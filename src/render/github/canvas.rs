//! Small indexed canvas for unfurls. One byte per pixel, including glyph edges.
//! Fonts and glyph masks are local. Only a requested PNG allocates a canvas.
use ab_glyph::{Font, FontRef, PxScale};
use std::{collections::HashMap, sync::OnceLock};

pub const WIDTH: i32 = 1280;
pub type Ink = u8;

// A ramp of 16 coverage levels per ink keeps antialiasing in the PNG palette.
pub const BG: Ink = 0;
pub const WHITE: Ink = 15;
pub const LIGHT: Ink = 31;
pub const GREY: Ink = 47;
pub const RED: Ink = 63;
pub const GOLD: Ink = 79;
pub const GREEN: Ink = 95;
pub const CYAN: Ink = 111;
pub const BLUE: Ink = 127;
pub const PURPLE: Ink = 143;
pub const PINK: Ink = 159;
pub const ACCENT: Ink = 175;
pub const DIM: Ink = 191;
pub const RULE: Ink = 2;
const GLOW: Ink = 192;
pub const TINT: Ink = GLOW + 27;
pub const ART_WIDTH: i32 = 360;
pub const ART_HEIGHT: i32 = 216;
pub const MARK: i32 = 42;

fn palette(accent: u32) -> Vec<u8> {
    let mut palette = Vec::with_capacity(768);
    let mut mix = |color: u32, n: u32, max: u32| {
        for shift in [16u32, 8, 0] {
            let from = (0x10121bu32 >> shift) & 255;
            let to = (color >> shift) & 255;
            palette.push(((from * (max - n) + to * n + max / 2) / max) as u8);
        }
    };
    for color in [
        0xf6f7ff, 0xc3cae0, 0x929dbb, 0xff8292, 0xffc781, 0x70e2ae, 0x72dde4, 0x87baff, 0xc1a2ff,
        0xf69cd7, accent, 0x6a728d,
    ] {
        for level in 0..16 {
            mix(color, level, 15);
        }
    }
    // Spend half the remaining palette on the dark end of the ramp so
    // subtle gradients stay smooth. The last eight entries are highlights.
    for level in 0..32 {
        mix(accent, level, 128);
    }
    for level in 0..24 {
        mix(accent, 8 + level, 32);
    }
    for level in 0..8 {
        for shift in [16u32, 8, 0] {
            let from = (accent >> shift) & 255;
            palette.push((from + (255 - from) * level / 10) as u8);
        }
    }
    palette
}

#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Icon {
    Github,
    Branch,
    CodeFile,
    Merge,
    Pull,
    Issue,
    Completed,
    Commit,
    Compare,
    Comment,
    Star,
    Fork,
    Repo,
    Tag,
    Person,
    Folder,
    File,
    Diff,
    Discussion,
    Code,
    People,
    ArrowLeft,
    Approved,
    Closed,
    Draft,
    License,
    Eye,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Face {
    Sans,
    Mono,
    Icon,
}

impl Face {
    fn font(self) -> &'static FontRef<'static> {
        static FONTS: OnceLock<[FontRef<'static>; 3]> = OnceLock::new();
        &FONTS.get_or_init(|| {
            [
                include_bytes!("fonts/Inter.ttf").as_slice(),
                include_bytes!("fonts/JetBrainsMono.ttf").as_slice(),
                include_bytes!("fonts/Octicons.ttf").as_slice(),
            ]
            .map(|bytes| FontRef::try_from_slice(bytes).expect("embedded font"))
        })[self as usize]
    }
}

#[derive(Clone, Copy)]
pub struct Style {
    face: Face,
    pub px: i32,
    pub ink: Ink,
}

pub fn sans(px: i32, ink: Ink) -> Style {
    Style {
        face: Face::Sans,
        px,
        ink,
    }
}
pub fn mono(px: i32, ink: Ink) -> Style {
    Style {
        face: Face::Mono,
        px,
        ink,
    }
}

impl Style {
    fn scale(self) -> f32 {
        self.px as f32 / self.face.font().units_per_em().unwrap()
    }

