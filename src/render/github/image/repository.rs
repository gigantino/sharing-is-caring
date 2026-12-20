use super::super::{canvas::*, count, highlights};
use super::{Details, PAD, Preview, summary::wrap};
use crate::providers::github::{Avatars, Language, Metric, Repository};

pub(super) const MINT: u32 = 0x66e0c3;
const TEXT_WIDTH: i32 = 790;

pub(super) fn accent(stats: &Repository) -> u32 {
    stats
        .primary_language()
        .map(|lang| lang.color)
        .or(stats.primary_color)
        .unwrap_or(MINT)
}

fn highlight(color: u32) -> u32 {
    let light = |shift: u32| -> u32 { (color >> shift) & 255 };
    let luminance = (light(16) * 3 + light(8) * 6 + light(0)) / 10;
    let tint = 155u32.saturating_sub(luminance);
    let channel = |shift: u32| -> u32 {
        light(shift) + (255 - light(shift)) * tint / (255 - luminance).max(1)
    };
    channel(16) << 16 | channel(8) << 8 | channel(0)
}

pub(in super::super) struct Cover<'a> {
    owner: &'a str,
    name: &'a str,
    title: Style,
    body: Style,
    lines: Vec<String>,
}

pub(in super::super) fn cover<'a>(post: &'a Preview, details: &Details) -> Option<Cover<'a>> {
    let (owner, name) = post.title.split_once('/')?;
    let body = sans(40, LIGHT);
    if details.context != "GitHub"
        || !body.supports(&post.title)
        || sans(36, LIGHT).width(owner) > 700
        || post.text.len() > 420
        || !body.supports(&post.text)
        || linkify::LinkFinder::new()
            .url_must_have_scheme(false)
            .links(&post.text)
            .next()
            .is_some()
    {
        return None;
    }
    let title = [84, 72, 60, 50]
        .into_iter()
        .map(|px| sans(px, WHITE))
        .find(|s| s.width(name) <= TEXT_WIDTH)?;
    for (px, rows) in [(40, 4), (36, 5)] {
        let body = sans(px, LIGHT);
        let lines = wrap(&post.text, body, TEXT_WIDTH, rows);
        if lines
            .iter()
            .flat_map(|line| line.split_whitespace())
            .eq(post.text.split_whitespace())
        {
            return Some(Cover {
                owner,
                name,
                title,
                body,
                lines,
            });
        }
    }
    None
}

pub(super) fn available(stats: &Repository) -> bool {
    let needed = if stats.languages.is_empty() { 2 } else { 1 };
    highlights(stats).count() >= needed
        && stats
            .languages
            .first()
            .is_none_or(|l| sans(34, LIGHT).supports(&l.name))
}

fn header(c: &mut Canvas, cover: Cover, stats: &Repository, bottom: i32) {
    c.glow(1080, bottom);
    let badge = c.badge("Repository", Some(Icon::Repo));
    c.illustration(&badge, bottom, include_bytes!("../../art/repo.deflate"));
    let mut x = c.text(PAD + 104, 73, sans(36, LIGHT), cover.owner);
    for (value, icon) in [
        (stats.branch.as_deref(), Some(Icon::Branch)),
        (stats.license.as_deref(), None),
    ] {
        let Some(value) = value else { continue };
        let style = sans(31, GREY);
        let padding = if icon.is_some() { 108 } else { 62 };
        if !value.is_empty()
            && style.supports(value)
            && x + padding + style.width(value) < badge.left - 20
        {
            c.rect(x + 30, 55, 2, 36, RULE);
            x += 62;
            if let Some(icon) = icon {
                c.icon(x, 73, 34, ACCENT, icon);
                x += 46;
            }
            x = c.text(x, 73, style, value);
        }
    }
    c.text(
        PAD - 2,
        match cover.lines.len() {
            0 => 216,
            1 => 190,
            _ => 174,
        },
        cover.title,
        cover.name,
    );
    for (i, line) in cover.lines.iter().enumerate() {
        c.text(
            PAD,
            if cover.lines.len() == 1 {
                284
            } else {
                260 + (cover.body.px + 12) * i as i32
            },
            cover.body,
            line,
        );
    }
    c.rect(PAD, bottom, c.right - PAD, 2, RULE);
}

fn metrics(c: &mut Canvas, stats: &Repository, avatars: &[Vec<u8>], top: i32) {
    let right = c.right;
    let space = if avatars.is_empty() { 0 } else { 210 };
    let width = right - PAD - space;
    let cols = highlights(stats).count() as i32;
    for (i, (metric, n)) in highlights(stats).enumerate() {
        let mark = match metric {
            Metric::Stars => Icon::Star,
            Metric::Forks => Icon::Fork,
            Metric::Contributors | Metric::Authors => Icon::People,
            Metric::Watchers => Icon::Person,
            Metric::Tags => Icon::Tag,
            _ => continue,
        };
        let x = PAD + i as i32 * width / cols;
        c.text(x, top + 59, sans(58, WHITE), &count(metric, n));
        c.icon(x, top + 118, 36, ACCENT, mark);
        let label = metric.label(n);
        let font = if sans(36, LIGHT).width(label) + 60 > width / cols {
            32
        } else {
            36
        };
        c.text(x + 48, top + 118, sans(font, LIGHT), label);
    }
}

