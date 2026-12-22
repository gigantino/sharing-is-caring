use super::{
    Client, Counts, Media, Preview, QuotedPost, Result, array, cdn_url, count, dimensions,
    first_json,
    http::{get_for, redirect_location},
    web_url,
};
use crate::link::{Link, Post};
use linkify::{LinkFinder, LinkKind};
use serde_json::Value;
use url::Url;

#[derive(spelter_worker::WorkerBindings)]
pub struct X {
    pub x_widget: spelter_worker::Service,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for X {
    fn default() -> Self {
        Self {
            x_widget: spelter_worker::Service::new("sharing-is-caring-x"),
        }
    }
}

impl X {
    pub(crate) fn video_path(path: &str) -> bool {
        let Some(path) = path
            .strip_prefix("/media/x/")
            .and_then(|p| p.strip_suffix(".mp4"))
        else {
            return false;
        };
        let mut parts = path.split('/');
        matches!(parts.next(), Some("amplify_video" | "ext_tw_video"))
            && parts.next().is_some_and(|id| {
                (1..=20).contains(&id.len())
                    && !id.starts_with('0')
                    && id.bytes().all(|b| b.is_ascii_digit())
            })
            && parts.next().is_some_and(|key| {
                key.len() == 16
                    && key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            })
            && parts.next().is_none()
    }

    // Slack shows one small thumbnail, and a video that fades in has a black poster.
    #[cfg(target_arch = "wasm32")]
    pub(crate) async fn replace_dark_poster(
        client: &Client,
        preview: &mut Preview,
        index: Option<usize>,
        origin: &str,
    ) {
        let position = index.map_or(Some(0), |i| preview.attachment_position(i));
        let media = match &mut preview.quote {
            Some(q) if index.is_none() && preview.media.is_empty() => &mut q.post.media,
            _ => &mut preview.media,
        };
        if let Some(media) = position.and_then(|i| media.get_mut(i))
            && let Some(still) = &media.still
            && let Some(url) = small_poster(&media.image)
            && let Ok(jpeg) = super::http::avatar(client, url).await
            && nearly_black(&jpeg)
        {
            media.image = format!("{origin}{still}");
        }
    }

    #[cfg(target_arch = "wasm32")]
    async fn widget(&self, client: &Client, id: &str) -> Option<Value> {
        let url = format!("https://platform.twitter.com/embed/Tweet.html?id={id}");
        let mut response = client.service(&self.x_widget, url).await.ok()?;
        if response.status_code() != 200 {
            return None;
        }
        let body = super::http::read_text(response.stream().ok()?, 512 * 1024)
            .await
            .ok()?;
        serde_json::from_str(&body).ok()
    }

    #[cfg(not(target_arch = "wasm32"))]
    async fn widget(&self, client: &Client, id: &str) -> Option<Value> {
        let url = Url::parse_with_params(
            "https://cdn.syndication.twimg.com/tweet-result",
            &[("id", id), ("lang", "en"), ("token", "0")],
        )
        .ok()?;
        let body = get_for(client, url, 1500).await.ok()?;
        serde_json::from_str(&body).ok()
    }

    pub(super) async fn fetch(&self, client: &Client, id: &str) -> Result<Preview> {
        if let Some(tweet) = self.widget(client, id).await
            && tweet["id_str"] == id
            && let Some(mut preview) = parse(&tweet)
        {
            #[cfg(target_arch = "wasm32")]
            if let Some(until) = tweet["edge_until"].as_u64() {
                preview.edge_ttl =
                    Some((until.saturating_sub(worker::Date::now().as_millis()) / 1000).min(60));
            }
            let recovered = cfg!(target_arch = "wasm32") && tweet["recovered"] == true;
            let missing_video = recovered && missing_media(&preview);
            let excerpt = preview.truncated || (recovered && preview.text.ends_with('…'));
            if (excerpt
                || missing_video
                || preview
                    .quote
                    .as_ref()
                    .is_some_and(|q| !q.repost && q.post.truncated)
                || (!cfg!(target_arch = "wasm32") && missing_counts(&preview.counts)))
                && let Some(user) = tweet["user"]["screen_name"].as_str()
                && let Some(page) = post_page(client, user, id, 1500).await
            {
                if let Some(post) = embedded_post(&page, id) {
                    if missing_video {
                        recover_video(&mut preview, post);
                    } else {
                        enrich(&mut preview, &tweet, &post);
                    }
                } else if excerpt
                    && let Some(short) = tweet["text"].as_str()
                    && let Some(full) =
                        public_text(&page, user, id, &html_escape::decode_html_entities(short))
                {
                    preview.text = caption(
                        &tweet,
                        &full,
                        &tweet["entities"]["urls"],
                        preview.quote.as_deref(),
                    );
                    preview.truncated = false;
                }
            }
            preview.fallback = recovered;
            return Ok(preview);
        }
        fetch_embedded(client, id).await
    }
}

fn media_posts(preview: &Preview) -> impl Iterator<Item = &Preview> {
    std::iter::once(preview).chain(preview.quote.iter().map(|q| &q.post))
}

fn has_video(preview: &Preview) -> bool {
    media_posts(preview).any(|p| p.media.iter().any(|m| m.video.is_some()))
}

fn recover_video(preview: &mut Preview, post: Value) {
    if let Some(richer) = parse(&normalize(post, true))
        && has_video(&richer)
        && preview.quote.as_ref().is_none_or(|quote| {
            richer
                .quote
                .as_ref()
                .is_some_and(|q| q.url.eq_ignore_ascii_case(&quote.url))
        })
    {
        *preview = richer;
    }
}

fn missing_media(preview: &Preview) -> bool {
    !has_video(preview)
        && media_posts(preview).any(|p| {
            p.text.contains("https://t.co/")
                || p.media.iter().any(|m| {
                    m.image
                        .starts_with("https://jf.x.com/images/media-preview/")
                })
        })
}

fn missing_counts(counts: &Counts) -> bool {
    counts.reposts.is_none()
        || counts.quotes.is_none()
        || counts.bookmarks.is_none()
        || counts.views.is_none()
}

fn views(post: &Value) -> Option<u64> {
    count(&post["views"]["count"]).or_else(|| count(&post["view_count"]))
}

fn valid_handle(user: &str) -> bool {
    (1..=15).contains(&user.len())
        && !user.eq_ignore_ascii_case("i")
        && user.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn redirect_handle<'a>(location: &'a str, id: &str) -> Option<&'a str> {
    let path = location
        .strip_prefix("https://x.com/")
        .or_else(|| location.strip_prefix('/'))?;
    let (user, status) = path.split_once("/status/")?;
    (valid_handle(user) && status == id).then_some(user)
}

