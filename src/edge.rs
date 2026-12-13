use crate::{
    FAILURE_TTL, LINK_LIMIT, MediaRequest, PREVIEW_TTL,
    link::{Link, Post},
    needs_preview,
    providers::{
        self, Preview,
        http::{Client, read_text},
    },
    render,
};
use url::Position;
use worker::{Cache, Context, Env, Method, Request, Response, Result, event};

#[event(fetch)]
async fn fetch(mut req: Request, env: Env, ctx: Context) -> Result<Response> {
    let url = req.url()?;
    if url.path() == "/link" {
        if req.method() != Method::Post {
            return Response::error("Use POST.", 405);
        }
        let Ok(stream) = req.stream() else {
            return Response::error("Missing URL.", 400);
        };
        return match read_text(stream, LINK_LIMIT).await {
            Err(status) => Response::error("Invalid request body.", status),
            Ok(raw) => match Link::parse(&raw) {
                Some(link) => Response::ok(link.share_path),
                None => Response::error("Unsupported post URL.", 400),
            },
        };
    }
    if !matches!(req.method(), Method::Get | Method::Head) {
        return Response::error("Use GET or HEAD.", 405);
    }

    let origin = &url[..Position::BeforePath];
    if let Some(file) = url.path().strip_prefix("/stats/v1/") {
        let Some(footer) = render::footer::Footer::parse(file) else {
            return Response::error("Unknown footer.", 404);
        };
        let key = url[..Position::AfterPath].to_string();
        let cache = Cache::default();
        if let Ok(Some(response)) = cache.get(&key, false).await {
            return Ok(response);
        }
        let Ok(bytes) = footer.png() else {
            return Response::error("Image unavailable.", 500);
        };
        let mut response = Response::from_bytes(bytes)?;
        response.headers_mut().set("Content-Type", "image/png")?;
        response
            .headers_mut()
            .set("Cache-Control", render::footer::CACHE_CONTROL)?;
        if let Ok(copy) = response.cloned() {
            ctx.wait_until(async move {
                let _ = cache.put(key, copy).await;
            });
        }
        return Ok(response);
    }
    if let Some(path) = url.path().strip_prefix("/media/instagram/") {
        let media = path
            .split_once('/')
            .and_then(|(code, file)| MediaRequest::parse(code, file));
        if let Some(media) = media
            && let Some(data) = lookup(&media.post, origin, &env, &ctx).await
            && let Some(target) = media.url(&data)
        {
            return redirect(target);
        }
        return Response::error("Media unavailable.", 404);
    }
    let Some(link) = Link::parse(&url[Position::BeforePath..]) else {
        return Response::error("Unsupported post URL.", 404);
    };
    let mut response = if req
        .headers()
        .get("User-Agent")?
        .as_deref()
        .is_some_and(needs_preview)
        && let Some(data) = lookup(&link.post, origin, &env, &ctx).await
    {
        Response::from_html(render::page(&link, &data, Some(origin)))?
    } else {
        redirect(&link.original)?
    };
    response.headers_mut().set("Vary", "User-Agent")?;
    response.headers_mut().set("Cache-Control", "no-store")?;
    Ok(response)
}

fn redirect(target: &str) -> Result<Response> {
    let mut response = Response::empty()?.with_status(307);
    response.headers_mut().set("Location", target)?;
    Ok(response)
}

async fn lookup(post: &Post, origin: &str, env: &Env, ctx: &Context) -> Option<Preview> {
    let extra = matches!(post, Post::X(_))
        && env
            .var("FXTWITTER_COUNTS")
            .is_ok_and(|v| matches!(v.to_string().as_str(), "true" | "1"));
    // Store just the post. Each link keeps its own timestamp, gallery selection and target.
    let key = match post {
        Post::X(id) => format!("{origin}/x/{id}?extra={extra}"),
        Post::YouTube(id) => format!("{origin}/{id}"),
        Post::Instagram(code) => format!("{origin}/p/{code}"),
        Post::Bluesky { actor, key } => format!("{origin}/b/{key}?actor={actor}"),
    };
    let cache = Cache::open("previews-v3".into()).await;
    if let Ok(Some(mut response)) = cache.get(&key, false).await
        && let Ok(entry) = response.json::<Option<Preview>>().await
    {
        return entry;
    }
    let entry = providers::fetch(&Client::for_lookup(), post, extra)
        .await
        .ok();
    let ttl = if entry.is_some() {
        PREVIEW_TTL
    } else {
        FAILURE_TTL
    };
    let response = Response::builder()
        .with_header("Cache-Control", &format!("public, max-age={ttl}"))
        .and_then(|builder| builder.from_json(&entry));
    if let Ok(response) = response {
        ctx.wait_until(async move {
            let _ = cache.put(key, response).await;
        });
    }
    entry
}
