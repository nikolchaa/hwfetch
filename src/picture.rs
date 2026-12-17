//! PNG pictures drawn as half blocks or sixels, for terminals that can't show
//! them through kitty or iTerm2.

use std::fmt::Write;

use crate::style::{Color, ColorMode};

pub struct Rgba {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
}

const ADAM7: [(usize, usize, usize, usize); 7] = [
    (0, 0, 8, 8),
    (4, 0, 8, 8),
    (0, 4, 4, 8),
    (2, 0, 4, 4),
    (0, 2, 2, 4),
    (1, 0, 2, 2),
    (0, 1, 1, 2),
];

pub fn decode_png(bytes: &[u8]) -> Option<Rgba> {
    let mut at = 8;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let (mut width, mut height, mut depth, mut kind, mut interlaced) = (0, 0, 0, 0, false);
    let (mut palette, mut alpha, mut key) = (Vec::new(), Vec::new(), None);
    let mut data = Vec::new();
    while at + 8 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[at..at + 4].try_into().ok()?) as usize;
        let name = &bytes[at + 4..at + 8];
        let body = bytes.get(at + 8..at + 8 + len)?;
        match name {
            b"IHDR" => {
                width = u32::from_be_bytes(body.get(0..4)?.try_into().ok()?) as usize;
                height = u32::from_be_bytes(body.get(4..8)?.try_into().ok()?) as usize;
                (depth, kind, interlaced) = (*body.get(8)?, *body.get(9)?, *body.get(12)? == 1);
            }
            b"PLTE" => palette = body.as_chunks::<3>().0.to_vec(),
            b"tRNS" if kind == 3 => alpha = body.to_vec(),
            b"tRNS" => key = Some(body.to_vec()),
            b"IDAT" => data.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + len;
    }
    let channels = match kind {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    if width == 0 || height == 0 || width * height > 1 << 24 || ![1, 2, 4, 8, 16].contains(&depth) {
        return None;
    }
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&data).ok()?;
    let depth = depth as usize;
    let bits = channels * depth;
    let step = bits.div_ceil(8);
    let max = (1u32 << depth) - 1;

    let mut pixels = vec![[0u8; 4]; width * height];
    let mut at = 0;
    let passes: &[_] = if interlaced { &ADAM7 } else { &[(0, 0, 1, 1)] };
    for &(x0, y0, dx, dy) in passes {
        let w = (width + dx - 1 - x0) / dx;
        let h = (height + dy - 1 - y0) / dy;
        if w == 0 || h == 0 {
            continue;
        }
        let stride = (w * bits).div_ceil(8);
        let mut prev = vec![0u8; stride];
        for row in 0..h {
            let filter = *raw.get(at)?;
            let mut line = raw.get(at + 1..at + 1 + stride)?.to_vec();
            at += 1 + stride;
            unfilter(filter, &mut line, &prev, step)?;
            let sample = |i: usize| -> u32 {
                if depth == 16 {
                    u16::from_be_bytes([line[i * 2], line[i * 2 + 1]]) as u32
                } else {
                    let bit = i * depth;
                    (line[bit / 8] as u32 >> (8 - depth - bit % 8)) & max
                }
            };
            let byte = |v: u32| (v * 255 / max) as u8;
            for col in 0..w {
                let s = |c: usize| sample(col * channels + c);
                let px = match kind {
                    3 => {
                        let i = s(0) as usize;
                        let [r, g, b] = *palette.get(i)?;
                        [r, g, b, alpha.get(i).copied().unwrap_or(255)]
                    }
                    0 => {
                        let v = byte(s(0));
                        let clear = key.as_ref().is_some_and(|k| {
                            k.len() >= 2 && u16::from_be_bytes([k[0], k[1]]) as u32 == s(0)
                        });
                        [v, v, v, if clear { 0 } else { 255 }]
                    }
                    2 => {
                        let rgb = [s(0), s(1), s(2)];
                        let clear = key.as_ref().is_some_and(|k| {
                            k.len() >= 6
                                && (0..3).all(|c| {
                                    u16::from_be_bytes([k[c * 2], k[c * 2 + 1]]) as u32 == rgb[c]
                                })
                        });
                        [
                            byte(rgb[0]),
                            byte(rgb[1]),
                            byte(rgb[2]),
                            if clear { 0 } else { 255 },
                        ]
                    }
                    4 => {
                        let v = byte(s(0));
                        [v, v, v, byte(s(1))]
                    }
                    _ => [byte(s(0)), byte(s(1)), byte(s(2)), byte(s(3))],
                };
                pixels[(y0 + row * dy) * width + x0 + col * dx] = px;
            }
            prev = line;
        }
    }
    Some(Rgba {
        width,
        height,
        pixels,
    })
}

