//! Recolouring a logo around a new accent, in OKLCH so that lightness and
//! colourfulness carry over the way they look.

use crate::style::Color;

fn linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn encoded(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

fn oklab([r, g, b]: [u8; 3]) -> [f32; 3] {
    let (r, g, b) = (linear(r), linear(g), linear(b));
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_99 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn srgb([l, a, b]: [f32; 3]) -> [u8; 3] {
    let lp = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let mp = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let sp = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l, m, s) = (lp.powi(3), mp.powi(3), sp.powi(3));
    [
        encoded(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
        encoded(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s),
        encoded(-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s),
    ]
}

fn chroma(c: &[f32; 3]) -> f32 {
    c[1].hypot(c[2])
}

/// Below this a colour counts as grey, with no hue to turn.
const GREY: f32 = 0.04;

/// `colors` turned towards `target`. The logo's main colour (its first, or
/// its most colourful when the first is grey) becomes `target`; every other
/// colour turns by the same angle, and moves in lightness and colourfulness
/// as far as it is coloured, so whites stay white and shades stay shades.
pub fn tint(colors: &[Color], target: Color) -> Vec<Color> {
    let Color::Rgb(tr, tg, tb) = target else {
        return colors.to_vec();
    };
    let lab: Vec<Option<[f32; 3]>> = colors
        .iter()
        .map(|c| match *c {
            Color::Rgb(r, g, b) => Some(oklab([r, g, b])),
            Color::Ansi(_) => None,
        })
        .collect();
    let main = lab
        .first()
        .copied()
        .flatten()
        .filter(|c| chroma(c) > GREY)
        .or_else(|| {
            lab.iter()
                .flatten()
                .copied()
                .max_by(|a, b| chroma(a).total_cmp(&chroma(b)))
                .filter(|c| chroma(c) > GREY)
        });
    let Some(main) = main else {
        return colors.to_vec();
    };
    let to = oklab([tr, tg, tb]);
    let turn = to[2].atan2(to[1]) - main[2].atan2(main[1]);
    let (sin, cos) = turn.sin_cos();
    let scale = chroma(&to) / chroma(&main);
    colors
        .iter()
        .zip(&lab)
        .map(|(c, lab)| {
            let Some([l, a, b]) = *lab else {
                return *c;
            };
            let share = (chroma(&[l, a, b]) / chroma(&main)).min(1.0);
            let [r, g, b] = srgb([
                l + (to[0] - main[0]) * share,
                (a * cos - b * sin) * scale,
                (a * sin + b * cos) * scale,
            ]);
            Color::Rgb(r, g, b)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Color, b: Color) -> bool {
        match (a, b) {
            (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
                [r1.abs_diff(r2), g1.abs_diff(g2), b1.abs_diff(b2)]
                    .iter()
                    .all(|&d| d <= 1)
            }
            _ => a == b,
        }
    }

    #[test]
    fn oklab_round_trips() {
        for c in [
            [0, 0, 0],
            [255, 255, 255],
            [81, 162, 218],
            [237, 91, 0],
            [12, 200, 99],
        ] {
            let back = srgb(oklab(c));
            assert!(
                c.iter().zip(back).all(|(a, b)| a.abs_diff(b) <= 1),
                "{c:?} -> {back:?}"
            );
        }
    }

    #[test]
    fn main_colour_becomes_the_accent_and_white_stays() {
        let blue = Color::Rgb(0x51, 0xa2, 0xda);
        let white = Color::Rgb(255, 255, 255);
        let between = Color::Rgb(0xab, 0xd2, 0xed);
        let orange = Color::Rgb(0xed, 0x5b, 0x00);
        let out = tint(&[blue, white, between], orange);
        assert!(close(out[0], orange), "{:?}", out[0]);
        assert_eq!(out[1], white);
        let Color::Rgb(r, g, b) = out[2] else {
            panic!()
        };
        assert!(r > g && g > b && b > 100, "a pale orange: {:?}", out[2]);
    }

    #[test]
    fn grey_first_colour_hands_over_to_the_most_colourful() {
        let white = Color::Rgb(255, 255, 255);
        let red = Color::Rgb(200, 30, 40);
        let green = Color::Rgb(40, 180, 70);
        let out = tint(&[white, red], green);
        assert_eq!(out[0], white);
        assert!(close(out[1], green), "{:?}", out[1]);
    }

    #[test]
    fn greys_only_stay_as_they_are() {
        let greys = [
            Color::Rgb(20, 20, 20),
            Color::Rgb(200, 200, 200),
            Color::Ansi(3),
        ];
        assert_eq!(tint(&greys, Color::Rgb(237, 91, 0)), greys);
    }
}
