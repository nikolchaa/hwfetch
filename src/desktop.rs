// Linux desktops' settings readers; Windows and macOS read their own.
#![cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]

use std::path::{Path, PathBuf};

#[derive(Default, Debug, Clone)]
pub struct Look {
    pub theme: Option<String>,
    pub icons: Option<String>,
    pub font: Option<String>,
    pub cursor: Option<String>,
    pub cursor_size: Option<String>,
    pub wm_theme: Option<String>,
    pub wallpaper: Option<String>,
    pub toolkit: Option<&'static str>,
}

/// The desktop's accent colour: GNOME's or KDE's on Linux, and the system's
/// on Windows and macOS.
pub fn accent() -> Option<crate::style::Color> {
    #[cfg(windows)]
    return crate::windows::accent();
    #[cfg(target_os = "macos")]
    return crate::macos::accent();
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        use crate::style::Color;
        match current_desktop().as_str() {
            "KDE" => {
                let rc = ini(&config_dir()?.join("kdeglobals"));
                let value = find(&rc, "General", "AccentColor")
                    .or_else(|| find(&rc, "Colors:Selection", "BackgroundNormal"))?;
                let rgb: Vec<u8> = value
                    .split(',')
                    .filter_map(|v| v.trim().parse().ok())
                    .collect();
                (rgb.len() >= 3).then(|| Color::Rgb(rgb[0], rgb[1], rgb[2]))
            }
            "GNOME" | "Unity" | "ubuntu" => {
                let name =
                    Settings::load().string((GNOME_IFACE.0, GNOME_IFACE.1, "accent-color"))?;
                gnome_accent(&name)
            }
            _ => None,
        }
    }
}

/// GNOME stores its accent by name; these are the colours it draws them in.
fn gnome_accent(name: &str) -> Option<crate::style::Color> {
    let (r, g, b) = match name {
        "blue" => (0x35, 0x84, 0xe4),
        "teal" => (0x21, 0x90, 0xa4),
        "green" => (0x3a, 0x94, 0x4a),
        "yellow" => (0xc8, 0x88, 0x00),
        "orange" => (0xed, 0x5b, 0x00),
        "red" => (0xe6, 0x2d, 0x42),
        "pink" => (0xd5, 0x61, 0x99),
        "purple" => (0x91, 0x41, 0xac),
        "slate" => (0x6f, 0x83, 0x96),
        _ => return None,
    };
    Some(crate::style::Color::Rgb(r, g, b))
}

pub fn current_desktop() -> String {
    std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .next_back()
        .unwrap_or_default()
        .to_string()
}

/// The window manager or compositor, from the desktop or its socket variables.
pub fn wm() -> Option<String> {
    let desktop = current_desktop();
    let name = match desktop.as_str() {
        "GNOME" | "Unity" | "ubuntu" => "Mutter",
        "KDE" => "KWin",
        "X-Cinnamon" | "Cinnamon" => "Muffin",
        "MATE" => "Marco",
        "XFCE" => "Xfwm4",
        "Pantheon" => "Gala",
        "Budgie" => "Magpie",
        "COSMIC" => "cosmic-comp",
        "Deepin" | "DDE" => "KWin",
        _ => {
            let var = |k: &str| std::env::var_os(k).is_some();
            if var("HYPRLAND_INSTANCE_SIGNATURE") {
                "Hyprland"
            } else if var("SWAYSOCK") {
                "Sway"
            } else if var("NIRI_SOCKET") {
                "niri"
            } else if var("I3SOCK") {
                "i3"
            } else if !desktop.is_empty() {
                return Some(desktop);
            } else {
                return None;
            }
        }
    };
    Some(name.to_string())
}

pub fn look() -> Look {
    #[cfg(windows)]
    return crate::windows::look();
    #[cfg(target_os = "macos")]
    return crate::macos::look();
    #[cfg(not(any(windows, target_os = "macos")))]
    match current_desktop().as_str() {
        "KDE" => kde(),
        "X-Cinnamon" | "Cinnamon" => gsettings(&CINNAMON),
        "MATE" => gsettings(&MATE),
        "GNOME" | "Unity" | "ubuntu" | "Budgie" | "Pantheon" => gsettings(&GNOME),
        _ => gtk_ini(),
    }
}

