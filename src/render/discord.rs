use super::{Link, Media, Post, Preview, counts_line, excerpt};
use serde_json::{Value, json};

const MAX_BYTES: usize = 3000;

pub(super) fn component(
    link: &Link,
    preview: &Preview,
    media: &[(usize, &Media)],
    origin: Option<&str>,
) -> Option<String> {
    let mut avatar = preview.avatar.as_deref();
    let mut items = gallery(link, media, origin);
    let mut caption_limit = if media.is_empty() { 1200 } else { 150 };
    let stats = counts_line(&link.post, &preview.counts, compact);

    // Check the final UTF-8 length, including JSON escapes and HTML-safe '<'.
    // Keep the gallery intact when an unusually large caption or avatar won't fit.
    loop {
        let mut parts = byline(link, preview, avatar, caption_limit, !items.is_empty());
        if !items.is_empty() {
            parts.push(json!({"type":12, "items":items}));
        }
        if !stats.is_empty() {
            parts.push(display(format!("-# {stats}")));
        }
        let payload = json!({"component":{"type":17, "components":parts}})
            .to_string()
            .replace('<', "\\u003c");
        if payload.len() <= MAX_BYTES {
            return Some(payload);
        }
        if items.iter().any(|item| item.get("description").is_some()) {
            for item in &mut items {
                item.as_object_mut()?.remove("description");
            }
        } else if avatar.is_some() {
            avatar = None;
        } else if caption_limit > 80 {
            caption_limit = 80;
        } else if items.len() > 1 {
            items.pop();
        } else {
            return None;
        }
    }
}

fn gallery(link: &Link, media: &[(usize, &Media)], origin: Option<&str>) -> Vec<Value> {
    media
        .iter()
        .map(|(index, item)| {
            let url = match (&link.post, origin) {
                (Post::Instagram(code), Some(base)) if media.len() > 1 => {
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

fn byline(
    link: &Link,
    preview: &Preview,
    avatar: Option<&str>,
    limit: usize,
    has_media: bool,
) -> Vec<Value> {
    let mut parts = vec![header(link, preview)];
    let text = preview.text.trim();
    if !matches!(link.post, Post::YouTube(_)) && !text.is_empty() {
        let caption = excerpt(text, limit, if has_media { 3 } else { 10 });
        let mut content = match caption.split_once("\n\n") {
            Some((lead, _)) if has_media && caption != text => markdown(lead),
            _ => markdown(&caption),
        };
        if caption != text {
            content.push_str(&format!(" [more]({})", link.original));
        }
        parts.push(display(content));
    }
    if let Some(url) = avatar {
        // Long text posts need the full width below the author.
        let count = if !has_media && text.len() > 150 {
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
    } else if matches!(link.post, Post::YouTube(_)) && !preview.text.trim().is_empty() {
        meta.push(markdown(&excerpt(&preview.text, 72, 1)));
    }
    meta.push(link.post.site().to_owned());
    if let Some(time) = preview.published {
        meta.push(format!("<t:{time}:R>"));
    }
    if let Some(t) = link.start_seconds {
        let (hours, minutes, seconds) = (t / 3600, t / 60 % 60, t % 60);
        meta.push(if hours > 0 {
            format!("at {hours}:{minutes:02}:{seconds:02}")
        } else {
            format!("at {minutes}:{seconds:02}")
        });
    }
    display(format!(
        "**[{title}]({})**\n-# {}",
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
