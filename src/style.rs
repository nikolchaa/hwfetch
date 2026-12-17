use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Color {
    Rgb(u8, u8, u8),
    Ansi(u8),
}

const NAMES: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

impl Color {
    pub fn parse(s: &str) -> Option<Color> {
        let s = s.trim().to_ascii_lowercase();
        if let Some(hex) = s.strip_prefix('#') {
            let hex = match hex.len() {
                3 => hex.chars().flat_map(|c| [c, c]).collect(),
                6 => hex.to_string(),
                _ => return None,
            };
            let n = u32::from_str_radix(&hex, 16).ok()?;
            return Some(Color::Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8));
        }
        if let Ok(n) = s.parse::<u8>() {
            return Some(Color::Ansi(n));
        }
        let (bright, name) = match s.strip_prefix("bright-") {
            Some(rest) => (8, rest),
            None => (0, s.as_str()),
        };
        let i = NAMES.iter().position(|n| *n == name)?;
        Some(Color::Ansi(i as u8 + bright))
    }

    fn ansi256(r: u8, g: u8, b: u8) -> u8 {
        if r == g && g == b {
            return match r {
                0..=7 => 16,
                249..=255 => 231,
                _ => 232 + ((r as u16 - 8) * 24 / 241) as u8,
            };
        }
        let level = |c: u8| if c < 48 { 0 } else { (c as u16 - 35) / 40 } as u8;
        16 + 36 * level(r) + 6 * level(g) + level(b)
    }

    fn sgr(self, mode: ColorMode, background: bool, out: &mut String) {
        let base = if background { 40 } else { 30 };
        let _ = match (self, mode) {
            (_, ColorMode::Off) => Ok(()),
            (Color::Ansi(n @ 0..=7), _) => write!(out, "\x1b[{}m", base + n as u16),
            (Color::Ansi(n @ 8..=15), _) => write!(out, "\x1b[{}m", base + 60 + n as u16 - 8),
            (Color::Ansi(n), _) => write!(out, "\x1b[{};5;{n}m", base + 8),
            (Color::Rgb(r, g, b), ColorMode::Truecolor) => {
                write!(out, "\x1b[{};2;{r};{g};{b}m", base + 8)
            }
            (Color::Rgb(r, g, b), ColorMode::Ansi256) => {
                write!(out, "\x1b[{};5;{}m", base + 8, Color::ansi256(r, g, b))
            }
        };
    }

    /// `#rrggbb`, or the palette number.
    pub fn describe(self) -> String {
        match self {
            Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
            Color::Ansi(n) => format!("palette colour {n}"),
        }
    }

    pub fn fg(self, mode: ColorMode, out: &mut String) {
        self.sgr(mode, false, out);
    }

    pub fn bg(self, mode: ColorMode, out: &mut String) {
        self.sgr(mode, true, out);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColorMode {
    Truecolor,
    Ansi256,
    Off,
}

impl ColorMode {
    pub fn detect() -> ColorMode {
        let var = |k| std::env::var(k).unwrap_or_default();
        if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
            return ColorMode::Off;
        }
        let colorterm = var("COLORTERM");
        if colorterm == "truecolor" || colorterm == "24bit" {
            return ColorMode::Truecolor;
        }
        if var("TERM") == "linux" || var("TERM_PROGRAM") == "Apple_Terminal" {
            ColorMode::Ansi256
        } else {
            ColorMode::Truecolor
        }
    }
}

/// A colour plus attributes, written in the config as e.g. `"bold #f067d8"`.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Style {
    pub fg: Option<Color>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
}

impl Style {
    pub fn parse(spec: &str, accent: Color) -> Result<Style, String> {
        let mut style = Style::default();
        for word in spec.split_whitespace() {
            match word.to_ascii_lowercase().as_str() {
                "bold" => style.bold = true,
                "dim" => style.dim = true,
                "italic" => style.italic = true,
                "underline" => style.underline = true,
                "default" | "none" => style.fg = None,
                "accent" => style.fg = Some(accent),
                _ => {
                    style.fg = Some(
                        Color::parse(word).ok_or_else(|| format!("`{word}` is not a colour"))?,
                    )
                }
            }
        }
        Ok(style)
    }

    pub fn paint(&self, text: &str, mode: ColorMode, out: &mut String) {
        if mode == ColorMode::Off || *self == Style::default() || text.is_empty() {
            out.push_str(text);
            return;
        }
        self.start(mode, out);
        out.push_str(text);
        out.push_str("\x1b[0m");
    }

    /// The escapes that turn this style on, with no reset after.
    pub fn start(&self, mode: ColorMode, out: &mut String) {
        if mode == ColorMode::Off {
            return;
        }
        for (on, code) in [
            (self.bold, "1"),
            (self.dim, "2"),
            (self.italic, "3"),
            (self.underline, "4"),
        ] {
            if on {
                let _ = write!(out, "\x1b[{code}m");
            }
        }
        if let Some(fg) = self.fg {
            fg.fg(mode, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours() {
        assert_eq!(Color::parse("#f067d8"), Some(Color::Rgb(240, 103, 216)));
        assert_eq!(Color::parse("#fff"), Some(Color::Rgb(255, 255, 255)));
        assert_eq!(Color::parse("blue"), Some(Color::Ansi(4)));
        assert_eq!(Color::parse("bright-red"), Some(Color::Ansi(9)));
        assert_eq!(Color::parse("208"), Some(Color::Ansi(208)));
        assert_eq!(Color::parse("blurple"), None);
    }

    #[test]
    fn styles() {
        let accent = Color::Ansi(5);
        let s = Style::parse("bold accent", accent).unwrap();
        assert!(s.bold);
        assert_eq!(s.fg, Some(accent));
        assert!(Style::parse("bold nope", accent).is_err());

        let mut out = String::new();
        s.paint("hi", ColorMode::Truecolor, &mut out);
        assert_eq!(out, "\x1b[1m\x1b[35mhi\x1b[0m");
    }
}
