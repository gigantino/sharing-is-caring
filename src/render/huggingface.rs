use super::{
    CARD_ROOT, Crawler, HUB_CARDS, Hub, Link, Media, Metadata, Preview,
    canvas::*,
    caption::markdown,
    discord::{MAX_BYTES, container, display},
    document, excerpt,
};
use crate::providers::huggingface::{Details, Kind};
use serde_json::json;
use std::hash::{DefaultHasher, Hash, Hasher};

struct Theme {
    label: &'static str,
    accent: u32,
    art: &'static [u8],
}

fn theme(kind: Kind) -> Theme {
    use Kind::*;
    let (label, accent, art): (_, _, &[u8]) = match kind {
        Model => ("Model", 0xffcb58, include_bytes!("art/hf-model.deflate")),
        Dataset => (
            "Dataset",
            0x5cded9,
            include_bytes!("art/hf-dataset.deflate"),
        ),
        Space => ("Space", 0xb69bff, include_bytes!("art/hf-space.deflate")),
        Paper => ("Paper", 0x80bbff, include_bytes!("art/hf-paper.deflate")),
        Collection => ("Collection", 0xffac74, include_bytes!("art/repo.deflate")),
        Profile | Organization => (
            if matches!(kind, Profile) {
                "Profile"
            } else {
                "Organization"
            },
            0xffcb58,
            include_bytes!("art/profile.deflate"),
        ),
        Discussion => (
            "Discussion",
            0x87baff,
            include_bytes!("art/conversation.deflate"),
        ),
        PullRequest => ("Pull request", 0x6de1a3, include_bytes!("art/pull.deflate")),
    };
    Theme { label, accent, art }
}

fn actions(link: &Link, hub: Hub, key: &str, details: &Details) -> String {
    let source = &link.original;
    let mut links = vec![];
    if hub.repository() || matches!(details.kind, Kind::Model) {
        let (repo, rev) = if matches!(details.kind, Kind::Discussion | Kind::PullRequest) {
            (
                key.rsplit_once("/discussions/").map_or(key, |p| p.0),
                "main",
            )
        } else {
            key.rsplit_once("/tree/").unwrap_or((key, "main"))
        };
        let root = format!("https://huggingface.co/{}{repo}", hub.prefix());
        let route = source
            .strip_prefix(&root)
            .unwrap_or_default()
            .split(['#', '?'])
            .next()
            .unwrap_or_default();
        let card = match hub {
            Hub::Space => "Open Space",
            Hub::Dataset => "Dataset card",
            _ => "Model card",
        };
        let first = match route.split('/').nth(1) {
            Some("discussions") if route.starts_with("/discussions/") => {
                if matches!(details.kind, Kind::PullRequest) {
                    "Pull request"
                } else {
                    "Discussion"
                }
                .into()
            }
            Some("resolve") => "Download file".into(),
            Some("blob" | "raw") => route
                .rsplit('/')
                .next()
                .filter(|s| s.len() <= 50 && !s.contains('%'))
                .unwrap_or("File")
                .to_owned(),
            Some("tree") => "Files".into(),
            Some("commit") => "Commit".into(),
            Some("viewer") => source.split_once("?row=").map_or_else(
                || "Viewer".into(),
                |(_, n)| format!("Row {}", n.split('#').next().unwrap_or(n)),
            ),
            Some("discussions") => "Community".into(),
            _ => card.into(),
        };
        links.push(format!("[{first}]({source})"));
        if first != card {
            links.push(format!("[{card}]({root})"));
        }
        if hub == Hub::Dataset && !route.starts_with("/viewer") {
            links.push(format!("[Viewer]({root}/viewer)"));
        }
        if first != "Files" {
            links.push(format!("[Files]({root}/tree/{rev})"));
        }
        if first != "Community" {
            links.push(format!("[Community]({root}/discussions)"));
        }
        if let Some(base) = &details.base_model {
            links.push(format!("[Base model](https://huggingface.co/{base})"));
        }
    } else if hub == Hub::Paper {
        links.push(format!("[Paper]({source})"));
        links.push(format!("[arXiv](https://arxiv.org/abs/{key})"));
        links.push(format!("[PDF](https://arxiv.org/pdf/{key})"));
    } else {
        links.push(format!("[Open on Hugging Face]({source})"));
    }
    links.join(" · ")
}

