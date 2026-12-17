//! Modules that read a file or two, or ask a bus, beyond the hardware scan.
//! Each returns one set of placeholder values per line it prints.

use std::path::Path;

use crate::config::Module;
use crate::info::Info;
use crate::modules::{Units, Vars};

fn read(path: impl AsRef<Path>) -> Option<String> {
    let s = std::fs::read_to_string(path).ok()?;
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn entries(dir: &str) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn one(pairs: &[(&'static str, String)]) -> Vec<Vars> {
    vec![pairs
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .cloned()
        .collect()]
}

/// Modules cheap enough to run inline; `None` for names that aren't these.
pub fn inline(name: &str, info: &Info, module: &Module, units: &Units) -> Option<Vec<Vars>> {
    #[cfg(windows)]
    if let Some(lines) = crate::windows::module(name) {
        return Some(lines);
    }
    #[cfg(target_os = "macos")]
    if let Some(lines) = crate::macos::module(name) {
        return Some(lines);
    }
    if let Some(lines) = crate::system::module(name, units) {
        return Some(lines);
    }
    Some(match name {
        "loadavg" => loadavg(),
        "processes" => processes(),
        "users" => users(),
        "datetime" => datetime(module),
        "terminal_size" => terminal_size(),
        "init" => init(),
        "editor" => editor(),
        "dns" => dns(),
        "brightness" => brightness(),
        "power_adapter" => power_adapter(),
        "sound" => sound(),
        "bluetooth" => bluetooth(),
        "bios" => bios(info),
        "board" => board(info),
        "chassis" => chassis(info),
        "cpu_cache" => cpu_cache(info),
        "wallpaper" => info
            .look
            .as_ref()
            .and_then(|l| l.wallpaper.clone())
            .map(|w| one(&[("name", w)]))
            .unwrap_or_default(),
        _ => return None,
    })
}

fn loadavg() -> Vec<Vars> {
    #[cfg(target_os = "linux")]
    {
        let Some(text) = read("/proc/loadavg") else {
            return Vec::new();
        };
        let f: Vec<&str> = text.split_whitespace().collect();
        if f.len() < 3 {
            return Vec::new();
        }
        one(&[
            ("1m", f[0].into()),
            ("5m", f[1].into()),
            ("15m", f[2].into()),
        ])
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        let mut l = [0f64; 3];
        if unsafe { libc::getloadavg(l.as_mut_ptr(), 3) } != 3 {
            return Vec::new();
        }
        one(&[
            ("1m", format!("{:.2}", l[0])),
            ("5m", format!("{:.2}", l[1])),
            ("15m", format!("{:.2}", l[2])),
        ])
    }
    #[cfg(windows)]
    Vec::new()
}

fn processes() -> Vec<Vec<(&'static str, String)>> {
    let n = std::fs::read_dir("/proc")
        .map(|d| {
            d.flatten()
                .filter(|e| {
                    e.file_name()
                        .as_encoded_bytes()
                        .iter()
                        .all(u8::is_ascii_digit)
                })
                .count()
        })
        .unwrap_or(0);
    if n == 0 {
        return Vec::new();
    }
    let mut v = vec![("count", n.to_string())];
    // The fourth field of loadavg is running/total scheduling entities.
    if let Some(total) = read("/proc/loadavg").and_then(|l| {
        l.split_whitespace()
            .nth(3)?
            .split_once('/')
            .map(|(_, t)| t.to_string())
    }) {
        v.push(("threads", total));
    }
    vec![v]
}

/// Logged-in users from logind's state directory.
fn users() -> Vec<Vars> {
    let mut names: Vec<String> = entries("/run/systemd/users")
        .iter()
        .filter_map(|p| {
            let text = std::fs::read_to_string(p).ok()?;
            text.lines()
                .find_map(|l| l.strip_prefix("NAME="))
                .map(str::to_string)
        })
        .collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        return Vec::new();
    }
    one(&[
        ("names", names.join(", ")),
        ("count", names.len().to_string()),
    ])
}

fn datetime(_module: &Module) -> Vec<Vars> {
    #[cfg(unix)]
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return Vec::new();
        }
        const DAYS: [&str; 7] = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        one(&[
            ("year", (tm.tm_year + 1900).to_string()),
            ("month", format!("{:02}", tm.tm_mon + 1)),
            ("day", format!("{:02}", tm.tm_mday)),
            ("hour", format!("{:02}", tm.tm_hour)),
            ("minute", format!("{:02}", tm.tm_min)),
            ("second", format!("{:02}", tm.tm_sec)),
            ("weekday", DAYS[tm.tm_wday.rem_euclid(7) as usize].into()),
        ])
    }
    #[cfg(not(unix))]
    Vec::new()
}

