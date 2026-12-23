use sharing_is_caring::{
    Crawler, LINK_LIMIT, MediaRequest, link, preview_ttl, providers, render, share_cache_control,
};
#[cfg(test)]
mod tests;

use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, OriginalUri, Path, State, rejection::StringRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use link::{Link, Post, Short};
use moka::{Expiry, future::Cache};
use providers::{
    Preview, ResolveError,
    translation::{self, Translations},
};
use reqwest::{Client, Url};
use std::{
    env,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{net::TcpListener, sync::Semaphore, time::timeout};

type Entry = Option<Arc<Preview>>;

#[derive(Clone)]
struct Card {
    png: Bytes,
    ttl: u64,
}

struct Expiration;

impl Expiry<String, Card> for Expiration {
    fn expire_after_create(&self, _: &String, card: &Card, _: Instant) -> Option<Duration> {
        Some(Duration::from_secs(card.ttl))
    }
}

impl Expiry<Post, Entry> for Expiration {
    fn expire_after_create(&self, post: &Post, entry: &Entry, _: Instant) -> Option<Duration> {
        Some(Duration::from_secs(preview_ttl(post, entry.as_deref())))
    }
}

struct App {
    client: Client,
    cache: Cache<Post, Entry>,
    cards: Cache<String, Card>,
    destinations: Cache<String, String>,
    translations: Cache<translation::Request, Translations>,
    slots: Semaphore,
    origin: Option<String>,
    x: providers::X,
}

impl App {
    fn new(origin: Option<String>) -> Self {
        Self {
            client: Client::builder()
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(2))
                .timeout(Duration::from_secs(3))
                .build()
                .expect("HTTP client"),
            cache: Cache::builder()
                .max_capacity(1024)
                .weigher(|_: &Post, entry: &Entry| {
                    let code = entry
                        .as_ref()
                        .and_then(|post| post.github.as_ref()?.code.as_ref());
                    match code {
                        Some(providers::github::Code::Source { text, .. }) => {
                            text.len().div_ceil(4096).max(1) as u32
                        }
                        _ => 1,
                    }
                })
                .expire_after(Expiration)
                .build(),
            destinations: Cache::builder()
                .max_capacity(1024)
                .time_to_live(Duration::from_secs(300))
                .build(),
            cards: Cache::builder()
                .max_capacity(4 * 1024 * 1024)
                .weigher(|key: &String, image: &Card| (key.len() + image.png.len()) as u32)
                .expire_after(Expiration)
                .build(),
            translations: Cache::builder()
                .max_capacity(1024)
                .time_to_live(Duration::from_secs(300))
                .build(),
            slots: Semaphore::new(32),
            origin,
            x: providers::X::default(),
        }
    }

    async fn parse_link(&self, input: &str) -> Result<Link, ResolveError> {
        if let Some(link) = Link::parse(input) {
            return Ok(link);
        }
        let short = Short::parse(input).ok_or(ResolveError::Invalid)?;
        if let Some(path) = self.destinations.get(&short.url).await
            && let Some(link) = Link::parse(&path)
        {
            return Ok(short.apply(link));
        }
        let _slot = self
            .slots
            .try_acquire()
            .map_err(|_| ResolveError::Unavailable)?;
        let link = timeout(
            Duration::from_secs(3),
            providers::resolve(&self.client, &short),
        )
        .await
        .unwrap_or(Err(ResolveError::Unavailable))?;
        self.destinations
            .insert(short.url.clone(), link.share_path.clone())
            .await;
        Ok(short.apply(link))
    }

    async fn translate(&self, link: &Link, preview: &Preview) -> Translations {
        let Some(request) = translation::Request::new(link, preview) else {
            return vec![];
        };
        self.translations
            .get_with(request.clone(), async {
                let Ok(_slot) = self.slots.try_acquire() else {
                    return vec![];
                };
                request.fetch(&self.client).await
            })
            .await
    }

    async fn telegram_video<'a>(
        &self,
        link: &Link,
        preview: &'a Preview,
        crawler: Crawler,
    ) -> Option<&'a str> {
        let _slot = self.slots.try_acquire().ok()?;
        sharing_is_caring::telegram_video(&self.client, link, preview, crawler).await
    }

    async fn lookup(&self, post: &Post) -> Entry {
        self.cache
            .get_with(post.clone(), async {
                let _slot = self.slots.try_acquire().ok()?;
                let result = timeout(
                    Duration::from_millis(providers::lookup_timeout_ms(post)),
                    providers::fetch(&self.client, post, &self.x),
                )
                .await
                .unwrap_or(Err("timeout"));
                match result {
                    Ok(data) => Some(Arc::new(data)),
                    Err(reason) => {
                        eprintln!("{} preview unavailable ({reason})", post.site());
                        None
                    }
                }
            })
            .await
    }
}