fn unfilter(filter: u8, line: &mut [u8], prev: &[u8], step: usize) -> Option<()> {
    for i in 0..line.len() {
        let a = if i >= step { line[i - step] } else { 0 };
        let b = prev[i];
        let c = if i >= step { prev[i - step] } else { 0 };
        line[i] = line[i].wrapping_add(match filter {
            0 => 0,
            1 => a,
            2 => b,
            3 => ((a as u16 + b as u16) / 2) as u8,
            4 => {
                let p = a as i16 + b as i16 - c as i16;
                let (pa, pb, pc) = (
                    (p - a as i16).abs(),
                    (p - b as i16).abs(),
                    (p - c as i16).abs(),
                );
                if pa <= pb && pa <= pc {
                    a
                } else if pb <= pc {
                    b
                } else {
                    c
                }
            }
            _ => return None,
        });
    }
    Some(())
}

/// The picture resized to `width` x `height`, averaging when shrinking.
/// Pixels less than half covered come out empty.
pub fn resize(img: &Rgba, width: usize, height: usize) -> Vec<Option<Color>> {
    let mut out = Vec::with_capacity(width * height);
    for y in 0..height {
        let (sy0, sy1) = span(y, height, img.height);
        for x in 0..width {
            let (sx0, sx1) = span(x, width, img.width);
            let (mut sum, mut weight, mut count) = ([0u64; 3], 0u64, 0u64);
            for sy in sy0..sy1 {
                for p in &img.pixels[sy * img.width + sx0..sy * img.width + sx1] {
                    let a = p[3] as u64;
                    for c in 0..3 {
                        sum[c] += p[c] as u64 * a;
                    }
                    weight += a;
                    count += 1;
                }
            }
            out.push((weight * 2 >= count * 255).then(|| {
                let [r, g, b] = sum.map(|s| (s / weight.max(1)) as u8);
                Color::Rgb(r, g, b)
            }));
        }
    }
    out
}

/// The source pixels behind output pixel `i` of `out`, at least one.
fn span(i: usize, out: usize, src: usize) -> (usize, usize) {
    let start = i * src / out;
    let end = ((i + 1) * src / out).max(start + 1).min(src);
    (start, end)
}

/// Two pixel rows per text line, so pixels come out square.
pub fn half_blocks(
    width: usize,
    height: usize,
    px: impl Fn(usize, usize) -> Option<Color>,
    mode: ColorMode,
) -> Vec<String> {
    (0..height.div_ceil(2))
        .map(|line| {
            let mut out = String::new();
            let (mut fg, mut bg) = (None, None);
            for x in 0..width {
                let top = px(x, line * 2);
                let bottom = if line * 2 + 1 < height {
                    px(x, line * 2 + 1)
                } else {
                    None
                };
                let (want_fg, want_bg, ch) = match (top, bottom) {
                    (None, None) => (fg, None, ' '),
                    (Some(t), None) => (Some(t), None, '▀'),
                    (None, Some(b)) => (Some(b), None, '▄'),
                    (Some(t), Some(b)) if t == b => (Some(t), None, '█'),
                    (Some(t), Some(b)) if mode == ColorMode::Off => (Some(t), Some(b), '█'),
                    (Some(t), Some(b)) => (Some(t), Some(b), '▀'),
                };
                if mode != ColorMode::Off {
                    if bg != want_bg {
                        match want_bg {
                            Some(c) => c.bg(mode, &mut out),
                            None => out.push_str("\x1b[49m"),
                        }
                        bg = want_bg;
                    }
                    if fg != want_fg {
                        if let Some(c) = want_fg {
                            c.fg(mode, &mut out);
                        }
                        fg = want_fg;
                    }
                }
                out.push(ch);
            }
            if mode != ColorMode::Off && fg.is_some() {
                out.push_str("\x1b[0m");
            }
            out
        })
        .collect()
}