fn terminal_size() -> Vec<Vars> {
    #[cfg(unix)]
    unsafe {
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) != 0 || ws.ws_col == 0 {
            return Vec::new();
        }
        let mut v = vec![
            ("columns", ws.ws_col.to_string()),
            ("rows", ws.ws_row.to_string()),
        ];
        if ws.ws_xpixel > 0 {
            v.push(("width", ws.ws_xpixel.to_string()));
            v.push(("height", ws.ws_ypixel.to_string()));
        }
        vec![v]
    }
    #[cfg(not(unix))]
    Vec::new()
}

fn init() -> Vec<Vars> {
    let Some(name) = read("/proc/1/comm") else {
        return Vec::new();
    };
    let mut v = vec![("name", name.clone())];
    if name == "systemd" {
        // The shared library systemd ships carries its version in the name.
        let version = [
            "/usr/lib64/systemd",
            "/usr/lib/systemd",
            "/usr/lib/x86_64-linux-gnu/systemd",
        ]
        .iter()
        .flat_map(|d| entries(d))
        .find_map(|p| {
            let n = p.file_name()?.to_string_lossy().into_owned();
            let rest = n.strip_prefix("libsystemd-shared-")?.strip_suffix(".so")?;
            Some(rest.split('-').next()?.to_string())
        });
        if let Some(version) = version {
            v.push(("version", version));
        }
    }
    vec![v]
}

fn editor() -> Vec<Vars> {
    let Some(path) = ["VISUAL", "EDITOR"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
    else {
        return Vec::new();
    };
    let name = Path::new(path.split_whitespace().next().unwrap_or(&path))
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.clone());
    one(&[("name", name), ("path", path)])
}

/// Name servers, looking past systemd-resolved's local stub when it's in use.
fn dns() -> Vec<Vars> {
    let servers = |path: &str| -> Vec<String> {
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.strip_prefix("nameserver"))
            .map(|s| s.trim().to_string())
            .collect()
    };
    let mut list = servers("/etc/resolv.conf");
    if list.iter().all(|s| s.starts_with("127.0.0.53")) {
        let upstream = servers("/run/systemd/resolve/resolv.conf");
        if !upstream.is_empty() {
            list = upstream;
        }
    }
    if list.is_empty() {
        return Vec::new();
    }
    one(&[("servers", list.join(", "))])
}

fn brightness() -> Vec<Vars> {
    entries("/sys/class/backlight")
        .iter()
        .filter_map(|p| {
            let now: f64 = read(p.join("brightness"))?.parse().ok()?;
            let max: f64 = read(p.join("max_brightness"))?.parse().ok()?;
            Some(vec![
                ("name", p.file_name()?.to_string_lossy().into_owned()),
                ("percent", format!("{:.0}", now * 100.0 / max.max(1.0))),
            ])
        })
        .collect()
}

fn power_adapter() -> Vec<Vars> {
    entries("/sys/class/power_supply")
        .iter()
        .filter(|p| read(p.join("type")).is_some_and(|t| t == "Mains" || t == "USB"))
        .filter_map(|p| {
            let online = read(p.join("online"))? == "1";
            let mut v = vec![
                ("name", p.file_name()?.to_string_lossy().into_owned()),
                (
                    "state",
                    if online { "Connected" } else { "Disconnected" }.into(),
                ),
            ];
            if let Some(uw) = read(p.join("power_now")).and_then(|w| w.parse::<f64>().ok()) {
                v.push(("watts", format!("{:.0}", uw / 1e6)));
            }
            Some(v)
        })
        .collect()
}

/// ALSA cards; the one with a stream playing right now is marked.
fn sound() -> Vec<Vars> {
    let Some(text) = read("/proc/asound/cards") else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|l| {
            let (num, rest) = l.trim_start().split_once(' ')?;
            let num: u32 = num.parse().ok()?;
            let name = rest.split_once(" - ")?.1.trim().to_string();
            let playing = entries(&format!("/proc/asound/card{num}"))
                .iter()
                .filter(|p| {
                    p.file_name()
                        .is_some_and(|n| n.to_string_lossy().ends_with('p'))
                })
                .any(|p| read(p.join("sub0/status")).is_some_and(|s| s.contains("RUNNING")));
            let mut v = vec![("name", name)];
            if playing {
                v.push(("active", "*".into()));
            }
            Some(v)
        })
        .collect()
}

/// Adapters and whether rfkill has them blocked.
fn bluetooth() -> Vec<Vars> {
    entries("/sys/class/bluetooth")
        .iter()
        .filter(|p| {
            !p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .contains(':')
        })
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            let blocked = entries(&p.display().to_string())
                .iter()
                .filter(|e| {
                    e.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("rfkill"))
                })
                .any(|e| {
                    read(e.join("soft")).as_deref() == Some("1")
                        || read(e.join("hard")).as_deref() == Some("1")
                });
            Some(vec![
                ("name", name),
                ("state", if blocked { "Off" } else { "On" }.into()),
            ])
        })
        .collect()
}

