use std::fmt::Write;
use std::path::Path;

use hwinfo_core::Os;

use unicode_width::UnicodeWidthStr;

use crate::style::{Color, ColorMode};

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

pub const ACCENT: Color = Color::Rgb(240, 103, 216);

pub struct Logo {
    pub name: String,
    pub colors: Vec<Color>,
    art: Art,
    width: usize,
}

enum Art {
    /// Palette numbers, 0 for empty, two rows to a line.
    Pixels(Vec<Vec<u8>>),
    /// Runs of text, each in a palette number, 0 for the terminal's own colour.
    Text(Vec<Vec<(u8, String)>>),
}

impl Logo {
    /// A grid of `.` and `1`-`9` is pixel art; anything else is text where
    /// `$1`-`$9` (or `${c1}`) switch colours and `$$` is a dollar sign.
    pub fn parse(name: &str, text: &str) -> Result<Logo, String> {
        let mut colors = Vec::new();
        let mut body = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim_end();
            if let Some(list) = line.strip_prefix("colors:") {
                for c in list.split_whitespace() {
                    colors.push(
                        Color::parse(c)
                            .ok_or_else(|| format!("{name}:{}: `{c}` is not a colour", n + 1))?,
                    );
                }
            } else if !(line.starts_with("match:") || (line.is_empty() && body.is_empty())) {
                body.push((n, line));
            }
        }
        while body.last().is_some_and(|(_, l)| l.is_empty()) {
            body.pop();
        }
        let pixels = body
            .iter()
            .all(|(_, l)| l.bytes().all(|b| matches!(b, b'.' | b' ' | b'1'..=b'9')));
        let (art, width) = if pixels {
            let mut rows = body
                .iter()
                .map(|(n, line)| {
                    line.bytes()
                        .map(|b| match b {
                            b'1'..=b'9' if ((b - b'0') as usize) > colors.len() => {
                                Err(format!("{name}:{}: `{}` has no colour", n + 1, b as char))
                            }
                            b'1'..=b'9' => Ok(b - b'0'),
                            _ => Ok(0),
                        })
                        .collect::<Result<Vec<u8>, String>>()
                })
                .collect::<Result<Vec<_>, _>>()?;
            while rows.last().is_some_and(|r| r.iter().all(|&c| c == 0)) {
                rows.pop();
            }
            let width = rows.iter().map(Vec::len).max().unwrap_or(0);
            (Art::Pixels(rows), width)
        } else {
            let mut color = 0;
            let rows: Vec<Vec<(u8, String)>> = body
                .iter()
                .map(|(_, line)| text_runs(line, &mut color))
                .collect();
            let width = rows
                .iter()
                .map(|r| r.iter().map(|(_, t)| t.width()).sum::<usize>())
                .max()
                .unwrap_or(0);
            (Art::Text(rows), width)
        };
        if width == 0 {
            return Err(format!("{name}: no pixels"));
        }
        Ok(Logo {
            name: name.to_string(),
            colors,
            art,
            width,
        })
    }

    pub fn builtin(name: &str) -> Option<Logo> {
        let (name, text) = BUILTIN.iter().find(|(n, _)| *n == name)?;
        Logo::parse(name, text).ok()
    }

    pub fn from_file(path: &Path) -> Result<Logo, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        Logo::parse(&name, &text)
    }

    pub fn recolor(&mut self, colors: &[Color]) {
        for (i, c) in colors.iter().enumerate() {
            match self.colors.get_mut(i) {
                Some(slot) => *slot = *c,
                None => self.colors.push(*c),
            }
        }
    }

    pub fn names() -> impl Iterator<Item = &'static str> {
        BUILTIN.iter().map(|(n, _)| *n)
    }

    pub fn width(&self) -> usize {
        self.width
    }

    fn color(&self, i: u8) -> Color {
        self.colors
            .get(i as usize - 1)
            .copied()
            .unwrap_or(Color::Ansi(i))
    }

    pub fn tint(&mut self, target: Color) {
        self.colors = crate::tint::tint(&self.colors, target);
    }

    pub fn accent(&self) -> Color {
        let first_used = match &self.art {
            Art::Text(rows) => rows.iter().flatten().map(|(c, _)| *c).find(|&c| c > 0),
            Art::Pixels(_) => None,
        };
        match (self.colors.first(), first_used) {
            (Some(c), _) => *c,
            (None, Some(i)) => self.color(i),
            (None, None) => ACCENT,
        }
    }

    pub fn render(&self, mode: ColorMode) -> Vec<String> {
        match &self.art {
            Art::Pixels(rows) => {
                let px = |x: usize, y: usize| {
                    let i = rows.get(y)?.get(x).copied().filter(|&i| i > 0)?;
                    Some(self.color(i))
                };
                crate::picture::half_blocks(self.width, rows.len(), px, mode)
            }
            Art::Text(rows) => rows
                .iter()
                .map(|row| {
                    let mut out = String::new();
                    let mut width = 0;
                    for (i, text) in row {
                        if mode != ColorMode::Off {
                            match i {
                                0 => out.push_str("\x1b[39m"),
                                &i => self.color(i).fg(mode, &mut out),
                            }
                        }
                        out.push_str(text);
                        width += text.width();
                    }
                    if mode != ColorMode::Off && !row.is_empty() {
                        out.push_str("\x1b[0m");
                    }
                    out.push_str(&" ".repeat(self.width - width));
                    out
                })
                .collect(),
        }
    }
}