fn legend(c: &mut Canvas, items: &[Language], y: i32) {
    let name = sans(35, LIGHT);
    let number = sans(34, GREY);
    let mut x = PAD;
    for (i, lang) in items.iter().take(7).enumerate() {
        let percent = lang.percentage();
        let hidden = items.len() - i;
        let remaining = if hidden > 1 { 100 } else { 0 };
        let max = c.right - x - 50 - number.width(&percent) - remaining;
        if max < name.width(&lang.name) && i > 0 || !name.supports(&lang.name) {
            c.text(x, y, number, &format!("+{hidden}"));
            break;
        }
        let color = c.language_color(i, lang.color);
        c.dot(x + 12, y, 11, color);
        let end = c.text(x + 38, y, name, &name.fit(&lang.name, max, false));
        x = c.text(end + 12, y, number, &percent) + 44;
    }
}

fn distribution(c: &mut Canvas, items: &[Language], y: i32) {
    let left = PAD;
    let width = c.right - left;
    let total: i32 = items.iter().map(|l| i32::from(l.tenths)).sum();
    if total == 0 {
        return;
    }
    let mut used = 0;
    let mut x = left;
    for (i, lang) in items.iter().take(7).enumerate() {
        let ink = c.language_color(i, lang.color);
        used += i32::from(lang.tenths);
        let end = left + (width * used + total / 2) / total;
        let gap = if used < total {
            4.min((end - x) / 5)
        } else {
            0
        };
        c.rect(x, y - 10, end - x - gap, 20, ink);
        x = end;
    }
    for dy in 0..10 {
        let inset = 10 - (100. - (dy as f32 + 0.5).powi(2)).sqrt().round() as i32;
        for row in [y + dy, y - 1 - dy] {
            c.rect(left, row, inset, 1, BG);
            c.rect(left + width - inset, row, inset, 1, BG);
        }
    }
}

pub(super) fn draw(
    layout: Layout,
    cover: Option<Cover>,
    stats: &Repository,
    avatars: &Avatars,
) -> Canvas {
    let top = cover.as_ref().map_or(0, |h| {
        (264 + (h.body.px + 12) * h.lines.len() as i32).max(355)
    });
    let has_languages = !stats.languages.is_empty();
    let bottom = top + if has_languages { 248 } else { 138 };
    let height = bottom
        + match layout {
            Layout::Gallery => 132,
            Layout::Full => PAD,
        };
    let mut c = Canvas::new(layout, height, highlight(accent(stats)));
    let covered = cover.is_some();
    if let Some(heading) = cover {
        header(&mut c, heading, stats, top);
    }
    let owner = avatars
        .owner
        .as_deref()
        .filter(|_| covered)
        .map(|data| (data, PAD, 73));
    if !c.portraits(&avatars.contributors, c.right, top + 88, owner) && covered {
        c.icon(PAD + 10, 73, 64, WHITE, Icon::Github);
    }
    metrics(&mut c, stats, &avatars.contributors, top);
    if has_languages {
        legend(&mut c, &stats.languages, top + 188);
        distribution(&mut c, &stats.languages, bottom - 10);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn gallery_leaves_space_for_the_alt_badge_at_phone_widths() {
        let mut stats = Repository {
            stars: Some(5),
            forks: Some(0),
            ..Default::default()
        };
        for with_bar in [false, true] {
            if with_bar {
                stats.languages.push(Language {
                    name: "Rust".into(),
                    tenths: 1000,
                    color: 0xdea584,
                });
            }
            let canvas = draw(Layout::Gallery, None, &stats, &Avatars::default());
            let png = canvas.png().unwrap();
            let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
            let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
            reader.next_frame(&mut pixels).unwrap();
            let scale = 280.0 / WIDTH as f32;
            let covered_rows = (28.0 / scale).ceil() as usize;
            let covered_cols = (40.0 / scale).ceil() as usize;
            assert!(
                pixels
                    .rchunks_exact(WIDTH as usize)
                    .take(covered_rows)
                    .all(|row| row[..covered_cols].iter().all(|ink| *ink == BG))
            );
        }
    }

    #[test]
    fn strip_preserves_all_github_language_shares() {
        let stats = Repository {
            stars: Some(50),
            forks: Some(2),
            contributors: Some(4),
            languages: [("Rust", 500), ("C", 250), ("Go", 100), ("R", 90), ("D", 60)]
                .into_iter()
                .map(|(name, tenths)| Language {
                    name: name.into(),
                    tenths,
                    color: 0xdea584,
                })
                .collect(),
            ..Default::default()
        };
        let png = draw(Layout::Full, None, &stats, &Avatars::default())
            .png()
            .unwrap();
        let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        let swatch = |&ink: &u8| {
            let i = usize::from(ink) * 3;
            reader.info().palette.as_ref().unwrap()[i..i + 3] == [0xde, 0xa5, 0x84]
        };
        let row = pixels
            .chunks_exact(WIDTH as usize)
            .max_by_key(|row| row.iter().filter(|p| swatch(p)).count())
            .unwrap();
        let mut widths = Vec::new();
        for segment in row.split(|p| !swatch(p)).filter(|s| !s.is_empty()) {
            widths.push(segment.len());
        }
        let total: usize = widths.iter().sum();
        assert_eq!(widths.len(), 5);
        for (width, percent) in widths.into_iter().zip([50, 25, 10, 9, 6]) {
            assert!((100 * width).abs_diff(percent * total) < total);
        }
    }
}
