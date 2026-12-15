use std::fmt::Write;

use hwinfo_core::Os;

macro_rules! builtin {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_str!(concat!("../logos/", $name, ".txt")))),*]
    };
}

const BUILTIN: &[(&str, &str)] = builtin![
    "hwfetch",
    "linux",
    "arch",
    "debian",
    "fedora",
    "ubuntu",
    "kubuntu",
    "xubuntu",
    "lubuntu",
    "mint",
    "pop",
    "zorin",
    "elementary",
    "manjaro",
    "endeavouros",
    "cachyos",
    "opensuse",
    "nixos",
    "gentoo",
    "void",
    "alpine",
    "redhat",
    "centos",
    "rocky",
    "almalinux",
    "raspbian",
    "freebsd",
    "macos",
    "windows11",
    "windows10",
    "windows7",
    "android",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn parse(s: &str) -> Option<Rgb> {
        let hex = s.strip_prefix('#')?;
        if hex.len() != 6 {
            return None;
        }
        let n = u32::from_str_radix(hex, 16).ok()?;
        Some(Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
    }

    fn ansi256(self) -> u8 {
        let Rgb(r, g, b) = self;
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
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
        let term = var("TERM");
        if term == "linux" || var("TERM_PROGRAM") == "Apple_Terminal" {
            ColorMode::Ansi256
        } else {
            ColorMode::Truecolor
        }
    }

    pub fn fg(self, c: Rgb) -> String {
        self.sgr(38, c)
    }

    fn sgr(self, base: u8, c: Rgb) -> String {
        match self {
            ColorMode::Truecolor => format!("\x1b[{base};2;{};{};{}m", c.0, c.1, c.2),
            ColorMode::Ansi256 => format!("\x1b[{base};5;{}m", c.ansi256()),
            ColorMode::Off => String::new(),
        }
    }
}

pub struct Logo {
    pub name: String,
    pub colors: Vec<Rgb>,
    rows: Vec<Vec<u8>>,
    width: usize,
}

impl Logo {
    pub fn parse(name: &str, text: &str) -> Result<Logo, String> {
        let mut colors = Vec::new();
        let mut rows = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim_end();
            if let Some(list) = line.strip_prefix("colors:") {
                for c in list.split_whitespace() {
                    colors.push(Rgb::parse(c).ok_or_else(|| {
                        format!("{name}:{}: `{c}` is not a #rrggbb colour", n + 1)
                    })?);
                }
            } else if line.starts_with("match:") || (line.is_empty() && rows.is_empty()) {
                continue;
            } else {
                let row = line
                    .bytes()
                    .map(|b| match b {
                        b'.' | b' ' => Ok(0),
                        b'1'..=b'9' if ((b - b'0') as usize) <= colors.len() => Ok(b - b'0'),
                        _ => Err(format!("{name}:{}: `{}` has no colour", n + 1, b as char)),
                    })
                    .collect::<Result<Vec<u8>, String>>()?;
                rows.push(row);
            }
        }
        while rows.last().is_some_and(|r| r.iter().all(|&c| c == 0)) {
            rows.pop();
        }
        if rows.is_empty() {
            return Err(format!("{name}: no pixels"));
        }
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        Ok(Logo {
            name: name.to_string(),
            colors,
            rows,
            width,
        })
    }

    pub fn builtin(name: &str) -> Option<Logo> {
        let (name, text) = BUILTIN.iter().find(|(n, _)| *n == name)?;
        Logo::parse(name, text).ok()
    }

    pub fn names() -> impl Iterator<Item = &'static str> {
        BUILTIN.iter().map(|(n, _)| *n)
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn accent(&self) -> Rgb {
        self.colors.first().copied().unwrap_or(Rgb(240, 103, 216))
    }

    /// Two pixel rows per line, drawn with half blocks so pixels come out square.
    pub fn render(&self, mode: ColorMode) -> Vec<String> {
        let px = |y: usize, x: usize| {
            self.rows
                .get(y)
                .and_then(|r| r.get(x))
                .copied()
                .unwrap_or(0)
        };
        let color = |i: u8| self.colors[i as usize - 1];

        (0..self.rows.len().div_ceil(2))
            .map(|line| {
                let mut out = String::new();
                let (mut fg, mut bg) = (None, None);
                for x in 0..self.width {
                    let (top, bottom) = (px(line * 2, x), px(line * 2 + 1, x));
                    let (want_fg, want_bg, ch) = match (top, bottom) {
                        (0, 0) => (fg, None, ' '),
                        (t, 0) => (Some(color(t)), None, '▀'),
                        (0, b) => (Some(color(b)), None, '▄'),
                        (t, b) if color(t) == color(b) => (Some(color(t)), None, '█'),
                        (t, b) if mode == ColorMode::Off => (Some(color(t)), Some(color(b)), '█'),
                        (t, b) => (Some(color(t)), Some(color(b)), '▀'),
                    };
                    if mode != ColorMode::Off {
                        if bg != want_bg {
                            match want_bg {
                                Some(c) => out.push_str(&mode.sgr(48, c)),
                                None => out.push_str("\x1b[49m"),
                            }
                            bg = want_bg;
                        }
                        if fg != want_fg {
                            if let Some(c) = want_fg {
                                out.push_str(&mode.fg(c));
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
}

/// Picks the built-in logo for the running system.
pub fn detect(os: Option<&Os>) -> &'static str {
    let Some(os) = os else { return "hwfetch" };
    match os.family.as_str() {
        "windows" => windows(os),
        "macos" | "ios" => "macos",
        "android" => "android",
        "freebsd" => "freebsd",
        "linux" => os
            .distribution_id
            .as_deref()
            .and_then(by_id)
            .or_else(|| id_like().iter().find_map(|id| by_id(id)))
            .unwrap_or("linux"),
        _ => "hwfetch",
    }
}

fn windows(os: &Os) -> &'static str {
    let build = os
        .build
        .as_deref()
        .and_then(|b| b.split('.').next()?.parse::<u32>().ok());
    match build {
        Some(b) if b >= 22000 => "windows11",
        Some(b) if b >= 9200 => "windows10",
        Some(_) => "windows7",
        None if os.version == "11" => "windows11",
        None => "windows10",
    }
}

fn by_id(id: &str) -> Option<&'static str> {
    BUILTIN.iter().find_map(|(name, text)| {
        let list = text.lines().find_map(|l| l.strip_prefix("match:"))?;
        list.split_whitespace().any(|m| m == id).then_some(*name)
    })
}

fn id_like() -> Vec<String> {
    ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .and_then(|text| {
            text.lines()
                .find_map(|l| l.strip_prefix("ID_LIKE="))
                .map(|v| {
                    v.trim_matches('"')
                        .split_whitespace()
                        .map(String::from)
                        .collect()
                })
        })
        .unwrap_or_default()
}

/// Every built-in logo with its name underneath, packed into the terminal width.
pub fn gallery(mode: ColorMode, columns: usize) -> String {
    const GAP: usize = 4;
    let logos: Vec<Logo> = Logo::names().filter_map(Logo::builtin).collect();
    let mut out = String::new();
    let mut start = 0;
    while start < logos.len() {
        let mut end = start;
        let mut used = 0;
        while end < logos.len() {
            let w = logos[end].width().max(logos[end].name.len());
            if end > start && used + GAP + w > columns {
                break;
            }
            used += if end > start { GAP + w } else { w };
            end += 1;
        }
        let row = &logos[start..end];
        let rendered: Vec<Vec<String>> = row.iter().map(|l| l.render(mode)).collect();
        let height = rendered.iter().map(Vec::len).max().unwrap_or(0);
        for line in 0..height + 2 {
            let mut text = String::new();
            for (i, logo) in row.iter().enumerate() {
                let w = logo.width().max(logo.name.len());
                if i > 0 {
                    text.push_str(&" ".repeat(GAP));
                }
                let pad = (w - logo.width()) / 2;
                let offset = height - rendered[i].len();
                if line >= offset && line < height {
                    let _ = write!(text, "{}{}", " ".repeat(pad), rendered[i][line - offset]);
                    text.push_str(&" ".repeat(w - pad - logo.width()));
                } else if line == height + 1 {
                    let _ = write!(text, "{:^w$}", logo.name);
                } else {
                    text.push_str(&" ".repeat(w));
                }
            }
            out.push_str(text.trim_end());
            out.push('\n');
        }
        out.push('\n');
        start = end;
    }
    out
}

pub fn terminal_columns() -> usize {
    #[cfg(unix)]
    unsafe {
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) == 0 && ws.ws_col > 0 {
            return ws.ws_col as usize;
        }
    }
    std::env::var("COLUMNS")
        .ok()
        .and_then(|c| c.parse().ok())
        .unwrap_or(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_logos_parse() {
        for name in Logo::names() {
            let text = BUILTIN.iter().find(|(n, _)| *n == name).unwrap().1;
            let logo = Logo::parse(name, text).unwrap_or_else(|e| panic!("{e}"));
            assert!(!logo.colors.is_empty(), "{name}");
            assert!(logo.width() <= 32, "{name} is {} wide", logo.width());
        }
    }

    #[test]
    fn match_ids() {
        assert_eq!(by_id("arch"), Some("arch"));
        assert_eq!(by_id("linuxmint"), Some("mint"));
        assert_eq!(by_id("rhel"), Some("redhat"));
        assert_eq!(by_id("opensuse-tumbleweed"), Some("opensuse"));
        assert_eq!(by_id("slackware"), None);
    }

    #[test]
    fn rejects_unknown_palette_index() {
        assert!(Logo::parse("x", "colors: #ffffff\n12\n").is_err());
        assert!(Logo::parse("x", "colors: #fff\n1\n").is_err());
    }

    #[test]
    fn half_blocks() {
        let logo = Logo::parse("x", "colors: #ff0000 #00ff00\n12.\n1..\n").unwrap();
        let lines = logo.render(ColorMode::Off);
        assert_eq!(lines, vec!["█▀ "]);
    }
}
