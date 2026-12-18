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

#[derive(Default, spelter_worker::WorkerBindings)]
pub struct X {
    pub fxtwitter_counts: bool,
    pub fxtwitter_previews: bool,
}

impl X {
    pub(super) async fn fetch(&self, client: &Client, id: &str) -> Result<Preview> {
        if self.fxtwitter_previews {
            if let Some(preview) = fx_preview(client, id).await {
                return Ok(preview);
            }
            return fetch_embedded(client, id).await;
        }
        let url = Url::parse_with_params(
            "https://cdn.syndication.twimg.com/tweet-result",
            &[("id", id), ("lang", "en"), ("token", "0")],
        )
        .expect("fixed endpoint");
        let tweet = get_for(client, url, 1500)
            .await
            .and_then(|body| serde_json::from_str(&body).map_err(|_| "invalid JSON"));
        let mut preview = if let Ok(tweet) = tweet
            && let Some(mut preview) = parse(&tweet)
        {
            if (preview.truncated || missing_counts(&preview.counts))
                && let Some(post) = public_post(client, id, &tweet).await
            {
                enrich(&mut preview, &tweet, &post);
            }
            preview
        } else {
            fetch_embedded(client, id).await?
        };
        if self.fxtwitter_counts
            && missing_counts(&preview.counts)
            && let Ok(url) = Url::parse(&format!("https://api.fxtwitter.com/status/{id}"))
            && let Ok(body) = get_for(client, url, 2000).await
            && let Ok(data) = serde_json::from_str::<Value>(&body)
        {
            supplement(&mut preview.counts, id, &data["tweet"]);
        }
        Ok(preview)
    }
}

async fn fx_preview(client: &Client, id: &str) -> Option<Preview> {
    let url = Url::parse(&format!("https://api.fxtwitter.com/2/status/{id}")).ok()?;
    let body = get_for(client, url, 3500).await.ok()?;
    let data: Value = serde_json::from_str(&body).ok()?;
    let status = &data["status"];
    if data["code"] != 200 || status["id"] != id {
        return None;
    }
    fx_post(status, true)
}

fn fx_quote_url(status: &Value) -> Option<String> {
    let nested = &status["quote"];
    let id = nested["id"].as_str()?;
    let user = nested["author"]["screen_name"]
        .as_str()
        .filter(|s| valid_handle(s))
        .unwrap_or("i");
    let url = format!("https://x.com/{user}/status/{id}");
    (status["id"] != id && matches!(Link::parse(&url)?.post, Post::X(parsed) if parsed == id))
        .then_some(url)
}

