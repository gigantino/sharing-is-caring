use crate::{
    Crawler,
    link::{GitHub, Hub, Language, Link, Post, Share},
    providers::{Counts, Media, Preview},
};
use html_escape::encode_double_quoted_attribute as escape;
use std::fmt::Write;
use unicode_segmentation::UnicodeSegmentation;

mod canvas;
mod caption;
mod discord;
mod github;
mod huggingface;
mod research;
mod slack;

pub(crate) use caption::translation_source;
pub(crate) use github::cover_owner;

pub(crate) const REPOSITORY_CARDS: &str = "github-cards-repository-v4";

pub(crate) const HUB_CARDS: &str = "huggingface-cards-v1";
const TITLE_BYTES: usize = 70;

// Discord caches images separately from the page. Bump this when the layout
// changes so even an existing share link can advertise the new artwork.
const CARD_ROOT: &str = "/card/v5";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Full,
    Gallery,
}

impl Layout {
    fn for_crawler(crawler: Crawler) -> Self {
        if crawler.discord() {
            Self::Gallery
        } else {
            Self::Full
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Full => "",
            Self::Gallery => "/discord",
        }
    }

    fn key(self, origin: &str, link: &Link) -> String {
        let path = link.share_path.split('#').next().unwrap();
        let (base, query) = path.split_at(path.find('?').unwrap_or(path.len()));
        format!("{origin}{CARD_ROOT}{}{base}.png{query}", self.prefix())
    }
}

pub struct CardRequest {
    pub link: Link,
    layout: Layout,
}

pub fn card_link(path: &str) -> Option<CardRequest> {
    let path = path
        .strip_prefix(CARD_ROOT)
        .or_else(|| path.strip_prefix("/card/v4"))?;
    let (layout, path) = match path.strip_prefix(Layout::Gallery.prefix()) {
        Some(rest) if rest.starts_with('/') => (Layout::Gallery, rest),
        _ => (Layout::Full, path),
    };
    let (base, query) = path.split_at(path.find('?').unwrap_or(path.len()));
    let version = query.strip_prefix("?r=");
    let query = if let Some(tag) = version {
        if tag.len() != 16 || !tag.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        ""
    } else {
        query
    };
    let canonical = format!("{}{query}", base.strip_suffix(".png")?);
    let link = Link::parse(&canonical)?;
    if canonical.contains('#') {
        return None;
    }
    if link.share_path != canonical {
        let prefix = canonical
            .strip_suffix(&link.share_path)?
            .strip_prefix('/')?;
        if !matches!(link.post, Post::GitHub(..))
            || !prefix
                .split(',')
                .all(|c| Language::parse(c).is_some_and(|l| l.code == c))
        {
            return None;
        }
    }
    match &link.post {
        Post::GitHub(GitHub::Repository, _) => {}
        Post::GitHub(..) if version.is_none() => {}
        Post::HuggingFace(Hub::Blog | Hub::Post, _) => return None,
        Post::HuggingFace(kind, key) if canonical == format!("/hf/{}{key}", kind.prefix()) => {}
        _ => return None,
    }
    Some(CardRequest { link, layout })
}

impl CardRequest {
    pub fn key(&self, origin: &str) -> String {
        self.layout.key(origin, &self.link)
    }

    pub fn image(
        &self,
        post: &Preview,
        avatars: &crate::providers::github::Avatars,
    ) -> Option<Vec<u8>> {
        match self.link.post {
            Post::HuggingFace(..) => huggingface::draw(self.layout, post, post.hub.as_deref()?),
            _ => github::draw(self.layout, &self.link, post, avatars),
        }
    }
}

