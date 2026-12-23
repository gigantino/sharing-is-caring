use super::Result;
use url::Url;

const HUB_LIMIT: usize = 192 * 1024;
const BODY_LIMIT: usize = 2 * 1024 * 1024;

#[cfg(not(target_arch = "wasm32"))]
pub use reqwest::Client;

#[cfg(target_arch = "wasm32")]
pub struct Client {
    deadline: u64,
    remaining: std::cell::Cell<u8>,
}

#[cfg(target_arch = "wasm32")]
impl Client {
    pub fn for_lookup(requests: u8) -> Self {
        Self::with_budget(requests, 4000)
    }

    fn with_budget(requests: u8, ms: u64) -> Self {
        Self {
            deadline: worker::Date::now().as_millis() + ms,
            remaining: std::cell::Cell::new(requests),
        }
    }

    pub fn for_post(post: &crate::link::Post, requests: u8) -> Self {
        Self::with_budget(requests, super::lookup_timeout_ms(post))
    }

    fn reserve(&self) -> Result<()> {
        self.remaining
            .set(self.remaining().checked_sub(1).ok_or("request limit")?);
        Ok(())
    }

    pub(super) async fn service(
        &self,
        service: &worker::Fetcher,
        url: String,
    ) -> Result<worker::Response> {
        use futures_util::future::{Either, select};
        use std::{pin::pin, time::Duration};

        self.reserve()?;
        let request = pin!(service.fetch(url, None));
        let timeout = worker::Delay::from(Duration::from_secs(5));
        match select(request, timeout).await {
            Either::Left((response, _)) => response.map_err(|_| "service unavailable"),
            Either::Right(_) => Err("service timeout"),
        }
    }

    pub fn remaining(&self) -> u8 {
        self.remaining.get()
    }

    pub fn release_reservation(&self, requests: u8) {
        self.remaining.set(self.remaining.get() + requests);
    }
}

fn agent(url: &Url) -> &'static str {
    // Claude negotiates social card metadata by preview client.
    if url.domain() == Some("claude.ai") {
        "SharingIsCaring/0.1 (+https://sharing.sh; link preview compatible with Twitterbot/1.0)"
    } else if url.domain() == Some("x.com") {
        "SharingIsCaring/0.1 (+https://sharing.sh; link preview compatible with Discordbot/2.0)"
    } else {
        "SharingIsCaring/0.1 (link preview)"
    }
}

pub async fn get(client: &Client, url: Url) -> Result<String> {
    get_for(client, url, 3000).await
}

pub async fn get_for(client: &Client, url: Url, ms: u32) -> Result<String> {
    let bytes = request(client, url, ms, Read::Full(BODY_LIMIT)).await?;
    String::from_utf8(bytes).map_err(|_| "invalid response")
}

pub(super) async fn between(
    client: &Client,
    url: Url,
    ms: u32,
    start: &[u8],
    end: &[u8],
    limit: usize,
) -> Result<Option<String>> {
    let mut scan = Between::new(start, end, limit);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut response = send(client, url, ms, None).await?;
        status(response.status().as_u16(), Read::Full(BODY_LIMIT))?;
        while let Some(chunk) = response.chunk().await.map_err(|_| "read failed")? {
            if scan.push(&chunk)? {
                break;
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        use futures_util::StreamExt;
        let mut response = send(client, &url, ms, None).await?;
        status(response.status_code(), Read::Full(BODY_LIMIT))?;
        let mut stream = response.stream().map_err(|_| "missing response")?;
        while let Some(chunk) = stream.next().await {
            if scan.push(&chunk.map_err(|_| "invalid response")?)? {
                break;
            }
        }
    }
    scan.finish()
}

struct Between<'a> {
    start: &'a [u8],
    end: &'a [u8],
    limit: usize,
    scanned: usize,
    start_match: Option<usize>,
    bytes: Vec<u8>,
}

impl<'a> Between<'a> {
    fn new(start: &'a [u8], end: &'a [u8], limit: usize) -> Self {
        debug_assert!(!start.is_empty() && !end.is_empty());
        Self {
            start,
            end,
            limit: limit.min(BODY_LIMIT),
            scanned: 0,
            start_match: Some(0),
            bytes: Vec::new(),
        }
    }