/// A setting as (schema, dconf directory, key).
type Key<'a> = (&'a str, &'a str, &'a str);

struct Keys {
    theme: Key<'static>,
    icons: Key<'static>,
    font: Key<'static>,
    cursor: Key<'static>,
    cursor_size: Key<'static>,
    wm_theme: Key<'static>,
    wallpaper: Key<'static>,
    wallpaper_dark: Option<Key<'static>>,
}

const GNOME_IFACE: (&str, &str) = (
    "org.gnome.desktop.interface",
    "/org/gnome/desktop/interface/",
);
const GNOME: Keys = Keys {
    theme: (GNOME_IFACE.0, GNOME_IFACE.1, "gtk-theme"),
    icons: (GNOME_IFACE.0, GNOME_IFACE.1, "icon-theme"),
    font: (GNOME_IFACE.0, GNOME_IFACE.1, "font-name"),
    cursor: (GNOME_IFACE.0, GNOME_IFACE.1, "cursor-theme"),
    cursor_size: (GNOME_IFACE.0, GNOME_IFACE.1, "cursor-size"),
    wm_theme: (
        "org.gnome.desktop.wm.preferences",
        "/org/gnome/desktop/wm/preferences/",
        "theme",
    ),
    wallpaper: (
        "org.gnome.desktop.background",
        "/org/gnome/desktop/background/",
        "picture-uri",
    ),
    wallpaper_dark: Some((
        "org.gnome.desktop.background",
        "/org/gnome/desktop/background/",
        "picture-uri-dark",
    )),
};

const CINNAMON_IFACE: (&str, &str) = (
    "org.cinnamon.desktop.interface",
    "/org/cinnamon/desktop/interface/",
);
const CINNAMON: Keys = Keys {
    theme: (CINNAMON_IFACE.0, CINNAMON_IFACE.1, "gtk-theme"),
    icons: (CINNAMON_IFACE.0, CINNAMON_IFACE.1, "icon-theme"),
    font: (CINNAMON_IFACE.0, CINNAMON_IFACE.1, "font-name"),
    cursor: (CINNAMON_IFACE.0, CINNAMON_IFACE.1, "cursor-theme"),
    cursor_size: (CINNAMON_IFACE.0, CINNAMON_IFACE.1, "cursor-size"),
    wm_theme: (
        "org.cinnamon.desktop.wm.preferences",
        "/org/cinnamon/desktop/wm/preferences/",
        "theme",
    ),
    wallpaper: (
        "org.cinnamon.desktop.background",
        "/org/cinnamon/desktop/background/",
        "picture-uri",
    ),
    wallpaper_dark: None,
};

const MATE_IFACE: (&str, &str) = ("org.mate.interface", "/org/mate/desktop/interface/");
const MATE_MOUSE: (&str, &str) = (
    "org.mate.peripherals-mouse",
    "/org/mate/desktop/peripherals/mouse/",
);
const MATE: Keys = Keys {
    theme: (MATE_IFACE.0, MATE_IFACE.1, "gtk-theme"),
    icons: (MATE_IFACE.0, MATE_IFACE.1, "icon-theme"),
    font: (MATE_IFACE.0, MATE_IFACE.1, "font-name"),
    cursor: (MATE_MOUSE.0, MATE_MOUSE.1, "cursor-theme"),
    cursor_size: (MATE_MOUSE.0, MATE_MOUSE.1, "cursor-size"),
    wm_theme: (
        "org.mate.Marco.general",
        "/org/mate/marco/general/",
        "theme",
    ),
    wallpaper: (
        "org.mate.background",
        "/org/mate/desktop/background/",
        "picture-filename",
    ),
    wallpaper_dark: None,
};

/// dconf databases in the order the profile lists them, then the compiled
/// schemas for anything still at its default.
struct Settings {
    dbs: Vec<Vec<u8>>,
    schemas: Option<Vec<u8>>,
}