pub fn page(
    link: &Link,
    preview: &Preview,
    origin: Option<&str>,
    crawler: Crawler,
    translations: &[Option<String>],
) -> String {
    if let (Post::Research(kind, id), Some(details)) = (&link.post, preview.research.as_deref()) {
        return research::page(link, *kind, id, preview, details, crawler, translations);
    }
    if let (Post::GitHub(kind, _), Some(details)) = (&link.post, preview.github.as_deref()) {
        return github::page(link, *kind, preview, details, origin, crawler);
    }
    if let (Post::HuggingFace(kind, key), Some(details)) = (&link.post, preview.hub.as_deref()) {
        return huggingface::page(link, *kind, key, preview, details, origin, crawler);
    }
    let author_link = link.with_x_author(preview.handle.as_deref().unwrap_or(&preview.title));
    let link = author_link.as_ref().unwrap_or(link);
    let slack = crawler == Crawler::Slack;
    let social = matches!(
        link.post,
        Post::X(_)
            | Post::Instagram(_)
            | Post::Reddit(_)
            | Post::SoundCloud(_)
            | Post::Bluesky { .. }
            | Post::HuggingFace(Hub::Post, _)
    );
    let accent = match link.post {
        Post::GitHub(..) => 0x4493f8,
        Post::HuggingFace(..) => 0xffcf55,
        Post::Shared(Share::Artifact | Share::PublishedArtifact, _) => 0xd97757,
        Post::Shared(_, _) => 0x10a37f,
        Post::X(_) => 0x1d9bf0,
        Post::YouTube(_) => 0xff0033,
        Post::Instagram(_) => 0xe1306c,
        Post::Bluesky { .. } => 0x1185fe,
        Post::Reddit(_) => 0xff4500,
        Post::SoundCloud(_) => 0xff5500,
        Post::Research(..) => 0x3f82de,
    };
    let media = match link.media_index {
        Some(i) => preview
            .attachment(i)
            .map(std::slice::from_ref)
            .unwrap_or_default(),
        None => &preview.media[..preview.media.len().min(10)],
    };
    let og_media = match &preview.quote {
        Some(q) if media.is_empty() && link.media_index.is_none() => q.post.media.as_slice(),
        _ => media,
    };
    let youtube = matches!(link.post, Post::YouTube(_));
    let versions = crate::providers::translation::versions(link, preview, translations);
    let video_titles = if youtube { versions.as_slice() } else { &[] };
    let mut stats = counts_line(
        &link.post,
        &preview.counts,
        if slack { compact } else { exact },
    );
    if let Some(music) = &preview.music {
        stats = music.description(link, &stats, slack);
    }
    if slack && let Some(seconds) = og_media.first().and_then(|m| m.seconds) {
        let separator = if stats.is_empty() { "" } else { " · " };
        let length = crate::link::playback_time(seconds);
        stats = format!("{length} video{separator}{stats}");
    }
    let caption = caption::Captions::new(preview, if youtube { &[] } else { &versions });
    let budget = if slack { 900usize } else { 350 }.saturating_sub(stats.len() + 2);
    let quoted = preview
        .quote
        .as_ref()
        .map(|q| caption::Captions::new(&q.post, &[]));
    let mut description = if let (Some(q), Some(quoted)) = (&preview.quote, &quoted) {
        let label = excerpt(q.post.handle.as_ref().unwrap_or(&q.post.title), 72, 1);
        let room = budget.saturating_sub(label.len() + 4);
        let outer = caption.open_graph(room - q.post.text.len().min(room / 2));
        let inner = quoted.open_graph(room.saturating_sub(outer.len()));
        let separator = if inner.is_empty() { "" } else { ": " };
        format!("{outer}\n\n{label}{separator}{inner}")
            .trim()
            .to_owned()
    } else {
        caption.open_graph(budget)
    };
    let site = link.post.site();
    let (title, source) = if matches!(link.post, Post::SoundCloud(_)) {
        let source = preview
            .handle
            .as_ref()
            .map(|artist| format!("{} · {site}", excerpt(artist, 72, 1)));
        let limit = if slack {
            slack::TITLE_BYTES
        } else {
            TITLE_BYTES
        };
        (excerpt(&preview.title, limit, 1), source)
    } else if slack && social {
        let card = slack::post(preview, site, &versions, og_media, &mut description);
        (card.title, Some(card.source))
    } else {
        let mut name = preview.title.clone();
        if let Some(handle) = &preview.handle {
            write!(name, " ({handle})").unwrap();
        }
        let limit = if slack {
            slack::TITLE_BYTES
        } else {
            TITLE_BYTES
        };
        (card_title(&name, video_titles, limit), None)
    };
    let site = source.as_deref().unwrap_or(site);
    // Discord hides player descriptions. Keep the player and oEmbed channel attribution intact.
    let player_title = (crawler.discord() && youtube)
        .then(|| counts_line(&link.post, &preview.counts, compact))
        .filter(|line| !line.is_empty())
        .map(|line| {
            if video_titles.len() == 2 {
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
                &preview.title,
                video_titles,
                TITLE_BYTES.saturating_sub(suffix.len()),
            ) + &suffix
        });
    if !stats.is_empty() {
        if !description.is_empty() {
            description.push_str("\n\n");
        }
        description.push_str(&stats);
    }
    let component = if crawler.discord() && !youtube {
        discord::component(
            link,
            preview,
            media,
            origin,
            accent,
            &caption,
            quoted.as_ref(),
        )
    } else {
        None
    };
    let avatar = (slack && social && link.media_index.is_none())
        .then_some(preview.avatar.as_deref())
        .flatten()
        .map(|url| {
            (
                url,
                preview.handle.as_ref().unwrap_or(&preview.title).as_str(),
            )
        });
    let page = document(
        link,
        crawler,
        origin,
        Metadata {
            site,
            title: &title,
            description: &description,
            accent,
            player_title: player_title.as_deref(),
            player_size: preview.player_size,
            media: og_media,
            avatar,
            component,
        },
    );
    if crawler == Crawler::Preview
        && let Some(message) = discord::track_message(link, preview)
        && let Ok(mut data) = serde_json::from_str::<serde_json::Value>(&page)
    {
        data["discord_message"] = message.into();
        return data.to_string();
    }
    page
}

