use crate::providers::X;

#[cfg_attr(not(target_arch = "wasm32"), derive(Default))]
#[derive(spelter_worker::Worker)]
pub struct Sharing {
    #[binding(flatten)]
    pub x: X,
}

#[cfg(any(target_arch = "wasm32", feature = "deploy"))]
const SUBREQUEST_LIMIT: u8 = 11;

#[cfg(all(feature = "deploy", not(target_arch = "wasm32")))]
impl Sharing {
    pub fn site(self, stack: &str, domain: &str) -> spelter_cloudflare::Website {
        use spelter_cloudflare::{BrowserWasm, Website};

        Website::new(stack, domain, self)
            .profile("worker")
            .assets("assets")
            .browser(BrowserWasm::new("sharing-links", "pkg/links").feature("browser"))
            .cpu_ms(20)
            .subrequests(u32::from(SUBREQUEST_LIMIT))
    }
}

#[cfg(target_arch = "wasm32")]
mod runtime {
    use super::{SUBREQUEST_LIMIT, Sharing};
    use crate::{
        Crawler, LINK_LIMIT, MediaRequest,
        link::{Link, Post, Short},
        preview_ttl,
        providers::{
            self, Preview, ResolveError,
            http::{Client, read_text},
            translation::{self, Translations},
        },
        render, share_cache_control,
    };
    use worker::{Cache, Context, Method, Request, Response, ResponseBuilder, Result};

    const CACHE_OPS_PER_ENTRY: u8 = 2;
    const SHORT_LINK_RESERVATION: u8 = CACHE_OPS_PER_ENTRY;
    const PREVIEW_REQUESTS: u8 = SUBREQUEST_LIMIT - SHORT_LINK_RESERVATION - CACHE_OPS_PER_ENTRY;
    const IMAGE_REQUESTS: u8 = PREVIEW_REQUESTS - CACHE_OPS_PER_ENTRY;