impl Settings {
    fn load() -> Settings {
        let config = config_dir();
        let profile = std::env::var("DCONF_PROFILE").unwrap_or_else(|_| "user".into());
        let profile = if profile.starts_with('/') {
            PathBuf::from(profile)
        } else {
            Path::new("/etc/dconf/profile").join(profile)
        };
        let lines = std::fs::read_to_string(profile).unwrap_or_else(|_| "user-db:user".into());
        let dbs = lines
            .lines()
            .filter_map(|l| {
                let l = l.trim();
                if let Some(name) = l.strip_prefix("user-db:") {
                    std::fs::read(config.as_ref()?.join("dconf").join(name)).ok()
                } else if let Some(name) = l.strip_prefix("system-db:") {
                    std::fs::read(Path::new("/etc/dconf/db").join(name)).ok()
                } else {
                    None
                }
            })
            .collect();
        Settings { dbs, schemas: None }
    }

    /// The value and its GVariant type.
    fn get(&mut self, (schema, dir, key): Key<'_>) -> Option<(Vec<u8>, String)> {
        use crate::gvdb::{schema_default, variant, Table};

        let path = format!("{dir}{key}");
        for db in &self.dbs {
            if let Some((value, kind)) = Table::open(db)
                .and_then(|t| t.get(&path))
                .and_then(|i| variant(i.value))
            {
                return Some((value.to_vec(), kind.to_string()));
            }
        }
        let schemas = self.schemas.get_or_insert_with(|| {
            let dirs = std::env::var("XDG_DATA_DIRS")
                .unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
            let found = dirs.split(':').chain(["/usr/share"]).find_map(|d| {
                std::fs::read(Path::new(d).join("glib-2.0/schemas/gschemas.compiled")).ok()
            });
            found.unwrap_or_default()
        });
        let item = Table::open(schemas)?.table(schema)?.get(key)?;
        let (tuple, kind) = variant(item.value)?;
        let inner = kind.strip_prefix('(')?.get(..1)?.to_string();
        Some((schema_default(tuple, &inner)?, inner))
    }

    fn string(&mut self, key: Key<'_>) -> Option<String> {
        let (value, kind) = self.get(key)?;
        (kind == "s")
            .then(|| crate::gvdb::string(&value))
            .flatten()
            .filter(|s| !s.is_empty())
    }

    fn int(&mut self, key: Key<'_>) -> Option<i32> {
        let (value, kind) = self.get(key)?;
        (kind == "i").then(|| crate::gvdb::int32(&value)).flatten()
    }

    #[cfg(unix)]
    fn bool(&mut self, key: Key<'_>) -> Option<bool> {
        let (value, kind) = self.get(key)?;
        (kind == "b")
            .then(|| value.first().map(|&b| b != 0))
            .flatten()
    }
}

fn gsettings(keys: &Keys) -> Look {
    let mut s = Settings::load();
    let (font, size) = split_font(s.string(keys.font));
    Look {
        theme: s.string(keys.theme),
        icons: s.string(keys.icons),
        font: join_font(font, size),
        cursor: s.string(keys.cursor),
        cursor_size: s
            .int(keys.cursor_size)
            .filter(|&n| n > 0)
            .map(|n| n.to_string()),
        wm_theme: s.string(keys.wm_theme),
        wallpaper: {
            let dark = s
                .string((GNOME_IFACE.0, GNOME_IFACE.1, "color-scheme"))
                .as_deref()
                == Some("prefer-dark");
            let uri = match keys.wallpaper_dark {
                Some(k) if dark => s.string(k).or_else(|| s.string(keys.wallpaper)),
                _ => s.string(keys.wallpaper),
            };
            uri.as_deref().and_then(file_name)
        },
        toolkit: Some("GTK"),
    }
}