fn text_runs(line: &str, color: &mut u8) -> Vec<(u8, String)> {
    let mut runs: Vec<(u8, String)> = Vec::new();
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        let code = if c == '$' {
            let digit = |s: &str| s.bytes().next().filter(|b| (b'1'..=b'9').contains(b));
            if rest[1..].starts_with('$') {
                rest = &rest[2..];
                Some(None)
            } else if let Some(d) = digit(&rest[1..]) {
                rest = &rest[2..];
                Some(Some(d - b'0'))
            } else if let Some(d) = rest
                .strip_prefix("${c")
                .and_then(|r| digit(r).filter(|_| r[1..].starts_with('}')))
            {
                rest = &rest[5..];
                Some(Some(d - b'0'))
            } else {
                None
            }
        } else {
            None
        };
        let ch = match code {
            Some(Some(d)) => {
                *color = d;
                continue;
            }
            Some(None) => '$',
            None => {
                rest = &rest[c.len_utf8()..];
                c
            }
        };
        match runs.last_mut() {
            Some((last, text)) if *last == *color => text.push(ch),
            _ => runs.push((*color, ch.to_string())),
        }
    }
    runs
}

/// `auto`, `none`, a path, a name from the user's logo folder, or a built-in.
pub fn resolve(
    name: &str,
    os: Option<&Os>,
    user_dir: Option<&Path>,
) -> Result<Option<Logo>, String> {
    let user = |n: &str| {
        let path = user_dir?.join(format!("{n}.txt"));
        path.is_file().then(|| Logo::from_file(&path))
    };
    match name {
        "none" => Ok(None),
        "auto" => {
            if let Some(dir) = user_dir.filter(|d| d.is_dir()) {
                let ids = distro_ids(os);
                if !ids.is_empty() {
                    if let Some(logo) = user_match(dir, &ids) {
                        return logo.map(Some);
                    }
                }
            }
            let detected = detect(os);
            match user(detected) {
                Some(logo) => logo.map(Some),
                None => Ok(Logo::builtin(detected)),
            }
        }
        _ if name.contains(['/', '\\']) || name.ends_with(".txt") => {
            Logo::from_file(Path::new(name)).map(Some)
        }
        _ => match user(name) {
            Some(logo) => logo.map(Some),
            None => Logo::builtin(name).map(Some).ok_or_else(|| {
                let names: Vec<_> = Logo::names().collect();
                format!("no logo called `{name}`; try one of: {}", names.join(", "))
            }),
        },
    }
}

fn user_match(dir: &Path, ids: &[String]) -> Option<Result<Logo, String>> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    let texts: Vec<_> = files
        .iter()
        .filter_map(|p| Some((p, std::fs::read_to_string(p).ok()?)))
        .collect();
    ids.iter().find_map(|id| {
        texts.iter().find_map(|(path, text)| {
            let list = text.lines().find_map(|l| l.strip_prefix("match:"))?;
            list.split_whitespace().any(|m| m == id).then(|| {
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                Logo::parse(&name, text)
            })
        })
    })
}