fn bios(info: &Info) -> Vec<Vars> {
    let Some(b) = info.board.as_ref() else {
        return Vec::new();
    };
    let bios = &b.bios;
    let mut v = Vec::new();
    let mut push = |k, val: &Option<String>| {
        if let Some(val) = val {
            v.push((k, val.clone()));
        }
    };
    push("vendor", &bios.vendor);
    push("version", &bios.version);
    push("date", &bios.release_date);
    push("mode", &bios.mode);
    if let Some(sb) = bios.secure_boot_enabled {
        v.push(("secure_boot", if sb { "On" } else { "Off" }.into()));
    }
    if v.is_empty() {
        return Vec::new();
    }
    vec![v]
}

fn board(info: &Info) -> Vec<Vars> {
    let Some(b) = info.board.as_ref() else {
        return Vec::new();
    };
    let mut v = Vec::new();
    for (k, val) in [
        ("vendor", &b.manufacturer),
        ("product", &b.product),
        ("version", &b.version),
    ] {
        if let Some(val) = val {
            v.push((k, val.clone()));
        }
    }
    if v.is_empty() {
        return Vec::new();
    }
    vec![v]
}

fn chassis(info: &Info) -> Vec<Vars> {
    let Some(c) = info.board.as_ref().map(|b| &b.chassis) else {
        return Vec::new();
    };
    let mut v = Vec::new();
    for (k, val) in [
        ("kind", &c.kind),
        ("vendor", &c.manufacturer),
        ("version", &c.version),
    ] {
        if let Some(val) = val {
            v.push((k, val.clone()));
        }
    }
    if v.is_empty() {
        return Vec::new();
    }
    vec![v]
}

fn kib(kb: u32) -> String {
    if kb >= 1024 && kb.is_multiple_of(1024) {
        format!("{} MiB", kb / 1024)
    } else {
        format!("{kb} KiB")
    }
}

fn cpu_cache(info: &Info) -> Vec<Vars> {
    info.cpu
        .iter()
        .map(|c| {
            let mut v = Vec::new();
            for (k, val) in [
                ("l1d", c.cache.l1d_kb),
                ("l1i", c.cache.l1i_kb),
                ("l2", c.cache.l2_kb),
                ("l3", c.cache.l3_kb),
            ] {
                if let Some(kb) = val {
                    v.push((k, kib(kb)));
                }
            }
            v
        })
        .filter(|v| !v.is_empty())
        .collect()
}

/// A temperature in °C from the first hwmon sensor whose driver is one of
/// `drivers`, trying the given inputs in order.
pub fn hwmon(drivers: &[&str], inputs: &[&str], device: Option<&Path>) -> Option<String> {
    let dirs = match device {
        Some(d) => entries(&d.join("hwmon").display().to_string()),
        None => entries("/sys/class/hwmon"),
    };
    dirs.iter()
        .filter(|d| {
            device.is_some() || read(d.join("name")).is_some_and(|n| drivers.contains(&n.as_str()))
        })
        .find_map(|d| {
            inputs.iter().find_map(|input| {
                let milli: f64 = read(d.join(format!("{input}_input")))?.parse().ok()?;
                Some(format!("{:.0}", milli / 1000.0))
            })
        })
}

/// The CPU package temperature: k10temp's Tctl, coretemp's package sensor,
/// or the SoC zone on Arm boards.
pub fn cpu_temp() -> Option<String> {
    let labelled = entries("/sys/class/hwmon").into_iter().find_map(|d| {
        let name = read(d.join("name"))?;
        if !["k10temp", "zenpower", "coretemp"].contains(&name.as_str()) {
            return None;
        }
        (1..=16).find_map(|i| {
            let label = read(d.join(format!("temp{i}_label")))?;
            if label == "Tctl" || label == "Tdie" || label.starts_with("Package id") {
                let milli: f64 = read(d.join(format!("temp{i}_input")))?.parse().ok()?;
                Some(format!("{:.0}", milli / 1000.0))
            } else {
                None
            }
        })
    });
    labelled.or_else(|| {
        hwmon(
            &[
                "k10temp",
                "zenpower",
                "coretemp",
                "cpu_thermal",
                "soc_thermal",
            ],
            &["temp1"],
            None,
        )
    })
}

/// The temperature of the GPU at `pci_bus`, from its driver's hwmon node.
pub fn gpu_temp(pci_bus: Option<&str>) -> Option<String> {
    let bus = pci_bus?;
    let device = Path::new("/sys/bus/pci/devices").join(bus);
    hwmon(&[], &["temp1", "temp2"], Some(&device))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_sizes() {
        assert_eq!(kib(32), "32 KiB");
        assert_eq!(kib(32768), "32 MiB");
    }
}
