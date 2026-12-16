use std::path::{Path, PathBuf};

#[derive(Default, Debug, Clone)]
pub struct Look {
    pub theme: Option<String>,
    pub icons: Option<String>,
    pub font: Option<String>,
    pub cursor: Option<String>,
    pub cursor_size: Option<String>,
    pub wm_theme: Option<String>,
    pub toolkit: Option<&'static str>,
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
    match current_desktop().as_str() {
        "KDE" => kde(),
        "X-Cinnamon" | "Cinnamon" => gsettings(&CINNAMON),
        "MATE" => gsettings(&MATE),
        "GNOME" | "Unity" | "ubuntu" | "Budgie" | "Pantheon" => gsettings(&GNOME),
        _ => gtk_ini(),
    }
}

/// A setting as (schema, dconf directory, key).
type Key = (&'static str, &'static str, &'static str);

struct Keys {
    theme: Key,
    icons: Key,
    font: Key,
    cursor: Key,
    cursor_size: Key,
    wm_theme: Key,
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
    fn get(&mut self, (schema, dir, key): Key) -> Option<(Vec<u8>, String)> {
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

    fn string(&mut self, key: Key) -> Option<String> {
        let (value, kind) = self.get(key)?;
        (kind == "s")
            .then(|| crate::gvdb::string(&value))
            .flatten()
            .filter(|s| !s.is_empty())
    }

    fn int(&mut self, key: Key) -> Option<i32> {
        let (value, kind) = self.get(key)?;
        (kind == "i").then(|| crate::gvdb::int32(&value)).flatten()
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
        toolkit: Some("GTK"),
    }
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
        toolkit: (!entries.is_empty()).then_some("GTK"),
    }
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
