use super::Counts;

pub const CACHE_CONTROL: &str = "public, max-age=31536000, immutable";

// The URL is a snapshot, so fetching an image never triggers a provider lookup.
// The six slots follow the icon order in scripts/footer.svg. A dash means unknown.
#[derive(Debug, PartialEq)]
pub struct Footer([Option<u64>; 6]);

impl Footer {
    pub(super) fn new(counts: &Counts) -> Option<Self> {
        let values = [
            counts.likes,
            counts.replies,
            counts.reposts,
            counts.quotes,
            counts.bookmarks,
            counts.views,
        ];
        values.iter().any(Option::is_some).then_some(Self(values))
    }

    pub(super) fn url(&self, origin: &str) -> String {
        let fields = self
            .0
            .map(|n| n.map_or_else(|| "-".into(), |n| n.to_string()));
        format!("{origin}/stats/v1/{}.png", fields.join("."))
    }

    pub fn parse(file: &str) -> Option<Self> {
        let mut fields = file.strip_suffix(".png")?.split('.');
        let mut values = [None; 6];
        for value in &mut values {
            let field = fields.next()?;
            if field == "-" {
                continue;
            }
            if field.len() > 20
                || field.starts_with('+')
                || (field.len() > 1 && field.starts_with('0'))
            {
                return None;
            }
            *value = Some(field.parse().ok()?);
        }
        (fields.next().is_none() && values.iter().any(Option::is_some)).then_some(Self(values))
    }

    pub fn png(&self) -> Result<Vec<u8>, png::EncodingError> {
        let mut entries: Vec<_> = self
            .0
            .iter()
            .enumerate()
            .filter_map(|(i, value)| value.map(|n| Entry::new(i, n)))
            .collect();
        // Keep the text at phone size. Wrap unusually wide sets of counts.
        let content: usize = entries.iter().map(|e| e.width).sum();
        let needed = content + (entries.len() - 1) * 18 + 48;
        let wrap = needed > 648;
        let (width, height) = if wrap {
            (576, 120)
        } else {
            (needed.max(576), 68)
        };
        let mut pixels = vec![15; width * height];
        for y in 0..18 {
            for x in 0..18 {
                let alpha = tile(23)[y * TILE + x] >> 4;
                for row in [y, height - 1 - y] {
                    pixels[row * width + x] = alpha;
                    pixels[(row + 1) * width - 1 - x] = alpha;
                }
            }
        }
        if wrap {
            let mid = entries.len().div_ceil(2);
            let (top, bottom) = entries.split_at_mut(mid);
            for (a, b) in top.iter_mut().zip(bottom.iter_mut()) {
                a.width = a.width.max(b.width);
                b.width = a.width;
            }
            row(&mut pixels, width, top, 16);
            row(&mut pixels, width, bottom, 68);
        } else {
            row(&mut pixels, width, &entries, 16);
        }
        encode(&pixels, width, height)
    }
}

const TILE: usize = 36;
const GLYPHS: &[u8] = b"0123456789.KMBTQE";
const ADVANCE: [usize; 17] = [
    17, 11, 16, 17, 17, 17, 17, 15, 17, 17, 7, 18, 24, 18, 17, 21, 17,
];

// Rasterized once at 2x so the Worker needs neither SVG rendering nor font loading.
fn tile(i: usize) -> &'static [u8] {
    const MASKS: &[u8; 24 * TILE * TILE] = include_bytes!("footer.alpha");
    &MASKS[i * TILE * TILE..(i + 1) * TILE * TILE]
}

struct Entry {
    icon: usize,
    digits: Vec<usize>,
    width: usize,
}

impl Entry {
    fn new(icon: usize, n: u64) -> Self {
        let digits: Vec<_> = compact(n)
            .bytes()
            .map(|c| GLYPHS.iter().position(|&b| b == c).unwrap())
            .collect();
        let width = 42 + digits.iter().map(|&i| ADVANCE[i]).sum::<usize>();
        Self {
            icon,
            digits,
            width,
        }
    }
}