async fn fetch_embedded(client: &Client, id: &str) -> Result<Preview> {
    let url = Url::parse(&format!("https://x.com/i/status/{id}")).map_err(|_| "invalid post")?;
    let location = redirect_location(client, url, 1500)
        .await?
        .ok_or("missing post")?;
    let user = redirect_handle(&location, id).ok_or("invalid redirect")?;
    let page = post_page(client, user, id, 2000)
        .await
        .ok_or("missing post")?;
    if let Some(post) = embedded_post(&page, id) {
        return parse(&normalize(post, true)).ok_or("missing post");
    }
    let head = super::html::metadata(&page, Some(128 * 1024));
    let field = |key| head.meta.iter().find_map(|tag| tag.meta(key));
    let url = format!("https://x.com/{user}/status/{id}");
    if field("og:url") != Some(url.as_str()) {
        return Err("unrelated page");
    }
    let text = field("og:description")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("missing text")?;
    let name = field("og:title").and_then(|title| title.strip_suffix(&format!(" (@{user}) on X")));
    let full = text
        .ends_with('…')
        .then(|| public_text(&page, user, id, text))
        .flatten();
    Ok(Preview {
        truncated: text.ends_with('…') && full.is_none(),
        text: full.unwrap_or_else(|| text.into()),
        fallback: true,
        ..Preview::author(name, user)
    })
}

