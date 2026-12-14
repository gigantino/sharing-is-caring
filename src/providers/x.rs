use super::{
    Client, Counts, Media, Preview, Result, cdn_url, count, dimensions, get_json, http::get_for,
    web_url,
};
use crate::link::Link;
use linkify::{LinkFinder, LinkKind};
use serde_json::Value;
use url::Url;

#[derive(Default, spelter_worker::WorkerBindings)]
pub struct X {
    pub fxtwitter_counts: bool,
}

impl X {
    pub(super) async fn fetch(&self, client: &Client, id: &str) -> Result<Preview> {
        let tweet = get_json(
            client,
            "https://cdn.syndication.twimg.com/tweet-result",
            &[("id", id), ("lang", "en"), ("token", "0")],
        )
        .await?;
        let mut preview = parse(&tweet).ok_or("missing post")?;
        if (preview.truncated || missing_counts(&preview.counts))
            && let Some(post) = public_post(client, id, &tweet).await
        {
            enrich(&mut preview, &tweet, &post);
        }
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

fn missing_counts(counts: &Counts) -> bool {
    counts.reposts.is_none()
        || counts.quotes.is_none()
        || counts.bookmarks.is_none()
        || counts.views.is_none()
}

fn views(post: &Value) -> Option<u64> {
    count(&post["views"]["count"]).or_else(|| count(&post["view_count"]))
}

// Syndication can return only the first 280 characters and a note ID.
async fn public_post(client: &Client, id: &str, tweet: &Value) -> Option<Value> {
    let user = tweet["user"]["screen_name"].as_str()?;
    if tweet["id_str"] != id
        || user.is_empty()
        || user.len() > 15
        || !user.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    let url = Url::parse(&format!("https://x.com/{user}/status/{id}")).ok()?;
    let page = get_for(client, url, 1500).await.ok()?;
    embedded_post(&page, id)
}

fn embedded_post(page: &str, id: &str) -> Option<Value> {
    // Read only the serialized data for this post, never replies or page scripts.
    page.match_indices(r#"value:"{\"data\":{"#)
        .take(4)
        .find_map(|(i, _)| {
            let json = serde_json::Deserializer::from_str(&page[i + "value:".len()..])
                .into_iter::<String>()
                .next()?
                .ok()?;
            let mut data: Value = serde_json::from_str(&json).ok()?;
            let mut post = data
                .pointer_mut("/data/tweet_result_by_rest_id/result")?
                .take();
            if post["__typename"] == "TweetWithVisibilityResults" {
                post = post.get_mut("tweet")?.take();
            }
            (post["rest_id"] == id).then_some(post)
        })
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
    let note = &post["note_tweet"]["note_tweet_results"]["result"];
    if let Some(full) = note["text"].as_str().filter(|s| !s.trim().is_empty()) {
        preview.text = caption(tweet, full, &note["entity_set"]["urls"]);
        preview.truncated = false;
    }
}

fn caption(tweet: &Value, raw: &str, urls: &Value) -> String {
    let raw = html_escape::decode_html_entities(raw);
    let attached: Vec<_> = tweet["mediaDetails"]
        .as_array()
        .into_iter()
        .flatten()
        .take(4)
        .filter_map(|item| {
            cdn_url(item["media_url_https"].as_str()?, &["pbs.twimg.com"])?;
            item["url"]
                .as_str()
                .filter(|s| s.starts_with("https://t.co/"))
        })
        .collect();
    let expanded: Vec<_> = urls
        .as_array()
        .into_iter()
        .flatten()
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
    let mut text = String::new();
    let mut finder = LinkFinder::new();
    finder.kinds(&[LinkKind::Url]);
    for span in finder.spans(&raw) {
        let s = span.as_str();
        if span.kind().is_none() {
            text.push_str(s);
        } else if !attached.contains(&s) {
            text.push_str(expand(s).unwrap_or(s));
        }
    }
    // A link card can be separate from the text, especially in the short excerpt.
    let card = tweet["card"]["url"]
        .as_str()
        .and_then(web_url)
        .map(|url| expand(url).unwrap_or(url));
    for url in expanded.iter().map(|(_, url)| *url).chain(card) {
        if !text.contains(url) {
            text.push_str("\n\n");
            text.push_str(url);
        }
    }
    // X sometimes supplies the quoted post only as a separate object.
    let quoted = &tweet["quoted_tweet"];
    if let Some(id) = quoted["id_str"].as_str()
        && !text.contains(&format!("/status/{id}"))
        && let Some(user) = quoted["user"]["screen_name"].as_str()
        && let Some(link) = Link::parse(&format!("https://x.com/{user}/status/{id}"))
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
    let user = &tweet["user"];
    let note = &tweet["note_tweet"];
    let full = note["text"].as_str().filter(|s| !s.is_empty());
    let text = if let Some(text) = full {
        caption(tweet, text, &note["entity_set"]["urls"])
    } else {
        caption(tweet, tweet["text"].as_str()?, &tweet["entities"]["urls"])
    };
    let mut media = Vec::new();
    if let Some(items) = tweet["mediaDetails"].as_array() {
        for item in items.iter().take(4) {
            let Some(mut m) = item["media_url_https"]
                .as_str()
                .and_then(|url| Media::new(url, &["pbs.twimg.com"]))
            else {
                continue;
            };
            m.alt = item["ext_alt_text"].as_str().unwrap_or_default().into();
            m.dimensions = dimensions(&item["original_info"]);
            if let Some(variants) = item["video_info"]["variants"].as_array() {
                // Prefer a small enough stream for chat over a high-bitrate original.
                m.video = variants
                    .iter()
                    .filter(|v| v["content_type"] == "video/mp4")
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
                    .map(|(_, url)| url);
            }
            media.push(m);
        }
    }
    if let Some(card) = card_image(tweet)
        && !media.iter().any(|m| m.image == card.image)
    {
        media.push(card);
    }
    Some(Preview {
        // The default 48px image blurs in Discord's section thumbnail.
        avatar: user["profile_image_url_https"].as_str().and_then(|url| {
            let image = if url.starts_with("https://pbs.twimg.com/profile_images/") {
                url.replace("_normal.", "_200x200.")
            } else {
                url.to_owned()
            };
            cdn_url(&image, &["pbs.twimg.com"])
        }),
        published: super::timestamp(&tweet["created_at"]),
        text,
        truncated: full.is_none() && note["id"].is_string(),
        media,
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