    impl spelter_worker::Fetch for Sharing {
        async fn fetch(&self, mut req: Request, ctx: Context) -> Result<Response> {
            let url = req.inner().url();
            let Some((_, rest)) = url.split_once("://") else {
                return Response::error("Invalid URL.", 400);
            };
            let start = url.len() - rest.len() + rest.find('/').unwrap_or(rest.len());
            let (origin, path_and_query) = url.split_at(start);
            let path = path_and_query.split('?').next().unwrap_or_default();
            let preview = path == "/preview";
            let input = if preview || matches!(path, "/link" | "/receive") {
                if req.method() != Method::Post {
                    return Response::error("Use POST.", 405);
                }
                let Ok(stream) = req.stream() else {
                    return Response::error("Missing URL.", 400);
                };
                let limit = if path == "/receive" {
                    crate::SHARE_FORM_LIMIT
                } else {
                    LINK_LIMIT
                };
                match read_text(stream, limit).await {
                    result if path == "/receive" => {
                        let raw = result.unwrap_or_default();
                        return Ok(Response::builder()
                            .with_status(303)
                            .with_header("Location", &crate::received_share(&raw))?
                            .with_header("Cache-Control", "no-store")?
                            .empty());
                    }
                    Err(status) => return Response::error("Invalid request body.", status),
                    Ok(raw) => Some(raw),
                }
            } else if matches!(req.method(), Method::Get | Method::Head) {
                None
            } else {
                return Response::error("Use GET or HEAD.", 405);
            };

            if path.starts_with("/media/x/") {
                if !super::X::video_path(path_and_query) {
                    return Response::error("Unknown video.", 404);
                }
                let mut media = Request::new(&url, req.method())?;
                if let Some(range) = req.headers().get("Range")? {
                    media.headers_mut()?.set("Range", &range)?;
                }
                return self.x.x_widget.fetch_request(media).await;
            }
            if path.starts_with("/card/") {
                let Some(card) = render::card_link(path_and_query) else {
                    return Response::error("Unknown card.", 404);
                };
                let link = &card.link;
                let key = card.key(origin);
                let namespace = match link.post {
                    Post::GitHub(crate::link::GitHub::Repository, _) => render::REPOSITORY_CARDS,
                    Post::HuggingFace(..) => render::HUB_CARDS,
                    _ => "github-cards",
                };
                let cache = Cache::open(namespace.into()).await;
                if let Ok(Some(response)) = cache.get(key.as_str(), false).await {
                    return Ok(response);
                }
                let client = Client::for_lookup(IMAGE_REQUESTS);
                let Some(post) = self.lookup(&link.post, origin, &ctx, Some(&client)).await else {
                    return Response::error("Post unavailable.", 404);
                };
                let avatars = providers::github::avatars(&client, &post).await;
                let Some(png) = card.image(&post, &avatars) else {
                    return Response::error("Image unavailable.", 404);
                };
                let ttl = preview_ttl(&link.post, Some(&post));
                let mut response = Response::from_bytes(png)?;
                let headers = response.headers_mut();
                headers.set("Content-Type", "image/png")?;
                headers.set("X-Content-Type-Options", "nosniff")?;
                headers.set("Cache-Control", &format!("public, max-age={ttl}"))?;
                if let Ok(copy) = response.cloned() {
                    ctx.wait_until(async move {
                        let _ = cache.put(key, copy).await;
                    });
                }
                return Ok(response);
            }
            if let Some(path) = path.strip_prefix("/media/instagram/") {
                let media = path
                    .split_once('/')
                    .and_then(|(code, file)| MediaRequest::parse(code, file));
                if let Some(media) = media
                    && let Some(data) = self.lookup(&media.post, origin, &ctx, None).await
                    && let Some(target) = media.url(&data)
                {
                    return redirect(Response::builder(), target);
                }
                return Response::error("Media unavailable.", 404);
            }
            let (link, resolved) =
                match parse_link(input.as_deref().unwrap_or(path_and_query), origin, &ctx).await {
                    Ok(result) => result,
                    Err(error) => {
                        return link_error(error, if input.is_some() { 400 } else { 404 });
                    }
                };
            if path == "/link" {
                return Response::ok(link.share_path);
            }
            let agent = req.headers().get("User-Agent")?.unwrap_or_default();
            let crawler = if preview {
                Some(Crawler::Preview)
            } else {
                Crawler::from_user_agent(&agent)
            };
            let response = if crawler.is_some() {
                share_response(crawler)?
            } else {
                thread_local! {
                    static VISITOR: ResponseBuilder = share_response(None).expect("fixed share headers");
                }
                VISITOR.with(Clone::clone)
            };
            let translate = if link.post.can_translate() && !link.languages.is_empty() {
                CACHE_OPS_PER_ENTRY + link.languages.len().min(2) as u8
            } else {
                0
            };
            let reserved = u8::from(resolved) + translate;
            let client = (reserved > 0 && crawler.is_some())
                .then(|| Client::for_post(&link.post, PREVIEW_REQUESTS.saturating_sub(reserved)));
            if let Some(crawler) = crawler
                && let Some(data) = self.lookup(&link.post, origin, &ctx, client.as_ref()).await
            {
                let client = Client::for_lookup(1);
                if let Some(video) = crate::telegram_video(&client, &link, &data, crawler).await {
                    return redirect(response, video);
                }
                let translations = translations(&link, &data, origin, &ctx).await;
                let payload = render::page(&link, &data, Some(origin), crawler, &translations);
                if preview {
                    return Ok(response
                        .with_header("Content-Type", "application/json")?
                        .fixed(payload.into_bytes()));
                }
                return response.from_html(payload);
            }
            if preview {
                return Response::error("Preview unavailable.", 404);
            }
            redirect(response, &link.into_destination(&agent))
        }
    }

    async fn parse_link(
        input: &str,
        origin: &str,
        ctx: &Context,
    ) -> std::result::Result<(Link, bool), ResolveError> {
        if let Some(link) = Link::parse(input) {
            return Ok((link, false));
        }
        let short = Short::parse(input).ok_or(ResolveError::Invalid)?;
        let key = format!(
            "{origin}/destinations/{}",
            short.url.trim_start_matches("https://")
        );
        let cache = Cache::open("destinations-v1".into()).await;
        if let Ok(Some(mut response)) = cache.get(&key, false).await
            && let Ok(path) = response.json::<String>().await
            && let Some(link) = Link::parse(&path)
        {
            return Ok((short.apply(link), true));
        }
        let link = providers::resolve(&Client::for_lookup(1), &short).await?;
        store(cache, key, &link.share_path, 300, ctx);
        Ok((short.apply(link), true))
    }

    fn link_error(error: ResolveError, invalid: u16) -> Result<Response> {
        match error {
            ResolveError::Invalid => Response::error("Unsupported post URL.", invalid),
            ResolveError::Unavailable => {
                let mut response = Response::error("Upstream unavailable.", 503)?;
                response.headers_mut().set("Cache-Control", "no-store")?;
                Ok(response)
            }
        }
    }