fn fx_post(status: &Value, expand_quote: bool) -> Option<Preview> {
    let author = &status["author"];
    let user = author["screen_name"].as_str()?;
    if status["type"] != "status" || !valid_handle(user) || author["protected"] == true {
        return None;
    }
    let quote_url = fx_quote_url(status);
    let quote = quote_url.as_ref().filter(|_| expand_quote).and_then(|url| {
        Some(Box::new(QuotedPost {
            url: url.clone(),
            post: fx_post(&status["quote"], false)?,
            repost: false,
        }))
    });
    let mut text = status["text"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let card_url = status["card"]["url"].as_str().and_then(web_url);
    for url in [card_url, quote_url.as_deref()].into_iter().flatten() {
        if !text.contains(url) && quote.as_ref().is_none_or(|q| q.url != url) {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(url);
        }
    }
    let (indices, mut media): (Vec<_>, Vec<_>) = array(&status["media"]["all"])
        .take(4)
        .enumerate()
        .filter_map(|(i, item)| Some((i, fx_media(item)?)))
        .unzip();
    let card = &status["card"]["image"];
    if let Some(mut item) = card["url"]
        .as_str()
        .and_then(|u| Media::new(u, &["pbs.twimg.com"]))
        && !media.iter().any(|m| m.image == item.image)
    {
        item.dimensions = dimensions(card);
        item.alt = card["alt"].as_str().unwrap_or_default().into();
        media.push(item);
    }
    if text.is_empty() && media.is_empty() && quote.is_none() {
        return None;
    }
    Some(Preview {
        avatar: author["avatar_url"]
            .as_str()
            .and_then(|u| cdn_url(u, &["pbs.twimg.com"])),
        published: status["created_timestamp"].as_i64(),
        language: status["lang"]
            .as_str()
            .filter(|s| s.len() == 2)
            .map(str::to_owned),
        text,
        media,
        attachment_indices: Some(indices),
        quote,
        counts: Counts {
            likes: count(&status["likes"]),
            replies: count(&status["replies"]),
            reposts: count(&status["reposts"]),
            quotes: count(&status["quotes"]),
            bookmarks: count(&status["bookmarks"]),
            views: count(&status["views"]),
        },
        ..Preview::author(author["name"].as_str(), user)
    })
}

fn fx_media(item: &Value) -> Option<Media> {
    let image = match item["type"].as_str()? {
        "photo" => item["url"].as_str()?,
        "gif" if item["thumbnail_url"].is_null() => item["url"].as_str()?,
        "video" | "gif" => item["thumbnail_url"].as_str()?,
        _ => return None,
    };
    let mut media = Media::new(image, &["pbs.twimg.com"])?;
    media.dimensions = dimensions(item);
    media.alt = item["altText"].as_str().unwrap_or_default().into();
    if item["type"] != "photo" {
        let formats = array(&item["formats"])
            .filter(|v| v["container"] == "mp4" && (v["codec"].is_null() || v["codec"] == "h264"));
        media.video = mp4(formats);
        if media.video.is_none()
            && let Some(url) = item["url"].as_str()
            && url
                .split('?')
                .next()
                .is_some_and(|path| path.ends_with(".mp4"))
        {
            media.video = cdn_url(url, &["video.twimg.com"]);
        }
    }
    Some(media)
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
    let post = post_page(client, user, id, 2000)
        .await
        .ok_or("missing post")?;
    parse(&normalize(post, true)).ok_or("missing post")
}

// Syndication can return only the first 280 characters and a note ID.
async fn public_post(client: &Client, id: &str, tweet: &Value) -> Option<Value> {
    let user = tweet["user"]["screen_name"].as_str()?;
    if tweet["id_str"] != id || !valid_handle(user) {
        return None;
    }
    post_page(client, user, id, 1500).await
}

async fn post_page(client: &Client, user: &str, id: &str, timeout: u32) -> Option<Value> {
    let url = Url::parse(&format!("https://x.com/{user}/status/{id}")).ok()?;
    let page = get_for(client, url, timeout).await.ok()?;
    embedded_post(&page, id)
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

fn caption(tweet: &Value, raw: &str, urls: &Value, quote: Option<&QuotedPost>) -> String {
    if quote.is_some_and(|q| q.repost) {
        return String::new();
    }
    let raw = html_escape::decode_html_entities(raw);
    let attached: Vec<_> = array(&tweet["mediaDetails"])
        .take(4)
        .filter_map(|item| {
            cdn_url(item["media_url_https"].as_str()?, &["pbs.twimg.com"])?;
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
    let mut finder = LinkFinder::new();
    finder.kinds(&[LinkKind::Url]);
    for span in finder.spans(&raw) {
        let s = span.as_str();
        if span.kind().is_none() {
            text.push_str(s);
        } else if !attached.contains(&s) {
            let url = expand(s).unwrap_or(s);
            if !is_quote(url) {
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
        if !text.contains(url) && !is_quote(url) {
            text.push_str("\n\n");
            text.push_str(url);
        }
    }
    if quote.is_none()
        && let Some((_, link, _)) = referenced(tweet)
        && let Post::X(id) = &link.post
        && !text.contains(&format!("/status/{id}"))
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

fn supplement(counts: &mut Counts, id: &str, tweet: &Value) {
    if tweet["id"] != id {
        return;
    }
    counts.reposts = counts.reposts.or(tweet["retweets"].as_u64());
    counts.quotes = counts.quotes.or(tweet["quotes"].as_u64());
    counts.bookmarks = counts.bookmarks.or(tweet["bookmarks"].as_u64());
    counts.views = counts.views.or_else(|| count(&tweet["views"]));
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

fn parse_post(tweet: &Value, quote: Option<Box<QuotedPost>>) -> Option<Preview> {
    let user = &tweet["user"];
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
    for item in array(&tweet["mediaDetails"]).take(4) {
        let Some(mut m) = item["media_url_https"]
            .as_str()
            .and_then(|url| Media::new(url, &["pbs.twimg.com"]))
        else {
            continue;
        };
        m.alt = item["ext_alt_text"].as_str().unwrap_or_default().into();
        m.dimensions = dimensions(&item["original_info"]);
        m.video = mp4(
            array(&item["video_info"]["variants"]).filter(|v| v["content_type"] == "video/mp4")
        );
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
    fn extra_counts_only_fill_missing_values_for_the_same_post() {
        let data = json!({"user":{"name":"Sam", "screen_name":"sam"}, "text":"Hi",
            "favorite_count":42,"conversation_count":3,"quote_count":0});
        let mut counts = parse(&data).unwrap().counts;
        assert_eq!(counts.likes, Some(42));
        assert_eq!(counts.replies, Some(3));
        assert_eq!(counts.reposts, None);
        let extra = json!({"id":"20","retweets":4,"quotes":5,"bookmarks":7,"views":null});
        supplement(&mut counts, "21", &extra);
        assert_eq!(counts.reposts, None);
        supplement(&mut counts, "20", &extra);
        assert_eq!(counts.reposts, Some(4));
        assert_eq!(counts.quotes, Some(0));
        assert_eq!(counts.bookmarks, Some(7));
        assert_eq!(counts.views, None);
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