pub fn user_logos(dir: Option<&Path>) -> Vec<Logo> {
    let Some(entries) = dir.and_then(|d| std::fs::read_dir(d).ok()) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    paths.sort();
    paths
        .iter()
        .filter_map(|p| Logo::from_file(p).ok())
        .collect()
}

fn distro_ids(os: Option<&Os>) -> Vec<String> {
    match os {
        Some(os) if os.family == "linux" => {
            let mut ids: Vec<String> = ubuntu_flavour(os)
                .map(|(id, _)| id.to_string())
                .into_iter()
                .collect();
            ids.extend(os.distribution_id.iter().cloned());
            ids.extend(id_like());
            ids
        }
        _ => Vec::new(),
    }
}

/// Ubuntu's flavours: logo, name, and the metapackage that installs it.
const FLAVOURS: &[(&str, &str, &str)] = &[
    ("kubuntu", "Kubuntu", "kubuntu-desktop"),
    ("xubuntu", "Xubuntu", "xubuntu-desktop"),
    ("lubuntu", "Lubuntu", "lubuntu-desktop"),
    ("ubuntu", "Ubuntu MATE", "ubuntu-mate-desktop"),
    ("ubuntu", "Ubuntu Budgie", "ubuntu-budgie-desktop"),
    ("ubuntu", "Ubuntu Studio", "ubuntustudio-desktop"),
    ("ubuntu", "Ubuntu Unity", "ubuntu-unity-desktop"),
    ("ubuntu", "Ubuntu Cinnamon", "ubuntucinnamon-desktop"),
    ("ubuntu", "Edubuntu", "edubuntu-desktop"),
    ("ubuntu", "Ubuntu Kylin", "ubuntukylin-desktop"),
];

/// Every flavour ships Ubuntu's os-release; the installer's record of the ISO
/// and the flavour's metapackage tell them apart.
pub fn ubuntu_flavour(os: &Os) -> Option<(&'static str, &'static str)> {
    if os.distribution_id.as_deref() != Some("ubuntu") {
        return None;
    }
    let media = std::fs::read_to_string("/var/log/installer/media-info").unwrap_or_default();
    flavour(&media, |package| {
        Path::new("/var/lib/dpkg/info")
            .join(format!("{package}.list"))
            .exists()
    })
}

fn flavour(media: &str, installed: impl Fn(&str) -> bool) -> Option<(&'static str, &'static str)> {
    FLAVOURS
        .iter()
        .find(|f| media.starts_with(&format!("{} ", f.1)))
        .or_else(|| FLAVOURS.iter().find(|f| installed(f.2)))
        .map(|f| (f.0, f.1))
}