fn introduction(raw: &str, budget: usize) -> String {
    let mut text = excerpt(raw, budget, 5);
    if text.ends_with('…')
        && let Some((i, mark)) =
            text.rmatch_indices(['.', '!', '?', '。', '！', '？'])
                .find(|(i, mark)| {
                    let tail = &text[i + mark.len()..];
                    mark.len() > 1 || tail.starts_with(char::is_whitespace) || tail == "…"
                })
        && i >= 100
    {
        text.truncate(i + mark.len());
    }
    text
}

pub(super) fn page(
    link: &Link,
    hub: Hub,
    key: &str,
    post: &Preview,
    details: &Details,
    origin: Option<&str>,
    crawler: Crawler,
) -> String {
    let Theme { label, accent, .. } = theme(details.kind);
    let site = format!("Hugging Face · {label}");
    let title = format!("{} · {}", post.title, details.owner);
    let facts = details.facts.join(" · ");
    let stats = details
        .stats
        .iter()
        .map(|(name, value)| match name.as_str() {
            "Status" | "Hardware" => value.to_owned(),
            "Downloads (30d)" => format!("{value} downloads in 30 days"),
            _ => format!("{value} {}", name.to_ascii_lowercase()),
        })
        .collect::<Vec<_>>()
        .join(" · ");
    let text = if hub == Hub::Paper {
        &post.text
    } else {
        &introduction(
            &post.text,
            if crawler == Crawler::Slack { 620 } else { 400 },
        )
    };
    let summary = [facts.as_str(), stats.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let description = format!("{summary}\n{text}");
    let image = origin.filter(|_| available(post, details)).map(|origin| {
        let mut hash = DefaultHasher::new();
        (HUB_CARDS, &post.title, details).hash(&mut hash);
        Media {
            image: format!(
                "{origin}{CARD_ROOT}{}/hf/{}{key}.png?r={:016x}",
                Layout::for_crawler(crawler).prefix(),
                hub.prefix(),
                hash.finish()
            ),
            alt: excerpt(&format!("{label} · {title}\n{summary}"), 960, 4),
            video: None,
            dimensions: None,
        }
    });
    let component = (crawler.discord())
        .then(|| {
            let mut parts = vec![];
            if let Some(image) = &image {
                parts.push(json!({
                    "type": 12,
                    "items": [{"media": {"url": image.image}, "description": image.alt}]
                }));
            } else {
                parts.push(display(format!(
                    "**{}**\n{} · {label}",
                    markdown(&post.title),
                    markdown(&details.owner)
                )));
                if !summary.is_empty() {
                    parts.push(display(markdown(&summary)));
                }
            }
            let footer = display(actions(link, hub, key, details));
            if !text.is_empty() {
                let body = if hub == Hub::Paper {
                    let mut frame = parts.clone();
                    frame.extend([display(String::new()), footer.clone()]);
                    let budget = MAX_BYTES.saturating_sub(container(frame, accent).len());
                    super::research::abstract_text(text, budget)
                } else {
                    markdown(text)
                };
                if !body.is_empty() {
                    parts.push(display(body));
                }
            }
            parts.push(footer);
            container(parts, accent)
        })
        .filter(|s| s.len() <= MAX_BYTES);
    document(
        link,
        crawler,
        None,
        Metadata {
            site: &site,
            title: &excerpt(&title, 180, 1),
            description: description.trim(),
            accent,
            player_title: None,
            player_size: None,
            avatar: None,
            media: image.as_slice(),
            component,
        },
    )
}

fn available(post: &Preview, details: &Details) -> bool {
    let font = sans(36, LIGHT);
    font.supports(&post.title)
        && font.supports(&details.owner)
        && details.facts.iter().all(|s| font.supports(s))
        && details.stats.iter().all(|(_, value)| font.supports(value))
}

fn title_lines(title: &str, room: i32) -> (Style, Vec<&str>) {
    let font = sans(78, WHITE);
    let width = font.width(title);
    if width <= room {
        return (font, vec![title]);
    }
    let mut lines = vec![title];
    if width * 58 > room * font.px {
        let mut best = None;
        let mut x = 0;
        for (i, ch) in title.char_indices() {
            x += font.width(&title[i..i + ch.len_utf8()]);
            if matches!(ch, ' ' | '-' | '_' | '/') && x > width / 4 && x < width * 3 / 4 {
                let score = (width - 2 * x).abs() + if ch == ' ' { 0 } else { width / 6 };
                if best.is_none_or(|(s, _)| score < s) {
                    best = Some((score, i + 1));
                }
            }
        }
        if let Some((_, i)) = best {
            lines = vec![title[..i].trim_end(), title[i..].trim_start()];
        }
    }
    let longest = lines.iter().map(|s| font.width(s)).max().unwrap_or(width);
    let max = if lines.len() == 1 { 78 } else { 62 };
    (
        sans((font.px * room / longest.max(1)).clamp(38, max), WHITE),
        lines,
    )
}

pub(super) fn draw(layout: Layout, post: &Preview, details: &Details) -> Option<Vec<u8>> {
    if !available(post, details) {
        return None;
    }
    const LOGO: &[u8] = include_bytes!("art/huggingface.bin");
    let Theme { label, accent, art } = theme(details.kind);
    let room = layout.right(0) - PAD - 320;
    let (title, lines) = title_lines(&post.title, room);
    let mut rows = vec![];
    let fact = sans(36, LIGHT);
    let mut row = String::new();
    for (i, item) in details.facts.iter().enumerate() {
        if !row.is_empty() {
            if (i == 2 && details.facts.len() >= 4)
                || fact.width(&row) + fact.width(" · ") + fact.width(item) > room
            {
                rows.push(std::mem::take(&mut row));
            } else {
                row.push_str(" · ");
            }
        }
        row.push_str(item);
    }
    if !row.is_empty() {
        rows.push(row);
    }
    let mut y = if lines.len() > 1 { 174 } else { 194 };
    let bottom = (y + (lines.len() as i32 - 1) * 71 + rows.len() as i32 * 53 + 98).max(362);
    let height = bottom + if details.stats.is_empty() { 0 } else { 188 };
    let mut c = Canvas::new(layout, height, accent);
    c.glow(1040, bottom);
    c.mark::<{ 52 * 52 }>(PAD - 3, 73, 48, &LOGO[..48], &LOGO[48..]);
    let badge = c.badge(label, None);
    let owner = sans(35, LIGHT);
    c.text(
        PAD + 66,
        73,
        owner,
        &owner.fit(&details.owner, badge.left - PAD - 100, false),
    );
    c.illustration(&badge, bottom, art);
    for line in lines {
        c.text(PAD - 2, y, title, &title.fit(line, room, false));
        y += 71;
    }
    for line in rows {
        c.text(PAD, y + 16, fact, &fact.fit(&line, room, false));
        y += 53;
    }
    if !details.stats.is_empty() {
        c.rect(PAD, bottom, c.right - PAD, 2, RULE);
        let cell = (c.right - PAD + 30) / 3;
        for (i, (label, value)) in details.stats.iter().take(3).enumerate() {
            let x = PAD + i as i32 * cell;
            let number = sans(55, WHITE);
            let scaled = (number.px * (cell - 30) / number.width(value).max(1)).clamp(33, 55);
            let style = sans(scaled, WHITE);
            c.text(x, bottom + 66, style, &style.fit(value, cell - 30, false));
            c.text(x, bottom + 130, sans(32, LIGHT), label);
        }
    }
    c.png()
}
