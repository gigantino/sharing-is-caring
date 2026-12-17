use super::super::canvas::*;
use super::{Details, PAD, Preview, right_edge};
use crate::{
    providers::github::{Language, Metric, Repository},
    render::compact,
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

fn footer(c: &mut Canvas, name: &str, stats: &Repository) {
    let y = c.height - 54;
    let mut right = right_edge(c.height);
    c.rect(0, c.height - 106, WIDTH, 2, RULE);
    let room = (sans(32, WHITE).width(name) + 70).clamp(300, 820);
    for (text, label, mark) in [
        (stats.branch.as_deref(), mono(30, LIGHT), Icon::Branch),
        (stats.license.as_deref(), sans(30, LIGHT), Icon::License),
    ] {
        if let Some(text) = text.filter(|s| label.supports(s)) {
            let text = label.fit(
                text,
                if matches!(mark, Icon::License) {
                    428
                } else {
                    250
                },
                true,
            );
            let x = right - label.width(&text);
            if x - 96 < PAD + room {
                continue;
            }
            c.text(x, y, label, &text);
            c.icon(x - 48, y, 34, GREY, mark);
            right = x - 100;
        }
    }
    super::repo(c, name, y, right - PAD);
}

fn metrics(c: &mut Canvas, stats: &Repository, right: i32) {
    let count = stats.metrics().count();
    let cols = if count == 4 { 2 } else { count.min(3) as i32 };
    let width = right - PAD;
    for (i, (metric, n)) in stats.metrics().enumerate() {
        let (icon, ink) = match metric {
            Metric::Stars => (Icon::Star, GOLD),
            Metric::Forks => (Icon::Fork, BLUE),
            Metric::Contributors | Metric::Authors => (Icon::People, PURPLE),
            Metric::Commits => (Icon::Commit, CYAN),
            Metric::Issues => (Icon::Issue, GREEN),
            Metric::Pulls => (Icon::Pull, PINK),
            Metric::Watchers => (Icon::Eye, GREEN),
            Metric::Tags => (Icon::Tag, PINK),
        };
        let y = if count <= 3 {
            if stats.languages.is_empty() { 88 } else { 170 }
        } else {
            100 + (i as i32 / cols) * 158
        };
        let x = PAD + (i as i32 % cols) * width / cols;
        c.icon(x, y, 44, ink, icon);
        let value = if metric.capped(n) {
            "5K+".into()
        } else if (1000..10000).contains(&n) {
            format!("{},{:03}", n / 1000, n % 1000)
        } else {
            compact(n)
        };
        let px = if sans(55, WHITE).width(&value) + 78 > width / cols {
            46
        } else {
            55
        };
        c.text(x + 60, y, sans(px, WHITE), &value);
        c.text(x, y + 64, sans(36, LIGHT), metric.label(n));
    }
}

fn distribution(c: &mut Canvas, items: &[Language], center: i32) {
    let width = right_edge(c.height) - PAD;
    // Keep at most two rows of three labels at chat size. The native
    // description still lists every language GitHub reports.
    let mut other = Language {
        name: "Other".into(),
        tenths: 0,
        color: 0,
    };
    let mut langs: Vec<_> = items.iter().collect();
    if langs.len() > 6 {
        other.tenths = langs.drain(5..).map(|l| l.tenths).sum();
        langs.push(&other);
    }
    let slices: Vec<_> = langs
        .iter()
        .enumerate()
        .map(|(i, l)| (l.tenths, c.language_color(i, color(l))))
        .collect();
    c.ring(center, 203, 143, &slices);
    let y = if items.len() == 1 { 159 } else { 203 };
    if !c.central_mark(center, y, &items[0].name) {
        c.icon(center - 46, y, 92, ACCENT, Icon::Code);
    }
    if let [only] = items {
        let label = sans(29, WHITE);
        let name = label.fit(&only.name, 178, false);
        c.text(center - label.width(&name) / 2, 235, label, &name);
        let value = only.percentage();
        let style = sans(30, ACCENT);
        c.text(center - style.width(&value) / 2, 273, style, &value);
        return;
    }
    c.rect(PAD, 398, width, 2, RULE);
    let cols = if langs.len() == 4 {
        2
    } else {
        langs.len().min(3) as i32
    };
    let label = sans(34, LIGHT);
    for (i, lang) in langs.iter().enumerate() {
        let x = PAD + (i as i32 % cols) * (width + 30) / cols;
        let y = 468 + (i as i32 / cols) * 76;
        let ink = slices[i].1;
        if !c.language(x, y, &lang.name) {
            if lang.name == "Other" {
                for n in 0..3 {
                    c.dot(x + 6 + n * 15, y, 5, GREY);
                }
            } else {
                c.icon(x, y, MARK, ink, Icon::Code);
            }
        }
        let pct = lang.percentage();
        let pct_style = sans(32, ink);
        let available = (width + 30) / cols - 96 - pct_style.width(&pct);
        let label = if label.width(&lang.name) > available {
            sans(30, LIGHT)
        } else {
            label
        };
        let display = match lang.name.as_str() {
            "Jupyter Notebook" => "Jupyter",
            "Visual Basic .NET" => "VB.NET",
            name => name,
        };
        let name = label.fit(display, available, false);
        let end = c.text(x + 58, y, label, &name);
        c.text(end + 16, y, pct_style, &pct);
    }
}

pub(super) fn draw(post: &Preview, details: &Details, stats: &Repository) -> Canvas {
    let height = match stats.languages.len() {
        0 if stats.metrics().count() <= 3 => 346,
        0 | 1 => 506,
        2..=3 => 640,
        _ => 716,
    };
    let mut c = Canvas::new(height, accent(details));
    c.glow(740, 330);
    footer(&mut c, &post.title, stats);
    let right = right_edge(height);
    if !stats.languages.is_empty() {
        distribution(&mut c, &stats.languages, right - 143);
        metrics(&mut c, stats, right - 302);
    } else if let [primary] = details.facts.as_slice()
        && c.central_mark(right - 143, (height - 106) / 2 - 30, primary)
    {
        // A primary language alone doesn't tell us its percentage.
        let label = sans(32, LIGHT);
        c.text(
            right - 143 - label.width(primary) / 2,
            (height - 106) / 2 + 54,
            label,
            primary,
        );
        metrics(&mut c, stats, right - 302);
    } else {
        let left = right - ART_WIDTH + 32;
        c.illustration(
            left,
            (height - 106 - ART_HEIGHT) / 2,
            include_bytes!("../art/repo.deflate"),
        );
        metrics(&mut c, stats, left + 24);
    }
    c
}