/// Picks the built-in logo for the running system.
pub fn detect(os: Option<&Os>) -> &'static str {
    let Some(os) = os else { return "hwfetch" };
    match os.family.as_str() {
        "windows" => windows(os),
        "macos" | "ios" => "macos",
        "android" => "android",
        "freebsd" => "freebsd",
        "linux" => ubuntu_flavour(os)
            .map(|(id, _)| id)
            .or_else(|| os.distribution_id.as_deref().and_then(by_id))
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
pub fn gallery(logos: &[Logo], mode: ColorMode, columns: usize) -> String {
    const GAP: usize = 4;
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
    fn ubuntu_flavours_come_from_the_install_then_the_packages() {
        let none = |_: &str| false;
        let media = "Xubuntu 24.04 LTS \"Noble Numbat\" - Release amd64";
        assert_eq!(flavour(media, none), Some(("xubuntu", "Xubuntu")));
        assert_eq!(
            flavour("Ubuntu MATE 24.04 LTS", none),
            Some(("ubuntu", "Ubuntu MATE"))
        );
        assert_eq!(flavour("Ubuntu 24.04 LTS", none), None);
        let kubuntu = |p: &str| p == "kubuntu-desktop";
        assert_eq!(flavour("", kubuntu), Some(("kubuntu", "Kubuntu")));
    }

    #[test]
    fn builtin_logos_parse() {
        for name in Logo::names() {
            let text = BUILTIN.iter().find(|(n, _)| *n == name).unwrap().1;
            let logo = Logo::parse(name, text).unwrap_or_else(|e| panic!("{e}"));
            assert!(!logo.colors.is_empty(), "{name}");
            assert!(logo.width() <= 40, "{name} is {} wide", logo.width());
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
        assert!(Logo::parse("x", "colors: #ff\n1\n").is_err());
    }

    #[test]
    fn half_blocks() {
        let logo = Logo::parse("x", "colors: #ff0000 #00ff00\n12.\n1..\n").unwrap();
        let lines = logo.render(ColorMode::Off);
        assert_eq!(lines, vec!["█▀ "]);
    }
}

/// A picture drawn by the terminal itself: the escape sequence and the
/// columns and rows it covers.
pub struct Image {
    pub escape: String,
    pub columns: usize,
    pub rows: usize,
    pub cursor: Cursor,
}

/// Where the cursor is left once the picture is drawn.
#[derive(Clone, Copy, PartialEq)]
pub enum Cursor {
    /// kitty, told not to move it.
    Stays,
    /// iTerm2: on the line under the picture.
    Below,
    /// Sixel terminals disagree, so the lines are made first and the
    /// cursor saved and put back around the picture.
    Restored,
}

pub enum Picture {
    Escape(Image),
    /// Half-block lines, laid out like a logo.
    Blocks(Vec<String>, usize),
}

fn graphics_protocol() -> &'static str {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    let term = var("TERM");
    // A multiplexer keeps the outer terminal's variables but rarely passes
    // its pictures through, so only what it answers itself counts there.
    let multiplexed = !var("TMUX").is_empty() || !var("STY").is_empty();
    if multiplexed {
        return if crate::tty::sixel() {
            "sixel"
        } else {
            text_mode()
        };
    }
    if std::env::var_os("KITTY_WINDOW_ID").is_some()
        || term.contains("kitty")
        || ["ghostty", "WezTerm"].contains(&var("TERM_PROGRAM").as_str())
        || std::env::var_os("KONSOLE_VERSION").is_some()
    {
        "kitty"
    } else if var("TERM_PROGRAM") == "iTerm.app" || var("LC_TERMINAL") == "iTerm2" {
        "iterm"
    } else if term.starts_with("foot")
        || term.contains("mlterm")
        || term == "contour"
        || std::env::var_os("WT_SESSION").is_some()
        || crate::tty::sixel()
    {
        "sixel"
    } else {
        text_mode()
    }
}

/// Quarter blocks, except where the characters for them may be missing: the
/// Linux console and the old Windows console.
fn text_mode() -> &'static str {
    if std::env::var("TERM").is_ok_and(|t| t == "linux") || cfg!(windows) {
        "blocks"
    } else {
        "quarters"
    }
}

pub fn image(path: &str, protocol: &str, columns: usize, mode: ColorMode) -> Option<Picture> {
    let expanded = match path.strip_prefix("~/") {
        Some(rest) => Path::new(&std::env::var_os("HOME")?).join(rest),
        None => Path::new(path).to_path_buf(),
    };
    let path = expanded.as_path();
    let protocol = match protocol {
        "auto" => graphics_protocol(),
        p => p,
    };
    let columns = columns.max(1);
    if matches!(protocol, "sixel" | "blocks" | "quarters") {
        return drawn(path, protocol, columns, mode);
    }
    let bytes = std::fs::read(path).ok()?;
    let (w, h) = image_size(&bytes)?;
    // A terminal cell is about twice as tall as it is wide.
    let rows = ((columns as f64 * h as f64 / w as f64) / 2.0)
        .round()
        .max(1.0) as usize;
    let escape = match protocol {
        "kitty" => {
            // PNGs can be handed over by path, so the terminal reads the file.
            if !bytes.starts_with(b"\x89PNG") {
                return None;
            }
            let full = std::fs::canonicalize(path).ok()?;
            format!(
                "\x1b_Ga=T,f=100,t=f,c={columns},r={rows},C=1,q=2;{}\x1b\\",
                base64(full.to_string_lossy().as_bytes())
            )
        }
        "iterm" => format!(
            "\x1b]1337;File=inline=1;width={columns};height={rows};preserveAspectRatio=0:{}\x07",
            base64(&bytes)
        ),
        _ => return None,
    };
    Some(Picture::Escape(Image {
        escape,
        columns,
        rows,
        cursor: if protocol == "iterm" {
            Cursor::Below
        } else {
            Cursor::Stays
        },
    }))
}

