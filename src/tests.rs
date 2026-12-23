use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use providers::Media;
use tower::ServiceExt;

fn example() -> Entry {
    Some(Arc::new(Preview {
        title: "Test author".into(),
        text: "Public caption".into(),
        media: vec![Media {
            image: "https://s.cdninstagram.com/photo.jpg".into(),
            video: None,
            dimensions: None,
            alt: String::new(),
        }],
        ..Preview::default()
    }))
}

async fn get_path(app: &Arc<App>, path: &str, agent: &str) -> Response {
    let request = Request::get(path)
        .header(header::USER_AGENT, agent)
        .body(Body::empty())
        .unwrap();
    router(app.clone()).oneshot(request).await.unwrap()
}

async fn body(response: Response) -> String {
    let data = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    String::from_utf8(data.to_vec()).unwrap()
}

async fn bot_page(app: &Arc<App>, path: &str, agent: &str) -> String {
    let response = get_path(app, path, agent).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::VARY], "User-Agent");
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    body(response).await
}

#[tokio::test]
async fn people_skip_lookups_and_bots_get_shared_metadata() {
    let app = Arc::new(App::new(None));
    let key = Post::X("20".into());
    let response = get_path(&app, "/jack/status/20?ref=discard", "Mozilla/5.0").await;
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        response.headers()[header::LOCATION],
        "https://x.com/jack/status/20"
    );
    assert_eq!(response.headers()[header::VARY], "User-Agent");
    assert_eq!(
        response.headers()[header::CACHE_CONTROL],
        "private, max-age=86400"
    );
    assert!(!app.cache.contains_key(&key));

    app.cache.insert(key, example()).await;
    for (path, ua) in [
        (
            "/x.com/jack/status/20",
            "Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)",
        ),
        (
            "/https://twitter.com/jack/status/20?s=20",
            "Slackbot-LinkExpanding 1.0",
        ),
        ("/i/web/status/20", "TelegramBot"),
        ("/x/20", "Discordbot/2.0"),
    ] {
        let text = bot_page(&app, path, ua).await;
        assert_eq!(
            text.contains("discord:component-embed"),
            ua.contains("Discordbot")
        );
        if ua.contains("Slackbot") {
            assert!(text.contains(r#"property="og:title" content="Public caption""#));
        } else {
            assert!(text.contains(r#"property="og:description" content="Public caption""#));
        }
    }
}

#[tokio::test]
async fn prefix_accepts_the_unedited_query_and_keeps_it_out_of_previews() {
    let app = Arc::new(App::new(None));
    let post = "x.com/kitlangton/status/2132036234663109088";
    let target = format!("https://{post}");
    app.cache
        .insert(Post::X("2132036234663109088".into()), example())
        .await;
    for path in [
        format!("/{post}?a=tracking&s=19"),
        format!("/{target}?a=tracking&s=19"),
    ] {
        let click = get_path(&app, &path, "Mozilla/5.0").await;
        assert_eq!(click.headers()[header::LOCATION], target);
        let html = bot_page(&app, &path, "Discordbot/2.0").await;
        assert!(html.contains(&target));
        assert!(!html.contains("tracking"));
        assert!(!html.contains("s=19"));
    }
}

#[tokio::test]
async fn unavailable_post_falls_back_to_original_and_unknown_hosts_fail() {
    let app = Arc::new(App::new(None));
    app.cache.insert(Post::Instagram("abc".into()), None).await;
    let response = get_path(&app, "/reel/abc?igsh=discard", "Discordbot").await;
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        response.headers()[header::LOCATION],
        "https://www.instagram.com/reel/abc/"
    );
    let response = get_path(&app, "/example.org/p/abc", "Discordbot").await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert!(response.headers().get(header::LOCATION).is_none());
}

#[tokio::test]
async fn media_route_only_serves_existing_items() {
    let app = Arc::new(App::new(Some("https://s.test".into())));
    app.cache
        .insert(Post::Instagram("abc".into()), example())
        .await;
    let image = get_path(&app, "/media/instagram/abc/0.jpg", "Discordbot").await;
    assert_eq!(
        image.headers()[header::LOCATION],
        "https://s.cdninstagram.com/photo.jpg"
    );
    for file in ["0.mp4", "1.jpg", "0.txt", "10.jpg"] {
        let path = format!("/media/instagram/abc/{file}");
        assert_eq!(
            get_path(&app, &path, "Discordbot").await.status(),
            StatusCode::NOT_FOUND
        );
    }
}

#[tokio::test]
async fn telegram_gets_instagram_videos_it_can_play() {
    let cdn = Router::new().route(
        "/{size}",
        get(async |Path(size): Path<String>, headers: HeaderMap| {
            assert_eq!(headers[header::RANGE], "bytes=0-0");
            match size.parse::<u64>() {
                Ok(size) => (
                    StatusCode::PARTIAL_CONTENT,
                    [(header::CONTENT_RANGE, format!("bytes 0-0/{size}"))],
                )
                    .into_response(),
                Err(_) => StatusCode::FORBIDDEN.into_response(),
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async { axum::serve(listener, cdn).await.unwrap() });

    let mut app = App::new(None);
    app.client = Client::new();
    let app = Arc::new(app);
    let mut post = Arc::into_inner(example().unwrap()).unwrap();
    for size in ["15728640", "15728641", "expired"] {
        post.media.push(Media {
            image: "https://s.cdninstagram.com/poster.jpg".into(),
            video: Some(format!("{base}/{size}")),
            dimensions: None,
            alt: String::new(),
        });
    }
    app.cache
        .insert(Post::Instagram("abc".into()), Some(Arc::new(post)))
        .await;

    let telegram = "TelegramBot (like TwitterBot)";
    let response = get_path(&app, "/p/abc?i=2", telegram).await;
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        response.headers()[header::LOCATION],
        format!("{base}/15728640")
    );
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    for (path, agent) in [
        ("/p/abc?i=1", telegram),
        ("/p/abc?i=3", telegram),
        ("/p/abc?i=4", telegram),
        ("/p/abc?i=2", "WhatsApp/2.0"),
    ] {
        assert!(bot_page(&app, path, agent).await.contains("Public caption"));
    }
}

#[tokio::test]
async fn only_app_links_need_a_slot_to_shorten() {
    let app = Arc::new(App::new(None));
    let _slots = app.slots.try_acquire_many(32).unwrap();
    let target = "https://soundcloud.com/forss/flickermood";
    let post =
        |url| router(app.clone()).oneshot(Request::post("/link").body(Body::from(url)).unwrap());
    assert_eq!(post("on.soundcloud.com/").await.unwrap().status(), 400);
    let response = post(target).await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(body(response).await, "/sc/forss/flickermood");
    let click = get_path(&app, "/sc/forss/flickermood", "Mozilla").await;
    assert_eq!(click.status(), 307);
    assert_eq!(click.headers()[header::LOCATION], target);
    let response = post("redd.it/173399").await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(body(response).await, "/rd/173399");
    for response in [
        post("www.reddit.com/r/comics/s/TjDGhcl22d").await.unwrap(),
        post("on.soundcloud.com/token").await.unwrap(),
        get_path(&app, "/on.soundcloud.com/token", "Mozilla").await,
    ] {
        assert_eq!(response.status(), 503);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    }
}

#[tokio::test]
async fn link_builder_and_redirect_agree_on_timestamps() {
    let app = Arc::new(App::new(None));
    let request = Request::post("/link")
        .body(Body::from("https://youtu.be/jNQXAC9IVRw?si=discard&t=1m5s"))
        .unwrap();
    let response = router(app.clone()).oneshot(request).await.unwrap();
    let path = body(response).await;
    assert_eq!(path, "/jNQXAC9IVRw?t=65");
    let response = get_path(&app, &path, "Mozilla/5.0").await;
    assert_eq!(
        response.headers()[header::LOCATION],
        "https://www.youtube.com/watch?v=jNQXAC9IVRw&t=65s"
    );
}

#[test]
fn public_origin_cannot_include_paths_or_credentials() {
    assert_eq!(
        public_origin("https://share.example/").unwrap(),
        "https://share.example"
    );
    for url in ["https://a@b", "https://a/path", "https://a?q", "file:///"] {
        assert!(public_origin(url).is_none());
    }
}

#[tokio::test]
async fn discovery_files_use_the_configured_origin_and_example() {
    let origin = "http://share.example:9100";
    let app = Arc::new(App::new(Some(origin.into())));
    for (path, mime) in [
        ("/", "text/html"),
        ("/llms.txt", "text/plain"),
        ("/robots.txt", "text/plain"),
        ("/index.md", "text/markdown"),
        ("/openapi.json", "application/json"),
        ("/sitemap.xml", "application/xml"),
    ] {
        let response = get_path(&app, path, "Googlebot").await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert!(
            response.headers()[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with(mime)
        );
        let content = body(response).await;
        assert!(content.contains(origin), "{path}");
        assert!(
            !content
                .replace("The extension always uses sharing.sh,", "")
                .contains("sharing.sh"),
            "{path}"
        );
    }

    let spec: serde_json::Value =
        serde_json::from_str(&body(get_path(&app, "/openapi.json", "agent").await).await).unwrap();
    assert_eq!(spec["servers"][0]["url"], origin);
    let operation = &spec["paths"]["/link"]["post"];
    let example = &operation["requestBody"]["content"]["text/plain"]["example"];
    let request = Request::post("/link")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from(example.as_str().unwrap().to_owned()))
        .unwrap();
    let result = router(app).oneshot(request).await.unwrap();
    assert_eq!(result.status(), StatusCode::OK);
    assert_eq!(
        body(result).await,
        operation["responses"]["200"]["content"]["text/plain"]["example"]
    );
}

#[test]
fn retry_x_text_fallbacks_early() {
    let post = Post::X("20".into());
    let preview = Preview {
        fallback: true,
        ..Preview::default()
    };
    assert_eq!(preview_ttl(&post, Some(&preview)), 60);
    assert_eq!(preview_ttl(&post, Some(&Preview::default())), 300);
}

#[test]
fn youtube_fallback_expires_early_but_hidden_likes_do_not_trigger_retries() {
    let video = Post::YouTube("jNQXAC9IVRw".into());
    let mut preview = Preview::default();
    assert_eq!(preview_ttl(&video, None), 15);
    assert_eq!(preview_ttl(&video, Some(&preview)), 60);
    preview.counts.views = Some(0);
    assert_eq!(preview_ttl(&video, Some(&preview)), 300);
}

#[tokio::test]
async fn phone_clicks_skip_the_youtube_mobile_redirect_without_changing_the_player() {
    let app = Arc::new(App::new(None));
    let path = "/jNQXAC9IVRw?t=5";
    for (agent, host) in [
        ("Mozilla/5.0 (Linux; Android 13)", "m"),
        (
            "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X)",
            "m",
        ),
        ("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", "www"),
    ] {
        let response = get_path(&app, path, agent).await;
        assert_eq!(response.headers()[header::VARY], "User-Agent");
        assert_eq!(
            response.headers()[header::LOCATION],
            format!("https://{host}.youtube.com/watch?v=jNQXAC9IVRw&t=5s")
        );
    }
    assert!(!app.cache.contains_key(&Post::YouTube("jNQXAC9IVRw".into())));
}

#[tokio::test]
async fn discord_youtube_previews_use_the_player_at_the_requested_time() {
    let app = Arc::new(App::new(None));
    let video = Post::YouTube("jNQXAC9IVRw".into());
    let mut data = example().unwrap();
    let counts = &mut Arc::get_mut(&mut data).unwrap().counts;
    counts.views = Some(1300);
    counts.likes = Some(1);
    app.cache.insert(video, Some(data)).await;
    let path = "/jNQXAC9IVRw?t=5";
    for ua in [
        "Discordbot/2.0",
        "Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)",
        "Slackbot",
    ] {
        let html = bot_page(&app, path, ua).await;
        assert!(html.contains(
            r#"property="og:video:url" content="https://www.youtube.com/embed/jNQXAC9IVRw?start=5""#
        ));
        assert!(!html.contains("discord:component-embed"));
        if ua == "Slackbot" {
            assert!(html.contains(r#"property="og:title" content="Test author""#));
        } else {
            assert!(
                html.contains(r#"property="og:title" content="Test author · 1.3K views · 1 like""#)
            );
        }
    }
}

#[tokio::test]
async fn homepage_keeps_agent_links_in_the_head() {
    let app = Arc::new(App::new(None));
    let page = body(get_path(&app, "/", "Mozilla/5.0").await).await;
    let (head, content) = page.split_once("<body>").unwrap();
    for path in ["/llms.txt", "/openapi.json"] {
        assert!(head.contains(path));
        assert!(!content.contains(path));
    }
    assert!(content.contains("github.com/notes-supply/sharing-is-caring"));
}

fn github_source(repo: &str, context: &str, title: &str, text: &str) -> Arc<Preview> {
    use providers::github::{Code, Details};
    Arc::new(Preview {
        title: title.into(),
        github: Some(Box::new(Details {
            repo: repo.into(),
            context: context.into(),
            code: Some(Code::Source {
                text: text.into(),
                total: Some(text.lines().count()),
            }),
            ..Details::default()
        })),
        ..Preview::default()
    })
}

#[tokio::test]
async fn github_clicks_skip_lookups_and_cache_by_source_revision() {
    let app = Arc::new(App::new(None));
    let path = "/github.com/org/repo/blob/dev/src%2Flib.rs?L2";
    let post = Link::parse(path).unwrap().post;
    let response = get_path(&app, path, "Mozilla").await;
    assert_eq!(
        response.headers()[header::LOCATION],
        "https://github.com/org/repo/blob/dev/src/lib.rs#L2"
    );
    assert!(!app.cache.contains_key(&post));
    let preview = github_source("org/repo", "dev", "src/lib.rs", "first\nsecond\n");
    let pinned = Link::parse(&format!("/gh/org/repo/b/{}/src/lib.rs", "a".repeat(40))).unwrap();
    assert_eq!(preview_ttl(&pinned.post, Some(&preview)), 3600);
    assert_eq!(preview_ttl(&pinned.post, None), 15);
    assert_eq!(preview_ttl(&post, Some(&preview)), 300);
    app.cache.insert(post, Some(preview)).await;
    for (path, expected, other) in [
        (path, "second", "first"),
        ("/gh/org/repo/b/dev/src/lib.rs?L1", "first", "second"),
    ] {
        let html = bot_page(&app, path, "Discordbot").await;
        assert!(html.contains(expected));
        assert!(!html.contains(other));
    }
}

#[tokio::test]
async fn github_images_use_the_configured_origin_and_have_a_separate_bounded_cache() {
    let app = Arc::new(App::new(Some("https://share.example".into())));
    let file = "/gh/org/project/b/main/file.rs";
    let key = Link::parse(file).unwrap().post;
    let preview = github_source(
        "org/project",
        "main",
        "file.rs",
        "fn hello() {\n    println!(\"hello\");\n}",
    );
    app.cache.insert(key.clone(), Some(preview)).await;
    let selection = format!("{file}?L2");
    let path = format!("/card/v5/discord{file}.png?L2");
    let full = format!("/card/v5{file}.png?L2");
    for (agent, path) in [
        ("Discordbot", &path),
        ("Slackbot-LinkExpanding", &full),
        ("Twitterbot", &full),
    ] {
        let html = bot_page(&app, &selection, agent).await;
        assert!(html.contains(&format!(
            "property=\"og:image\" content=\"https://share.example{path}\""
        )));
        assert!(html.contains("summary_large_image"));
        assert!(html.contains("Line 2 of 3"));
        assert!(!html.contains("fn hello()"));
    }
    assert!(app.cards.get(&path).await.is_none());
    let response = get_path(&app, &path, "Mozilla/5.0").await;
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
    assert_eq!(
        response.headers()[header::CACHE_CONTROL],
        "public, max-age=300"
    );
    let image = to_bytes(response.into_body(), 256 * 1024).await.unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(&image))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(info.width, 1280);
    assert!(info.height <= 1280);
    assert_eq!(info.color_type, png::ColorType::Indexed);
    // At 600px wide, Discord's gallery clips the rightmost 34px. The
    // selection, line count and labels must stay out of that strip.
    let visible = 1280 * 566 / 600;
    let palette = reader.info().palette.as_deref().unwrap();
    assert!(
        pixels
            .chunks_exact(1280)
            .all(|row| row[visible..].iter().all(|index| {
                let i = usize::from(*index) * 3;
                palette[i..i + 3].iter().all(|&channel| channel < 100)
            }))
    );
    let highlighted = pixels
        .chunks_exact(1280)
        .filter(|row| row[0] != 0 && row[0] != row[800])
        .count();
    assert!(highlighted > 24);
    let uncropped = get_path(&app, &full, "Slack-ImgProxy").await;
    let full_image = to_bytes(uncropped.into_body(), 256 * 1024).await.unwrap();
    assert_ne!(image, full_image);
    app.cache.invalidate(&key).await;
    assert_eq!(app.cards.get(&path).await.unwrap().png, image);
    assert_eq!(app.cards.get(&full).await.unwrap().png, full_image);
    let hit = get_path(&app, &path, "Slack-ImgProxy").await;
    assert_eq!(to_bytes(hit.into_body(), 256 * 1024).await.unwrap(), image);
    assert!(!app.cache.contains_key(&key));
    assert_eq!(
        get_path(&app, "/card/v5/x/20.png", "Discordbot")
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn preview_uses_the_crawlers_cache_and_returns_json() {
    let app = Arc::new(App::new(None));
    app.cache.insert(Post::X("20".into()), example()).await;
    let request = Request::post("/preview")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from("/x/20"))
        .unwrap();
    let response = router(app.clone()).oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
    let payload = body(response).await;
    let page = bot_page(&app, "/x/20", "Discordbot").await;
    assert!(page.contains(&payload));
    assert!(payload.contains("Public caption"));
}

#[tokio::test]
async fn incoming_share_prepares_the_builder_without_an_external_redirect() {
    let request = Request::post("/receive")
        .body(Body::from(
            "text=Watch+htTps%3A%2F%2Fyoutu.be%2FjNQXAC9IVRw%3Ft%3D5%26v%3D1",
        ))
        .unwrap();
    let response = router(Arc::new(App::new(None)))
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let path = response.headers()[header::LOCATION].to_str().unwrap();
    assert!(path.starts_with("/#share="));
    assert_eq!(
        url::form_urlencoded::parse(&path.as_bytes()[2..])
            .next()
            .unwrap()
            .1,
        "htTps://youtu.be/jNQXAC9IVRw?t=5&v=1"
    );
}

#[tokio::test]
async fn oversized_phone_shares_open_the_empty_builder() {
    let request = Request::post("/receive")
        .body(Body::from(
            "x".repeat(sharing_is_caring::SHARE_FORM_LIMIT + 1),
        ))
        .unwrap();
    let response = router(Arc::new(App::new(None)))
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[header::LOCATION], "/#share=");
}
