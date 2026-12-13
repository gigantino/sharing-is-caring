use crate::{
    link::{Link, Post},
    providers::{Counts, Preview},
};
use html_escape::encode_double_quoted_attribute as escape;
use serde_json::json;
use std::fmt::Write;

pub fn page(link: &Link, preview: &Preview, origin: Option<&str>) -> String {
    let site = link.post.site();
    let accent = match link.post {
        Post::X(_) => 0x1d9bf0,
        Post::YouTube(_) => 0xff0033,
        Post::Instagram(_) => 0xe1306c,
        Post::Bluesky { .. } => 0x1185fe,
    };
    let media: Vec<_> = preview
        .media
        .iter()
        .enumerate()
        .filter(|(i, _)| link.media_index.is_none_or(|selected| selected == *i))
        .take(10)
        .collect();
    let video = media.first().and_then(|(_, item)| item.video.as_deref());
    let (kind, card) = if video.is_some() {
        ("video.other", "player")
    } else if media.is_empty() {
        ("article", "summary")
    } else {
        ("article", "summary_large_image")
    };
    let title = clip(&preview.title, 256);
    let text = clip(&preview.text, 2000);
    let stats = counts_line(&link.post, &preview.counts);
    let description = match (text.is_empty(), stats.is_empty()) {
        (_, true) => text.to_string(),
        (true, _) => stats.clone(),
        _ => format!("{text}\n\n{stats}"),
    };
    let original = escape(&link.original);
    let mut html = format!(
        r##"<!doctype html><html lang="en"><head>
<meta charset="utf-8">
<title>{}</title>
<meta property="og:site_name" content="{site}">
<meta property="og:url" content="{original}">
<meta property="og:title" content="{}">
<meta property="og:description" content="{}">
<meta property="og:type" content="{kind}">
<meta name="twitter:card" content="{card}">
<meta name="theme-color" content="#{accent:06x}">
"##,
        html_escape::encode_text(title),
        escape(title),
        escape(&description)
    );

    // Keep an ordinary Open Graph preview even if the client ignores Discord components.
    if let Some(video) = video {
        writeln!(
            html,
            r#"<meta property="og:video" content="{}">
<meta property="og:video:type" content="video/mp4">"#,
            escape(video)
        )
        .unwrap();
    }
    for (_, item) in media.iter().take(if video.is_some() { 1 } else { 4 }) {
        writeln!(
            html,
            r#"<meta property="og:image" content="{}">"#,
            escape(&item.image)
        )
        .unwrap();
        if let Some((w, h)) = item.dimensions {
            writeln!(
                html,
                r#"<meta property="og:image:width" content="{w}">
<meta property="og:image:height" content="{h}">"#
            )
            .unwrap();
        }
        if !item.alt.is_empty() {
            writeln!(
                html,
                r#"<meta property="og:image:alt" content="{}">"#,
                escape(clip(&item.alt, 512))
            )
            .unwrap();
        }
    }

    // Keep the entire inline payload within Discord's byte limit, including JSON escaping.
    let items = media
        .iter()
        .map(|(i, item)| {
            let url = match (&link.post, origin) {
                (Post::Instagram(code), Some(base)) if media.len() > 1 => {
                    let ext = if item.video.is_some() { "mp4" } else { "jpg" };
                    format!("{base}/media/instagram/{code}/{i}.{ext}")
                }
                _ => item.video.as_ref().unwrap_or(&item.image).clone(),
            };
            json!({"media": {"url": url}})
        })
        .collect::<Vec<_>>();
    if let Some(payload) = component(link, title, text, &stats, items, accent) {
        writeln!(
            html,
            r#"<script id="discord:component-embed" type="application/json">{payload}</script>"#
        )
        .unwrap();
    }
    write!(
        html,
        r#"</head><body><a href="{original}">Open on {site}</a></body></html>"#
    )
    .unwrap();
    html
}

fn counts_line(post: &Post, counts: &Counts) -> String {
    let (reply, replies) = if matches!(post, Post::Instagram(_) | Post::YouTube(_)) {
        ("comment", "comments")
    } else {
        ("reply", "replies")
    };
    [
        (counts.likes, "like", "likes"),
        (counts.replies, reply, replies),
        (counts.reposts, "repost", "reposts"),
        (counts.quotes, "quote", "quotes"),
        (counts.bookmarks, "bookmark", "bookmarks"),
        (counts.views, "view", "views"),
    ]
    .into_iter()
    .filter_map(|(value, singular, plural)| {
        let n = value?;
        let label = if n == 1 { singular } else { plural };
        let mut digits = n.to_string();
        let mut pos = digits.len();
        while pos > 3 {
            pos -= 3;
            digits.insert(pos, ',');
        }
        Some(format!("{digits} {label}"))
    })
    .collect::<Vec<_>>()
    .join(" · ")
}

