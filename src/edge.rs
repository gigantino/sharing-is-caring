use crate::providers::X;

#[derive(Default, spelter_worker::Worker)]
pub struct Sharing {
    #[binding(flatten)]
    pub x: X,
}

#[cfg(all(feature = "deploy", not(target_arch = "wasm32")))]
impl Sharing {
    pub fn site(self, stack: &str, domain: &str) -> spelter_cloudflare::Website {
        use spelter_cloudflare::{BrowserWasm, Website};

        Website::new(stack, domain, self)
            .profile("worker")
            .assets("assets")
            .browser(BrowserWasm::new("sharing-links", "pkg/links").feature("browser"))
            .cpu_ms(20)
            .subrequests(9)
    }
}

#[cfg(target_arch = "wasm32")]
mod runtime {
    use super::Sharing;
    use crate::{
        Crawler, LINK_LIMIT, MediaRequest,
        link::{Link, Post},
        preview_ttl,
        providers::{
            self, Preview,
            http::{Client, read_text},
            translation::{self, Translations},
        },
        render, share_cache_control,
    };
    use worker::{Cache, Context, Method, Request, Response, ResponseBuilder, Result};

    // Reserve a match and a put for metadata, plus another pair on a PNG
    // request. The remaining budget includes any upstream redirects.
    const PREVIEW_REQUESTS: u8 = 9 - 2;
    const IMAGE_REQUESTS: u8 = PREVIEW_REQUESTS - 2;

    impl spelter_worker::Fetch for Sharing {
        async fn fetch(&self, mut req: Request, ctx: Context) -> Result<Response> {
            // workerd has serialized the URL already. Keep the query for start
            // times and gallery selections without parsing the whole URL again.
            let url = req.inner().url();
            let Some((_, rest)) = url.split_once("://") else {
                return Response::error("Invalid URL.", 400);
            };
            let start = url.len() - rest.len() + rest.find('/').unwrap_or(rest.len());
            let (origin, path_and_query) = url.split_at(start);
            let path = path_and_query.split('?').next().unwrap_or_default();
            if path == "/link" {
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

            if path.starts_with("/card/") {
                let Some(card) = render::card_link(path_and_query) else {
                    return Response::error("Unknown card.", 404);
                };
                // A repository revision refreshes chat clients. All revisions
                // still render from the same authoritative metadata here.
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
            let Some(link) = Link::parse(path_and_query) else {
                return Response::error("Unsupported post URL.", 404);
            };
            let agent = req.headers().get("User-Agent")?.unwrap_or_default();
            let crawler = Crawler::from_user_agent(&agent);
            let response = if crawler.is_some() {
                share_response(crawler)?
            } else {
                thread_local! {
                    static VISITOR: ResponseBuilder = share_response(None).expect("fixed share headers");
                }
                VISITOR.with(Clone::clone)
            };
            if let Some(crawler) = crawler
                && let Some(data) = self.lookup(&link.post, origin, &ctx, None).await
            {
                let translations = translations(&link, &data, origin, &ctx).await;
                return response.from_html(render::page(
                    &link,
                    &data,
                    Some(origin),
                    crawler,
                    &translations,
                ));
            }
            redirect(response, &link.into_destination(&agent))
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
        // One cache read and write for the pair keeps both languages within the request budget.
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
            let extra = self.x.fxtwitter_counts;
            // Store just the post. Each link keeps its own timestamp, gallery selection and target.
            let key = match post {
                // Include comment IDs, even though GitHub uses URL fragments.
                Post::GitHub(crate::link::GitHub::Repository, _) => {
                    format!("{origin}/repository-v2/{:016x}", digest(post))
                }
                Post::GitHub(..) => format!("{origin}/github/{:016x}", digest(post)),
                Post::HuggingFace(..) => format!("{origin}/hf/{:016x}", digest(post)),
                Post::Shared(kind, id) => format!("{origin}{}", kind.path(id)),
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
            let page_client;
            let client = match image_client {
                Some(client) => client,
                None => {
                    page_client = Client::for_lookup(PREVIEW_REQUESTS);
                    &page_client
                }
            };
            let entry = providers::fetch(client, post, &self.x).await.ok();
            // A cold PNG at a different edge can need all three GitHub reads
            // and three photos. Cache the finished PNG instead of writing
            // metadata as well when that last request buys another portrait.
            if image_client.is_some()
                && let Some(repo) = entry
                    .as_ref()
                    .and_then(|p| p.github.as_ref()?.repository.as_ref())
                && repo.avatar_ids.len() > usize::from(client.remaining())
            {
                client.release_reservation();
                return entry;
            }
            let ttl = preview_ttl(post, entry.as_ref());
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