#[tokio::main]
async fn main() {
    let origin = env::var("PUBLIC_ORIGIN")
        .ok()
        .filter(|s| !s.is_empty())
        .map(|s| public_origin(&s).expect("PUBLIC_ORIGIN must be an HTTP(S) origin with no path"));
    let bind = env::var("BIND").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let listener = TcpListener::bind(&bind)
        .await
        .expect("cannot bind HTTP listener");
    eprintln!(
        "Sharing is Caring listening on {}",
        listener.local_addr().unwrap()
    );
    axum::serve(listener, router(Arc::new(App::new(origin))))
        .with_graceful_shutdown(shutdown())
        .await
        .unwrap();
}

fn public_origin(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    (matches!(url.scheme(), "https" | "http")
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none())
    .then(|| url.origin().ascii_serialization())
}

async fn shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).unwrap();
        tokio::select! {
            _ = term.recv() => {},
            _ = tokio::signal::ctrl_c() => {},
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}

fn router(app: Arc<App>) -> Router {
    macro_rules! text {
        ($path:literal, $mime:literal) => {
            ($path, $mime, include_str!(concat!("../assets", $path)))
        };
    }
    macro_rules! binary {
        ($path:literal, $mime:literal) => {
            (
                $path,
                $mime,
                include_bytes!(concat!("../assets", $path)).as_slice(),
            )
        };
    }
    let mut site = Router::new();
    for (path, mime, source) in [
        (
            "/",
            "text/html; charset=utf-8",
            include_str!("../assets/index.html"),
        ),
        text!("/index.md", "text/markdown; charset=utf-8"),
        text!("/llms.txt", "text/plain; charset=utf-8"),
        text!("/languages.txt", "text/plain; charset=utf-8"),
        text!("/openapi.json", "application/json"),
        text!("/robots.txt", "text/plain; charset=utf-8"),
        text!("/sitemap.xml", "application/xml"),
    ] {
        let content = match &app.origin {
            None => axum::body::Bytes::from_static(source.as_bytes()),
            Some(origin) => {
                let (_, host) = origin.split_once("://").unwrap();
                source
                    .replace("https://sharing.sh", origin)
                    .replace("`sharing.sh/`", &format!("`{host}/`"))
                    .replace(">sharing.sh/<", &format!(">{host}/<"))
                    .into()
            }
        };
        site = site.route(
            path,
            get(move || async move { ([(header::CONTENT_TYPE, mime)], content) }),
        );
    }
    for (path, mime, bytes) in [
        binary!("/icon.svg", "image/svg+xml"),
        binary!("/icon.png", "image/png"),
        binary!("/social.png", "image/png"),
        binary!("/share.js", "text/javascript"),
        binary!("/preview.js", "text/javascript"),
        binary!("/icon-192.png", "image/png"),
        binary!("/right-click.zip", "application/zip"),
        binary!("/app.webmanifest", "application/manifest+json"),
        (
            "/redirect.js",
            "text/javascript",
            include_bytes!("../assets/receive.js").as_slice(),
        ),
        (
            "/shorten.js",
            "text/javascript",
            include_bytes!("shorten.js").as_slice(),
        ),
    ] {
        site = site.route(
            path,
            get(move || async move { ([(header::CONTENT_TYPE, mime)], bytes) }),
        );
    }
    site.route("/healthz", get(async || "ok\n"))
        .route(
            "/link",
            post(make_link).layer(DefaultBodyLimit::max(LINK_LIMIT)),
        )
        .route(
            "/preview",
            post(preview).layer(DefaultBodyLimit::max(LINK_LIMIT)),
        )
        .route(
            "/receive",
            post(receive_share).layer(DefaultBodyLimit::max(sharing_is_caring::SHARE_FORM_LIMIT)),
        )
        .route("/media/instagram/{code}/{file}", get(instagram_media))
        .route("/card/{*link}", get(image_card))
        .route("/{*link}", get(share))
        .with_state(app)
}

