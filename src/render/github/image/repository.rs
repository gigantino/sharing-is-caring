use super::super::{canvas::*, count, highlights};
use super::{Details, PAD, Preview, right_edge, summary::wrap};
use crate::providers::github::{Language, Metric, Repository};

pub(super) const MINT: u32 = 0x66e0c3;
const TEXT_WIDTH: i32 = 762;

pub(in super::super) struct Cover<'a> {
    owner: &'a str,
    name: &'a str,
    title: Style,
    lines: Vec<String>,
}

// Discord and the renderer make the same choice. Leave links, unsupported
// scripts and long descriptions in chat text instead of cutting them off.
pub(in super::super) fn cover<'a>(post: &'a Preview, details: &Details) -> Option<Cover<'a>> {
    let (owner, name) = post.title.split_once('/')?;
    let body = sans(37, LIGHT);
    if details.context != "GitHub"
        || !body.supports(&post.title)
        || sans(35, LIGHT).width(owner) > 780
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
    let lines = wrap(&post.text, body, TEXT_WIDTH, 3);
    if !lines
        .iter()
        .flat_map(|line| line.split_whitespace())
        .eq(post.text.split_whitespace())
    {
        return None;
    }
    Some(Cover {
        owner,
        name,
        title,
        lines,
    })
}

pub(super) fn available(stats: &Repository) -> bool {
    let needed = if stats.languages.is_empty() { 2 } else { 1 };
    highlights(stats).count() >= needed
        && stats
            .languages
            .first()
            .is_none_or(|l| sans(34, LIGHT).supports(&l.name))
}

fn header(c: &mut Canvas, cover: Cover, bottom: i32) {
    c.glow(1040, bottom);
    c.icon(PAD, 73, 45, WHITE, Icon::Github);
    c.text(PAD + 64, 73, sans(35, LIGHT), cover.owner);
    let badge = sans(31, ACCENT);
    let width = badge.width("Repository") + 104;
    let left = right_edge(c.height) - width;
    c.round(left, 39, width, 68, 34, TINT);
    c.icon(left + 26, 73, 34, ACCENT, Icon::Repo);
    c.text(left + 76, 73, badge, "Repository");
    c.text(PAD - 2, 194, cover.title, cover.name);
    for (i, line) in cover.lines.iter().enumerate() {
        c.text(PAD, 288 + 51 * i as i32, sans(37, LIGHT), line);
    }
    let top = (bottom + 96 - ART_HEIGHT) / 2;
    c.illustration(
        right_edge(c.height) - ART_WIDTH + 16,
        top,
        include_bytes!("../../art/repo.deflate"),
    );
    c.rect(PAD, bottom, right_edge(c.height) - PAD, 2, RULE);
}

fn metrics(c: &mut Canvas, stats: &Repository, avatars: &[Vec<u8>], top: i32) {
    let right = right_edge(c.height);
    let space = if avatars.is_empty() { 0 } else { 184 };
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
        c.text(x, top + 70, sans(60, WHITE), &count(metric, n));
        c.icon(x, top + 140, 34, GREY, mark);
        c.text(x + 47, top + 140, sans(33, LIGHT), metric.label(n));
    }
    c.portraits(avatars, right, top + 104);
}

fn distribution(c: &mut Canvas, items: &[Language], y: i32) {
    let Some(first) = items.first() else {
        return;
    };
    let name = sans(34, LIGHT);
    let end = c.text(PAD, y, name, &name.fit(&first.name, 400, false));
    let left = c.text(end + 18, y, sans(34, GREY), &first.percentage()) + 50;
    let width = right_edge(c.height) - left;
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
    // Clip only the outside corners, so even narrow slices remain visible.
    for dy in 0..10 {
        let inset = 10 - (100. - (dy as f32 + 0.5).powi(2)).sqrt().round() as i32;
        for row in [y + dy, y - 1 - dy] {
            c.rect(left, row, inset, 1, BG);
            c.rect(left + width - inset, row, inset, 1, BG);
        }
    }
}

pub(super) fn draw(cover: Option<Cover>, stats: &Repository, avatars: &[Vec<u8>]) -> Canvas {
    let top = cover
        .as_ref()
        .map_or(0, |h| 316 + 51 * h.lines.len() as i32);
    let height = top + if stats.languages.is_empty() { 207 } else { 310 };
    let mut c = Canvas::new(height, MINT);
    if let Some(heading) = cover {
        header(&mut c, heading, top);
    }
    metrics(&mut c, stats, avatars, top);
    distribution(&mut c, &stats.languages, top + 238);
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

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
        let png = draw(None, &stats, &[]).png().unwrap();
        let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        // The leading language label shares this row with the strip.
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