fn component(
    link: &Link,
    title: &str,
    text: &str,
    stats: &str,
    mut items: Vec<serde_json::Value>,
    accent: u32,
) -> Option<String> {
    let label = if matches!(link.post, Post::YouTube(_)) {
        "Watch on YouTube".to_owned()
    } else {
        format!("Open on {}", link.post.site())
    };
    let heading = markdown(title);
    let mut body = text;
    loop {
        let content = format!("**{heading}**\n{}", markdown(body));
        let mut parts = vec![json!({"type":10, "content":content})];
        if !items.is_empty() {
            parts.push(json!({"type":12, "items":items}));
        }
        if !stats.is_empty() {
            parts.push(json!({"type":10, "content":format!("-# {stats}")}));
        }
        parts.push(json!({"type":1, "components":[{"type":2, "style":5, "label":label, "url":link.original}]}));
        let json = json!({"component":{"type":17, "accent_color":accent, "components":parts}})
            .to_string()
            .replace('<', "\\u003c");
        if json.len() <= 3000 {
            return Some(json);
        }
        // Keep space for the first few lines of a post while fitting as many media as possible.
        let excess = json.len() - 3000;
        if items.len() > 1 && body.len().saturating_sub(excess) < 350 {
            items.pop();
        } else if !body.is_empty() {
            body = clip(body, body.len().saturating_sub(excess));
        } else {
            return None;
        }
    }
}

fn clip(text: &str, limit: usize) -> &str {
    &text[..text.floor_char_boundary(limit.min(text.len()))]
}

fn markdown(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        if "\\*_~`|[]<>#".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::Media;
    use serde_json::Value;

    fn gallery() -> Preview {
        Preview {
            title: "Sam </script><script>".into(),
            text: "\"A & B\" 🦀".into(),
            counts: Counts::default(),
            media: (0..10)
                .map(|i| Media {
                    image: format!("https://s.fbcdn.net/{i}.jpg?{}", "a".repeat(610)),
                    video: None,
                    dimensions: Some((300, 400)),
                    alt: String::new(),
                })
                .collect(),
        }
    }

    fn component_from(html: &str) -> Value {
        let data = html
            .split_once(r#"type="application/json">"#)
            .unwrap()
            .1
            .split_once("</script>")
            .unwrap()
            .0;
        assert!(data.len() <= 3000);
        serde_json::from_str(data).unwrap()
    }

    #[test]
    fn counts_appear_in_both_previews_only_when_provided() {
        let link = Link::parse("/r/code").unwrap();
        let mut preview = gallery();
        preview.media.clear();
        let html = page(&link, &preview, None);
        assert!(!html.contains("-# "));
        preview.counts = Counts {
            likes: Some(12_345_678),
            replies: Some(1),
            views: Some(0),
            ..Counts::default()
        };
        let html = page(&link, &preview, None);
        let line = "12,345,678 likes · 1 comment · 0 views";
        assert!(html.contains(&format!("\n\n{line}\"")));
        let doc = component_from(&html);
        assert_eq!(
            doc["component"]["components"][1]["content"],
            format!("-# {line}")
        );
        assert!(!html.contains("reposts"));
        assert_eq!(
            counts_line(&Post::X("20".into()), &preview.counts),
            "12,345,678 likes · 1 reply · 0 views"
        );
    }

    #[test]
    fn fits_ten_items_with_short_urls_and_escapes_markup() {
        let mut p = gallery();
        p.text.push_str(&"🦀".repeat(2000));
        p.counts.likes = Some(1000);
        let html = page(&Link::parse("/p/code").unwrap(), &p, Some("https://s.test"));
        assert_eq!(html.matches("<script").count(), 1);
        assert!(html.contains("&quot;A &amp; B&quot;"));
        let doc = component_from(&html);
        let items = &doc["component"]["components"][1]["items"];
        assert_eq!(items.as_array().unwrap().len(), 10);
        assert_eq!(
            items[9]["media"]["url"],
            "https://s.test/media/instagram/code/9.jpg"
        );
    }

    #[test]
    fn oversized_unicode_and_long_urls_still_fit() {
        let mut p = gallery();
        p.text = "🦀".repeat(2000);
        let html = page(&Link::parse("/p/code").unwrap(), &p, None);
        let doc = component_from(&html);
        assert_eq!(doc["component"]["components"][1]["type"], 12);
    }

    #[test]
    fn single_selected_video_and_poster() {
        let mut p = gallery();
        p.media[1].video = Some("https://s.fbcdn.net/video.mp4?a=1&b=2".into());
        let html = page(&Link::parse("/p/code?img_index=2").unwrap(), &p, None);
        assert!(html.contains("video.mp4?a=1&amp;b=2"));
        assert!(html.contains("1.jpg"));
        assert!(!html.contains("0.jpg"));
        assert!(html.contains("video/mp4"));
    }
}