async fn receive_share(form: Result<String, StringRejection>) -> Redirect {
    Redirect::to(&sharing_is_caring::received_share(
        &form.unwrap_or_default(),
    ))
}

async fn image_card(
    State(app): State<Arc<App>>,
    OriginalUri(uri): OriginalUri,
) -> Result<impl IntoResponse, StatusCode> {
    let path = uri.path_and_query().unwrap().as_str();
    let request = render::card_link(path).ok_or(StatusCode::NOT_FOUND)?;
    let card = app
        .cards
        .optionally_get_with(request.key(""), async {
            let data = app.lookup(&request.link.post).await?;
            let ttl = preview_ttl(&request.link.post, Some(&data));
            let _slot = app.slots.try_acquire().ok()?;
            let avatars = providers::github::avatars(&app.client, &data).await;
            tokio::task::spawn_blocking(move || {
                request.image(&data, &avatars).map(|png| Card {
                    png: png.into(),
                    ttl,
                })
            })
            .await
            .ok()?
        })
        .await
        .ok_or(StatusCode::NOT_FOUND)?;
    let cache = format!("public, max-age={}", card.ttl);
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CACHE_CONTROL, cache.as_str()),
        ],
        card.png,
    )
        .into_response())
}

fn link_error(error: ResolveError, invalid: StatusCode) -> Response {
    match error {
        ResolveError::Invalid => (invalid, "Unsupported post URL.").into_response(),
        ResolveError::Unavailable => (
            StatusCode::SERVICE_UNAVAILABLE,
            [(header::CACHE_CONTROL, "no-store")],
            "Upstream unavailable.",
        )
            .into_response(),
    }
}

async fn make_link(State(app): State<Arc<App>>, raw: String) -> Response {
    match app.parse_link(&raw).await {
        Ok(link) => link.share_path.into_response(),
        Err(error) => link_error(error, StatusCode::BAD_REQUEST),
    }
}

async fn preview(State(app): State<Arc<App>>, raw: String) -> Response {
    let link = match app.parse_link(&raw).await {
        Ok(link) => link,
        Err(error) => return link_error(error, StatusCode::BAD_REQUEST),
    };
    let Some(data) = app.lookup(&link.post).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let translations = app.translate(&link, &data).await;
    let payload = render::page(
        &link,
        &data,
        app.origin.as_deref(),
        Crawler::Preview,
        &translations,
    );
    (
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        payload,
    )
        .into_response()
}

async fn share(
    State(app): State<Arc<App>>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Response {
    let path = uri.path_and_query().unwrap().as_str();
    let link = match app.parse_link(path).await {
        Ok(link) => link,
        Err(error) => return link_error(error, StatusCode::NOT_FOUND),
    };
    let agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let crawler = Crawler::from_user_agent(agent);
    let mut response = if let Some(crawler) = crawler
        && let Some(data) = app.lookup(&link.post).await
    {
        if let Some(video) = app.telegram_video(&link, &data, crawler).await {
            Redirect::temporary(video).into_response()
        } else {
            let translations = app.translate(&link, &data).await;
            Html(render::page(
                &link,
                &data,
                app.origin.as_deref(),
                crawler,
                &translations,
            ))
            .into_response()
        }
    } else {
        Redirect::temporary(&link.into_destination(agent)).into_response()
    };
    response
        .headers_mut()
        .insert(header::VARY, HeaderValue::from_static("User-Agent"));
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(share_cache_control(crawler)),
    );
    response
}

async fn instagram_media(
    State(app): State<Arc<App>>,
    Path((code, file)): Path<(String, String)>,
) -> Result<Redirect, StatusCode> {
    let media = MediaRequest::parse(&code, &file).ok_or(StatusCode::NOT_FOUND)?;
    let data = app.lookup(&media.post).await.ok_or(StatusCode::NOT_FOUND)?;
    let url = media.url(&data).ok_or(StatusCode::NOT_FOUND)?;
    Ok(Redirect::temporary(url))
}
