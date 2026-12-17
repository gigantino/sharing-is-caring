use super::caption::{Captions, encoded_len, markdown};
use super::{Link, Media, Post, Preview, compact, counts_line, excerpt};
use crate::providers::QuotedPost;
use serde_json::{Value, json};

pub(super) const MAX_BYTES: usize = 3000;

pub(super) fn component(
    link: &Link,
    preview: &Preview,
    media: &[Media],
    origin: Option<&str>,
    accent: u32,
    caption: &Captions,
    quoted: Option<&Captions>,
) -> Option<String> {
    let mut avatar = preview.avatar.as_deref();
    let mut short_urls = media.len() > 1;
    let mut items = gallery(link, media, origin.filter(|_| short_urls));
    let quote = preview.quote.as_deref();
    let mut quoted_items = quote
        .filter(|_| link.media_index.is_none())
        .map(|q| gallery(link, &q.post.media, None))
        .unwrap_or_default();
    let quote_body = quoted.map(Captions::full).unwrap_or_default();
    let quote_size = encoded_len(&quote_body);
    let quote_truncated = quoted.is_some_and(|c| c.truncated);
    let truncated = caption.truncated || quote_truncated;
    let stats = counts_line(&link.post, &preview.counts, compact);
    let body = caption.full();
    let full = body.as_ref();
    let full_size = encoded_len(full) + quote_size;
    let mut compact_alt = false;

    loop {
        let render = |text: Option<&str>, quote_text: &str, avatar: Option<&str>| {
            let mut parts = byline(link, preview, avatar, text);
            if !items.is_empty() {
                parts.push(json!({"type":12, "items":items}));
            }
            if link.media_index.is_none() && items.len() < preview.media.len() {
                parts.push(display(format!(
                    "[View all {} items]({})",
                    preview.media.len(),
                    link.original
                )));
            }
            if let Some(q) = quote {
                parts.push(display(quote_block(q, quote_text)));
                if !quoted_items.is_empty() {
                    parts.push(json!({"type":12, "items":quoted_items}));
                }
            }
            if !stats.is_empty() {
                parts.push(display(format!("-# {stats}")));
            }
            container(parts, accent)
        };

        if !truncated && full_size <= MAX_BYTES {
            let payload = render((!full.is_empty()).then_some(full), &quote_body, avatar);
            if payload.len() <= MAX_BYTES {
                return Some(payload);
            }
        }
        let available = MAX_BYTES.saturating_sub(render(Some(""), "", avatar).len());
        if avatar.is_some_and(|url| {
            available < 512
                || url.len() > 350
                || (!truncated && full_size + render(Some(""), "", None).len() <= MAX_BYTES)
        }) {
            avatar = None;
            continue;
        }
        // A short redirect can save hundreds of bytes on a single Instagram CDN URL.
        if !short_urls && origin.is_some() && matches!(link.post, Post::Instagram(_)) {
            short_urls = true;
            items = gallery(link, media, origin);
            continue;
        }
        // Keep useful alt text even for a long caption and a full gallery.
        if !compact_alt
            && items
                .iter()
                .chain(&quoted_items)
                .any(|item| item.get("description").is_some())
        {
            compact_alt = true;
            for item in items.iter_mut().chain(&mut quoted_items) {
                if let Some(alt) = item["description"].as_str() {
                    item["description"] = json!(excerpt(alt, 40, 2));
                }
            }
            continue;
        }
        let alt_bytes: usize = items
            .iter()
            .chain(&quoted_items)
            .filter_map(|item| item["description"].as_str())
            .map(|s| encoded_len(s) + ",\"description\":\"\"".len())
            .sum();
        if alt_bytes > 0 && (available < 512 || full_size <= available + alt_bytes) {
            for item in items.iter_mut().chain(&mut quoted_items) {
                item.as_object_mut()?.remove("description");
            }
            continue;
        }
        // Give each post half the remaining space and pass unused space to the longer one.
        let reserved = if quote_truncated {
            available / 2 // Leave room for the link to the full quoted note.
        } else {
            quote_size.min(available / 2)
        };
        if let Some(text) = caption.fit(available - reserved, &link.original) {
            let rest = available.saturating_sub(encoded_len(&text));
            let inner = match (quoted, quote) {
                (Some(c), Some(q)) => c.fit(rest, &q.url),
                _ => Some(String::new()),
            };
            if let Some(inner) = inner {
                let payload = render((!text.is_empty()).then_some(text.as_str()), &inner, avatar);
                if payload.len() <= MAX_BYTES {
                    return Some(payload);
                }
            }
        }
        if !quoted_items.is_empty() && quoted_items.len() >= items.len() {
            quoted_items.pop();
        } else if items.len() > 1 {
            items.pop();
        } else {
            return None;
        }
    }
}