    async fn translations(
        link: &Link,
        preview: &Preview,
        origin: &str,
        ctx: &Context,
    ) -> Translations {
        let Some(request) = translation::Request::new(link, preview) else {
            return vec![];
        };
        let key = format!("{origin}/translations/{:016x}", digest(&request));
        let cache = Cache::open("translations-v1".into()).await;
        if let Ok(Some(mut response)) = cache.get(&key, false).await
            && let Ok(entry) = response.json::<Translations>().await
        {
            return entry;
        }
        let entry = request.fetch(&Client::for_lookup(2)).await;
        let ttl = if entry.iter().all(Option::is_some) {
            3600
        } else {
            60
        };
        store(cache, key, &entry, ttl, ctx);
        entry
    }

    fn digest(key: &impl std::hash::Hash) -> u64 {
        use std::hash::{DefaultHasher, Hasher};
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        hasher.finish()
    }

    fn share_response(crawler: Option<Crawler>) -> Result<ResponseBuilder> {
        Response::builder()
            .with_header("Vary", "User-Agent")?
            .with_header("Cache-Control", share_cache_control(crawler))
    }

    fn redirect(response: ResponseBuilder, target: &str) -> Result<Response> {
        Ok(response
            .with_status(307)
            .with_header("Location", target)?
            .empty())
    }

    impl Sharing {
        async fn lookup(
            &self,
            post: &Post,
            origin: &str,
            ctx: &Context,
            image_client: Option<&Client>,
        ) -> Option<Preview> {
            let key = match post {
                Post::Research(..) | Post::HuggingFace(crate::link::Hub::Paper, _) => {
                    format!("{origin}/research-v1/{:016x}", digest(post))
                }
                Post::GitHub(crate::link::GitHub::Repository, _) => {
                    format!("{origin}/repository-v4/{:016x}", digest(post))
                }
                Post::GitHub(..) => format!("{origin}/github/{:016x}", digest(post)),
                Post::HuggingFace(..) => format!("{origin}/hf/{:016x}", digest(post)),
                Post::Shared(kind, id) => format!("{origin}{}", kind.path(id)),
                Post::X(id) => format!("{origin}/x/{id}?widget=3"),
                Post::Reddit(id) => format!("{origin}/rd/{id}"),
                Post::SoundCloud(path) => format!("{origin}/soundcloud-v3/{path}"),
                Post::TikTok(id) => format!("{origin}/tt/{id}"),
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
            let page_client;
            let client = match image_client {
                Some(client) => client,
                None => {
                    page_client = Client::for_post(post, PREVIEW_REQUESTS);
                    &page_client
                }
            };
            let mut entry = providers::fetch(client, post, &self.x).await.ok();
            if matches!(post, Post::X(_))
                && let Some(data) = entry.as_mut()
            {
                let quoted = data.quote.iter_mut().flat_map(|q| &mut q.post.media);
                for media in data.media.iter_mut().chain(quoted) {
                    if let Some(video) = &mut media.video
                        && video.starts_with("/media/x/")
                    {
                        video.insert_str(0, origin);
                    }
                }
            }
            if let Some(client) = image_client {
                client.release_reservation(SHORT_LINK_RESERVATION);
                if let Some(preview) = entry.as_ref()
                    && providers::github::portrait_requests(preview)
                        > usize::from(client.remaining())
                {
                    client.release_reservation(1);
                    return entry;
                }
            }
            if matches!(post, Post::X(_)) && entry.as_ref().is_none_or(|p| p.fallback) {
                return entry;
            }
            let ttl = entry
                .as_ref()
                .and_then(|p| p.edge_ttl)
                .unwrap_or_else(|| preview_ttl(post, entry.as_ref()));
            if ttl == 0 {
                return entry;
            }
            store(cache, key, &entry, ttl, ctx);
            entry
        }
    }

    fn store(cache: Cache, key: String, entry: &impl serde::Serialize, ttl: u64, ctx: &Context) {
        let response = Response::builder()
            .with_header("Cache-Control", &format!("public, max-age={ttl}"))
            .and_then(|builder| builder.from_json(entry));
        if let Ok(response) = response {
            ctx.wait_until(async move {
                let _ = cache.put(key, response).await;
            });
        }
    }
}