fn public_text(page: &str, user: &str, id: &str, excerpt: &str) -> Option<String> {
    let prefix = excerpt.trim().trim_end_matches('…').trim_end();
    let (_, record) = page.rsplit_once(&format!(r#"focalTweetId:"{id}","#))?;
    let (record, _) = record.split_once("},isSinglePost:")?;
    let (_, post) = record.split_once(&format!(
        r#",canonicalUrl:"https://x.com/{user}/status/{id}""#
    ))?;
    let (_, text) =
        post.split_once(&format!(r#",screenName:"{user}",status:"available",text:"#))?;
    let full = serde_json::from_str::<String>(text).ok()?;
    let rest = full.strip_prefix(prefix)?.trim();
    (!prefix.is_empty() && !rest.is_empty() && !full.ends_with('…')).then_some(full)
}

async fn post_page(client: &Client, user: &str, id: &str, timeout: u32) -> Option<String> {
    let url = Url::parse(&format!("https://x.com/{user}/status/{id}")).ok()?;
    get_for(client, url, timeout).await.ok()
}

fn embedded_post(page: &str, id: &str) -> Option<Value> {
    page.match_indices(r#"value:"{\"data\":{"#)
        .take(4)
        .find_map(|(i, _)| {
            let json = first_json::<String>(&page[i + "value:".len()..])?;
            let mut data: Value = serde_json::from_str(&json).ok()?;
            let post = unwrap_visibility(data.pointer_mut("/data/tweet_result_by_rest_id/result")?);
            (post["rest_id"] == id).then_some(post)
        })
}

fn unwrap_visibility(post: &mut Value) -> Value {
    if post["__typename"] == "TweetWithVisibilityResults" {
        post["tweet"].take()
    } else {
        post.take()
    }
}

fn media_url<'a>(text: &'a str, indices: &Value) -> Option<&'a str> {
    let offset = |n: &Value| {
        text.char_indices()
            .map(|(i, _)| i)
            .chain([text.len()])
            .nth(usize::try_from(n.as_u64()?).ok()?)
    };
    let url = text.get(offset(&indices[0])?..offset(&indices[1])?)?;
    url.starts_with("https://t.co/").then_some(url)
}

fn first_str(primary: &Value, fallback: &Value) -> Value {
    if primary.is_string() {
        primary
    } else {
        fallback
    }
    .clone()
}

fn user_field(post: &Value, field: &str) -> Value {
    let user = &post["core"]["user_results"]["result"];
    first_str(&user["core"][field], &user["legacy"][field])
}

fn embedded_media(post: &mut Value, text: &str) -> Value {
    let mut media = post
        .get_mut("media_entities2")
        .filter(|v| v.is_array())
        .map(Value::take)
        .unwrap_or_else(|| post["legacy"]["extended_entities"]["media"].clone());
    if let Some(media) = media.as_array_mut() {
        for item in media.iter_mut().take(4) {
            if item.get("url").and_then(Value::as_str).is_none()
                && let Some(url) = media_url(text, &item["indices"])
            {
                item["url"] = url.into();
            }
        }
    }
    media
}

fn embedded_card(card: &Value) -> Value {
    let card = card.get("legacy").filter(|v| v.is_object()).unwrap_or(card);
    let Some(entries) = card["binding_values"].as_array() else {
        return card.clone();
    };
    let mut result = Value::Null;
    result["url"] = card["url"].clone();
    for entry in entries {
        if let Some(key) = entry["key"].as_str() {
            result["binding_values"][key] = entry["value"].clone();
        }
    }
    result
}

fn take_reference(post: &mut Value, paths: &[&str]) -> Option<Value> {
    paths.iter().find_map(|path| {
        let inner = unwrap_visibility(post.pointer_mut(path)?);
        inner["rest_id"].as_str().filter(|id| !id.is_empty())?;
        Some(inner)
    })
}

fn reference_stub(post: &Value) -> Value {
    let mut stub = Value::Null;
    stub["id_str"] = post["rest_id"].clone();
    stub["user"]["screen_name"] = user_field(post, "screen_name");
    stub
}

fn normalize(mut post: Value, include_reference: bool) -> Value {
    let user = &post["core"]["user_results"]["result"];
    let details = &post["details"];
    let legacy = &post["legacy"];
    let mut tweet = Value::Null;
    tweet["id_str"] = post["rest_id"].clone();
    for field in ["name", "screen_name"] {
        tweet["user"][field] = user_field(&post, field);
    }
    tweet["user"]["profile_image_url_https"] = first_str(
        &user["avatar"]["image_url"],
        &user["legacy"]["profile_image_url_https"],
    );
    tweet["text"] = first_str(&details["full_text"], &legacy["full_text"]);
    tweet["created_at_ms"] = details["created_at_ms"].clone();
    tweet["created_at"] = legacy["created_at"].clone();
    tweet["lang"] = legacy["lang"].clone();
    for field in [
        "favorite_count",
        "reply_count",
        "retweet_count",
        "quote_count",
        "bookmark_count",
    ] {
        tweet[field] = post["counts"][field].clone();
    }
    tweet["views"] = post["views"].clone();
    tweet["entities"]["urls"] = post
        .get("url_entities")
        .filter(|v| v.is_array())
        .unwrap_or(&legacy["entities"]["urls"])
        .clone();
    if let Some(note) = post.pointer_mut("/note_tweet/note_tweet_results/result") {
        tweet["note_tweet"] = note.take();
    }
    tweet["mediaDetails"] = embedded_media(&mut post, tweet["text"].as_str().unwrap_or_default());
    if let Some(card) = post.get("card") {
        tweet["card"] = embedded_card(card);
    }
    for (field, paths) in [
        ("quoted_tweet", &["/quoted_tweet_results/result"][..]),
        (
            "retweeted_tweet",
            &[
                "/legacy/retweeted_status_results/result",
                "/retweeted_status_result/result",
                "/legacy/retweeted_status_result/result",
            ][..],
        ),
    ] {
        if let Some(result) = take_reference(&mut post, paths) {
            tweet[field] = if include_reference {
                normalize(result, false)
            } else {
                reference_stub(&result)
            };
        }
    }
    tweet
}

fn enrich(preview: &mut Preview, tweet: &Value, post: &Value) {
    let counts = &post["counts"];
    let c = &mut preview.counts;
    c.likes = counts["favorite_count"].as_u64().or(c.likes);
    c.replies = counts["reply_count"].as_u64().or(c.replies);
    c.reposts = counts["retweet_count"].as_u64().or(c.reposts);
    c.quotes = counts["quote_count"].as_u64().or(c.quotes);
    c.bookmarks = counts["bookmark_count"].as_u64().or(c.bookmarks);
    c.views = views(post).or(c.views);
    complete_note(preview, tweet, post);
    if let Some(q) = preview.quote.as_mut() {
        let nested = &tweet["quoted_tweet"];
        let result = &post["quoted_tweet_results"]["result"];
        if q.post.truncated && nested["id_str"].is_string() && result["rest_id"] == nested["id_str"]
        {
            complete_note(&mut q.post, nested, result);
        }
    }
}

fn complete_note(preview: &mut Preview, tweet: &Value, post: &Value) {
    let note = &post["note_tweet"]["note_tweet_results"]["result"];
    if let Some(full) = note["text"].as_str().filter(|s| !s.trim().is_empty()) {
        preview.text = caption(
            tweet,
            full,
            &note["entity_set"]["urls"],
            preview.quote.as_deref(),
        );
        preview.truncated = false;
    }
}

fn referenced(tweet: &Value) -> Option<(&Value, Link, bool)> {
    let repost = ["retweeted_status", "retweeted_tweet"]
        .iter()
        .find_map(|key| tweet.get(key).filter(|p| p.is_object()));
    let post = repost.unwrap_or(&tweet["quoted_tweet"]);
    let id = post["id_str"].as_str()?;
    let user = post["user"]["screen_name"].as_str().unwrap_or("i");
    let url = format!("https://x.com/{user}/status/{id}");
    let link = Link::parse(&url)?;
    (link.original == url && link.media_index.is_none() && tweet["id_str"] != id).then_some((
        post,
        link,
        repost.is_some(),
    ))
}

fn attachment_image(tweet: &Value, item: &Value) -> Option<Media> {
    let image = item["media_url_https"].as_str()?;
    if let Some(id) = image.strip_prefix("https://jf.x.com/images/media-preview/") {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || tweet["id_str"] != id {
            return None;
        }
        return Media::new(image, &["jf.x.com"]);
    }
    Media::new(image, &["pbs.twimg.com"])
}

fn caption(tweet: &Value, raw: &str, urls: &Value, quote: Option<&QuotedPost>) -> String {
    if quote.is_some_and(|q| q.repost) {
        return String::new();
    }
    let raw = html_escape::decode_html_entities(raw);
    let attached: Vec<_> = array(&tweet["mediaDetails"])
        .take(4)
        .filter_map(|item| {
            attachment_image(tweet, item)?;
            item["url"]
                .as_str()
                .filter(|s| s.starts_with("https://t.co/"))
        })
        .collect();
    let expanded: Vec<_> = array(urls)
        .take(100)
        .filter_map(|item| {
            let short = item["url"].as_str()?.strip_prefix("https://t.co/")?;
            Some((short, web_url(item["expanded_url"].as_str()?)?))
        })
        .collect();
    let expand = |url: &str| {
        let key = url.strip_prefix("https://t.co/")?;
        expanded
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, dest)| *dest)
    };
    let is_quote = |url: &str| {
        quote.is_some()
            && url.contains("/status/")
            && Link::parse(url).is_some_and(|link| {
                matches!(link.post, Post::X(id) if tweet["quoted_tweet"]["id_str"] == id)
                    && link.media_index.is_none()
            })
    };
    let mut text = String::new();
    let mut links = Vec::new();
    let mut finder = LinkFinder::new();
    finder.kinds(&[LinkKind::Url]);
    for span in finder.spans(&raw) {
        let s = span.as_str();
        if span.kind().is_none() {
            text.push_str(s);
        } else if !attached.contains(&s) {
            let url = expand(s).unwrap_or(s);
            if !is_quote(url) {
                links.push(url);
                text.push_str(url);
            }
        }
    }
    // A link card can be separate from the text, especially in the short excerpt.
    let card = tweet["card"]["url"]
        .as_str()
        .and_then(web_url)
        .map(|url| expand(url).unwrap_or(url));
    for url in expanded.iter().map(|(_, url)| *url).chain(card) {
        if !is_quote(url) && !links.contains(&url) {
            links.push(url);
            text.push_str("\n\n");
            text.push_str(url);
        }
    }
    if quote.is_none()
        && let Some((_, link, _)) = referenced(tweet)
        && !links
            .iter()
            .any(|url| Link::parse(url).is_some_and(|other| other.post == link.post))
    {
        text.push_str("\n\n");
        text.push_str(&link.original);
    }
    text.trim().into()
}

fn card_image(tweet: &Value) -> Option<Media> {
    let fields = &tweet["card"]["binding_values"];
    for key in [
        "photo_image_full_size_large",
        "summary_photo_image_large",
        "photo_image_full_size",
        "thumbnail_image",
    ] {
        let data = &fields[key]["image_value"];
        if let Some(mut item) = data["url"]
            .as_str()
            .and_then(|url| Media::new(url, &["pbs.twimg.com"]))
        {
            item.dimensions = dimensions(data);
            item.alt = fields["description"]["string_value"]
                .as_str()
                .unwrap_or_default()
                .into();
            return Some(item);
        }
    }
    None
}

fn parse(tweet: &Value) -> Option<Preview> {
    let quote = referenced(tweet).and_then(|(nested, link, repost)| {
        Some(Box::new(QuotedPost {
            url: link.original,
            post: parse_post(nested, None)?,
            repost,
        }))
    });
    parse_post(tweet, quote)
}

fn mp4<'a>(variants: impl Iterator<Item = &'a Value>) -> Option<String> {
    variants
        .filter_map(|v| {
            Some((
                v["bitrate"].as_u64().unwrap_or(0),
                cdn_url(v["url"].as_str()?, &["video.twimg.com"])?,
            ))
        })
        .max_by_key(|(rate, _)| {
            if *rate <= 4_000_000 {
                (true, *rate)
            } else {
                (false, u64::MAX - rate)
            }
        })
        .map(|(_, url)| url)
}

