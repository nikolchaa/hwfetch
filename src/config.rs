use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

pub const DEFAULT: &str = include_str!("../default-config.toml");

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub modules: Vec<String>,
    pub general: General,
    pub logo: Logo,
    pub colors: Colors,
    pub usage: Usage,
    #[serde(default)]
    pub module: HashMap<String, Module>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct General {
    pub separator: String,
    pub accent: String,
    pub size_unit: SizeUnit,
    pub precision: usize,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum SizeUnit {
    Binary,
    Decimal,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Logo {
    pub name: String,
    pub colors: Vec<ColorSpec>,
    pub position: Position,
    pub gap: usize,
    pub image: String,
    pub protocol: String,
    pub width: usize,
    pub tint: String,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    Left,
    Top,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(untagged)]
pub enum ColorSpec {
    Index(u8),
    Text(String),
}

impl ColorSpec {
    pub fn as_text(&self) -> String {
        match self {
            ColorSpec::Index(n) => n.to_string(),
            ColorSpec::Text(s) => s.clone(),
        }
    }
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Colors {
    pub title: String,
    pub underline: String,
    pub key: String,
    pub separator: String,
    pub value: String,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    pub colors: Vec<String>,
    pub levels: [u8; 2],
    pub temp_levels: [u8; 2],
    pub bar_width: usize,
    pub bar_full: String,
    pub bar_empty: String,
}

#[derive(Deserialize, Debug, Default, Clone)]
#[serde(deny_unknown_fields)]
pub struct Module {
    pub label: Option<String>,
    pub format: Option<String>,
    pub key_color: Option<String>,
    pub value_color: Option<String>,
    pub mounts: Option<Vec<String>>,
    /// The GPUs to show, in this order; empty for every real one.
    pub kinds: Option<Vec<GpuType>>,
    pub char: Option<String>,
    pub symbol: Option<String>,
    /// Sampling window for the rate modules, in milliseconds.
    pub interval: Option<u64>,
    /// Network timeout, in milliseconds.
    pub timeout: Option<u64>,
    pub url: Option<String>,
    pub location: Option<String>,
    pub command: Option<String>,
}

/// What `kinds` can list.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum GpuType {
    Discrete,
    Integrated,
    Virtual,
    Software,
    /// The system can't tell, like for an NVIDIA card on nouveau.
    Unknown,
}

#[cfg(test)]
pub fn defaults() -> Config {
    Config::deserialize(DEFAULT.parse::<toml::Table>().unwrap()).unwrap()
}

pub fn default_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("config.toml"))
}

pub fn config_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")));
    base.map(|b| b.join("hwfetch"))
}

/// Reads the user's file over the defaults. A missing file at the default
/// location is fine; one passed with `--config` must exist.
pub fn load(explicit: Option<&Path>) -> Result<Config, String> {
    let mut table: toml::Table = DEFAULT.parse().expect("default config parses");
    let path = explicit.map(Path::to_path_buf).or_else(default_path);
    if let Some(path) = &path {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let user: toml::Table = text
                    .parse()
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                merge(&mut table, user);
            }
            Err(e) if explicit.is_some() || e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("{}: {e}", path.display()));
            }
            Err(_) => {}
        }
    }
    Config::deserialize(table).map_err(|e| match path {
        Some(p) => format!("{}: {e}", p.display()),
        None => e.to_string(),
    })
}

fn merge(base: &mut toml::Table, over: toml::Table) {
    for (key, value) in over {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(b)), toml::Value::Table(o)) => merge(b, o),
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_loads() {
        let table: toml::Table = DEFAULT.parse().unwrap();
        let cfg = Config::deserialize(table).unwrap();
        for name in &cfg.modules {
            assert!(cfg.module.contains_key(name) || name == "break", "{name}");
        }
    }

    #[test]
    fn every_module_is_documented() {
        let table: toml::Table = DEFAULT.parse().unwrap();
        let cfg = Config::deserialize(table).unwrap();
        for name in crate::modules::BUILTIN.iter().filter(|n| **n != "break") {
            assert!(
                cfg.module.contains_key(*name),
                "no [module.{name}] in default-config.toml"
            );
        }
        for name in cfg.module.keys() {
            assert!(
                crate::modules::BUILTIN.contains(&name.as_str()),
                "[module.{name}] isn't a module"
            );
        }
    }

    #[test]
    fn user_values_override_defaults() {
        let mut table: toml::Table = DEFAULT.parse().unwrap();
        let user: toml::Table = "modules = [\"cpu\"]\n[module.cpu]\nlabel = \"Processor\"\n"
            .parse()
            .unwrap();
        merge(&mut table, user);
        let cfg = Config::deserialize(table).unwrap();
        assert_eq!(cfg.modules, ["cpu"]);
        let cpu = &cfg.module["cpu"];
        assert_eq!(cpu.label.as_deref(), Some("Processor"));
        assert!(cpu.format.is_some());
    }

    #[test]
    fn typos_are_reported() {
        let mut table: toml::Table = DEFAULT.parse().unwrap();
        merge(&mut table, "[colors]\nkye = \"red\"\n".parse().unwrap());
        assert!(Config::deserialize(table).is_err());
    }
}