/// Quarter-block characters by which of their four pixels are drawn in the
/// foreground: top left 1, top right 2, bottom left 4, bottom right 8.
const QUARTERS: [char; 16] = [
    ' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
];

fn rgb(c: Color) -> [f32; 3] {
    match c {
        Color::Rgb(r, g, b) => [r as f32, g as f32, b as f32],
        Color::Ansi(_) => [255.0; 3],
    }
}

fn mean(colors: &[[f32; 3]]) -> [f32; 3] {
    let n = colors.len().max(1) as f32;
    [0, 1, 2].map(|i| colors.iter().map(|c| c[i]).sum::<f32>() / n)
}

fn error(colors: &[[f32; 3]], to: [f32; 3]) -> f32 {
    colors
        .iter()
        .map(|c| (0..3).map(|i| (c[i] - to[i]).powi(2)).sum::<f32>())
        .sum()
}

fn color([r, g, b]: [f32; 3]) -> Color {
    Color::Rgb(r.round() as u8, g.round() as u8, b.round() as u8)
}

/// Which of a character's four pixels get the foreground, and the two
/// colours: the split of the pixels into two groups that's closest to them.
/// Transparent pixels have to stay background, leaving one colour for the rest.
fn quarter(pixels: [Option<Color>; 4]) -> (usize, Option<Color>, Option<Color>) {
    let drawn: Vec<(usize, [f32; 3])> = pixels
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Some((i, rgb((*p)?))))
        .collect();
    if drawn.is_empty() {
        return (0, None, None);
    }
    let all: Vec<[f32; 3]> = drawn.iter().map(|(_, c)| *c).collect();
    if drawn.len() < 4 {
        let mask = drawn.iter().fold(0, |m, (i, _)| m | 1 << i);
        return (mask, Some(color(mean(&all))), None);
    }
    let mut best = (error(&all, mean(&all)), 15, mean(&all), None);
    // Masks with the first pixel in the foreground cover every split once.
    for mask in (1..15).step_by(2) {
        let side = |fg: bool| -> Vec<[f32; 3]> {
            (0..4)
                .filter(|i| (mask >> i & 1 == 1) == fg)
                .map(|i| all[i])
                .collect()
        };
        let (front, back) = (side(true), side(false));
        let (f, b) = (mean(&front), mean(&back));
        let e = error(&front, f) + error(&back, b);
        if e < best.0 {
            best = (e, mask, f, Some(b));
        }
    }
    (best.1, Some(color(best.2)), best.3.map(color))
}

/// Four pixels per character: twice as sharp across as half blocks, with two
/// colours per character. `px` is addressed in pixels, `width` in characters.
pub fn quarters(
    width: usize,
    height: usize,
    px: impl Fn(usize, usize) -> Option<Color>,
    mode: ColorMode,
) -> Vec<String> {
    (0..height.div_ceil(2))
        .map(|line| {
            let mut out = String::new();
            let (mut fg, mut bg) = (None, None);
            for x in 0..width {
                let at = |dx: usize, dy: usize| {
                    let y = line * 2 + dy;
                    if y < height {
                        px(x * 2 + dx, y)
                    } else {
                        None
                    }
                };
                let (mask, want_fg, want_bg) = quarter([at(0, 0), at(1, 0), at(0, 1), at(1, 1)]);
                if mode != ColorMode::Off {
                    if bg != want_bg {
                        match want_bg {
                            Some(c) => c.bg(mode, &mut out),
                            None => out.push_str("\x1b[49m"),
                        }
                        bg = want_bg;
                    }
                    if mask != 0 && fg != want_fg {
                        if let Some(c) = want_fg {
                            c.fg(mode, &mut out);
                        }
                        fg = want_fg;
                    }
                }
                out.push(QUARTERS[mask]);
            }
            if mode != ColorMode::Off && (fg.is_some() || bg.is_some()) {
                out.push_str("\x1b[0m");
            }
            out
        })
        .collect()
}