    fn push(&mut self, mut chunk: &[u8]) -> Result<bool> {
        if chunk.len() > BODY_LIMIT - self.scanned {
            return Err("response too large");
        }
        self.scanned += chunk.len();
        if let Some(n) = self.start_match {
            let pos = marker_position(&self.start[..n], chunk, self.start, false);
            let matched = n + chunk.len() - pos;
            if matched < self.start.len() {
                self.start_match = Some(matched);
                return Ok(false);
            }
            chunk = &chunk[pos + self.start.len() - n..];
            self.start_match = None;
        }

        let remaining = self.limit + self.end.len() - self.bytes.len();
        let chunk = &chunk[..chunk.len().min(remaining)];
        let pos = marker_position(&self.bytes, chunk, self.end, true);
        if pos > self.limit {
            return Err("response too large");
        }
        if pos + self.end.len() <= self.bytes.len() + chunk.len() {
            self.bytes.truncate(pos);
            self.bytes
                .extend_from_slice(&chunk[..pos - self.bytes.len()]);
            return Ok(true);
        }
        self.bytes.extend_from_slice(chunk);
        Ok(false)
    }

    fn finish(self) -> Result<Option<String>> {
        if self.start_match.is_some() {
            return Ok(None);
        }
        if self.bytes.len() > self.limit {
            return Err("response too large");
        }
        String::from_utf8(self.bytes)
            .map(Some)
            .map_err(|_| "invalid response")
    }
}

fn marker_position(previous: &[u8], chunk: &[u8], marker: &[u8], insensitive: bool) -> usize {
    let matches = |a: &[u8], b: &[u8]| {
        if insensitive {
            a.eq_ignore_ascii_case(b)
        } else {
            a[0] == b[0] && a == b
        }
    };
    let overlap = marker.len() - 1;
    for i in previous.len().saturating_sub(overlap)..previous.len() {
        let (left, right) = marker.split_at(previous.len() - i);
        let n = right.len().min(chunk.len());
        if matches(&previous[i..], left) && (n == 0 || matches(&chunk[..n], &right[..n])) {
            return i;
        }
    }
    if let Some(i) = chunk.windows(marker.len()).position(|s| matches(s, marker)) {
        return previous.len() + i;
    }
    let partial = (chunk.len().saturating_sub(overlap)..chunk.len())
        .find(|&i| matches(&chunk[i..], &marker[..chunk.len() - i]));
    previous.len() + partial.unwrap_or(chunk.len())
}

pub(super) async fn hub_json(client: &Client, url: Url) -> Result<serde_json::Value> {
    let data = request(client, url, 2000, Read::Hub).await?;
    serde_json::from_slice(&data).map_err(|_| "invalid Hub response")
}

pub(super) async fn github_json(client: &Client, url: Url) -> Result<serde_json::Value> {
    async fn get(client: &Client, url: Url) -> Result<serde_json::Value> {
        let data = request(client, url, 2500, Read::GitHub).await?;
        serde_json::from_slice(&data).map_err(|_| "invalid JSON")
    }
    let data = get(client, url).await?;
    // A renamed repository returns a 301 with its stable numeric API URL.
    // Follow at most one move and only within GitHub's repository API.
    if data["message"] == "Moved Permanently" {
        let target = data["url"]
            .as_str()
            .filter(|s| {
                s.strip_prefix("https://api.github.com/repositories/")
                    .and_then(|path| path.split('/').next())
                    .is_some_and(|id| id.parse::<u64>().is_ok())
            })
            .ok_or("unexpected GitHub redirect")?;
        return get(client, Url::parse(target).map_err(|_| "invalid redirect")?).await;
    }
    Ok(data)
}

pub(super) async fn prefix(client: &Client, url: Url, bytes: usize) -> Result<Vec<u8>> {
    request(client, url, 3000, Read::Prefix(bytes)).await
}

pub(super) async fn github_page(client: &Client, url: Url, bytes: usize) -> Result<Vec<u8>> {
    request(client, url, 3000, Read::GitHubPage(bytes)).await
}

pub(super) async fn github_diff(client: &Client, url: Url, bytes: usize) -> Result<Vec<u8>> {
    request(client, url, 2000, Read::Diff(bytes)).await
}

