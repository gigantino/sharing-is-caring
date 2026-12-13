use super::{Client, Counts, Media, Preview, Result, cdn_url, dimensions, get_json, http::get_for};
use serde_json::Value;
use url::Url;

pub async fn fetch(client: &Client, id: &str, fxtwitter_counts: bool) -> Result<Preview> {
    let params = [("id", id), ("lang", "en"), ("token", "0")];
    let direct = get_json(
        client,
        "https://cdn.syndication.twimg.com/tweet-result",
        &params,
    );
    let extra = async {
        if !fxtwitter_counts {
            return None;
        }
        let url = format!("https://api.fxtwitter.com/status/{id}");
        let body = get_for(client, Url::parse(&url).ok()?, 2000).await.ok()?;
        serde_json::from_str::<Value>(&body).ok()
    };
    let (tweet, extra) = futures_util::future::join(direct, extra).await;
    let mut preview = parse(&tweet?).ok_or("missing post")?;
    if let Some(data) = extra {
        supplement(&mut preview.counts, id, &data["tweet"]);
    }
    Ok(preview)
}

fn supplement(counts: &mut Counts, id: &str, tweet: &Value) {
    if tweet["id"] != id {
        return;
    }
    counts.reposts = counts.reposts.or(tweet["retweets"].as_u64());
    counts.quotes = counts.quotes.or(tweet["quotes"].as_u64());
    counts.bookmarks = counts.bookmarks.or(tweet["bookmarks"].as_u64());
    counts.views = counts.views.or(tweet["views"].as_u64());
}

fn parse(tweet: &Value) -> Option<Preview> {
    let user = &tweet["user"];
    let mut text = html_escape::decode_html_entities(tweet["text"].as_str()?).into_owned();
    let mut media = Vec::new();
    if let Some(items) = tweet["mediaDetails"].as_array() {
        for item in items.iter().take(4) {
            let Some(mut m) = Media::new(item["media_url_https"].as_str()?, &["pbs.twimg.com"])
            else {
                continue;
            };
            if let Some(link) = item["url"].as_str() {
                text = text.replace(link, "");
            }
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
        text: text.trim().into(),
        media,
        counts: Counts {
            likes: tweet["favorite_count"].as_u64(),
            replies: tweet["reply_count"]
                .as_u64()
                .or_else(|| tweet["conversation_count"].as_u64()),
            reposts: tweet["retweet_count"].as_u64(),
            quotes: tweet["quote_count"].as_u64(),
            bookmarks: tweet["bookmark_count"].as_u64(),
            views: tweet["view_count"].as_u64(),
        },
        ..Preview::author(user["name"].as_str(), user["screen_name"].as_str()?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
