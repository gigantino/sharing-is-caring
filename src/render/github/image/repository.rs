use super::super::canvas::*;
use super::{Details, PAD, right_edge};
use crate::{
    providers::github::{Language, Repository},
    render::github::{count, highlights},
};

pub(super) fn accent(details: &Details) -> u32 {
    let Some(lang) = details
        .repository
        .as_deref()
        .and_then(|r| r.languages.first())
    else {
        return 0x66e0c3;
    };
    color(lang)
}

fn color(lang: &Language) -> u32 {
    if lang.name == "Other" {
        return 0x9ca5c5;
    }
    // Preserve GitHub's hues. Lift dark swatches so percentages still
    // have enough contrast on charcoal, even after Discord downsamples.
    let [_, r, g, b] = lang.color.to_be_bytes();
    let light = (u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b)) / 10;
    if light >= 162 {
        return lang.color;
    }
    let lift = |v: u8| v + (((255 - v) as u32) * (162 - light) / (255 - light)) as u8;
    u32::from_be_bytes([0, lift(r), lift(g), lift(b)])
}

pub(super) fn available(stats: &Repository) -> bool {
    // A lone counter is easier to read as native chat text.
    let needed = if stats.languages.is_empty() { 2 } else { 1 };
    highlights(stats).count() >= needed
        && stats
            .languages
            .iter()
            .take(3)
            .all(|l| sans(34, LIGHT).supports(&l.name))
}

fn metrics(c: &mut Canvas, stats: &Repository) {
    let cols = highlights(stats).count() as i32;
    let width = right_edge(c.height) - PAD;
    for (i, (metric, n)) in highlights(stats).enumerate() {
        let center = PAD + (2 * i as i32 + 1) * width / (2 * cols);
        let value = count(metric, n);
        let label = metric.label(n);
        let number = sans(72, WHITE);
        let caption = sans(40, LIGHT);
        c.text(center - number.width(&value) / 2, 88, number, &value);
        c.text(center - caption.width(label) / 2, 164, caption, label);
    }
}

fn distribution(c: &mut Canvas, items: &[Language]) {
    let width = right_edge(c.height) - PAD;
    let cols = items.len().min(3) as i32;
    let total: i32 = items.iter().map(|l| i32::from(l.tenths)).sum();
    if total == 0 {
        return;
    }
    let mut used = 0;
    let mut x = PAD;
    for (i, lang) in items.iter().take(3).enumerate() {
        let ink = c.language_color(i, color(lang));
        used += i32::from(lang.tenths);
        let end = PAD + (width * used + total / 2) / total;
        let gap = if used < total {
            5.min((end - x) / 4)
        } else {
            0
        };
        c.round(x, 235, end - x - gap, 20, 6, ink);
        x = end;

        let center = PAD + (2 * i as i32 + 1) * width / (2 * cols);
        let display = match lang.name.as_str() {
            "Jupyter Notebook" => "Jupyter",
            "Visual Basic .NET" => "VB.NET",
            "Objective-C++" => "Obj-C++",
            name => name,
        };
        let pct = lang.percentage();
        let pct_style = sans(36, LIGHT);
        let available = width / cols - 36 - pct_style.width(&pct);
        let label = if sans(38, ink).width(display) > available {
            sans(34, ink)
        } else {
            sans(38, ink)
        };
        let name = label.fit(display, available, false);
        let start = center - (label.width(&name) + 14 + pct_style.width(&pct)) / 2;
        let end = c.text(start, 317, label, &name);
        c.text(end + 14, 317, pct_style, &pct);
    }
    // Smaller languages share a neutral tail. Alt text retains every entry.
    if used < total {
        c.round(x, 235, PAD + width - x, 20, 6, GREY);
    }
}

pub(super) fn draw(stats: &Repository) -> Canvas {
    let height = if stats.languages.is_empty() { 234 } else { 388 };
    let mut c = Canvas::new(height, 0x66e0c3);
    metrics(&mut c, stats);
    if !stats.languages.is_empty() {
        distribution(&mut c, &stats.languages);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn strip_preserves_proportions_and_groups_only_the_tail() {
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
        let png = draw(&stats).png().unwrap();
        let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        // The widest painted scan line is the strip. Allow for the narrow
        // gaps between segments when checking each share of the total.
        let row = pixels
            .chunks_exact(WIDTH as usize)
            .max_by_key(|row| row.iter().filter(|&&p| p != BG).count())
            .unwrap();
        let mut widths = Vec::new();
        for segment in row.split(|&p| p == BG).filter(|s| !s.is_empty()) {
            widths.push(segment.len());
        }
        let total: usize = widths.iter().sum();
        assert_eq!(widths.len(), 4);
        for (width, percent) in widths.into_iter().zip([50, 25, 10, 15]) {
            assert!((100 * width).abs_diff(percent * total) < total);
        }
    }
}