/// The last path component of a file URI or path, percent-decoded.
pub fn file_name(uri: &str) -> Option<String> {
    let path = uri.strip_prefix("file://").unwrap_or(uri);
    let name = path.rsplit('/').next().filter(|n| !n.is_empty())?;
    let bytes = name.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match (bytes[i], bytes.get(i + 1..i + 3)) {
            (b'%', Some(hex)) => match u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16) {
                Ok(b) => {
                    out.push(b);
                    i += 3;
                    continue;
                }
                Err(_) => out.push(b'%'),
            },
            (b, _) => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// "Adwaita Sans 11" into ("Adwaita Sans", "11").
fn split_font(font: Option<String>) -> (Option<String>, Option<String>) {
    let Some(font) = font else {
        return (None, None);
    };
    match font.rsplit_once(' ') {
        Some((name, size)) if size.parse::<f32>().is_ok() => (Some(name.into()), Some(size.into())),
        _ => (Some(font), None),
    }
}

/// Fonts are kept as "name|size" so the module can format them.
fn join_font(name: Option<String>, size: Option<String>) -> Option<String> {
    name.map(|n| match size {
        Some(s) => format!("{n}|{s}"),
        None => n,
    })
}

fn ini(path: &Path) -> Vec<(String, String, String)> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut section = String::new();
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if let Some(s) = l.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = s.to_string();
                return None;
            }
            let (k, v) = l.split_once('=')?;
            Some((section.clone(), k.trim().to_string(), v.trim().to_string()))
        })
        .collect()
}

fn find(entries: &[(String, String, String)], section: &str, key: &str) -> Option<String> {
    entries
        .iter()
        .rev()
        .find(|(s, k, _)| s == section && k == key)
        .map(|(.., v)| v.clone())
        .filter(|v| !v.is_empty())
}

fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))
}

fn kde() -> Look {
    let dir = config_dir().unwrap_or_default();
    let globals = ini(&dir.join("kdeglobals"));
    let input = ini(&dir.join("kcminputrc"));
    let kwin = ini(&dir.join("kwinrc"));
    let font = find(&globals, "General", "font").map(|f| {
        let mut parts = f.split(',');
        let name = parts.next().unwrap_or_default().to_string();
        match parts.next() {
            Some(size) => format!("{name}|{size}"),
            None => name,
        }
    });
    Look {
        theme: find(&globals, "KDE", "widgetStyle").or(Some("Breeze".into())),
        icons: find(&globals, "Icons", "Theme").or(Some("breeze".into())),
        font: font.or(Some("Noto Sans|10".into())),
        cursor: find(&input, "Mouse", "cursorTheme").or(Some("breeze_cursors".into())),
        cursor_size: find(&input, "Mouse", "cursorSize").or(Some("24".into())),
        wm_theme: find(&kwin, "org.kde.kdecoration2", "theme")
            .map(|t| t.rsplit('.').next().unwrap_or(&t).to_string())
            .or(Some("Breeze".into())),
        wallpaper: ini(&dir.join("plasma-org.kde.plasma.desktop-appletsrc"))
            .iter()
            .find(|(s, k, _)| k == "Image" && s.ends_with("[Wallpaper][org.kde.image][General]"))
            .and_then(|(.., v)| file_name(v)),
        toolkit: Some("Qt"),
    }
}

fn gtk_ini() -> Look {
    let dir = config_dir().unwrap_or_default();
    let entries = ["gtk-4.0", "gtk-3.0"]
        .iter()
        .map(|d| ini(&dir.join(d).join("settings.ini")))
        .find(|e| !e.is_empty())
        .unwrap_or_default();
    let get = |k| find(&entries, "Settings", k);
    let (font, size) = split_font(get("gtk-font-name"));
    Look {
        theme: get("gtk-theme-name"),
        icons: get("gtk-icon-theme-name"),
        font: join_font(font, size),
        cursor: get("gtk-cursor-theme-name"),
        cursor_size: get("gtk-cursor-theme-size"),
        wm_theme: None,
        wallpaper: None,
        toolkit: (!entries.is_empty()).then_some("GTK"),
    }
}

