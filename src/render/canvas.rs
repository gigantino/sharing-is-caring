pub(super) use super::Layout;
use ab_glyph::{Font, FontRef, PxScale};
use std::{collections::HashMap, sync::OnceLock};

mod portraits;

pub const WIDTH: i32 = 1280;
pub const PAD: i32 = 52;

// Discord sizes one gallery image to 600 × 350 but crops it to the
// container's inner width (566 px). Taller cards already fit. Only the
// background, rules and line highlights should run into the cropped area.
impl Layout {
    pub fn right(self, height: i32) -> i32 {
        let visible = match self {
            Self::Full => WIDTH,
            Self::Gallery => (566 * height / 350).clamp(WIDTH * 566 / 600, WIDTH),
        };
        visible - PAD
    }
}

pub type Ink = u8;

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
const SWATCH: Ink = DIM - 15;
pub const RULE: Ink = 2;
const GLOW: Ink = 192;
pub const TINT: Ink = GLOW + 27;
pub const ART_WIDTH: i32 = 240;
pub const ART_HEIGHT: i32 = 208;
pub const MARK: i32 = 42;

fn mix(color: u32, n: u32, max: u32) -> [u8; 3] {
    [16u32, 8, 0].map(|shift| {
        let from = (0x10121bu32 >> shift) & 255;
        let to = (color >> shift) & 255;
        ((from * (max - n) + to * n + max / 2) / max) as u8
    })
}

