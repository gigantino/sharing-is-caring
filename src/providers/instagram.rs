use super::{Client, Counts, Media, Preview, Result, cdn_url, dimensions, get};
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

const CDNS: &[&str] = &["cdninstagram.com", "fbcdn.net"];

pub async fn fetch(client: &Client, code: &str) -> Result<Preview> {
    let base = Url::parse(&format!("https://www.instagram.com/p/{code}/")).unwrap();
    // The captioned public embed can contain the complete carousel and video files.
    if let Ok(html) = get(client, base.join("embed/captioned/").unwrap()).await
        && let Some(preview) = embedded(&html, code)
    {
        return Ok(preview);
    }
    let html = get(client, base).await?;
    open_graph(&html).ok_or("no public media")
}

fn embedded(html: &str, code: &str) -> Option<Preview> {
    // The field is a JSON string inside a script. Decode only that value, never the JS.
    let (_, tail) = html.split_once("\"contextJSON\"")?;
    let mut values = serde_json::Deserializer::from_str(tail.trim_start().strip_prefix(':')?)
        .into_iter::<String>();
    let data: Value = serde_json::from_str(&values.next()?.ok()?).ok()?;
    let post = &data["gql_data"]["shortcode_media"];
    if post["shortcode"] != code {
        return None;
    }
    let owner = &post["owner"];
    let text = post["edge_media_to_caption"]["edges"][0]["node"]["text"]
        .as_str()
        .unwrap_or_default()
        .into();
    let media = match post["edge_sidecar_to_children"]["edges"].as_array() {
        Some(edges) if !edges.is_empty() => edges
            .iter()
            .take(20)
            .filter_map(|edge| media(&edge["node"]))
            .collect(),
        _ => vec![media(post)?],
    };
    let counts = Counts {
        likes: post["edge_liked_by"]["count"].as_u64(),
        replies: post["edge_media_to_comment"]["count"].as_u64(),
        views: post["video_view_count"].as_u64(),
        ..Counts::default()
    };
    (!media.is_empty()).then_some(Preview {
        avatar: owner["profile_pic_url"]
            .as_str()
            .and_then(|v| cdn_url(v, CDNS)),
        published: post["taken_at_timestamp"].as_i64(),
        text,
        media,
        counts,
        ..Preview::author(owner["full_name"].as_str(), owner["username"].as_str()?)
    })
}

fn media(node: &Value) -> Option<Media> {
    let mut item = Media::new(node["display_url"].as_str()?, CDNS)?;
    item.video = node["video_url"].as_str().and_then(|v| cdn_url(v, CDNS));
    item.dimensions = dimensions(&node["dimensions"]);
    item.alt = node["accessibility_caption"]
        .as_str()
        .unwrap_or_default()
        .into();
    Some(item)
}

fn open_graph(html: &str) -> Option<Preview> {
    let head = html.split("</head>").next()?;
    let head = Html::parse_document(&head[..head.floor_char_boundary(128 * 1024)]);
    let meta = Selector::parse("meta[content]").unwrap();
    let field = |key| {
        head.select(&meta).find_map(|tag| {
            let name = tag.attr("property").or_else(|| tag.attr("name"))?;
            (name == key).then(|| tag.attr("content")).flatten()
        })
    };
    let mut item = Media::new(field("og:image")?, CDNS)?;
    item.video = field("og:video:secure_url")
        .or_else(|| field("og:video"))
        .and_then(|v| cdn_url(v, CDNS));
    let title = field("og:title").or_else(|| field("twitter:title"))?;
    Some(Preview {
        title: title.into(),
        text: field("og:description").unwrap_or_default().into(),
        media: vec![item],
        ..Preview::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn captioned_carousel() {
        let context = json!({"gql_data":{"shortcode_media":{
            "shortcode":"abc", "owner":{"username":"sara"},
            "edge_liked_by":{"count":120}, "edge_media_to_comment":{"count":0}, "video_view_count":500,
            "edge_media_to_caption":{"edges":[{"node":{"text":"A \"quote\""}}]},
            "edge_sidecar_to_children":{"edges":[
                {"node":{"display_url":"https://s.cdninstagram.com/a.jpg"}},
                {"node":{"display_url":"https://s.fbcdn.net/b.jpg","video_url":"https://s.fbcdn.net/b.mp4"}}
            ]}
        }}});
        let html = format!(
            "<script>init({});</script>",
            json!({"contextJSON":context.to_string()})
        );
        let p = embedded(&html, "abc").unwrap();
        assert_eq!(p.text, "A \"quote\"");
        assert_eq!(p.media.len(), 2);
        assert_eq!(p.counts.likes, Some(120));
        assert_eq!(p.counts.replies, Some(0));
        assert_eq!(p.counts.views, Some(500));
        assert!(p.media[1].video.is_some());
        assert!(embedded(&html, "other").is_none());
    }

    #[test]
    fn fallback_decodes_entities_and_rejects_login_pages() {
        let html = r#"<meta content="A &amp; B" property="og:title">
        <meta property='og:image' content='https://s.fbcdn.net/a.jpg?a=1&amp;b=2'>"#;
        let p = open_graph(html).unwrap();
        assert_eq!(p.title, "A & B");
        assert!(p.media[0].image.ends_with("?a=1&b=2"));
        assert!(open_graph("<title>Login</title>").is_none());
    }
}
