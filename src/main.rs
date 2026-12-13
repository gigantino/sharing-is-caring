use sharing_is_caring::{
    FAILURE_TTL, LINK_LIMIT, MediaRequest, PREVIEW_TTL, link, needs_preview, providers, render,
};
#[cfg(test)]
mod tests;

use axum::{
    Router,
    extract::{DefaultBodyLimit, OriginalUri, Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use link::{Link, Post};
use moka::{Expiry, future::Cache};
use providers::Preview;
use reqwest::{Client, Url};
use std::{
    env,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{net::TcpListener, sync::Semaphore, time::timeout};

type Entry = Option<Arc<Preview>>;

struct Expiration;

impl Expiry<Post, Entry> for Expiration {
    fn expire_after_create(&self, _: &Post, entry: &Entry, _: Instant) -> Option<Duration> {
        Some(Duration::from_secs(if entry.is_some() {
            PREVIEW_TTL
        } else {
            FAILURE_TTL
        }))
    }
}

struct App {
    client: Client,
    cache: Cache<Post, Entry>,
    slots: Semaphore,
    origin: Option<String>,
    fxtwitter_counts: bool,
}

impl App {
    fn new(origin: Option<String>) -> Self {
        Self {
            client: Client::builder()
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .user_agent("SharingIsCaring/0.1 (link preview)")
                .connect_timeout(Duration::from_secs(2))
                .timeout(Duration::from_secs(3))
                .build()
                .expect("HTTP client"),
            cache: Cache::builder()
                .max_capacity(1024)
                .expire_after(Expiration)
                .build(),
            slots: Semaphore::new(32),
            origin,
            fxtwitter_counts: matches!(env::var("FXTWITTER_COUNTS").as_deref(), Ok("true" | "1")),
        }
    }

    async fn lookup(&self, post: &Post) -> Entry {
        // get_with lets simultaneous crawler requests for one post share a single fetch.
        self.cache
            .get_with(post.clone(), async {
                let _slot = self.slots.try_acquire().ok()?;
                let result = timeout(
                    Duration::from_secs(4),
                    providers::fetch(&self.client, post, self.fxtwitter_counts),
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
    // Resolve public URLs once at startup. Never use a request's Host header in site metadata.
    let mut site = Router::new();
    for (path, mime, source) in [
        (
            "/",
            "text/html; charset=utf-8",
            include_str!("../assets/index.html"),
        ),
        (
            "/index.md",
            "text/markdown; charset=utf-8",
            include_str!("../assets/index.md"),
        ),
        (
            "/llms.txt",
            "text/plain; charset=utf-8",
            include_str!("../assets/llms.txt"),
        ),
        (
            "/openapi.json",
            "application/json",
            include_str!("../assets/openapi.json"),
        ),
        (
            "/robots.txt",
            "text/plain; charset=utf-8",
            include_str!("../assets/robots.txt"),
        ),
        (
            "/sitemap.xml",
            "application/xml",
            include_str!("../assets/sitemap.xml"),
        ),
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
        (
            "/icon.svg",
            "image/svg+xml",
            include_bytes!("../assets/icon.svg").as_slice(),
        ),
        (
            "/icon.png",
            "image/png",
            include_bytes!("../assets/icon.png").as_slice(),
        ),
        (
            "/social.png",
            "image/png",
            include_bytes!("../assets/social.png").as_slice(),
        ),
        (
            "/share.js",
            "text/javascript",
            include_bytes!("../assets/share.js").as_slice(),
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
        .route("/media/instagram/{code}/{file}", get(instagram_media))
        .route("/stats/v1/{file}", get(stats_image))
        .route("/{*link}", get(share))
        .with_state(app)
}

async fn stats_image(Path(file): Path<String>) -> Result<Response, StatusCode> {
    let footer = render::footer::Footer::parse(&file).ok_or(StatusCode::NOT_FOUND)?;
    let png = footer
        .png()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, render::footer::CACHE_CONTROL),
        ],
        png,
    )
        .into_response())
}

async fn make_link(raw: String) -> Result<String, StatusCode> {
    Link::parse(&raw)
        .map(|link| link.share_path)
        .ok_or(StatusCode::BAD_REQUEST)
}

async fn share(
    State(app): State<Arc<App>>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Response {
    let path = uri.path_and_query().unwrap().as_str();
    let Some(link) = Link::parse(path) else {
        return (StatusCode::NOT_FOUND, "Unsupported post URL.").into_response();
    };
    let mut response = if headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(needs_preview)
        && let Some(data) = app.lookup(&link.post).await
    {
        Html(render::page(&link, &data, app.origin.as_deref())).into_response()
    } else {
        Redirect::temporary(&link.original).into_response()
    };
    response
        .headers_mut()
        .insert(header::VARY, "User-Agent".parse().unwrap());
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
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