fn palette(accent: u32) -> Vec<u8> {
    let mut palette = Vec::with_capacity(768);
    for color in [
        0xf6f7ff, 0xc3cae0, 0x929dbb, 0xff8292, 0xffc781, 0x70e2ae, 0x72dde4, 0x87baff, 0xc1a2ff,
        0xf69cd7, accent, 0x6a728d,
    ] {
        for level in 0..16 {
            palette.extend(mix(color, level, 15));
        }
    }
    for level in 0..32 {
        palette.extend(mix(accent, level, 128));
    }
    for level in 0..24 {
        palette.extend(mix(accent, 8 + level, 32));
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
            let width = bounds.width() as i32;
            let height = bounds.height() as i32;
            (mask.left, mask.top) = if style.face == Face::Icon {
                ((style.px - width) / 2, -height / 2)
            } else {
                (bounds.min.x as i32, bounds.min.y as i32)
            };
            mask.width = width as usize;
            mask.alpha.resize(mask.width * height as usize, 0);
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
    if (SWATCH..SWATCH + 7).contains(&ink) {
        return match alpha {
            0..=3 => bg,
            4..=11 => ink + 7,
            _ => ink,
        };
    }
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

pub struct Badge {
    pub left: i32,
    pub center: i32,
}

pub struct Canvas {
    pub height: i32,
    pub right: i32,
    pixels: Vec<u8>,
    palette: Vec<u8>,
    glyphs: HashMap<(Face, i32, char), Mask>,
}

impl Canvas {
    pub fn new(layout: Layout, height: i32, accent: u32) -> Self {
        Self {
            height,
            right: layout.right(height),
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

    pub fn badge(&mut self, label: &str, icon: Option<Icon>) -> Badge {
        let font = sans(32, ACCENT);
        let content = font.width(label) + if icon.is_some() { 50 } else { 0 };
        let width = (content + 60).max(184);
        let left = self.right - width;
        let center = left + width / 2;
        self.round(left, 39, width, 68, 34, TINT);
        let mut x = center - content / 2;
        if let Some(icon) = icon {
            self.icon(x, 73, 34, ACCENT, icon);
            x += 50;
        }
        self.text(x, 73, font, label);
        Badge { left, center }
    }

    pub fn illustration(&mut self, badge: &Badge, bottom: i32, compressed: &[u8]) {
        let left = badge.center - ART_WIDTH / 2;
        let top = (bottom + 107 - ART_HEIGHT) / 2;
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
            for (p, index) in row.iter_mut().take((WIDTH - left) as usize).zip(line) {
                *p = (*p).max(*index);
            }
        }
    }

    pub fn language(&mut self, x: i32, y: i32, name: &str) -> bool {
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
        self.mark::<{ (MARK * MARK) as usize }>(
            x,
            y,
            224,
            &ATLAS[..COLORS],
            &ATLAS[offset(index)..offset(index + 1)],
        );
        true
    }

    pub fn mark<const N: usize>(
        &mut self,
        x: i32,
        y: i32,
        first: usize,
        colors: &[u8],
        data: &[u8],
    ) {
        let side = N.isqrt() as i32;
        let mut pixels = [0; N];
        let written = miniz_oxide::inflate::decompress_slice_iter_to_slice(
            &mut pixels,
            std::iter::once(data),
            false,
            true,
        )
        .expect("embedded mark");
        assert_eq!(written, pixels.len());
        self.palette[first * 3..first * 3 + colors.len()].copy_from_slice(colors);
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
    }

    pub fn language_color(&mut self, i: usize, color: u32) -> Ink {
        let ink = usize::from(SWATCH) + i;
        self.palette[ink * 3..ink * 3 + 3].copy_from_slice(&color.to_be_bytes()[1..]);
        let edge = (ink + 7) * 3;
        self.palette[edge..edge + 3].copy_from_slice(&mix(color, 1, 2));
        ink as Ink
    }

    pub fn dot(&mut self, x: i32, y: i32, r: i32, ink: Ink) {
        self.round(x - r, y - r, 2 * r, 2 * r, r, ink);
    }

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

    pub fn text(&mut self, x: i32, cap_center_y: i32, style: Style, s: &str) -> i32 {
        let mut pen = x as f32;
        let baseline = if style.face == Face::Icon {
            cap_center_y
        } else {
            cap_center_y + (style.px * 36 + 50) / 100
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
                            shade(*p, style.ink, a)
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
    fn badges_and_artwork_share_a_center_in_the_visible_frame() {
        let art = std::fs::read_dir("src/render/art")
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "deflate"))
            .map(|path| std::fs::read(path).unwrap())
            .collect::<Vec<_>>();
        assert!(!art.is_empty());
        for (layout, height, visible) in [
            (Layout::Full, 586, 1280),
            (Layout::Gallery, 586, 1207),
            (Layout::Gallery, 760, 1229),
            (Layout::Gallery, 820, 1280),
        ] {
            let mut canvas = Canvas::new(layout, height, 0xffcb58);
            for (label, icon) in [("Model", None), ("Repository", Some(Icon::Repo))] {
                canvas.pixels.fill(BG);
                let badge = canvas.badge(label, icon);
                let row = canvas.pixels.chunks_exact(WIDTH as usize).nth(73).unwrap();
                let left = row.iter().position(|&p| p != BG).unwrap();
                let right = row.iter().rposition(|&p| p != BG).unwrap();
                assert_eq!(visible - right - 1, PAD as usize);
                for mask in &art {
                    canvas.pixels.fill(BG);
                    canvas.illustration(&badge, 400, mask);
                    let mut bounds = (WIDTH as usize, 0);
                    let mut vertical = (height as usize, 0);
                    for (y, row) in canvas.pixels.chunks_exact(WIDTH as usize).enumerate() {
                        if let Some(start) = row.iter().position(|&p| p != BG) {
                            vertical.0 = vertical.0.min(y);
                            vertical.1 = y;
                            bounds.0 = bounds.0.min(start);
                            bounds.1 = bounds.1.max(row.iter().rposition(|&p| p != BG).unwrap());
                        }
                    }
                    assert!(bounds.0 < bounds.1 && bounds.1 < visible);
                    assert!((bounds.0 + bounds.1).abs_diff(left + right) <= 2);
                    assert!(vertical.0 > 107 && vertical.1 < 400);
                    assert!((vertical.0 + vertical.1).abs_diff(107 + 400 - 1) <= 2);
                }
            }
        }
    }

    #[test]
    fn octicons_are_centered_within_their_allocated_square() {
        let mut canvas = Canvas::new(Layout::Full, 96, 0x66e0c3);
        for px in [31, 36, 45, 60] {
            for id in 0..=Icon::Draft as u32 {
                canvas.pixels.fill(BG);
                let symbol = char::from_u32(0xe000 + id).unwrap();
                canvas.text(
                    24,
                    48,
                    Style {
                        face: Face::Icon,
                        px,
                        ink: WHITE,
                    },
                    symbol.encode_utf8(&mut [0; 4]),
                );
                let mut x = (WIDTH, 0);
                let mut y = (96, 0);
                for (i, _) in canvas
                    .pixels
                    .iter()
                    .enumerate()
                    .filter(|(_, ink)| **ink != BG)
                {
                    let i = i as i32;
                    x = (x.0.min(i % WIDTH), x.1.max(i % WIDTH));
                    y = (y.0.min(i / WIDTH), y.1.max(i / WIDTH));
                }
                assert!(
                    (x.0 + x.1 + 1).abs_diff(48 + px) <= 2,
                    "icon {id} at {px}px, x {x:?}"
                );
                assert!(
                    (y.0 + y.1 + 1).abs_diff(96) <= 2,
                    "icon {id} at {px}px, y {y:?}"
                );
            }
        }
    }

    #[test]
    fn every_language_mark_is_visible() {
        let mut c = Canvas::new(Layout::Full, 100, 0x66e0c3);
        for name in include_str!("art/languages.txt").lines() {
            c.pixels.fill(BG);
            assert!(c.language(0, 50, name));
            let bright = c
                .pixels
                .iter()
                .filter(|&&ink| {
                    let i = ink as usize * 3;
                    c.palette[i..i + 3].iter().any(|&v| v > 128)
                })
                .count();
            assert!(bright > 40, "{name}: {bright} visible pixels");
        }
        assert!(!c.language(0, 50, "Not a language"));
    }

    #[test]
    fn rounded_badges_blend_into_the_background_without_a_dark_rim() {
        let mut canvas = Canvas::new(Layout::Full, 68, 0xb390ff);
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
