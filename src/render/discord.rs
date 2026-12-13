use super::caption::{Caption, encoded_len, markdown};
use super::{Link, Media, Post, Preview, counts_line, excerpt};
use serde_json::{Value, json};

const MAX_BYTES: usize = 3000;

pub(super) fn component(
    link: &Link,
    preview: &Preview,
    media: &[(usize, &Media)],
    origin: Option<&str>,
    accent: u32,
    caption: &Caption,
) -> Option<String> {
    let mut avatar = preview.avatar.as_deref();
    let mut short_urls = media.len() > 1;
    let mut items = gallery(link, media, origin.filter(|_| short_urls));
    let stats = counts_line(&link.post, &preview.counts, |n, _, icon| {
        format!("{icon} {}", compact(n))
    });
    let full = caption.full.as_str();
    let full_size = encoded_len(full);
    let mut compact_alt = false;

    loop {
        let render = |text: Option<&str>, avatar: Option<&str>| {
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
            if !stats.is_empty() {
                parts.push(display(format!("-# {stats}")));
            }
            json!({"component":{"type":17, "accent_color":accent, "components":parts}})
                .to_string()
                .replace('<', "\\u003c")
        };

        if !preview.truncated && full_size <= MAX_BYTES {
            let payload = render((!full.is_empty()).then_some(full), avatar);
            if payload.len() <= MAX_BYTES {
                return Some(payload);
            }
        }
        let available = MAX_BYTES.saturating_sub(render(Some(""), avatar).len());
        if avatar.is_some_and(|url| {
            available < 512
                || url.len() > 350
                || (!preview.truncated && full_size + render(Some(""), None).len() <= MAX_BYTES)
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
        if !compact_alt && items.iter().any(|item| item.get("description").is_some()) {
            compact_alt = true;
            for item in &mut items {
                if let Some(alt) = item["description"].as_str() {
                    item["description"] = json!(excerpt(alt, 40, 2));
                }
            }
            continue;
        }
        let alt_bytes: usize = items
            .iter()
            .filter_map(|item| item["description"].as_str())
            .map(|s| encoded_len(s) + ",\"description\":\"\"".len())
            .sum();
        if alt_bytes > 0 && (available < 512 || full_size <= available + alt_bytes) {
            for item in &mut items {
                item.as_object_mut()?.remove("description");
            }
            continue;
        }
        if let Some(text) = caption.fit(available, &link.original) {
            let payload = render(Some(&text), avatar);
            if payload.len() <= MAX_BYTES {
                return Some(payload);
            }
        }
        if items.len() <= 1 {
            return None;
        }
        items.pop();
    }
}

fn gallery(link: &Link, media: &[(usize, &Media)], origin: Option<&str>) -> Vec<Value> {
    media
        .iter()
        .map(|(index, item)| {
            let url = match (&link.post, origin) {
                (Post::Instagram(code), Some(base)) => {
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

fn display(content: String) -> Value {
    json!({"type":10, "content":content})
}

fn header(link: &Link, preview: &Preview) -> Value {
    let title = markdown(&excerpt(&preview.title, 200, 1));
    let mut meta = Vec::new();
    if let Some(handle) = &preview.handle {
        meta.push(markdown(&excerpt(handle, 72, 1)));
    }
    meta.push(link.post.site().to_owned());
    if let Some(time) = preview.published {
        meta.push(format!("<t:{time}:R>"));
    }
    display(format!(
        "## [{title}]({})\n-# {}",
        link.original,
        meta.join(" · ")
    ))
}

fn compact(n: u64) -> String {
    if n < 1000 {
        return format!("**{n}**");
    }
    // Round to one decimal place and carry 1000K into 1M.
    let mut unit = 1000;
    let mut suffix = "K";
    for next in ["M", "B", "T"] {
        if n.saturating_add(unit / 20) < unit * 1000 {
            break;
        }
        unit *= 1000;
        suffix = next;
    }
    let tenths = n.saturating_add(unit / 20) / (unit / 10);
    let whole = tenths / 10;
    if tenths.is_multiple_of(10) {
        format!("**{whole}{suffix}**")
    } else {
        format!("**{whole}.{}{suffix}**", tenths % 10)
    }
}
