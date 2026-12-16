use crate::{
    Crawler,
    link::{Language, Link, Post, Share},
    providers::{Counts, Media, Preview},
};
use html_escape::encode_double_quoted_attribute as escape;
use std::fmt::Write;
use unicode_segmentation::UnicodeSegmentation;

mod caption;
mod discord;

pub(crate) use caption::translation_source;

const TITLE_BYTES: usize = 70;

pub fn page(
    link: &Link,
    preview: &Preview,
    origin: Option<&str>,
    crawler: Crawler,
    translations: &[Option<String>],
) -> String {
    let author_link = link.with_x_author(preview.handle.as_deref().unwrap_or(&preview.title));
    let link = author_link.as_ref().unwrap_or(link);
    let site = link.post.site();
    let accent = match link.post {
        Post::Shared(Share::Artifact | Share::PublishedArtifact, _) => 0xd97757,
        Post::Shared(_, _) => 0x10a37f,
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
    // Clients with one gallery can show the quoted media when the author added none.
    let fallback_media = if media.is_empty() && link.media_index.is_none() {
        preview
            .quote
            .as_ref()
            .map(|q| q.post.media.iter().enumerate().collect::<Vec<_>>())
    } else {
        None
    };
    let og_media = fallback_media.as_deref().unwrap_or(&media);
    let video = og_media.first().and_then(|(_, item)| item.video.as_deref());
    let (kind, card) = if video.is_some() || matches!(link.post, Post::YouTube(_)) {
        ("video.other", "player")
    } else if og_media.is_empty() {
        ("article", "summary")
    } else {
        ("article", "summary_large_image")
    };
    let mut name = preview.title.clone();
    if let Some(handle) = &preview.handle {
        write!(name, " ({handle})").unwrap();
    }
    let youtube = matches!(link.post, Post::YouTube(_));
    let versions: Vec<_> = link
        .languages
        .iter()
        .zip(translations)
        .filter_map(|(lang, text)| Some((*lang, text.as_deref()?)))
        .collect();
    let video_titles = if youtube { versions.as_slice() } else { &[] };
    let title = card_title(&name, video_titles, TITLE_BYTES);
    // Discord hides player descriptions. Keep the player and oEmbed channel attribution intact.
    let player_title = (crawler == Crawler::Discord && youtube)
        .then(|| counts_line(&link.post, &preview.counts, compact))
        .filter(|line| !line.is_empty())
        .map(|line| {
            if video_titles.len() == 2 {
                // Add only the counts that fit after both titles, views first.
                let mut shown = title.clone();
                for count in line.split(" · ") {
                    if shown.len() + " · ".len() + count.len() > TITLE_BYTES {
                        break;
                    }
                    write!(shown, " · {count}").unwrap();
                }
                return shown;
            }
            let suffix = format!(" · {line}");
            card_title(
                &name,
                video_titles,
                TITLE_BYTES.saturating_sub(suffix.len()),
            ) + &suffix
        });
    let stats = counts_line(&link.post, &preview.counts, exact);
    // Keep room for counts even when the fallback preview crops a long caption.
    let caption = caption::Captions::new(preview, if youtube { &[] } else { &versions });
    let budget = 350usize.saturating_sub(stats.len() + 2);
    let mut description = if let Some(q) = &preview.quote {
        let label = excerpt(q.post.handle.as_ref().unwrap_or(&q.post.title), 72, 1);
        let room = budget.saturating_sub(label.len() + 4);
        let outer = caption.open_graph(room - q.post.text.len().min(room / 2));
        let inner =
            caption::Captions::new(&q.post, &[]).open_graph(room.saturating_sub(outer.len()));
        let separator = if inner.is_empty() { "" } else { ": " };
        format!("{outer}\n\n{label}{separator}{inner}")
            .trim()
            .to_owned()
    } else {
        caption.open_graph(budget)
    };
    if !stats.is_empty() {
        if !description.is_empty() {
            description.push_str("\n\n");
        }
        description.push_str(&stats);
    }
    let original = escape(&link.original);
    let mut html = format!(
        r##"<!doctype html><html lang="en"><head>
<meta charset="utf-8">
<meta name="robots" content="noindex">
<link rel="canonical" href="{original}">
<title>{}</title>
<meta property="og:site_name" content="{site}">
<meta property="og:url" content="{original}">
<meta property="og:title" content="{}">
<meta property="og:description" content="{}">
<meta property="og:type" content="{kind}">
<meta name="twitter:card" content="{card}">
<meta name="theme-color" content="#{accent:06x}">
"##,
        html_escape::encode_text(&title),
        escape(player_title.as_deref().unwrap_or(&title)),
        escape(&description)
    );

    if matches!(link.post, Post::Shared(..)) {
        writeln!(
            html,
            r#"<meta name="twitter:title" content="{}">
<meta name="twitter:description" content="{}">"#,
            escape(&title),
            escape(&description)
        )
        .unwrap();
        if let Some((_, image)) = media.first() {
            writeln!(
                html,
                r#"<meta name="twitter:image" content="{}">
<meta name="twitter:image:alt" content="{}">"#,
                escape(&image.image),
                escape(&image.alt)
            )
            .unwrap();
        } else if let Some(origin) = origin {
            writeln!(
                html,
                r#"<meta name="twitter:image" content="{}/icon.png">"#,
                escape(origin)
            )
            .unwrap();
        }
    }

    // Keep an ordinary Open Graph preview even if the client ignores Discord components.
    if let Some(video) = video {
        writeln!(
            html,
            r#"<meta property="og:video" content="{}">
<meta property="og:video:type" content="video/mp4">"#,
            escape(video)
        )
        .unwrap();
    } else if let Post::YouTube(id) = &link.post {
        // Advertise the external player without declaring a direct video file.
        let mut player = format!("https://www.youtube.com/embed/{id}");
        if let Some(start) = link.start_seconds {
            write!(player, "?start={start}").unwrap();
        }
        let (width, height) = preview.player_size.unwrap_or((640, 360));
        writeln!(
            html,
            r#"<meta property="og:video" content="{player}">
<meta property="og:video:url" content="{player}">
<meta property="og:video:secure_url" content="{player}">
<meta property="og:video:width" content="{width}">
<meta property="og:video:height" content="{height}">
<meta name="twitter:player" content="{player}">
<meta name="twitter:player:width" content="{width}">
<meta name="twitter:player:height" content="{height}">
<link rel="alternate" type="application/json+oembed" href="https://www.youtube.com/oembed?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3D{id}&amp;format=json">"#
        )
        .unwrap();
    }
    for (_, item) in og_media.iter().take(if video.is_some() { 1 } else { 4 }) {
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
                escape(&excerpt(&item.alt, 1024, 20))
            )
            .unwrap();
        }
    }

    if !matches!(link.post, Post::YouTube(_))
        && let Some(payload) = discord::component(link, preview, &media, origin, accent, &caption)
    {
        writeln!(
            html,
            r#"<script id="discord:component-embed" type="application/json">{payload}</script>"#
        )
        .unwrap();
    }
    write!(
        html,
        r#"</head><body><a href="{original}">{}</a></body></html>"#,
        html_escape::encode_text(&title)
    )
    .unwrap();
    html
}

