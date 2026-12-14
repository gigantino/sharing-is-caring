use super::Result;
use url::Url;

const BODY_LIMIT: usize = 2 * 1024 * 1024;

#[cfg(not(target_arch = "wasm32"))]
pub use reqwest::Client;

#[cfg(target_arch = "wasm32")]
pub struct Client {
    deadline: u64,
}

#[cfg(target_arch = "wasm32")]
impl Client {
    pub fn for_lookup() -> Self {
        Self {
            deadline: worker::Date::now().as_millis() + 4000,
        }
    }
}

fn agent(url: &Url) -> &'static str {
    // Claude negotiates social card metadata by preview client.
    if url.domain() == Some("claude.ai") {
        "SharingIsCaring/0.1 (+https://sharing.sh; link preview compatible with Twitterbot/1.0)"
    } else {
        "SharingIsCaring/0.1 (link preview)"
    }
}

pub async fn get(client: &Client, url: Url) -> Result<String> {
    get_for(client, url, 3000).await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn get_for(client: &Client, url: Url, ms: u32) -> Result<String> {
    let user_agent = agent(&url);
    let mut response = client
        .get(url)
        .header("User-Agent", user_agent)
        .timeout(std::time::Duration::from_millis(ms.into()))
        .send()
        .await
        .map_err(|_| "request failed")?;
    if !response.status().is_success() {
        return Err(response.status().canonical_reason().unwrap_or("HTTP error"));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "read failed")? {
        if body.len() + chunk.len() > BODY_LIMIT {
            return Err("response too large");
        }
        body.extend_from_slice(&chunk);
    }
    String::from_utf8(body).map_err(|_| "invalid response")
}

#[cfg(target_arch = "wasm32")]
pub async fn get_for(client: &Client, url: Url, ms: u32) -> Result<String> {
    use worker::{Date, Fetch, Request, RequestInit, RequestRedirect, web_sys};
    let remaining = client.deadline.saturating_sub(Date::now().as_millis());
    if remaining == 0 {
        return Err("timeout");
    }
    let signal = web_sys::AbortSignal::timeout_with_u32(ms.min(remaining as u32)).into();
    let mut init = RequestInit::new();
    init.with_redirect(RequestRedirect::Manual);
    init.headers
        .set("User-Agent", agent(&url))
        .map_err(|_| "header")?;
    let request = Request::new_with_init(url.as_str(), &init).map_err(|_| "request")?;
    let mut response = Fetch::Request(request)
        .send_with_signal(&signal)
        .await
        .map_err(|_| "request failed")?;
    if !(200..300).contains(&response.status_code()) {
        return Err("HTTP error");
    }
    let stream = response.stream().map_err(|_| "missing response")?;
    read_text(stream, BODY_LIMIT)
        .await
        .map_err(|_| "invalid response")
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn read_text(
    mut stream: worker::ByteStream,
    limit: usize,
) -> std::result::Result<String, u16> {
    use futures_util::StreamExt;
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| 400u16)?;
        if bytes.len() + chunk.len() > limit {
            return Err(413);
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|_| 400)
}