pub(super) fn container(parts: Vec<Value>, accent: u32) -> String {
    // Move the tree into the envelope instead of serializing it through json! again.
    let mut payload = json!({"component":{"type":17, "accent_color":accent}});
    payload["component"]["components"] = Value::Array(parts);
    payload.to_string().replace('<', "\\u003c")
}

fn gallery(link: &Link, media: &[Media], origin: Option<&str>) -> Vec<Value> {
    media
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let url = match (&link.post, origin) {
                (Post::Instagram(code), Some(base)) => {
                    let index = link.media_index.unwrap_or(index);
                    let ext = if item.video.is_some() { "mp4" } else { "jpg" };
                    format!("{base}/media/instagram/{code}/{index}.{ext}")
                }
                _ => item.video.as_ref().unwrap_or(&item.image).clone(),
            };
            let mut entry = json!({"media": {"url": url}});
            if !item.alt.trim().is_empty() {
                entry["description"] = json!(excerpt(&item.alt, 1024 / media.len(), 20));
            }
            entry
        })
        .collect()
}

fn byline(link: &Link, preview: &Preview, avatar: Option<&str>, text: Option<&str>) -> Vec<Value> {
    let mut parts = vec![header(link, preview)];
    if let Some(content) = text {
        parts.push(display(content.into()));
    }
    if let Some(url) = avatar {
        // Long text posts need the full width below the author.
        let count = if preview.text.len() > 150 {
            1
        } else {
            parts.len()
        };
        let section = json!({
            "type": 9,
            "components": &parts[..count],
            "accessory": {"type": 11, "media": {"url": url}},
        });
        parts.splice(..count, [section]);
    }
    parts
}

pub(super) fn display(content: String) -> Value {
    json!({"type":10, "content":content})
}

// Discord shows backslashes literally inside link labels. Only link simple
// names or handles, and escape the surrounding Markdown separately.
fn author(preview: &Preview, url: &str) -> (String, Option<String>) {
    let title = excerpt(&preview.title, 200, 1);
    let handle = preview.handle.as_deref().map(|h| excerpt(h, 72, 1));
    let decoration = |c: char| c.len_utf8() == 4 || !(c.is_alphanumeric() || "@_".contains(c));
    let can_link =
        |s: &str| !s.is_empty() && s.chars().all(|c| !decoration(c) || " .-'’".contains(c));
    let name = title.trim_matches(decoration);
    if !can_link(name) {
        let label = handle.as_deref().filter(|h| can_link(h)).unwrap_or("Post");
        return (markdown(&title), Some(format!("[{label}]({url})")));
    }
    let (before, after) = title.split_once(name).unwrap();
    (
        format!("{}[{name}]({url}){}", markdown(before), markdown(after)),
        handle.as_deref().map(markdown),
    )
}

fn quote_block(quote: &QuotedPost, text: &str) -> String {
    let post = &quote.post;
    let (title, handle) = author(post, &quote.url);
    let mut line = format!(">>> **{title}**");
    if let Some(handle) = handle {
        line.push_str(&format!("  {handle}"));
    }
    if let Some(time) = post.published {
        line.push_str(&format!(" · <t:{time}:R>"));
    }
    if !post.text.is_empty() {
        line.push('\n');
        line.push_str(text);
    }
    line
}

fn header(link: &Link, preview: &Preview) -> Value {
    let (title, handle) = author(preview, &link.original);
    let mut meta = Vec::new();
    meta.extend(handle);
    meta.push(link.post.site().to_owned());
    if preview.quote.as_ref().is_some_and(|q| q.repost) {
        meta.push("Reposted".to_owned());
    }
    if let Some(time) = preview.published {
        meta.push(format!("<t:{time}:R>"));
    }
    display(format!("## {title}\n-# {}", meta.join(" · ")))
}