fn card_title(name: &str, versions: &[(Language, &str)], budget: usize) -> String {
    const LABEL_BYTES: usize = 3; // Two-letter language code and a space.
    fn labeled((lang, title): &(Language, &str), bytes: usize) -> String {
        format!(
            "{} {}",
            lang.code.to_ascii_uppercase(),
            excerpt(title, bytes, 1)
        )
    }
    match versions {
        [one] => labeled(one, budget.saturating_sub(LABEL_BYTES)),
        [first, second] => {
            let room = budget.saturating_sub(2 * LABEL_BYTES + " · ".len());
            let left = first
                .1
                .len()
                .min((room / 2).max(room.saturating_sub(second.1.len())));
            format!(
                "{} · {}",
                labeled(first, left),
                labeled(second, room - left)
            )
        }
        _ => excerpt(name, budget, 1),
    }
}

fn counts_line(post: &Post, counts: &Counts, number: fn(u64) -> String) -> String {
    let (reply, replies) = if matches!(post, Post::Instagram(_) | Post::YouTube(_)) {
        ("comment", "comments")
    } else {
        ("reply", "replies")
    };
    let mut fields = [
        (counts.likes, "like", "likes"),
        (counts.replies, reply, replies),
        (counts.reposts, "repost", "reposts"),
        (counts.quotes, "quote", "quotes"),
        (counts.bookmarks, "bookmark", "bookmarks"),
        (counts.views, "view", "views"),
    ];
    if matches!(post, Post::YouTube(_)) {
        fields.rotate_right(1);
    }
    fields
        .into_iter()
        .filter_map(|(value, singular, plural)| {
            let n = value?;
            let label = if n == 1 { singular } else { plural };
            Some(format!("{} {label}", number(n)))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

fn exact(n: u64) -> String {
    let mut digits = n.to_string();
    let mut pos = digits.len();
    while pos > 3 {
        pos -= 3;
        digits.insert(pos, ',');
    }
    digits
}

fn compact(n: u64) -> String {
    if n < 1000 {
        return format!("{n}");
    }
    // Round to one decimal place and carry 1000K into 1M.
    let mut unit = 1000;
    let mut suffix = "K";
    for next in ["M", "B", "T", "Q", "E"] {
        if n.saturating_add(unit / 20) < unit * 1000 {
            break;
        }
        unit *= 1000;
        suffix = next;
    }
    let tenths = n.saturating_add(unit / 20) / (unit / 10);
    let whole = tenths / 10;
    if tenths.is_multiple_of(10) {
        format!("{whole}{suffix}")
    } else {
        format!("{whole}.{}{suffix}", tenths % 10)
    }
}

// Limits are UTF-8 bytes. Prefer the last whole word, falling back to whole
// graphemes for scripts without spaces, emoji and long unbroken words.
pub(crate) fn excerpt(raw: &str, bytes: usize, lines: usize) -> String {
    let text = raw.trim();
    let end = text
        .match_indices('\n')
        .nth(lines - 1)
        .map_or(text.len(), |(i, _)| i);
    if end == text.len() && end <= bytes {
        return text.to_owned();
    }
    let mut prefix = text[..end].trim_end();
    if prefix.len() + '…'.len_utf8() > bytes {
        let budget = bytes.saturating_sub('…'.len_utf8());
        let cut = prefix
            .grapheme_indices(true)
            .find(|(i, ch)| i + ch.len() > budget)
            .map_or(prefix.len(), |(i, _)| i);
        let (left, right) = prefix.split_at(cut);
        prefix = left.trim_end();
        if !right.starts_with(char::is_whitespace)
            && let Some((words, last)) = left.rsplit_once(char::is_whitespace)
            && (words.len() >= budget / 2
                || last.starts_with("https://")
                || last.starts_with("http://"))
        {
            prefix = words.trim_end();
        }
    }
    format!("{}…", prefix.trim_end_matches('…'))
}

#[cfg(test)]
mod tests;