/// The terminal's font and size, from wherever that terminal keeps it.
#[cfg(unix)]
pub fn terminal_font() -> Option<(String, Option<String>)> {
    #[cfg(target_os = "macos")]
    if let Some(font) = crate::macos::terminal_font() {
        return Some(font);
    }
    let var = |k: &str| std::env::var_os(k).is_some();
    let terminal = crate::env::terminal().unwrap_or_default().to_lowercase();
    let config = config_dir()?;
    if var("KITTY_WINDOW_ID") || terminal.contains("kitty") {
        let text = std::fs::read_to_string(config.join("kitty/kitty.conf")).unwrap_or_default();
        let get = |key: &str| {
            text.lines()
                .rev()
                .filter_map(|l| l.trim().strip_prefix(key))
                .find(|rest| rest.starts_with(char::is_whitespace))
                .map(|rest| rest.trim().to_string())
        };
        return Some((
            get("font_family").unwrap_or("monospace".into()),
            Some(get("font_size").unwrap_or("11".into())),
        ));
    }
    if var("ALACRITTY_WINDOW_ID") || var("ALACRITTY_SOCKET") || terminal.contains("alacritty") {
        let text =
            std::fs::read_to_string(config.join("alacritty/alacritty.toml")).unwrap_or_default();
        let table: toml::Table = text.parse().unwrap_or_default();
        let font = table.get("font");
        let family = font
            .and_then(|f| f.get("normal"))
            .and_then(|n| n.get("family"))
            .and_then(|f| f.as_str())
            .unwrap_or("monospace");
        let size = font
            .and_then(|f| f.get("size"))
            .and_then(|s| s.as_float().or(s.as_integer().map(|i| i as f64)));
        return Some((family.to_string(), Some(size.unwrap_or(11.25).to_string())));
    }
    if std::env::var("TERM").is_ok_and(|t| t.starts_with("foot")) || terminal.contains("foot") {
        let font = find(&ini(&config.join("foot/foot.ini")), "main", "font")
            .unwrap_or("monospace:size=8".into());
        let first = font.split(',').next().unwrap_or_default();
        let (name, opts) = first.split_once(':').unwrap_or((first, ""));
        let size = opts
            .split(':')
            .find_map(|o| o.strip_prefix("size="))
            .map(str::to_string);
        return Some((name.to_string(), size));
    }
    if var("KONSOLE_VERSION") || terminal.contains("konsole") {
        let rc = ini(&config.join("konsolerc"));
        let profile = find(&rc, "Desktop Entry", "DefaultProfile");
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/share")))?;
        let font = profile
            .and_then(|p| find(&ini(&data.join("konsole").join(p)), "Appearance", "Font"))
            .or_else(|| find(&ini(&config.join("kdeglobals")), "General", "fixed"))
            .unwrap_or("Hack,10".into());
        let mut parts = font.split(',');
        let name = parts.next().unwrap_or_default().to_string();
        return Some((name, parts.next().map(str::to_string)));
    }
    let mut s = Settings::load();
    let system_mono = |s: &mut Settings| {
        split_font(s.string((GNOME_IFACE.0, GNOME_IFACE.1, "monospace-font-name")))
    };
    let pair = |(name, size): (Option<String>, Option<String>)| Some((name?, size));
    if var("PTYXIS_VERSION") || terminal.contains("ptyxis") {
        let dir = "/org/gnome/Ptyxis/";
        let schema = "org.gnome.Ptyxis";
        if s.bool((schema, dir, "use-system-font")) == Some(false) {
            return pair(split_font(s.string((schema, dir, "font-name"))));
        }
        return pair(system_mono(&mut s));
    }
    if var("GNOME_TERMINAL_SCREEN")
        || terminal.contains("gnome-terminal")
        || terminal.contains("gnome terminal")
    {
        let root = "/org/gnome/terminal/legacy/profiles:/";
        let uuid = s.string(("org.gnome.Terminal.ProfilesList", root, "default"));
        if let Some(uuid) = uuid {
            let dir = format!("{root}:{uuid}/");
            let schema = "org.gnome.Terminal.Legacy.Profile";
            if s.bool((schema, &dir, "use-system-font")) == Some(false) {
                return pair(split_font(s.string((schema, &dir, "font"))));
            }
        }
        return pair(system_mono(&mut s));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts() {
        assert_eq!(
            split_font(Some("Adwaita Sans 11".into())),
            (Some("Adwaita Sans".into()), Some("11".into()))
        );
        assert_eq!(
            split_font(Some("Inter".into())),
            (Some("Inter".into()), None)
        );
    }
}