/// A sixel image, with empty pixels left see-through. Up to 256 colours
/// are kept exactly; more are rounded to a fixed palette.
pub fn sixel(pixels: &[Option<Color>], width: usize, height: usize) -> String {
    let rgb = |c: Color| match c {
        Color::Rgb(r, g, b) => [r, g, b],
        Color::Ansi(_) => [255, 255, 255],
    };
    let mut colors: Vec<[u8; 3]> = Vec::new();
    for c in pixels.iter().flatten() {
        let c = rgb(*c);
        if !colors.contains(&c) {
            colors.push(c);
            if colors.len() > 256 {
                break;
            }
        }
    }
    let exact = colors.len() <= 256;
    let level = |v: u8, n: u16| ((v as u16 * (n - 1) + 127) / 255) as usize;
    let index: Vec<Option<usize>> = pixels
        .iter()
        .map(|p| {
            let [r, g, b] = rgb((*p)?);
            Some(if exact {
                colors.iter().position(|c| *c == [r, g, b])?
            } else {
                (level(r, 6) * 7 + level(g, 7)) * 6 + level(b, 6)
            })
        })
        .collect();
    let palette: Vec<[u8; 3]> = if exact {
        colors
    } else {
        (0..252)
            .map(|i| {
                let scale = |v: usize, n: usize| (v * 255 / (n - 1)) as u8;
                [scale(i / 42, 6), scale(i / 6 % 7, 7), scale(i % 6, 6)]
            })
            .collect()
    };

    let mut out = format!("\x1bP0;1;0q\"1;1;{width};{height}");
    for (i, [r, g, b]) in palette.iter().enumerate() {
        let pct = |v: u8| (v as u32 * 100 + 127) / 255;
        let _ = write!(out, "#{i};2;{};{};{}", pct(*r), pct(*g), pct(*b));
    }
    for band in 0..height.div_ceil(6) {
        let mut used: Vec<usize> = Vec::new();
        for y in band * 6..(band * 6 + 6).min(height) {
            for i in index[y * width..(y + 1) * width].iter().flatten() {
                if !used.contains(i) {
                    used.push(*i);
                }
            }
        }
        for (n, &color) in used.iter().enumerate() {
            let _ = write!(out, "#{color}");
            let column = |x: usize| {
                (0..6).fold(0u8, |bits, r| {
                    let y = band * 6 + r;
                    bits | (((y < height && index[y * width + x] == Some(color)) as u8) << r)
                })
            };
            let mut x = 0;
            let mut row = String::new();
            while x < width {
                let bits = column(x);
                let mut run = 1;
                while x + run < width && column(x + run) == bits {
                    run += 1;
                }
                let ch = (63 + bits) as char;
                if run > 3 {
                    let _ = write!(row, "!{run}{ch}");
                } else {
                    row.extend(std::iter::repeat_n(ch, run));
                }
                x += run;
            }
            out.push_str(
                row.trim_end_matches('?')
                    .trim_end_matches(|c| c == '!' || char::is_ascii_digit(&c)),
            );
            if n + 1 < used.len() {
                out.push('$');
            }
        }
        out.push('-');
    }
    out.push_str("\x1b\\");
    out
}