// Slack's thumbnail is about 100 pixels high, so the smallest file has enough detail.
// Cloudflare serves the frame once Media Transformations are on for the zone.
// It rejects videos longer than ten minutes, so those keep their poster.
fn still_path(info: &Value, seconds: Option<u32>) -> Option<String> {
    let url = array(&info["variants"])
        .filter(|v| v["content_type"] == "video/mp4")
        .min_by_key(|v| v["bitrate"].as_u64().unwrap_or(u64::MAX))?["url"]
        .as_str()?;
    let video = cdn_url(url.split('?').next()?, &["video.twimg.com"])?;
    let time = (seconds.filter(|&s| s <= 600)? / 2).min(5);
    Some(format!(
        "/cdn-cgi/media/mode=frame,time={time}s,format=jpg/{video}"
    ))
}

// X ignores `name` when the path keeps its extension.
#[cfg(any(target_arch = "wasm32", test))]
fn small_poster(image: &str) -> Option<Url> {
    let base = image
        .strip_suffix(".jpg")
        .filter(|s| s.starts_with("https://pbs.twimg.com/"))?;
    Url::parse(&format!("{base}?format=jpg&name=tiny")).ok()
}

#[cfg(target_arch = "wasm32")]
fn nearly_black(jpeg: &[u8]) -> bool {
    use zune_jpeg::{
        JpegDecoder,
        zune_core::{bytestream::ZCursor, options::DecoderOptions},
    };
    let options = DecoderOptions::new_safe()
        .set_max_width(64)
        .set_max_height(64);
    JpegDecoder::new_with_options(ZCursor::new(jpeg), options)
        .decode()
        .is_ok_and(|pixels| {
            let total: u64 = pixels.iter().map(|&p| u64::from(p)).sum();
            total < 10 * pixels.len() as u64
        })
}