fn row(pixels: &mut [u8], width: usize, entries: &[Entry], y: usize) {
    let space = width - entries.iter().map(|e| e.width).sum::<usize>();
    let gaps = entries.len() - 1;
    let gap = ((space - 48) / gaps.max(1)).min(100);
    let mut x = (space - gaps * gap) / 2;
    for entry in entries {
        let draw = |pixels: &mut [u8], index, x: usize| {
            for (dy, line) in tile(index).chunks_exact(TILE).enumerate() {
                let start = (y + dy) * width + x;
                for (dx, &alpha) in line.iter().enumerate() {
                    if alpha >= 16 {
                        pixels[start + dx] = ((entry.icon + 1) * 16) as u8 + (alpha >> 4);
                    }
                }
            }
        };
        draw(pixels, entry.icon, x);
        let mut pen = x + 42;
        for &digit in &entry.digits {
            draw(pixels, 6 + digit, pen);
            pen += ADVANCE[digit];
        }
        x += entry.width + gap;
    }
}

fn encode(pixels: &[u8], width: usize, height: usize) -> Result<Vec<u8>, png::EncodingError> {
    // Six ink colours with 16 antialiasing levels each, plus the rounded background.
    let background = [23, 24, 31];
    let mut palette = background.repeat(16);
    for ink in [
        [255, 115, 155],
        [112, 184, 255],
        [77, 217, 170],
        [189, 166, 255],
        [244, 190, 105],
        [171, 195, 226],
    ] {
        for step in 0..16 {
            for (bg, fg) in background.into_iter().zip(ink) {
                palette.push(((bg as u16 * (15 - step) + fg * step + 7) / 15) as u8);
            }
        }
    }
    let mut output = Vec::new();
    let mut encoder = png::Encoder::new(&mut output, width as u32, height as u32);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_palette(palette);
    encoder.set_trns((0..16).map(|a| a * 16).collect::<Vec<_>>());
    encoder.set_deflate_compression(png::DeflateCompression::Level(3));
    encoder.set_filter(png::Filter::NoFilter);
    encoder.write_header()?.write_image_data(pixels)?;
    Ok(output)
}

pub(super) fn compact(n: u64) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn only_six_canonical_counts_can_generate_an_image() {
        let counts = Counts {
            likes: Some(0),
            views: Some(u64::MAX),
            ..Counts::default()
        };
        let footer = Footer::new(&counts).unwrap();
        let url = footer.url("https://s.test");
        assert_eq!(
            url,
            "https://s.test/stats/v1/0.-.-.-.-.18446744073709551615.png"
        );
        assert_eq!(Footer::parse(url.rsplit('/').next().unwrap()), Some(footer));
        assert!(Footer::new(&Counts::default()).is_none());
        for file in [
            "-.-.-.-.-.-.png",
            "1.2.3.4.5.png",
            "1.2.3.4.5.6.7.png",
            "1.2.3.4.5.6.jpg",
            "1.2.3.4.5..png",
            "1.2.3.4.5.+6.png",
            "1.2.3.4.5.06.png",
            "1.2.3.4.5.18446744073709551616.png",
        ] {
            assert!(Footer::parse(file).is_none(), "{file}");
        }
    }

    #[test]
    fn missing_metrics_leave_no_icons_and_zero_keeps_its_colour() {
        let image = Footer::parse("0.15.-.-.-.4100.png").unwrap().png().unwrap();
        let mut reader = png::Decoder::new(Cursor::new(image)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        assert_eq!((frame.width, frame.height), (576, 68));
        assert_eq!(frame.color_type, png::ColorType::Indexed);
        let mut inks = [false; 7];
        for index in pixels {
            inks[index as usize / 16] = true;
        }
        assert_eq!(inks, [true, true, true, false, false, false, true]);
    }

    #[test]
    fn compact_counts_wrap_only_when_needed() {
        assert_eq!(compact(999_999), "1M");
        assert_eq!(compact(u64::MAX), "18.4E");
        for (n, height) in [(7, 68), (888_800_000, 120), (u64::MAX, 120)] {
            let bytes = Footer([Some(n); 6]).png().unwrap();
            let reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
            assert_eq!(reader.info().height, height);
        }
        let current = Footer::parse("263.15.10.5.71.11647.png")
            .unwrap()
            .png()
            .unwrap();
        let reader = png::Decoder::new(Cursor::new(current)).read_info().unwrap();
        assert_eq!(reader.info().height, 68);
    }
}
