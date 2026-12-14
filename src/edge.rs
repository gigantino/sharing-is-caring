#[derive(spelter_worker::WorkerBindings)]
pub struct Settings {
    pub fxtwitter_counts: bool,
}

/// Build the same Worker for any stack and production domain.
#[cfg(all(feature = "deploy", not(target_arch = "wasm32")))]
pub fn site(stack: &str, domain: &str) -> spelter_cloudflare::Website {
    use spelter_cloudflare::{BrowserWasm, Website, WorkerBuild};

    let worker = WorkerBuild::rust()
        .profile("worker")
        .assets("assets")
        .browser(BrowserWasm::new("sharing-links", "pkg/links").feature("browser"));

    Website::new(stack, domain)
        .build(worker)
        .bindings(Settings {
            fxtwitter_counts: false,
        })
        .cpu_ms(20)
        .subrequests(8)
}

#[cfg(target_arch = "wasm32")]
mod runtime {
    use super::Settings;
    use crate::{
        Crawler, LINK_LIMIT, MediaRequest,
        link::{Link, Post},
        preview_ttl,
        providers::{
            self, Preview,
            http::{Client, read_text},
        },
        render,
    };
    use spelter_worker::WorkerBindings;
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

        let settings = Settings::from_env(&env)?;
        let origin = &url[..Position::BeforePath];
        if let Some(path) = url.path().strip_prefix("/media/instagram/") {
            let media = path
                .split_once('/')
                .and_then(|(code, file)| MediaRequest::parse(code, file));
            if let Some(media) = media
                && let Some(data) = lookup(&media.post, origin, &settings, &ctx).await
                && let Some(target) = media.url(&data)
            {
                return redirect(target);
            }
            return Response::error("Media unavailable.", 404);
        }
        let Some(link) = Link::parse(&url[Position::BeforePath..]) else {
            return Response::error("Unsupported post URL.", 404);
        };
        let mut response = if let Some(crawler) = req
            .headers()
            .get("User-Agent")?
            .as_deref()
            .and_then(Crawler::from_user_agent)
            && let Some(data) = lookup(&link.post, origin, &settings, &ctx).await
        {
            Response::from_html(render::page(&link, &data, Some(origin), crawler))?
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

    async fn lookup(
        post: &Post,
        origin: &str,
        settings: &Settings,
        ctx: &Context,
    ) -> Option<Preview> {
        let extra = matches!(post, Post::X(_)) && settings.fxtwitter_counts;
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
        let ttl = preview_ttl(post, entry.as_ref());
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
}