pub(super) async fn github_sidebar(client: &Client, url: Url) -> Result<serde_json::Value> {
    let data = request(client, url, 1750, Read::Sidebar { follow: true }).await?;
    serde_json::from_slice(&data).map_err(|_| "invalid GitHub sidebar")
}

pub(super) async fn avatar(client: &Client, url: Url) -> Result<Vec<u8>> {
    request(client, url, 750, Read::Full(32 * 1024)).await
}

pub(super) async fn github_count(client: &Client, mut url: Url) -> Result<u64> {
    url.query_pairs_mut().append_pair("per_page", "1");
    let (body, count) = request_with_count(client, url, 1250, Read::FirstPage).await?;
    if let Some(n) = count {
        return Ok(n);
    }
    let mut chars = body.into_iter().filter(|c| !c.is_ascii_whitespace());
    match (chars.next(), chars.next()) {
        (Some(b'['), Some(b']')) => Ok(0),
        (Some(b'['), Some(b'{')) => Ok(1),
        _ => Err("invalid GitHub page"),
    }
}

fn last_page(links: &str) -> Result<u64> {
    links
        .split(',')
        .find_map(|part| {
            let target = part
                .trim()
                .strip_suffix(r#">; rel="last""#)?
                .strip_prefix('<')?;
            let url = Url::parse(target).ok()?;
            url.query_pairs().find(|(k, _)| k == "page")?.1.parse().ok()
        })
        .ok_or("missing last page")
}

#[derive(Clone, Copy)]
enum Read {
    Hub,
    GitHub,
    FirstPage,
    Diff(usize),
    GitHubPage(usize),
    Sidebar { follow: bool },
    Full(usize),
    Prefix(usize),
}

impl Read {
    fn redirect(self, status: u16) -> bool {
        status == 301 || matches!(self, Self::Hub) && matches!(status, 302 | 307 | 308)
    }

    fn moved(self, old: &Url, location: &str) -> Option<(Url, Self)> {
        if matches!(self, Self::Hub) {
            let prefix = match old.path().split('/').nth(2)? {
                "models" => "/api/models/",
                "datasets" => "/api/datasets/",
                "spaces" => "/api/spaces/",
                _ => return None,
            };
            let target = location
                .strip_prefix("https://huggingface.co")
                .unwrap_or(location);
            let path = target.split('?').next()?;
            let (owner, repo) = path.strip_prefix(prefix)?.split_once('/')?;
            if ![owner, repo].iter().all(|s| {
                !matches!(*s, "" | "." | "..")
                    && s.len() <= 96
                    && s.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            }) {
                return None;
            }
            let mut url = old.clone();
            url.set_path(path);
            return Some((url, Self::Full(HUB_LIMIT)));
        }
        let next = match self {
            Self::GitHubPage(limit) => Self::Prefix(limit),
            Self::Sidebar { follow: true } => Self::Sidebar { follow: false },
            _ => return None,
        };
        let new = location.strip_prefix("https://github.com/")?;
        let mut path = new.splitn(3, '/');
        for segment in [path.next()?, path.next()?] {
            if matches!(segment, "" | "." | "..")
                || !segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            {
                return None;
            }
        }
        let route = old.path().strip_prefix('/')?.splitn(3, '/').nth(2);
        if old.host_str()? != "github.com" || path.next() != route {
            return None;
        }
        Some((Url::parse(location).ok()?, next))
    }

    fn header(self) -> Option<(&'static str, String)> {
        match self {
            Self::Prefix(n) | Self::GitHubPage(n) => Some(("Range", format!("bytes=0-{}", n - 1))),
            Self::GitHub | Self::FirstPage => {
                Some(("Accept", "application/vnd.github.text+json".into()))
            }
            Self::Hub | Self::Sidebar { .. } => Some(("Accept", "application/json".into())),
            Self::Diff(_) => Some(("Accept", "application/vnd.github.diff".into())),
            _ => None,
        }
    }

    // Some upstreams ignore Range. Drop the stream as soon as the requested
    // prefix is available, but never accept a partial API response.
    fn append(self, bytes: &mut Vec<u8>, chunk: &[u8]) -> Result<bool> {
        match self {
            Self::Prefix(n) | Self::GitHubPage(n) | Self::Diff(n) => {
                bytes.extend_from_slice(&chunk[..chunk.len().min(n - bytes.len())]);
                Ok(bytes.len() == n)
            }
            Self::Hub => Self::Full(HUB_LIMIT).append(bytes, chunk),
            Self::GitHub => Self::Full(512 * 1024).append(bytes, chunk),
            Self::FirstPage => Self::Prefix(128).append(bytes, chunk),
            Self::Sidebar { .. } => Self::Full(16 * 1024).append(bytes, chunk),
            Self::Full(n) if chunk.len() > n - bytes.len() => Err("response too large"),
            Self::Full(_) => {
                bytes.extend_from_slice(chunk);
                Ok(false)
            }
        }
    }
}

fn status(code: u16, read: Read) -> Result<()> {
    match code {
        200..=299 => Ok(()),
        404 if matches!(read, Read::Hub) => Err("Hub not found"),
        403 | 429 => Err("rate limited"),
        500..=599 => Err("server error"),
        301 if matches!(read, Read::GitHub) => Ok(()),
        _ => Err("HTTP error"),
    }
}

async fn request(client: &Client, url: Url, ms: u32, read: Read) -> Result<Vec<u8>> {
    Ok(request_with_count(client, url, ms, read).await?.0)
}

pub(super) async fn redirect_location(
    client: &Client,
    url: Url,
    ms: u32,
) -> Result<Option<String>> {
    #[cfg(not(target_arch = "wasm32"))]
    let (status, location) = {
        let response = send(client, url, ms, None).await?;
        let location = response
            .headers()
            .get("location")
            .and_then(|v| std::str::from_utf8(v.as_bytes()).ok())
            .map(str::to_owned);
        (response.status().as_u16(), location)
    };
    #[cfg(target_arch = "wasm32")]
    let (status, location) = {
        let response = send(client, &url, ms, None).await?;
        (
            response.status_code(),
            response.headers().get("Location").ok().flatten(),
        )
    };
    match status {
        301 | 302 | 303 | 307 | 308 => Ok(location),
        403 | 408 | 429 | 500..=599 => Err("unavailable"),
        _ => Ok(None),
    }
}

pub(crate) async fn size(client: &Client, url: Url, ms: u32) -> Result<u64> {
    let range = Some(("Range", "bytes=0-0".into()));
    #[cfg(not(target_arch = "wasm32"))]
    let (status, range) = {
        let response = send(client, url, ms, range).await?;
        let range = response
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        (response.status().as_u16(), range)
    };
    #[cfg(target_arch = "wasm32")]
    let (status, range) = {
        let response = send(client, &url, ms, range).await?;
        (
            response.status_code(),
            response.headers().get("Content-Range").ok().flatten(),
        )
    };
    range
        .filter(|_| status == 206)
        .and_then(|range| range.rsplit_once('/')?.1.parse().ok())
        .ok_or("unknown size")
}

#[cfg(not(target_arch = "wasm32"))]
async fn send(
    client: &Client,
    url: Url,
    ms: u32,
    header: Option<(&str, String)>,
) -> Result<reqwest::Response> {
    let agent = agent(&url);
    let mut request = client
        .get(url)
        .header("User-Agent", agent)
        .timeout(std::time::Duration::from_millis(ms.into()));
    if let Some((name, value)) = header {
        request = request.header(name, value);
    }
    request.send().await.map_err(|_| "request failed")
}

#[cfg(not(target_arch = "wasm32"))]
async fn request_with_count(
    client: &Client,
    url: Url,
    ms: u32,
    read: Read,
) -> Result<(Vec<u8>, Option<u64>)> {
    let mut response = send(client, url, ms, read.header()).await?;
    if read.redirect(response.status().as_u16())
        && let Some(location) = response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
        && let Some((new, next)) = read.moved(response.url(), location)
    {
        return Box::pin(request_with_count(client, new, ms, next)).await;
    }
    status(response.status().as_u16(), read)?;
    if matches!(read, Read::FirstPage)
        && let Some(link) = response.headers().get("link")
    {
        return Ok((
            vec![],
            Some(last_page(link.to_str().map_err(|_| "invalid Link")?)?),
        ));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "read failed")? {
        if read.append(&mut body, &chunk)? {
            break;
        }
    }
    Ok((body, None))
}

#[cfg(target_arch = "wasm32")]
async fn send(
    client: &Client,
    url: &Url,
    ms: u32,
    header: Option<(&str, String)>,
) -> Result<worker::Response> {
    use worker::{Date, Fetch, Request, RequestInit, RequestRedirect, web_sys};
    let remaining = client.deadline.saturating_sub(Date::now().as_millis());
    if remaining == 0 {
        return Err("timeout");
    }
    client.reserve()?;
    let signal = web_sys::AbortSignal::timeout_with_u32(ms.min(remaining as u32)).into();
    let mut init = RequestInit::new();
    init.with_redirect(RequestRedirect::Manual);
    init.headers
        .set("User-Agent", agent(url))
        .map_err(|_| "header")?;
    if let Some((name, value)) = header {
        init.headers.set(name, &value).map_err(|_| "header")?;
    }
    let request = Request::new_with_init(url.as_str(), &init).map_err(|_| "request")?;
    Fetch::Request(request)
        .send_with_signal(&signal)
        .await
        .map_err(|_| "request failed")
}

#[cfg(target_arch = "wasm32")]
async fn request_with_count(
    client: &Client,
    url: Url,
    ms: u32,
    read: Read,
) -> Result<(Vec<u8>, Option<u64>)> {
    let mut response = send(client, &url, ms, read.header()).await?;
    if read.redirect(response.status_code())
        && let Ok(Some(location)) = response.headers().get("Location")
        && let Some((new, next)) = read.moved(&url, &location)
    {
        return Box::pin(request_with_count(client, new, ms, next)).await;
    }
    status(response.status_code(), read)?;
    if matches!(read, Read::FirstPage)
        && let Some(link) = response.headers().get("link").map_err(|_| "invalid Link")?
    {
        return Ok((vec![], Some(last_page(&link)?)));
    }
    let stream = response.stream().map_err(|_| "missing response")?;
    read_stream(stream, read)
        .await
        .map(|bytes| (bytes, None))
        .map_err(|status| {
            if status == 413 {
                "response too large"
            } else {
                "invalid response"
            }
        })
}

#[cfg(target_arch = "wasm32")]
async fn read_stream(
    mut stream: worker::ByteStream,
    read: Read,
) -> std::result::Result<Vec<u8>, u16> {
    use futures_util::StreamExt;
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| 400u16)?;
        if read.append(&mut bytes, &chunk).map_err(|_| 413u16)? {
            break;
        }
    }
    Ok(bytes)
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn read_text(
    stream: worker::ByteStream,
    limit: usize,
) -> std::result::Result<String, u16> {
    String::from_utf8(read_stream(stream, Read::Full(limit)).await?).map_err(|_| 400)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_at_the_first_closing_tag_after_the_marker() {
        let page = b"\xff</script>playeplayer = hello</ScRiPt>\xff";
        for size in 1..=page.len() {
            let mut scan = Between::new(b"player = ", b"</script>", 5);
            let mut chunks = page.chunks(size);
            assert!(chunks.any(|chunk| scan.push(chunk).unwrap()));
            assert_eq!(scan.finish().unwrap().as_deref(), Some("hello"));
        }
    }

    #[test]
    fn returns_only_the_suffix_at_eof() {
        let mut scan = Between::new(b"start", b"end", 5);
        assert!(!scan.push(b"prefixsta").unwrap());
        assert_eq!(scan.finish().unwrap(), None);
        let mut scan = Between::new(b"start", b"end", 5);
        assert!(!scan.push(b"prefixstartvalue").unwrap());
        assert_eq!(scan.finish().unwrap().as_deref(), Some("value"));
    }

    #[test]
    fn bounds_both_the_prefix_and_the_capture() {
        let mut scan = Between::new(b"start", b"end", 5);
        assert!(!scan.push(&vec![0; BODY_LIMIT]).unwrap());
        assert!(scan.bytes.is_empty());
        assert_eq!(scan.push(b"x"), Err("response too large"));

        let mut scan = Between::new(b"start", b"end", 5);
        assert_eq!(scan.push(b"startvalues"), Err("response too large"));
        let mut scan = Between::new(b"start", b"end", 5);
        assert!(!scan.push(b"startvalueen").unwrap());
        assert_eq!(scan.finish(), Err("response too large"));
    }
}
