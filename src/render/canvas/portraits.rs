use super::{ACCENT, BG, Canvas, GREY, Ink, WIDTH};
use crate::providers::github::AVATAR_SIZE as SIZE;
use std::io::Cursor;
use zune_jpeg::{
    JpegDecoder,
    zune_core::{bytestream::ZCursor, options::DecoderOptions},
};

fn decode(data: &[u8]) -> Option<Vec<u8>> {
    if data.starts_with(&[0xff, 0xd8]) {
        let options = DecoderOptions::new_safe()
            .set_max_width(SIZE)
            .set_max_height(SIZE)
            .jpeg_set_max_scans(20);
        let mut reader = JpegDecoder::new_with_options(ZCursor::new(data), options);
        reader.decode_headers().ok()?;
        if reader.dimensions()? != (SIZE, SIZE) || reader.output_buffer_size()? != SIZE * SIZE * 3 {
            return None;
        }
        let mut rgb = vec![0; SIZE * SIZE * 3];
        reader.decode_into(&mut rgb).ok()?;
        return Some(rgb);
    }
    let mut decoder =
        png::Decoder::new_with_limits(Cursor::new(data), png::Limits { bytes: 256 * 1024 });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let info = decoder.read_header_info().ok()?;
    if info.size() != (SIZE as u32, SIZE as u32) {
        return None;
    }
    let mut reader = decoder.read_info().ok()?;
    let mut bytes = vec![0; SIZE * SIZE * 4];
    let frame = reader.next_frame(&mut bytes).ok()?;
    if frame.width != SIZE as u32 || frame.height != SIZE as u32 {
        return None;
    }
    let mut rgb = Vec::with_capacity(SIZE * SIZE * 3);
    for p in bytes[..frame.buffer_size()].chunks_exact(frame.color_type.samples()) {
        let (color, alpha) = match *p {
            [r, g, b] => ([r, g, b], 255),
            [r, g, b, a] => ([r, g, b], a),
            [v] => ([v; 3], 255),
            [v, a] => ([v; 3], a),
            _ => return None,
        };
        for (c, bg) in color.into_iter().zip([16, 18, 27]) {
            rgb.push(((u32::from(c) * u32::from(alpha) + bg * u32::from(255 - alpha)) / 255) as u8);
        }
    }
    Some(rgb)
}

#[derive(Default, Clone, Copy)]
struct Bin {
    key: usize,
    count: u32,
    sum: [u32; 3],
}

fn key(p: &[u8]) -> usize {
    (usize::from(p[0] >> 4) << 8) | (usize::from(p[1] >> 4) << 4) | usize::from(p[2] >> 4)
}

fn partition(bins: &mut [Bin], colors: &mut [u8], start: Ink, inks: &mut [Ink]) {
    if colors.len() == 3 || bins.len() == 1 {
        let mut count = 0;
        let mut total = [0; 3];
        for b in bins {
            inks[b.key] = start;
            count += b.count;
            for (dst, component) in total.iter_mut().zip(b.sum) {
                *dst += component;
            }
        }
        for (p, sum) in colors.iter_mut().zip(total) {
            *p = (sum / count) as u8;
        }
        return;
    }
    let shift = [8, 4, 0]
        .into_iter()
        .max_by_key(|shift| {
            let (mut lo, mut hi) = (15, 0);
            for b in bins.iter() {
                let v = (b.key >> shift) & 15;
                lo = lo.min(v);
                hi = hi.max(v);
            }
            hi - lo
        })
        .unwrap();
    let half = bins.len() / 2;
    bins.select_nth_unstable_by_key(half, |b| (b.key >> shift) & 15);
    let (a, b) = bins.split_at_mut(half);
    let n = colors.len() / 6;
    let (first, rest) = colors.split_at_mut(3 * n);
    partition(a, first, start, inks);
    partition(b, rest, start + n as Ink, inks);
}

impl Canvas {
    pub fn portraits(
        &mut self,
        images: &[Vec<u8>],
        right: i32,
        center: i32,
        owner: Option<(&[u8], i32, i32)>,
    ) -> bool {
        let owner = owner.and_then(|(data, x, y)| Some((decode(data)?, x, y)));
        let photos: Vec<_> = images.iter().take(3).filter_map(|b| decode(b)).collect();
        if photos.is_empty() && owner.is_none() {
            return false;
        }
        let mut bins = vec![Bin::default(); 4096];
        for p in photos
            .iter()
            .chain(owner.iter().map(|(img, ..)| img))
            .flat_map(|img| img.chunks_exact(3))
        {
            let key = key(p);
            let b = &mut bins[key];
            b.key = key;
            b.count += 1;
            for (sum, c) in b.sum.iter_mut().zip(p) {
                *sum += u32::from(*c);
            }
        }
        bins.retain(|b| b.count > 0);
        let mut inks = [0; 4096];
        const START: Ink = GREY + 1;
        partition(
            &mut bins,
            &mut self.palette[START as usize * 3..(ACCENT as usize - 15) * 3],
            START,
            &mut inks,
        );
        let radius = SIZE as i32 / 2;
        if let Some((img, left, y)) = &owner {
            let r = 18;
            let size = SIZE as i32;
            self.round(
                left - 2,
                y - radius - 2,
                size + 4,
                size + 4,
                r + 2,
                super::RULE,
            );
            let d = |i: i32| ((2 * i + 1 - size).abs() - (size - 2 * r)).max(0);
            for (j, p) in img.chunks_exact(3).enumerate() {
                let x = (j % SIZE) as i32;
                let dy = (j / SIZE) as i32;
                if d(x).pow(2) + d(dy).pow(2) <= (2 * r).pow(2) {
                    self.pixels[((y + dy - radius) * WIDTH + left + x) as usize] = inks[key(p)];
                }
            }
        }
        for (i, img) in photos.iter().rev().enumerate() {
            let cx = right - radius - i as i32 * 60;
            self.dot(cx, center, radius + 4, BG);
            for (j, p) in img.chunks_exact(3).enumerate() {
                let x = (j % SIZE) as i32 - radius;
                let y = (j / SIZE) as i32 - radius;
                if (2 * x + 1).pow(2) + (2 * y + 1).pow(2) <= (SIZE * SIZE) as i32 {
                    self.pixels[((center + y) * WIDTH + cx + x) as usize] = inks[key(p)];
                }
            }
        }
        owner.is_some()
    }
}