struct Metadata<'a> {
    site: &'a str,
    title: &'a str,
    description: &'a str,
    accent: u32,
    player_title: Option<&'a str>,
    player_size: Option<(u32, u32)>,
    media: &'a [Media],
    avatar: Option<(&'a str, &'a str)>,
    component: Option<String>,
}

fn tag(html: &mut String, key: &str, value: &str) {
    let attribute = if key.starts_with("og:") {
        "property"
    } else {
        "name"
    };
    let value = escape(value);
    writeln!(html, r#"<meta {attribute}="{key}" content="{value}">"#).unwrap();
}

fn document(link: &Link, crawler: Crawler, origin: Option<&str>, meta: Metadata<'_>) -> String {
    let Metadata {
        site,
        title,
        description,
        accent,
        player_title,
        player_size,
        media: og_media,
        avatar,
        component,
    } = meta;
    let slack = crawler == Crawler::Slack;
    if crawler == Crawler::Preview {
        return component.unwrap_or_else(|| {
            let label = caption::markdown(player_title.unwrap_or(title));
            let mut parts = vec![discord::display(format!("## {label}\n-# {site}"))];
            if let Some(item) = og_media.first() {
                parts.push(serde_json::json!({"type":12,"items":[{"media":{"url":item.image}}]}));
            }
            discord::container(parts, accent)
        });
    }
    let video = og_media.first().and_then(|item| item.video.as_deref());
    let (kind, card) = if video.is_some() || matches!(link.post, Post::YouTube(_)) {
        ("video.other", "player")
    } else if og_media.is_empty() {
        ("article", "summary")
    } else {
        ("article", "summary_large_image")
    };
    let original = escape(&link.original);
    let mut html = format!(
        r##"<!doctype html><html lang="en"><head>
<meta charset="utf-8">
<meta name="robots" content="noindex">
<link rel="canonical" href="{original}">
<title>{}</title>
"##,
        html_escape::encode_text(title)
    );
    tag(&mut html, "og:site_name", site);
    tag(&mut html, "og:url", &link.original);
    tag(&mut html, "og:title", player_title.unwrap_or(title));
    tag(&mut html, "og:description", description);
    tag(&mut html, "og:type", kind);
    tag(&mut html, "twitter:card", card);
    writeln!(
        html,
        r##"<meta name="theme-color" content="#{accent:06x}">"##
    )
    .unwrap();

    if slack
        || matches!(
            link.post,
            Post::Shared(..) | Post::GitHub(..) | Post::HuggingFace(..) | Post::Research(..)
        )
    {
        tag(&mut html, "twitter:title", title);
        tag(&mut html, "twitter:description", description);
        if let Some(image) = og_media.first() {
            tag(&mut html, "twitter:image", &image.image);
            tag(
                &mut html,
                "twitter:image:alt",
                &excerpt(&image.alt, 1024, 20),
            );
        } else if let Some((avatar, author)) = avatar {
            // Slack reserves a thumbnail even on text-only cards.
            tag(&mut html, "og:image", avatar);
            tag(&mut html, "og:image:alt", author);
            tag(&mut html, "twitter:image", avatar);
            tag(&mut html, "twitter:image:alt", author);
        } else if matches!(link.post, Post::Shared(..))
            && let Some(origin) = origin
        {
            tag(&mut html, "twitter:image", &format!("{origin}/icon.png"));
        }
    }

    if let Some(video) = video {
        tag(&mut html, "og:video", video);
        tag(&mut html, "og:video:type", "video/mp4");
        if slack {
            tag(&mut html, "og:video:secure_url", video);
        }
    } else if let Post::YouTube(id) = &link.post {
        let mut player = format!("https://www.youtube.com/embed/{id}");
        if let Some(start) = link.start_seconds {
            write!(player, "?start={start}").unwrap();
        }
        if let Some((_, query)) = link.share_path.split_once('?') {
            for param in query
                .split('&')
                .filter(|p| p.starts_with("list=") || p.starts_with("index="))
            {
                player.push(if player.contains('?') { '&' } else { '?' });
                if param.starts_with("list=") {
                    player.push_str("listType=playlist&");
                }
                player.push_str(param);
            }
        }
        let player = escape(&player);
        let (width, height) = player_size.unwrap_or((640, 360));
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
    for item in og_media.iter().take(if video.is_some() { 1 } else { 4 }) {
        tag(&mut html, "og:image", &item.image);
        if let Some((w, h)) = item.dimensions {
            writeln!(
                html,
                r#"<meta property="og:image:width" content="{w}">
<meta property="og:image:height" content="{h}">"#
            )
            .unwrap();
        }
        if !item.alt.is_empty() {
            tag(&mut html, "og:image:alt", &excerpt(&item.alt, 1024, 20));
        }
    }

    if let Some(payload) = component {
        writeln!(
            html,
            r#"<script id="discord:component-embed" type="application/json">{payload}</script>"#
        )
        .unwrap();
    }
    write!(
        html,
        r#"</head><body><a href="{original}">{}</a></body></html>"#,
        html_escape::encode_text(title)
    )
    .unwrap();
    html
}

fn card_title(name: &str, versions: &[(Language, &str)], budget: usize) -> String {
    const LABEL_BYTES: usize = 3;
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

pub(crate) fn date(ts: i64) -> Option<String> {
    use chrono::Datelike;
    let time = chrono::DateTime::from_timestamp(ts, 0)?;
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    Some(format!(
        "{} {} {}",
        time.day(),
        months[time.month0() as usize],
        time.year()
    ))
}

impl crate::providers::soundcloud::Details {
    fn byline(&self, link: &Link) -> String {
        let mut summary = self.summary.clone();
        if let Some(seconds) = link.start_seconds {
            write!(summary, " · From {}", crate::link::playback_time(seconds)).unwrap();
        }
        summary
    }

    fn description(&self, link: &Link, stats: &str, slack: bool) -> String {
        let mut text = self.byline(link);
        let limit = if slack { 600usize } else { 255 };
        let details = [self.facts.as_str(), self.credits.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let room = limit.saturating_sub(text.len() + stats.len() + 2);
        if !details.is_empty() && room > 8 {
            write!(text, "\n{}", excerpt(&details, room, 2)).unwrap();
        }
        if !stats.is_empty() {
            write!(text, "\n{stats}").unwrap();
        }
        if !self.tracks.is_empty() && text.len() + 40 < limit {
            let titles = self
                .tracks
                .iter()
                .map(|t| t.title.as_str())
                .collect::<Vec<_>>()
                .join(" · ");
            let titles = excerpt(&titles, limit - text.len() - 16, 1);
            write!(text, "\nTracks include {titles}").unwrap();
        }
        text
    }
}

fn counts_line(post: &Post, counts: &Counts, number: fn(u64) -> String) -> String {
    let (reply, replies) = if matches!(
        post,
        Post::Instagram(_) | Post::YouTube(_) | Post::SoundCloud(_)
    ) {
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
    if matches!(post, Post::SoundCloud(_)) {
        fields[5] = (counts.views, "play", "plays");
        fields.swap(1, 2);
    }
    if matches!(post, Post::YouTube(_) | Post::SoundCloud(_)) {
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

pub(crate) fn exact(n: u64) -> String {
    let mut digits = n.to_string();
    let mut pos = digits.len();
    while pos > 3 {
        pos -= 3;
        digits.insert(pos, ',');
    }
    digits
}

pub(crate) fn compact(n: u64) -> String {
    if n < 1000 {
        return format!("{n}");
    }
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
