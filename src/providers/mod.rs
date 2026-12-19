pub mod github;
mod html;
pub(crate) mod http;
pub mod huggingface;
mod instagram;
mod shared;
pub mod translation;
mod x;
mod youtube;

pub use x::X;

use crate::link::{LINK_LIMIT, Link, Post, Short, ShortKind};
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(skip)]
    pub text_fallback: bool,
    pub media: Vec<Media>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachment_indices: Option<Vec<usize>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<Box<QuotedPost>>,
    pub player_size: Option<(u32, u32)>,
    pub counts: Counts,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub github: Option<Box<github::Details>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hub: Option<Box<huggingface::Details>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct QuotedPost {
    pub url: String,
    pub post: Preview,
    pub repost: bool,
}

impl Preview {
    pub(crate) fn attachment(&self, index: usize) -> Option<&Media> {
        let position = match &self.attachment_indices {
            Some(indices) => indices.iter().position(|&i| i == index)?,
            None => index,
        };
        self.media.get(position)
    }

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

// X and YouTube both send some counters as decimal strings.
fn count(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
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

fn web_url(raw: &str) -> Option<&str> {
    if raw.len() > 4096 || raw.contains(['<', '>']) || raw.contains(char::is_whitespace) {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    (matches!(url.scheme(), "https" | "http")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(raw)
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

#[derive(Debug)]
pub enum ResolveError {
    Invalid,
    Unavailable,
}

fn https_target(input: &str) -> Option<Url> {
    let url = Url::parse(input).ok()?;
    (url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

pub async fn resolve(client: &Client, short: &Short) -> std::result::Result<Link, ResolveError> {
    use ResolveError::{Invalid, Unavailable};
    let url = Url::parse(&short.url).map_err(|_| Invalid)?;
    let location = http::redirect_location(client, url, 2500)
        .await
        .map_err(|_| Unavailable)?
        .ok_or(Invalid)?;
    if location.len() > LINK_LIMIT
        || location.contains(|c: char| c.is_whitespace() || c.is_control())
    {
        return Err(Invalid);
    }
    let location = if short.kind == ShortKind::Reddit
        && location.starts_with('/')
        && !location.starts_with("//")
    {
        format!("https://www.reddit.com{location}")
    } else {
        location
    };
    let target = https_target(&location).ok_or(Invalid)?;
    let link = Link::parse(&location).ok_or(Invalid)?;
    match (short.kind, target.host_str(), &link.post) {
        (
            ShortKind::SoundCloud,
            Some("soundcloud.com" | "m.soundcloud.com"),
            Post::SoundCloud(_),
        )
        | (
            ShortKind::Reddit,
            Some("reddit.com" | "www.reddit.com" | "old.reddit.com"),
            Post::Reddit(_),
        ) => Ok(link.with_languages(short.languages.clone())),
        _ => Err(Invalid),
    }
}

pub async fn fetch(client: &Client, post: &Post, x: &X) -> Result<Preview> {
    let preview = match post {
        Post::HuggingFace(kind, path) => return huggingface::fetch(client, *kind, path).await,
        Post::GitHub(kind, path) => return github::fetch(client, *kind, path).await,
        Post::Shared(kind, id) => return shared::fetch(client, *kind, id).await,
        Post::Instagram(code) => return instagram::fetch(client, code).await,
        Post::X(id) => return x.fetch(client, id).await,
        Post::YouTube(id) => return youtube::fetch(client, id).await,
        Post::Reddit(id) => {
            // https://www.reddit.com/oembed needs /r/all/ before comments/{id}/ and links the real subreddit in the first post anchor.
            let target = format!("https://www.reddit.com/r/all/comments/{id}/");
            let data =
                get_json(client, "https://www.reddit.com/oembed", &[("url", &target)]).await?;
            reddit(&data, id)
        }
        Post::SoundCloud(path) => {
            let target = format!("https://soundcloud.com/{path}");
            let data = get_json(
                client,
                "https://soundcloud.com/oembed",
                &[("format", "json"), ("url", &target)],
            )
            .await?;
            soundcloud(&data)
        }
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

fn reddit(data: &Value, id: &str) -> Option<Preview> {
    let title = data["title"].as_str()?.trim();
    if title.is_empty() {
        return None;
    }
    let source = html::find_href(data["html"].as_str()?, |href| {
        let url = https_target(href)?;
        if !matches!(url.host_str(), Some("www.reddit.com" | "reddit.com")) {
            return None;
        }
        let mut path = url.path_segments()?;
        let (Some("r"), Some(sub), Some("comments"), Some(post)) =
            (path.next(), path.next(), path.next(), path.next())
        else {
            return None;
        };
        (post.eq_ignore_ascii_case(id)
            && !sub.eq_ignore_ascii_case("all")
            && (1..=24).contains(&sub.len())
            && sub.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .then(|| format!("r/{sub}"))
    })?;
    Some(Preview {
        title: source,
        text: title.into(),
        ..Preview::default()
    })
}

fn soundcloud(data: &Value) -> Option<Preview> {
    let raw = data["title"].as_str()?.trim();
    if raw.is_empty() {
        return None;
    }
    let (title, track) = match data["author_name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(artist) => {
            let track = raw
                .strip_suffix(&format!(" by {artist}"))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(raw);
            (artist, track)
        }
        None => (raw, ""),
    };
    let mut text = track.to_owned();
    if let Some(desc) = data["description"].as_str().map(html::plain_text)
        && !desc.is_empty()
        && desc != title
        && desc != track
    {
        if !track.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&crate::render::excerpt(&desc, 400, 4));
    }
    let image = data["thumbnail_url"].as_str().and_then(|url| {
        let mut item = Media::new(url, &["sndcdn.com"])?;
        item.alt = if track.is_empty() { title } else { track }.to_owned();
        Some(item)
    });
    Some(Preview {
        title: title.into(),
        text,
        media: image.into_iter().collect(),
        ..Preview::default()
    })
}

fn array(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn first_json<'a, T: Deserialize<'a>>(data: &'a str) -> Option<T> {
    serde_json::Deserializer::from_str(data)
        .into_iter()
        .next()?
        .ok()
}

fn bluesky_text(record: &Value, external: &Value) -> Option<String> {
    let raw = record["text"].as_str()?;
    let mut text = String::new();
    let mut offset = 0;
    for facet in array(&record["facets"]) {
        let index = &facet["index"];
        let Some(start) = index["byteStart"].as_u64().map(|n| n as usize) else {
            continue;
        };
        let Some(end) = index["byteEnd"].as_u64().map(|n| n as usize) else {
            continue;
        };
        if start < end
            && let Some(prefix) = raw.get(offset..start)
            && let Some(label) = raw.get(start..end)
            && let Some(url) =
                array(&facet["features"]).find_map(|f| f["uri"].as_str().and_then(web_url))
        {
            text.push_str(prefix);
            if !url.contains(label.trim_end_matches('…')) {
                text.push_str(label);
                text.push(' ');
            }
            text.push_str(url);
            offset = end;
        }
    }
    text.push_str(&raw[offset..]);
    if let Some(url) = external["uri"]
        .as_str()
        .and_then(web_url)
        .filter(|url| !text.contains(url))
    {
        text.push_str("\n\n");
        text.push_str(url);
    }
    let quote = &record["embed"]["record"];
    if let Some(uri) = quote["uri"]
        .as_str()
        .or_else(|| quote["record"]["uri"].as_str())
        && let Some(path) = uri.strip_prefix("at://")
        && let Some((actor, key)) = path.split_once("/app.bsky.feed.post/")
        && let Some(link) = Link::parse(&format!("/b/{actor}/{key}"))
        && !text.contains(&link.original)
    {
        text.push_str("\n\n");
        text.push_str(&link.original);
    }
    Some(text)
}

fn bluesky(data: &Value) -> Option<Preview> {
    let post = &data["thread"]["post"];
    let author = &post["author"];
    let handle = author["handle"].as_str()?;
    let embed = post["embed"].get("media").unwrap_or(&post["embed"]);
    let mut media = Vec::new();
    if let Some(images) = embed["images"].as_array() {
        for photo in images.iter().take(4) {
            if let Some(mut item) = photo["fullsize"]
                .as_str()
                .and_then(|url| Media::new(url, &["cdn.bsky.app"]))
            {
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
        text: bluesky_text(&post["record"], &embed["external"])?,
        language: match post["record"]["langs"].as_array().map(Vec::as_slice) {
            Some([lang]) => lang.as_str().filter(|s| s.len() == 2).map(str::to_owned),
            _ => None,
        },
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
    fn reddit_uses_the_subreddit_of_the_matching_post() {
        let data = |href: &str| {
            json!({
                "title": "  A photon  ",
                "html": format!("<a href='https://reddit.com/u/author'>author</a><a href='{href}'>post</a>"),
                "thumbnail_url": "https://share.redd.it/image"
            })
        };
        let mut valid = data("https://www.reddit.com/r/Physics/comments/173399/slug/");
        let preview = reddit(&valid, "173399").unwrap();
        assert_eq!(preview.title, "r/Physics");
        assert_eq!(preview.text, "A photon");
        assert!(preview.handle.is_none() && preview.media.is_empty());
        valid["title"] = json!(" ");
        assert!(reddit(&valid, "173399").is_none());
        assert!(reddit(&data("https://reddit.com/r/Sub_1/comments/AB"), "ab").is_some());
        for href in [
            "https://reddit.com/r/Physics/comments/1733990",
            "https://reddit.com/r/ALL/comments/173399",
            "https://reddit.com/r/bad-sub/comments/173399",
            "http://reddit.com/r/Physics/comments/173399",
            "https://evil.test/r/Physics/comments/173399",
            "https://user@reddit.com/r/Physics/comments/173399",
            "https://reddit.com:8080/r/Physics/comments/173399",
        ] {
            assert!(reddit(&data(href), "173399").is_none(), "{href}");
        }
    }

    #[test]
    fn soundcloud_uses_the_artist_and_public_artwork() {
        let data = json!({
            "title": "Flickermood by Forss", "author_name": " Forss ",
            "description": "<p>From&nbsp;the <a href='url'>album</a></p> Soulhack",
            "thumbnail_url": "https://i1.sndcdn.com/art.jpg"
        });
        let preview = soundcloud(&data).unwrap();
        assert_eq!(preview.title, "Forss");
        assert_eq!(preview.text, "Flickermood\n\nFrom the album Soulhack");
        assert_eq!(preview.media[0].image, "https://i1.sndcdn.com/art.jpg");
        assert_eq!(preview.media[0].alt, "Flickermood");

        let playlist = soundcloud(&json!({"title":"Set by Guest", "author_name":"Host", "description":"Set by Guest", "thumbnail_url":"https://evil.test/image"})).unwrap();
        assert_eq!(playlist.text, "Set by Guest");
        assert!(playlist.media.is_empty());
        let unnamed = soundcloud(&json!({"title":"Mix", "thumbnail_url":"https://soundcloud.com/images/fb_placeholder.png"})).unwrap();
        assert_eq!(unnamed.title, "Mix");
        assert!(unnamed.text.is_empty() && unnamed.media.is_empty());
        assert!(soundcloud(&json!({"title":" "})).is_none());
    }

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
    fn bluesky_links_use_byte_offsets_and_keep_the_card_once() {
        let url = "https://example.org/hello_world";
        let record = json!({"text":"🌊 docs v1.0", "facets":[
            {"index":{"byteStart":1,"byteEnd":3},"features":[{"uri":"https://bad.test/"}]},
            {"index":{"byteStart":5,"byteEnd":14},"features":[{"uri":url}]}
        ]});
        assert_eq!(
            bluesky_text(&record, &json!({"uri":url})).unwrap(),
            format!("🌊 docs v1.0 {url}")
        );
        let post = json!({"thread":{"post":{"author":{"handle":"a.test"},
            "record":{"text":"Hello"},"embed":{"external":{"uri":url,
                "thumb":"https://cdn.bsky.app/img/test.jpg"}}}}});
        let p = bluesky(&post).unwrap();
        assert_eq!(p.text, format!("Hello\n\n{url}"));
        assert_eq!(p.media[0].image, "https://cdn.bsky.app/img/test.jpg");
    }

    #[test]
    fn bluesky_quotes_preserve_the_link_with_or_without_attached_media() {
        let quote = json!({"uri":"at://did:plc:abc/app.bsky.feed.post/xyz"});
        for record in [quote.clone(), json!({"record":quote})] {
            let post = json!({"text":"Look", "embed":{"record":record}});
            assert_eq!(
                bluesky_text(&post, &Value::Null).unwrap(),
                "Look\n\nhttps://bsky.app/profile/did:plc:abc/post/xyz"
            );
        }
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