/// The size of one character cell in pixels, if the terminal says.
pub fn cell_pixels() -> Option<(usize, usize)> {
    #[cfg(unix)]
    unsafe {
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) == 0
            && ws.ws_col > 0
            && ws.ws_row > 0
            && ws.ws_xpixel > 0
            && ws.ws_ypixel > 0
        {
            return Some((
                ws.ws_xpixel as usize / ws.ws_col as usize,
                ws.ws_ypixel as usize / ws.ws_row as usize,
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(
        kind: u8,
        depth: u8,
        interlace: u8,
        w: u32,
        h: u32,
        raw: &[u8],
        extra: &[(&[u8; 4], &[u8])],
    ) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |name: &[u8; 4], body: &[u8]| {
            out.extend((body.len() as u32).to_be_bytes());
            out.extend(name);
            out.extend(body);
            out.extend([0; 4]);
        };
        let mut ihdr = w.to_be_bytes().to_vec();
        ihdr.extend(h.to_be_bytes());
        ihdr.extend([depth, kind, 0, 0, interlace]);
        chunk(b"IHDR", &ihdr);
        for (name, body) in extra {
            chunk(name, body);
        }
        chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(raw, 6));
        chunk(b"IEND", &[]);
        out
    }

    #[test]
    fn rgba_with_filters() {
        // Row 0 unfiltered, row 1 "up": the same pixels again.
        let raw = [0, 255, 0, 0, 255, 0, 0, 255, 128, 2, 0, 0, 0, 0, 0, 0, 0, 0];
        let img = decode_png(&png(6, 8, 0, 2, 2, &raw, &[])).unwrap();
        assert_eq!(
            img.pixels,
            [
                [255, 0, 0, 255],
                [0, 0, 255, 128],
                [255, 0, 0, 255],
                [0, 0, 255, 128]
            ]
        );
    }

    #[test]
    fn palette_two_bit_with_transparency() {
        let raw = [0, 0b00_01_10_00];
        let extra: [(&[u8; 4], &[u8]); 2] = [
            (b"PLTE", &[1, 2, 3, 10, 20, 30, 200, 100, 50]),
            (b"tRNS", &[0]),
        ];
        let img = decode_png(&png(3, 2, 0, 4, 1, &raw, &extra)).unwrap();
        assert_eq!(
            img.pixels,
            [
                [1, 2, 3, 0],
                [10, 20, 30, 255],
                [200, 100, 50, 255],
                [1, 2, 3, 0]
            ]
        );
    }

    #[test]
    fn interlaced_matches_plain() {
        // 3x3 grey: pass 1 gets (0,0); pass 4 gets (2,0); pass 5 gets (0,2),(2,2); pass 6 gets (1,0),(1,2); pass 7 gets row 1.
        let v = |x: u8, y: u8| x * 10 + y * 100;
        let raw = [
            0,
            v(0, 0),
            0,
            v(2, 0),
            0,
            v(0, 2),
            v(2, 2),
            0,
            v(1, 0),
            0,
            v(1, 2),
            0,
            v(0, 1),
            v(1, 1),
            v(2, 1),
        ];
        let img = decode_png(&png(0, 8, 1, 3, 3, &raw, &[])).unwrap();
        for y in 0..3u8 {
            for x in 0..3u8 {
                assert_eq!(img.pixels[(y * 3 + x) as usize][0], v(x, y), "({x}, {y})");
            }
        }
    }

    #[test]
    fn resize_averages_and_drops_mostly_empty() {
        let img = Rgba {
            width: 2,
            height: 1,
            pixels: vec![[200, 0, 0, 255], [0, 0, 100, 255]],
        };
        assert_eq!(resize(&img, 1, 1), [Some(Color::Rgb(100, 0, 50))]);
        let faint = Rgba {
            width: 2,
            height: 1,
            pixels: vec![[255, 255, 255, 255], [0, 0, 0, 0]],
        };
        assert_eq!(resize(&faint, 1, 1), [Some(Color::Rgb(255, 255, 255))]);
        assert_eq!(resize(&faint, 2, 1)[1], None);
    }

    #[test]
    fn quarters_split_into_two_colours() {
        let red = Some(Color::Rgb(255, 0, 0));
        let blue = Some(Color::Rgb(0, 0, 255));
        assert_eq!(quarter([red, red, blue, blue]), (3, red, blue));
        assert_eq!(quarter([red, blue, blue, red]), (9, red, blue));
        assert_eq!(quarter([red, red, red, red]), (15, red, None));
        assert_eq!(
            quarter([red, None, None, blue]),
            (9, Some(Color::Rgb(128, 0, 128)), None)
        );
        assert_eq!(quarter([None; 4]), (0, None, None));

        let lines = quarters(1, 2, |x, _| if x == 0 { red } else { None }, ColorMode::Off);
        assert_eq!(lines, ["▌"]);
    }

    #[test]
    fn sixel_runs() {
        let red = Some(Color::Rgb(255, 0, 0));
        let s = sixel(&[red, red, red, red, red, None], 6, 1);
        assert_eq!(s, "\x1bP0;1;0q\"1;1;6;1#0;2;100;0;0#0!5@-\x1b\\");
    }
}
