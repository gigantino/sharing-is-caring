pub(crate) mod http;
mod instagram;
mod x;
mod youtube;

use crate::link::Post;
use http::{Client, get};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Preview {
    pub title: String,
    pub handle: Option<String>,
    pub avatar: Option<String>,
    pub published: Option<i64>,
    pub text: String,
    pub media: Vec<Media>,
    pub player_size: Option<(u32, u32)>,
    pub counts: Counts,
}

impl Preview {
    fn author(name: Option<&str>, username: &str) -> Self {
        let handle = format!("@{username}");
        match name
            .map(str::trim)
            .filter(|n| !n.is_empty() && *n != handle)
        {
            Some(name) => Self {
                title: name.into(),
                handle: Some(handle),
                ..Self::default()
            },
            None => Self {
                title: handle,
                ..Self::default()
            },
        }
    }
}

fn timestamp(date: &Value) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(date.as_str()?)
        .ok()
        .map(|d| d.timestamp())
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Counts {
    pub likes: Option<u64>,
    pub replies: Option<u64>,
    pub reposts: Option<u64>,
    pub quotes: Option<u64>,
    pub bookmarks: Option<u64>,
    pub views: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Media {
    pub image: String,
    pub video: Option<String>,
    pub dimensions: Option<(u32, u32)>,
    pub alt: String,
}

impl Media {
    fn new(image: &str, hosts: &[&str]) -> Option<Self> {
        Some(Self {
            image: cdn_url(image, hosts)?,
            video: None,
            dimensions: None,
            alt: String::new(),
        })
    }
}

fn cdn_url(raw: &str, hosts: &[&str]) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    let domain = url.domain()?;
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.as_str().len() <= 2048
        && hosts.iter().any(|host| {
            domain == *host || domain.strip_suffix(host).is_some_and(|s| s.ends_with('.'))
        }))
    .then(|| url.into())
}

fn dimensions(info: &Value) -> Option<(u32, u32)> {
    size(&info["width"], &info["height"])
}

fn size(width: &Value, height: &Value) -> Option<(u32, u32)> {
    let w = width.as_u64()?;
    let h = height.as_u64()?;
    ((1..=32768).contains(&w) && (1..=32768).contains(&h)).then_some((w as u32, h as u32))
}

type Result<T> = std::result::Result<T, &'static str>;

async fn get_json(client: &Client, endpoint: &str, params: &[(&str, &str)]) -> Result<Value> {
    let url = Url::parse_with_params(endpoint, params).expect("fixed endpoint");
    serde_json::from_str(&get(client, url).await?).map_err(|_| "invalid JSON")
}

pub async fn fetch(client: &Client, post: &Post, fxtwitter_counts: bool) -> Result<Preview> {
    let preview = match post {
        Post::Instagram(code) => return instagram::fetch(client, code).await,
        Post::X(id) => return x::fetch(client, id, fxtwitter_counts).await,
        Post::YouTube(id) => return youtube::fetch(client, id).await,
        Post::Bluesky { actor, key } => {
            let uri = format!("at://{actor}/app.bsky.feed.post/{key}");
            let data = get_json(
                client,
                "https://public.api.bsky.app/xrpc/app.bsky.feed.getPostThread",
                &[("uri", &uri), ("depth", "0"), ("parentHeight", "0")],
            )
            .await?;
            bluesky(&data)
        }
    };
    preview.ok_or("missing post")
}

fn bluesky(data: &Value) -> Option<Preview> {
    let post = &data["thread"]["post"];
    let author = &post["author"];
    let handle = author["handle"].as_str()?;
    let embed = post["embed"].get("media").unwrap_or(&post["embed"]);
    let mut media = Vec::new();
    if let Some(images) = embed["images"].as_array() {
        for photo in images.iter().take(4) {
            if let Some(mut item) = Media::new(photo["fullsize"].as_str()?, &["cdn.bsky.app"]) {
                item.alt = photo["alt"].as_str().unwrap_or_default().into();
                item.dimensions = dimensions(&photo["aspectRatio"]);
                media.push(item);
            }
        }
    } else if let Some(poster) = embed["thumbnail"]
        .as_str()
        .or_else(|| embed["external"]["thumb"].as_str())
    {
        media.extend(Media::new(poster, &["cdn.bsky.app", "video.bsky.app"]));
    }
    Some(Preview {
        avatar: author["avatar"]
            .as_str()
            .and_then(|v| cdn_url(v, &["cdn.bsky.app"])),
        published: timestamp(&post["record"]["createdAt"]),
        text: post["record"]["text"].as_str()?.into(),
        media,
        counts: Counts {
            likes: post["likeCount"].as_u64(),
            replies: post["replyCount"].as_u64(),
            reposts: post["repostCount"].as_u64(),
            quotes: post["quoteCount"].as_u64(),
            bookmarks: post["bookmarkCount"].as_u64(),
            ..Counts::default()
        },
        ..Preview::author(author["displayName"].as_str(), handle)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn bluesky_record_with_media() {
        let data = json!({"thread":{"post":{
            "author":{"handle":"a.test"}, "record":{"text":"Hello"},
            "likeCount":0, "replyCount":3, "repostCount":4, "quoteCount":5, "bookmarkCount":6,
            "embed":{"media":{"images":[{"fullsize":"https://cdn.bsky.app/pic","alt":"A cat"}]}}
        }}});
        let preview = bluesky(&data).unwrap();
        assert_eq!(preview.title, "@a.test");
        assert_eq!(preview.media[0].alt, "A cat");
        assert_eq!(preview.counts.likes, Some(0));
        assert_eq!(preview.counts.replies, Some(3));
        assert_eq!(preview.counts.reposts, Some(4));
        assert_eq!(preview.counts.quotes, Some(5));
        assert_eq!(preview.counts.bookmarks, Some(6));
        assert_eq!(preview.counts.views, None);
    }

    #[test]
    fn accepts_only_platform_media() {
        for url in [
            "https://nottwimg.com/a",
            "https://twimg.com.test/a",
            "http://pbs.twimg.com/a",
            "https://me@pbs.twimg.com/a",
        ] {
            assert_eq!(cdn_url(url, &["twimg.com"]), None);
        }
        assert!(cdn_url("https://pbs.twimg.com/a", &["twimg.com"]).is_some());
    }
}