/// A PNG as sixels or half blocks. The result is cached until the file,
/// the width or the terminal changes, since big pictures take a while.
fn drawn(path: &Path, protocol: &str, columns: usize, mode: ColorMode) -> Option<Picture> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let (cell_w, cell_h) = match protocol {
        "sixel" => crate::picture::cell_pixels().unwrap_or((10, 20)),
        _ => (1, 2),
    };
    let key = format!(
        "{}\t{mtime}\t{}\t{protocol}\t{columns}\t{cell_w}x{cell_h}\t{mode:?}",
        path.display(),
        meta.len()
    );
    let picture = |rows: usize, body: &str| match protocol {
        "sixel" => Picture::Escape(Image {
            escape: body.to_string(),
            columns,
            rows,
            cursor: Cursor::Restored,
        }),
        _ => Picture::Blocks(body.split('\n').map(String::from).collect(), columns),
    };

    let cache = crate::env::cache_dir().map(|d| d.join("picture"));
    if let Some(text) = cache.as_ref().and_then(|c| std::fs::read_to_string(c).ok()) {
        let hit = text
            .strip_prefix(&key)
            .and_then(|r| r.strip_prefix('\n'))
            .and_then(|r| r.split_once('\n'))
            .and_then(|(rows, body)| Some((rows.parse().ok()?, body)));
        if let Some((rows, body)) = hit {
            return Some(picture(rows, body));
        }
    }

    let img = crate::picture::decode_png(&std::fs::read(path).ok()?)?;
    let (rows, body) = if protocol == "sixel" {
        let px_w = columns * cell_w;
        let px_h = ((px_w * img.height) as f64 / img.width as f64)
            .round()
            .max(1.0) as usize;
        let pixels = crate::picture::resize(&img, px_w, px_h);
        (
            px_h.div_ceil(cell_h),
            crate::picture::sixel(&pixels, px_w, px_h),
        )
    } else {
        let rows = ((columns * img.height) as f64 / img.width as f64 / 2.0)
            .round()
            .max(1.0) as usize;
        let lines = if protocol == "quarters" {
            let pixels = crate::picture::resize(&img, columns * 2, rows * 2);
            crate::picture::quarters(columns, rows * 2, |x, y| pixels[y * columns * 2 + x], mode)
        } else {
            let pixels = crate::picture::resize(&img, columns, rows * 2);
            crate::picture::half_blocks(columns, rows * 2, |x, y| pixels[y * columns + x], mode)
        };
        (rows, lines.join("\n"))
    };
    if let Some(cache) = cache {
        if let Some(dir) = cache.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(cache, format!("{key}\n{rows}\n{body}"));
    }
    Some(picture(rows, &body))
}

/// Width and height from a PNG, JPEG or GIF header.
fn image_size(b: &[u8]) -> Option<(u32, u32)> {
    let be32 = |at: usize| Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?));
    if b.starts_with(b"\x89PNG") {
        return Some((be32(16)?, be32(20)?));
    }
    if b.starts_with(b"GIF8") {
        let le16 = |at: usize| Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as u32);
        return Some((le16(6)?, le16(8)?));
    }
    if b.starts_with(&[0xff, 0xd8]) {
        let mut at = 2;
        while at + 9 < b.len() {
            if b[at] != 0xff {
                return None;
            }
            let marker = b[at + 1];
            let len = u16::from_be_bytes([b[at + 2], b[at + 3]]) as usize;
            if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
                let h = u16::from_be_bytes([b[at + 5], b[at + 6]]) as u32;
                let w = u16::from_be_bytes([b[at + 7], b[at + 8]]) as u32;
                return Some((w, h));
            }
            at += 2 + len;
        }
    }
    None
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod image_tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn png_size() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(512u32.to_be_bytes());
        png.extend(256u32.to_be_bytes());
        assert_eq!(image_size(&png), Some((512, 256)));
    }
}