    pub fn width(self, s: &str) -> i32 {
        if self.face == Face::Mono {
            return self.cell() * s.chars().count() as i32;
        }
        let font = self.face.font();
        let width: f32 = s
            .chars()
            .map(|c| font.h_advance_unscaled(font.glyph_id(c)))
            .sum();
        (width * self.scale()).round() as i32
    }

    pub fn cell(self) -> i32 {
        (self.px * 3 + 2) / 5
    }

    pub fn supports(self, s: &str) -> bool {
        s.chars().all(|c| {
            c.is_ascii_graphic()
                || matches!(c, ' ' | '\n' | '\t')
                || self.face.font().glyph_id(c).0 != 0
        })
    }

    pub fn fit(self, s: &str, width: i32, keep_end: bool) -> String {
        if self.width(s) <= width {
            return s.to_owned();
        }
        let mut room = width - self.width("…");
        let mut cut = |c: &char| {
            room -= self.width(c.encode_utf8(&mut [0; 4]));
            room >= 0
        };
        if keep_end {
            let chars: Vec<_> = s.chars().rev().take_while(&mut cut).collect();
            format!("…{}", chars.into_iter().rev().collect::<String>())
        } else {
            let prefix: String = s.chars().take_while(cut).collect();
            format!("{prefix}…")
        }
    }
}

struct Mask {
    left: i32,
    top: i32,
    advance: f32,
    width: usize,
    alpha: Vec<u8>,
}

impl Mask {
    fn new(style: Style, c: char) -> Self {
        let font = style.face.font();
        let id = font.glyph_id(c);
        let scale = style.scale();
        let advance = if style.face == Face::Mono {
            style.cell() as f32
        } else {
            font.h_advance_unscaled(id) * scale
        };
        let mut mask = Self {
            left: 0,
            top: 0,
            advance,
            width: 0,
            alpha: vec![],
        };
        let size = PxScale::from(font.height_unscaled() * scale);
        if let Some(outline) = font.outline_glyph(id.with_scale(size)) {
            let bounds = outline.px_bounds();
            mask.left = bounds.min.x as i32;
            mask.top = bounds.min.y as i32;
            mask.width = bounds.width() as usize;
            mask.alpha.resize(mask.width * bounds.height() as usize, 0);
            outline.draw(|x, y, a| {
                mask.alpha[y as usize * mask.width + x as usize] = (a * 15. + 0.5).min(15.) as u8;
            });
        }
        mask
    }
}

fn shade(bg: Ink, ink: Ink, alpha: u8) -> Ink {
    if alpha == 15 {
        return ink;
    }
    // The badge and the background share the fine-grained accent ramp.
    // Interpolate on that ramp to avoid a dark seam around the badge.
    if ink >= GLOW && bg >= GLOW {
        let a = u16::from(alpha);
        return ((u16::from(ink) * a + u16::from(bg) * (15 - a) + 7) / 15) as Ink;
    }
    let base = ink & 0xf0;
    let under = if bg & 0xf0 == base {
        bg - base
    } else if bg >= GLOW {
        (bg - GLOW + 4) / 8
    } else {
        0
    };
    base + ((ink - base) * alpha + under * (15 - alpha) + 7) / 15
}

pub struct Canvas {
    pub height: i32,
    pixels: Vec<u8>,
    palette: Vec<u8>,
    glyphs: HashMap<(Face, i32, char), Mask>,
}

impl Canvas {
    pub fn new(height: i32, accent: u32) -> Self {
        Self {
            height,
            pixels: vec![BG; (WIDTH * height) as usize],
            palette: palette(accent),
            glyphs: HashMap::new(),
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, ink: Ink) {
        let left = x.max(0);
        let right = (x + w).min(WIDTH);
        if left >= right {
            return;
        }
        for y in y.max(0)..(y + h).min(self.height) {
            self.pixels[(y * WIDTH + left) as usize..(y * WIDTH + right) as usize].fill(ink);
        }
    }

    pub fn round(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, color: Ink) {
        let r = r.min(w / 2).min(h / 2);
        self.rect(x, y + r, w, h - 2 * r, color);
        self.rect(x + r, y, w - 2 * r, r, color);
        self.rect(x + r, y + h - r, w - 2 * r, r, color);
        for i in 0..r {
            let dy = (r - i) as f32 - 0.5;
            for j in (0..r).rev() {
                let dx = (r - j) as f32 - 0.5;
                let coverage = (r as f32 + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
                let a = (coverage * 15.).round() as u8;
                if a == 0 {
                    break;
                }
                for row in [y + i, y + h - 1 - i] {
                    for col in [x + j, x + w - 1 - j] {
                        if (0..WIDTH).contains(&col) && (0..self.height).contains(&row) {
                            let p = &mut self.pixels[(row * WIDTH + col) as usize];
                            *p = shade(*p, color, a);
                        }
                    }
                }
            }
        }
    }

    pub fn illustration(&mut self, left: i32, top: i32, compressed: &[u8]) {
        // These are precomputed palette indices, independent of the card's accent.
        let mut mask = vec![0; (ART_WIDTH * ART_HEIGHT) as usize];
        let size = miniz_oxide::inflate::decompress_slice_iter_to_slice(
            &mut mask,
            std::iter::once(compressed),
            false,
            true,
        )
        .expect("embedded illustration");
        debug_assert_eq!(size, mask.len());
        let start = (top * WIDTH + left) as usize;
        for (row, line) in self.pixels[start..]
            .chunks_mut(WIDTH as usize)
            .zip(mask.chunks_exact(ART_WIDTH as usize))
        {
            for (p, index) in row.iter_mut().zip(line) {
                *p = (*p).max(*index);
            }
        }
    }

    // Code and repository cards have no illustration. Reuse its high palette
    // indices for the marks (224..248) and the language bar (248..256).
    pub fn language(&mut self, x: i32, y: i32, name: &str) -> bool {
        self.mark(x, y, name, false)
    }

    pub fn central_mark(&mut self, x: i32, y: i32, name: &str) -> bool {
        self.mark(x - 48, y, name, true)
    }

    fn mark(&mut self, x: i32, y: i32, name: &str, large: bool) -> bool {
        const COLORS: usize = 24 * 3;
        const NAMES: &str = include_str!("art/languages.txt");
        const ATLAS: &[u8] = include_bytes!("art/languages.bin");
        let Some(index) = NAMES.lines().position(|label| label == name) else {
            return false;
        };
        let offset = |index: usize| {
            let at = COLORS + index * 4;
            u32::from_le_bytes(ATLAS[at..at + 4].try_into().unwrap()) as usize
        };
        let tile = index * 2 + usize::from(large);
        let side = if large { 96 } else { MARK };
        let mut pixels = vec![0; (side * side) as usize];
        let written = miniz_oxide::inflate::decompress_slice_iter_to_slice(
            &mut pixels,
            std::iter::once(&ATLAS[offset(tile)..offset(tile + 1)]),
            false,
            true,
        )
        .expect("embedded language mark");
        assert_eq!(written, pixels.len());
        self.palette[224 * 3..248 * 3].copy_from_slice(&ATLAS[..COLORS]);
        let start = ((y - side / 2) * WIDTH + x) as usize;
        for (row, line) in self.pixels[start..]
            .chunks_mut(WIDTH as usize)
            .zip(pixels.chunks_exact(side as usize))
        {
            for (p, &index) in row.iter_mut().zip(line) {
                if index != BG {
                    *p = index;
                }
            }
        }
        true
    }

    pub fn language_color(&mut self, i: usize, color: u32) -> Ink {
        let ink = 248 + i;
        self.palette[ink * 3..ink * 3 + 3].copy_from_slice(&color.to_be_bytes()[1..]);
        ink as Ink
    }

    // Arbitrary language colours each have a single palette entry. Use
    // the nearest existing colour ramp only for partially covered pixels.
    fn ramp(&self, ink: Ink) -> Ink {
        if ink < 248 {
            return ink;
        }
        let color = |i: Ink| &self.palette[i as usize * 3..][..3];
        (0..12)
            .map(|i| i * 16 + 15)
            .min_by_key(|i| {
                color(*i)
                    .iter()
                    .zip(color(ink))
                    .map(|(&a, &b)| (i32::from(a) - i32::from(b)).pow(2))
                    .sum::<i32>()
            })
            .unwrap()
    }

    pub fn ring(&mut self, cx: i32, cy: i32, radius: i32, slices: &[(u16, Ink)]) {
        // Clockwise from the top. Project onto a diamond so comparisons
        // inside the ring need no per-pixel trigonometry.
        fn turn(x: f32, y: f32) -> f32 {
            let v = x / (x.abs() + y.abs());
            if y >= 0. {
                2. - v
            } else if x < 0. {
                4. + v
            } else {
                v
            }
        }
        let total: u16 = slices.iter().map(|(n, _)| n).sum();
        let mut before = 0;
        let mut spans = Vec::new();
        let outer = radius as f32;
        let inner = outer - 33.;
        let tau = std::f32::consts::TAU;
        for &(n, ink) in slices {
            if n == 0 {
                continue;
            }
            before += n;
            let (dx, dy) = (tau * f32::from(before) / f32::from(total)).sin_cos();
            let end = if before == total { 4. } else { turn(dx, -dy) };
            let gap = (tau * inner * f32::from(n) / f32::from(total) * 0.18).min(2.);
            spans.push((end, ink, self.ramp(ink), dx, -dy, gap));
        }
        for py in -radius..radius {
            let y = py as f32 + 0.5;
            for px in -radius..radius {
                let x = px as f32 + 0.5;
                let d2 = x * x + y * y;
                if d2 > (outer + 0.5).powi(2) || d2 < (inner - 0.5).powi(2) {
                    continue;
                }
                let d = d2.sqrt();
                let mut coverage = (outer - d).min(d - inner) + 0.5;
                let angle = turn(x, y);
                let Some(i) = spans.iter().position(|span| angle < span.0) else {
                    continue;
                };
                let (_, ink, ramp, _, _, gap) = spans[i];
                if spans.len() > 1 {
                    for &(_, _, _, dx, dy, _) in [
                        &spans[i],
                        &spans[if i == 0 { spans.len() - 1 } else { i - 1 }],
                    ] {
                        if x * dx + y * dy > 0. {
                            coverage = coverage.min((x * dy - y * dx).abs() + 0.5 - gap);
                        }
                    }
                }
                if coverage > 0. {
                    let p = &mut self.pixels[((cy + py) * WIDTH + cx + px) as usize];
                    *p = if coverage >= 1. {
                        ink
                    } else {
                        shade(*p, ramp, (coverage * 15.).round() as u8)
                    };
                }
            }
        }
    }

    pub fn dot(&mut self, x: i32, y: i32, r: i32, ink: Ink) {
        self.round(x - r, y - r, 2 * r, 2 * r, r, ink);
    }

    // The upper right carries the accent. A narrow, quadratic falloff keeps
    // the left side quiet behind the title and compresses well without filters.
    pub fn glow(&mut self, width: i32, height: i32) {
        for y in 0..height {
            let row = (y * WIDTH + WIDTH - width) as usize;
            let k = 31 * (height - y) * (height - y) / height / height;
            for (x, p) in self.pixels[row..row + width as usize]
                .iter_mut()
                .enumerate()
            {
                *p = GLOW + (k * x as i32 / width) as u8;
            }
        }
    }

    pub fn icon(&mut self, x: i32, y: i32, px: i32, ink: Ink, icon: Icon) {
        let c = char::from_u32(0xe000 + icon as u32).unwrap();
        self.text(
            x,
            y,
            Style {
                face: Face::Icon,
                px,
                ink,
            },
            c.encode_utf8(&mut [0; 4]),
        );
    }

    // y is the centre of a line of capitals. Rasterise each glyph only once,
    // reusing its coverage mask for every token colour and line.
    pub fn text(&mut self, x: i32, y: i32, style: Style, s: &str) -> i32 {
        let mut pen = x as f32;
        let ramp = self.ramp(style.ink);
        let baseline = y + if style.face == Face::Icon {
            style.px / 2
        } else {
            (style.px * 36 + 50) / 100
        };
        for c in s.chars() {
            let mask = self
                .glyphs
                .entry((style.face, style.px, c))
                .or_insert_with(|| Mask::new(style, c));
            let x = pen.round() as i32 + mask.left;
            let y = baseline + mask.top;
            pen += mask.advance;
            if mask.width == 0 || x < 0 || x + mask.width as i32 > WIDTH {
                continue;
            }
            for (i, line) in mask.alpha.chunks_exact(mask.width).enumerate() {
                let row = y + i as i32;
                if !(0..self.height).contains(&row) {
                    continue;
                }
                let offset = (row * WIDTH + x) as usize;
                for (p, &a) in self.pixels[offset..offset + line.len()]
                    .iter_mut()
                    .zip(line)
                {
                    if a > 0 {
                        *p = if a == 15 {
                            style.ink
                        } else {
                            shade(*p, ramp, a)
                        };
                    }
                }
            }
        }
        pen.round() as i32
    }

    pub fn png(self) -> Option<Vec<u8>> {
        let mut output = Vec::with_capacity(64 * 1024);
        let mut encoder = png::Encoder::new(&mut output, WIDTH as u32, self.height as u32);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_palette(self.palette);
        encoder.set_deflate_compression(png::DeflateCompression::Level(1));
        encoder.set_filter(png::Filter::NoFilter);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&self.pixels).ok()?;
        writer.finish().ok()?;
        Some(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_starts_at_noon_and_runs_clockwise_without_filling_the_hole() {
        let mut c = Canvas::new(360, 0x66e0c3);
        let first = c.language_color(0, 0xdea584);
        let rest = c.language_color(1, 0x3278c6);
        c.ring(180, 180, 140, &[(250, first), (0, GREY), (750, rest)]);
        let at = |x: usize, y: usize| c.pixels[y * WIDTH as usize + x];
        assert_eq!(at(180, 180), BG);
        assert_eq!(at(269, 91), first);
        assert_eq!(at(91, 91), rest);
        assert_eq!(at(269, 269), rest);
        let area = |ink| c.pixels.iter().filter(|&&p| p == ink).count() as f32;
        assert!((area(rest) / area(first) - 3.).abs() < 0.1);
    }

    #[test]
    fn every_language_mark_is_visible_at_both_sizes() {
        let mut c = Canvas::new(100, 0x66e0c3);
        for name in include_str!("art/languages.txt").lines() {
            for large in [false, true] {
                c.pixels.fill(BG);
                assert!(c.mark(0, 50, name, large));
                let bright = c
                    .pixels
                    .iter()
                    .filter(|&&ink| {
                        let i = ink as usize * 3;
                        c.palette[i..i + 3].iter().any(|&v| v > 128)
                    })
                    .count();
                assert!(
                    bright > if large { 200 } else { 40 },
                    "{name}: {bright} visible pixels"
                );
            }
        }
        assert!(!c.language(0, 50, "Not a language"));
    }

    #[test]
    fn rounded_badges_blend_into_the_background_without_a_dark_rim() {
        let mut canvas = Canvas::new(68, 0xb390ff);
        let background = GLOW + 13;
        canvas.pixels.fill(background);
        canvas.round(0, 0, 216, 68, 34, TINT);
        let mut blended = 0;
        for row in canvas.pixels.chunks_exact(WIDTH as usize) {
            let badge = &row[..216];
            assert!(badge.iter().eq(badge.iter().rev()));
            assert!(badge.iter().all(|p| (background..=TINT).contains(p)));
            blended += badge
                .iter()
                .filter(|&&p| p > background && p < TINT)
                .count();
        }
        assert!(blended > 50);
    }
}