fn parse_post(tweet: &Value, quote: Option<Box<QuotedPost>>) -> Option<Preview> {
    let user = &tweet["user"];
    if !valid_handle(user["screen_name"].as_str()?) || user["protected"] == true {
        return None;
    }
    let note = &tweet["note_tweet"];
    let full = note["text"].as_str().filter(|s| !s.is_empty());
    let text = if let Some(text) = full {
        caption(tweet, text, &note["entity_set"]["urls"], quote.as_deref())
    } else {
        caption(
            tweet,
            tweet["text"].as_str().unwrap_or_default(),
            &tweet["entities"]["urls"],
            quote.as_deref(),
        )
    };
    let mut media = Vec::new();
    let mut indices = Vec::new();
    for (index, item) in array(&tweet["mediaDetails"]).take(4).enumerate() {
        let Some(mut m) = attachment_image(tweet, item) else {
            continue;
        };
        m.alt = item["ext_alt_text"].as_str().unwrap_or_default().into();
        m.dimensions = dimensions(&item["original_info"]);
        let info = &item["video_info"];
        m.seconds = info["duration_millis"]
            .as_u64()
            .and_then(|ms| u32::try_from(ms.div_ceil(1000)).ok())
            .filter(|&s| s > 0);
        m.still = still_path(info, m.seconds);
        m.video = mp4(
            array(&item["video_info"]["variants"]).filter(|v| v["content_type"] == "video/mp4")
        );
        if cfg!(target_arch = "wasm32") && m.video.is_none() {
            m.video = item["playback"]
                .as_str()
                .filter(|s| X::video_path(s))
                .map(String::from);
        }
        indices.push(index);
        media.push(m);
    }
    if let Some(card) = card_image(tweet)
        && !media.iter().any(|m| m.image == card.image)
    {
        media.push(card);
    }
    if quote.is_none() && text.is_empty() && media.is_empty() {
        return None;
    }
    Some(Preview {
        avatar: user["profile_image_url_https"].as_str().and_then(|url| {
            let image = if url.starts_with("https://pbs.twimg.com/profile_images/") {
                url.replace("_normal.", "_200x200.")
            } else {
                url.to_owned()
            };
            cdn_url(&image, &["pbs.twimg.com"])
        }),
        published: super::timestamp(&tweet["created_at"]).or_else(|| {
            count(&tweet["created_at_ms"]).and_then(|ms| i64::try_from(ms / 1000).ok())
        }),
        text,
        language: tweet["lang"]
            .as_str()
            .filter(|s| s.len() == 2)
            .map(str::to_owned),
        truncated: full.is_none() && note["id"].is_string(),
        media,
        attachment_indices: Some(indices),
        quote,
        counts: Counts {
            likes: tweet["favorite_count"].as_u64(),
            replies: tweet["reply_count"]
                .as_u64()
                .or_else(|| tweet["conversation_count"].as_u64()),
            reposts: tweet["retweet_count"].as_u64(),
            quotes: tweet["quote_count"].as_u64(),
            bookmarks: tweet["bookmark_count"].as_u64(),
            views: views(tweet),
        },
        ..Preview::author(user["name"].as_str(), user["screen_name"].as_str()?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn public_text_requires_the_requested_post_and_a_matching_continuation() {
        let page = r#"{focalTweetId:"20",post:{type:"post",canonicalUrl:"https://x.com/sam/status/20",screenName:"sam",status:"available",text:"A full post"},isSinglePost:!0}"#;
        let complete = |page: &str| public_text(page, "sam", "20", "A full…");
        assert_eq!(complete(page).as_deref(), Some("A full post"));
        for (from, to) in [
            ("status/20", "status/200"),
            ("Id:\"20\"", "Id:\"22\""),
            ("Name:\"sam\"", "Name:\"other\""),
            ("available", "unavailable"),
            ("A full post", "Some other post"),
            ("A full post", "A full…"),
            ("A full post", "A full"),
        ] {
            assert!(complete(&page.replace(from, to)).is_none());
        }
    }

    #[test]
    fn only_follow_canonical_post_redirects() {
        for path in ["/a_2/status/20", "https://x.com/a_2/status/20"] {
            assert_eq!(redirect_handle(path, "20"), Some("a_2"));
        }
        for path in [
            "//evil.test/u/status/20",
            "https://evil.test/u/status/20",
            "/i/status/20",
            "/I/status/20",
            "/i/flow/login",
            "/u/status/21",
            "/u/status/20?next=1",
            "/u/status/20#more",
            "https://x.com:8080/u/status/20",
            "https://u@x.com/u/status/20",
            "/abcdefghijklmnop/status/20",
            "//status/20",
            "/a b/status/20",
            "/a\tb/status/20",
        ] {
            assert_eq!(redirect_handle(path, "20"), None, "{path}");
        }
    }

    #[test]
    fn embedded_video_uses_character_offsets_before_decoding_html() {
        let post = json!({
            "rest_id":"20", "core":{"user_results":{"result":{
                "core":{"name":"Sam","screen_name":"sam"},
                "avatar":{"image_url":"https://pbs.twimg.com/profile_images/sam_normal.jpg"}
            }}},
            "details":{"full_text":"🌊 &amp; B https://t.co/a","created_at_ms":1797626916123_u64},
            "legacy":{"lang":"en"},
            "counts":{"favorite_count":1,"reply_count":2,"retweet_count":3,"quote_count":4,"bookmark_count":5},
            "views":{"count":"6"},
            "media_entities2":[{"indices":[10,24],"media_url_https":"https://pbs.twimg.com/p.jpg",
                "ext_alt_text":"Waves","video_info":{"variants":[
                    {"content_type":"video/mp4","url":"https://video.twimg.com/waves.mp4"}
                ]}}]
        });
        let p = parse(&normalize(post, true)).unwrap();
        assert_eq!(p.text, "🌊 & B");
        assert_eq!(p.published, Some(1797626916));
        assert_eq!(p.language.as_deref(), Some("en"));
        assert_eq!(p.title, "Sam");
        assert_eq!(p.handle.as_deref(), Some("@sam"));
        assert_eq!(
            p.avatar.as_deref(),
            Some("https://pbs.twimg.com/profile_images/sam_200x200.jpg")
        );
        assert_eq!(p.media[0].alt, "Waves");
        assert_eq!(
            p.media[0].video.as_deref(),
            Some("https://video.twimg.com/waves.mp4")
        );
        let c = p.counts;
        assert_eq!(
            [
                c.likes,
                c.replies,
                c.reposts,
                c.quotes,
                c.bookmarks,
                c.views
            ],
            [1, 2, 3, 4, 5, 6].map(Some)
        );
    }

    #[test]
    fn only_valid_media_ranges_supply_missing_urls() {
        let post = json!({"details":{"full_text":"Hi https://t.co/a"},
            "media_entities2":[{"indices":[3,18]},{"indices":[17,3]},{"indices":[0,2]},
                {"indices":[3,17],"url":"https://t.co/b"}]});
        let tweet = normalize(post, true);
        let media = tweet["mediaDetails"].as_array().unwrap();
        assert!(media[..3].iter().all(|item| item.get("url").is_none()));
        assert_eq!(media[3]["url"], "https://t.co/b");
    }

    #[test]
    fn embedded_cards_and_nested_notes_expand_their_own_links() {
        let nested = json!({"result":{"__typename":"TweetWithVisibilityResults","tweet":{
            "rest_id":"21", "core":{"user_results":{"result":{"legacy":{"screen_name":"lee"}}}},
            "legacy":{"full_text":"Excerpt"},
            "note_tweet":{"note_tweet_results":{"result":{
                "text":"Full https://t.co/b", "entity_set":{"urls":[{"url":"https://t.co/b","expanded_url":"https://example.org/b"}]}
            }}}
        }}});
        let mut post = json!({
            "rest_id":"20","core":{"user_results":{"result":{"core":{"screen_name":"sam"}}}},
            "details":{"full_text":"See https://t.co/a"},
            "url_entities":[{"url":"https://t.co/a","expanded_url":"https://example.org/a"}],
            "card":{"legacy":{"url":"https://t.co/a","binding_values":[
                {"key":"thumbnail_image","value":{"image_value":{"url":"https://pbs.twimg.com/card.jpg"}}}
            ]}},
            "quoted_tweet_results":nested
        });
        let p = parse(&normalize(post.clone(), true)).unwrap();
        assert_eq!(p.text, "See https://example.org/a");
        assert_eq!(p.media[0].image, "https://pbs.twimg.com/card.jpg");
        let q = p.quote.unwrap();
        assert!(!q.repost);
        assert_eq!(q.url, "https://x.com/lee/status/21");
        assert_eq!(q.post.text, "Full https://example.org/b");
        post["legacy"]["retweeted_status_results"] = post["quoted_tweet_results"].take();
        post["retweeted_status_result"] = json!({"result": {}});
        post["legacy"]["retweeted_status_result"] = json!({"result": null});
        let p = parse(&normalize(post, true)).unwrap();
        assert!(p.text.is_empty());
        let q = p.quote.unwrap();
        assert!(q.repost);
        assert_eq!(q.post.text, "Full https://example.org/b");
    }

    #[test]
    fn embedded_nulls_fall_back_and_second_level_references_keep_their_link() {
        let post = json!({
            "rest_id":"20",
            "core":{"user_results":{"result":{
                "core":{"name":null,"screen_name":null},
                "avatar":{"image_url":null},
                "legacy":{"name":"Sam","screen_name":"sam","profile_image_url_https":"https://pbs.twimg.com/profile_images/s_normal.jpg"}
            }}},
            "details":{"full_text":null},
            "legacy":{
                "full_text":"See https://t.co/u https://t.co/m",
                "entities":{"urls":[{"url":"https://t.co/u","expanded_url":"https://example.org/u"}]},
                "extended_entities":{"media":[{"indices":[19,33],"url":null,"media_url_https":"https://pbs.twimg.com/m.jpg"}]},
                "retweeted_status_results":{"result":{"__typename":"TweetTombstone"}}
            },
            "url_entities":null,
            "media_entities2":null,
            "card":{"legacy":null,"url":"https://example.org/c"},
            "quoted_tweet_results":{"result":{
                "rest_id":"21",
                "core":{"user_results":{"result":{"core":{"screen_name":"lee"}}}},
                "details":{"full_text":"Middle"},
                "quoted_tweet_results":{"result":{"__typename":"TweetWithVisibilityResults","tweet":{
                    "rest_id":"22",
                    "core":{"user_results":{"result":{"core":{"screen_name":"thijs"}}}},
                    "details":{"full_text":"Inner"}
                }}}
            }}
        });
        let p = parse(&normalize(post.clone(), true)).unwrap();
        assert_eq!(p.title, "Sam");
        assert_eq!(p.handle.as_deref(), Some("@sam"));
        assert_eq!(
            p.avatar.as_deref(),
            Some("https://pbs.twimg.com/profile_images/s_200x200.jpg")
        );
        assert_eq!(
            p.text,
            "See https://example.org/u \n\nhttps://example.org/c"
        );
        assert_eq!(p.media[0].image, "https://pbs.twimg.com/m.jpg");
        let q = p.quote.unwrap();
        assert!(!q.repost);
        assert!(q.post.quote.is_none());
        assert_eq!(q.post.text, "Middle\n\nhttps://x.com/thijs/status/22");

        let mut repost = post;
        repost["legacy"]["retweeted_status_results"] = repost["quoted_tweet_results"].take();
        let p = parse(&normalize(repost, true)).unwrap();
        let q = p.quote.unwrap();
        assert!(q.repost);
        assert_eq!(q.post.text, "Middle\n\nhttps://x.com/thijs/status/22");
    }

    #[test]
    fn post_views_can_be_strings_or_numbers_but_never_come_from_attached_media() {
        let tweet = json!({"user":{"screen_name":"sam"}, "text":"Hi", "view_count":"1024"});
        let mut p = parse(&tweet).unwrap();
        assert_eq!(p.counts.views, Some(1024));
        enrich(&mut p, &tweet, &json!({"views":{"count":1200}}));
        assert_eq!(p.counts.views, Some(1200));
        enrich(&mut p, &tweet, &json!({"views":{}}));
        assert_eq!(p.counts.views, Some(1200));
        assert_eq!(views(&json!({"views":{"count":"0"}})), Some(0));
        assert_eq!(views(&json!({"mediaDetails":[{"view_count":123}]})), None);
        assert_eq!(views(&json!({"views":{"count":"unknown"}})), None);
    }

    #[test]
    fn only_the_requested_note_can_complete_a_short_excerpt() {
        let tweet = json!({"user":{"screen_name":"sam"}, "text":"For the",
            "note_tweet":{"id":"note"}, "card":{"url":"https://t.co/doc"}});
        let mut p = parse(&tweet).unwrap();
        assert!(p.truncated);
        assert_eq!(p.text, "For the\n\nhttps://t.co/doc");
        let page = format!("value:{}", json!(json!({"data":{"tweet_result_by_rest_id":{"result":{
            "__typename":"TweetWithVisibilityResults", "tweet": {
                "rest_id":"20", "note_tweet":{"note_tweet_results":{"result":{
                    "text":"For the record https://t.co/doc",
                    "entity_set":{"urls":[{"url":"https://t.co/doc","expanded_url":"https://example.org/a_b"}]}
                }}}
            }
        }}}}).to_string()));
        assert!(embedded_post("value:broken", "20").is_none());
        assert!(embedded_post(&page, "21").is_none());
        enrich(&mut p, &tweet, &embedded_post(&page, "20").unwrap());
        assert!(!p.truncated);
        assert_eq!(p.text, "For the record https://example.org/a_b");
    }

    #[test]
    fn expanded_link_with_final_punctuation_appears_once() {
        let data = json!({"user":{"screen_name":"sam"}, "text":"Read https://t.co/a",
            "entities":{"urls":[{"url":"https://t.co/a","expanded_url":"https://example.org/a."}]},
            "card":{"url":"https://t.co/a"}
        });
        assert_eq!(parse(&data).unwrap().text, "Read https://example.org/a.");
    }

    #[test]
    fn attachments_do_not_hide_a_separate_link_card_or_quote() {
        let data = json!({"user":{"screen_name":"sam"}, "text":"Look",
            "mediaDetails":[{"media_url_https":"https://pbs.twimg.com/photo.jpg"}],
            "card":{"url":"https://example.org", "binding_values":{
                "thumbnail_image":{"image_value":{"url":"https://pbs.twimg.com/card.jpg"}}}},
            "quoted_tweet":{"id_str":"20","user":{"screen_name":"jack"}}
        });
        let p = parse(&data).unwrap();
        assert_eq!(p.media.len(), 2);
        assert_eq!(
            p.text,
            "Look\n\nhttps://example.org\n\nhttps://x.com/jack/status/20"
        );
    }

    #[test]
    fn quoted_notes_only_expand_from_the_matching_embedded_post() {
        let data = json!({
            "user":{"screen_name":"sam"}, "text":"Comment",
            "quoted_tweet":{"id_str":"21","user":{"screen_name":"jack"},
                "note_tweet":{"id":"note"}, "text":"A long post",
                "quoted_tweet":{"id_str":"22","user":{"screen_name":"third"},"text":"More"}
            }
        });
        let mut p = parse(&data).unwrap();
        let full = |id| {
            json!({"quoted_tweet_results":{"result":{"rest_id":id,
                "note_tweet":{"note_tweet_results":{"result":{"text":"The full text"}}}
            }}})
        };
        enrich(&mut p, &data, &full("22"));
        let quoted = &p.quote.as_ref().unwrap().post;
        assert!(quoted.truncated);
        assert!(quoted.quote.is_none());
        assert_eq!(quoted.text, "A long post\n\nhttps://x.com/third/status/22");
        enrich(&mut p, &data, &full("21"));
        let quoted = &p.quote.unwrap().post;
        assert!(!quoted.truncated);
        assert_eq!(
            quoted.text,
            "The full text\n\nhttps://x.com/third/status/22"
        );
    }

    #[test]
    fn unrelated_links_survive_and_plain_links_never_create_quotes() {
        let mut data = json!({
            "user":{"screen_name":"sam"},
            "text":"https://example.org/status/21 https://x.com/jack/status/210 https://x.com/jack/status/21"
        });
        assert!(parse(&data).unwrap().quote.is_none());
        data["quoted_tweet"] = json!({"id_str":"21","user":{"screen_name":"jack"},"text":"Hi"});
        let p = parse(&data).unwrap();
        assert_eq!(
            p.text,
            "https://example.org/status/21 https://x.com/jack/status/210"
        );
        assert_eq!(p.quote.unwrap().url, "https://x.com/jack/status/21");
        data["quoted_tweet"]["user"]["screen_name"] = json!("bad)/path");
        assert!(parse(&data).unwrap().quote.is_none());
    }

    #[test]
    fn media_links_only_disappear_when_the_media_can_be_shown() {
        let data = json!({"user":{"screen_name":"sam"},
        "text":"Look https://t.co/one https://t.co/onetwo https://t.co/c",
        "mediaDetails":[
            {"url":"https://t.co/one", "media_url_https":"https://pbs.twimg.com/p.jpg"},
            {"url":"https://t.co/c", "media_url_https":"https://elsewhere.test/p.jpg"}
        ]});
        assert_eq!(
            parse(&data).unwrap().text,
            "Look  https://t.co/onetwo https://t.co/c"
        );
    }

    #[test]
    fn video_stills_use_the_smallest_file_and_skip_the_fade_in() {
        let still = |ms: u64, path: &str| {
            let data = json!({"user":{"screen_name":"sam"}, "text":"Hi", "mediaDetails":[{
                "media_url_https":"https://pbs.twimg.com/p.jpg",
                "video_info":{"duration_millis":ms, "variants":[
                    {"content_type":"application/x-mpegURL", "url":"https://video.twimg.com/a.m3u8"},
                    {"content_type":"video/mp4", "bitrate":2000000, "url":"https://video.twimg.com/large.mp4"},
                    {"content_type":"video/mp4", "bitrate":256000, "url":format!("https://video.twimg.com/{path}")}
                ]}
            }]});
            let media = parse(&data).unwrap().media.remove(0);
            (media.seconds, media.still)
        };
        let frame = |time: u32, path: &str| {
            let options = format!("mode=frame,time={time}s,format=jpg");
            Some(format!(
                "/cdn-cgi/media/{options}/https://video.twimg.com/{path}"
            ))
        };
        assert_eq!(
            still(223_683, "a.mp4?tag=29"),
            (Some(224), frame(5, "a.mp4"))
        );
        assert_eq!(still(4000, "a.mp4"), (Some(4), frame(2, "a.mp4")));
        assert_eq!(still(0, "a.mp4"), (None, None));
        assert_eq!(still(600_000, "a.mp4"), (Some(600), frame(5, "a.mp4")));
        assert_eq!(still(600_001, "a.mp4"), (Some(601), None));
        let small = small_poster("https://pbs.twimg.com/a/img/b.jpg").unwrap();
        assert_eq!(
            small.as_str(),
            "https://pbs.twimg.com/a/img/b?format=jpg&name=tiny"
        );
        assert!(small_poster("https://jf.x.com/images/media-preview/20").is_none());
    }

    #[test]
    fn selects_chat_sized_mp4_and_removes_media_link() {
        let data = json!({"user":{"name":"Sam", "screen_name":"sam"},
        "text":"A &amp; B https://t.co/a", "mediaDetails":[{
            "url":"https://t.co/a", "media_url_https":"https://pbs.twimg.com/p.jpg",
            "video_info":{"variants":[
                {"content_type":"application/x-mpegURL", "url":"https://video.twimg.com/a.m3u8"},
                {"content_type":"video/mp4", "bitrate":8000000, "url":"https://video.twimg.com/large.mp4"},
                {"content_type":"video/mp4", "bitrate":2000000, "url":"https://video.twimg.com/good.mp4"},
                {"content_type":"video/mp4", "bitrate":500000, "url":"https://video.twimg.com/small.mp4"}
            ]}
        }]});
        let p = parse(&data).unwrap();
        assert_eq!(p.text, "A & B");
        assert_eq!(
            p.media[0].video.as_deref(),
            Some("https://video.twimg.com/good.mp4")
        );
    }
}
