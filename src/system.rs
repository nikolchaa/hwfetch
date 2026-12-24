//! Modules read straight from the kernel's files: firmware, input devices,
//! cameras and btrfs.

use std::path::Path;

use crate::modules::{Units, Vars};

fn read(path: impl AsRef<Path>) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.trim().to_string()).filter(|t| !t.is_empty())
}

fn entries(dir: impl AsRef<Path>) -> Vec<std::path::PathBuf> {
    let mut list: Vec<_> = std::fs::read_dir(dir)
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    list.sort();
    list
}

pub fn module(name: &str, units: &Units) -> Option<Vec<Vars>> {
    Some(match name {
        "version" => vec![vec![
            ("name", "hwfetch".into()),
            ("version", env!("CARGO_PKG_VERSION").into()),
        ]],
        "tpm" => tpm(),
        "bootmgr" => bootmgr(),
        "login_manager" => login_manager(),
        "keyboard" => inputs(Input::Keyboard),
        "mouse" => inputs(Input::Mouse),
        "gamepad" => inputs(Input::Gamepad),
        "camera" => cameras(),
        "btrfs" => btrfs(units),
        _ => return None,
    })
}

fn tpm() -> Vec<Vars> {
    #[cfg(windows)]
    return crate::windows::tpm();
    #[cfg(not(windows))]
    {
        let dir = Path::new("/sys/class/tpm/tpm0");
        if !dir.exists() {
            return Vec::new();
        }
        let version = match read(dir.join("tpm_version_major")).as_deref() {
            Some("2") => "2.0",
            Some("1") => "1.2",
            _ => return vec![vec![("state", "Present".into())]],
        };
        vec![vec![
            ("version", version.into()),
            ("state", "Present".into()),
        ]]
    }
}

const EFI_GLOBAL: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";

/// The UEFI boot entry this boot came from: its name and the loader's file.
fn bootmgr() -> Vec<Vars> {
    let var =
        |name: &str| std::fs::read(format!("/sys/firmware/efi/efivars/{name}-{EFI_GLOBAL}")).ok();
    let Some(current) = var("BootCurrent").filter(|c| c.len() >= 6) else {
        return Vec::new();
    };
    let n = u16::from_le_bytes([current[4], current[5]]);
    let Some(option) = var(&format!("Boot{n:04X}")) else {
        return Vec::new();
    };
    match load_option(option.get(4..).unwrap_or_default()) {
        Some((name, file)) => {
            let mut v = vec![("name", name)];
            if let Some(file) = file {
                v.push(("file", file));
            }
            vec![v]
        }
        None => Vec::new(),
    }
}

/// An `EFI_LOAD_OPTION`: attributes, the path list's length, a UTF-16
/// description, then device path nodes, one of which may name a file.
fn load_option(data: &[u8]) -> Option<(String, Option<String>)> {
    let path_len = u16::from_le_bytes([*data.get(4)?, *data.get(5)?]) as usize;
    let units: Vec<u16> = data
        .get(6..)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|&u| u != 0)
        .collect();
    let name = String::from_utf16_lossy(&units).trim().to_string();
    let mut at = 6 + (units.len() + 1) * 2;
    let end = (at + path_len).min(data.len());
    let mut file = None;
    while at + 4 <= end {
        let (kind, sub) = (data[at], data[at + 1]);
        let len = u16::from_le_bytes([data[at + 2], data[at + 3]]) as usize;
        if kind == 0x7f || len < 4 {
            break;
        }
        // Media device path, file path subtype.
        if kind == 4 && sub == 4 {
            let path: Vec<u16> = data
                .get(at + 4..at + len)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .take_while(|&u| u != 0)
                .collect();
            let path = String::from_utf16_lossy(&path);
            file = path.rsplit(['\\', '/']).next().map(str::to_string);
        }
        at += len;
    }
    (!name.is_empty()).then_some((name, file.filter(|f| !f.is_empty())))
}

fn login_manager() -> Vec<Vars> {
    let Ok(target) = std::fs::read_link("/etc/systemd/system/display-manager.service") else {
        return Vec::new();
    };
    let Some(unit) = target.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
        return Vec::new();
    };
    let name = match unit.as_str() {
        "gdm" | "gdm3" => "GDM",
        "sddm" => "SDDM",
        "lightdm" => "LightDM",
        "lxdm" => "LXDM",
        "xdm" => "XDM",
        "ly" => "Ly",
        "slim" => "SLiM",
        "cosmic-greeter" => "COSMIC Greeter",
        "plasmalogin" => "Plasma Login",
        other => other,
    };
    let mut v = vec![("name", name.to_string())];
    if let Ok(session) = std::env::var("XDG_SESSION_TYPE") {
        if !session.is_empty() {
            v.push(("session", session));
        }
    }
    vec![v]
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Input {
    Keyboard,
    Mouse,
    Gamepad,
}

fn inputs(kind: Input) -> Vec<Vars> {
    let devices = read("/proc/bus/input/devices").unwrap_or_default();
    input_names(&devices, kind)
        .into_iter()
        .map(|n| vec![("name", n)])
        .collect()
}

/// Input devices from the kernel's list, one per physical device: its
/// interfaces share a `Phys` path, and the first one says what it is, so a
/// mouse's macro keys don't make it a keyboard. A keyboard interface has the
/// `kbd` handler and key repeat, which power buttons and media keys lack.
fn input_names(text: &str, kind: Input) -> Vec<String> {
    // (device, interface number, name, what the interface is)
    let mut found: Vec<(String, u32, String, Option<Input>)> = Vec::new();
    for block in text.split("\n\n") {
        let field = |tag: &str| {
            block
                .lines()
                .find_map(|l| l.strip_prefix(tag))
                .unwrap_or_default()
        };
        let name = field("N: Name=").trim_matches('"').trim().to_string();
        if name.is_empty() {
            continue;
        }
        let phys = field("P: Phys=");
        let (base, interface) = match phys.rsplit_once("/input") {
            Some((base, n)) => (base, n.parse().unwrap_or(0)),
            None => (phys, 0),
        };
        let device = match (base, field("U: Uniq=")) {
            ("", "") => name.clone(),
            (base, uniq) => format!("{base}|{uniq}"),
        };
        let handlers: Vec<&str> = field("H: Handlers=").split_whitespace().collect();
        let ev = u64::from_str_radix(field("B: EV=").trim(), 16).unwrap_or(0);
        // Linux can take a virtual machine's mouse for a joystick as well.
        let role = if handlers.iter().any(|h| h.starts_with("mouse")) {
            Some(Input::Mouse)
        } else if handlers.iter().any(|h| h.starts_with("js")) {
            Some(Input::Gamepad)
        } else if handlers.contains(&"kbd") && ev & (1 << 20) != 0 {
            Some(Input::Keyboard)
        } else {
            None
        };
        found.push((device, interface, name, role));
    }
    let mut names: Vec<String> = Vec::new();
    for (device, ..) in &found {
        let parts = found.iter().filter(|(d, ..)| d == device);
        let first = parts
            .clone()
            .filter(|(.., r)| r.is_some())
            .min_by_key(|(_, n, ..)| *n);
        let is = match kind {
            Input::Gamepad => parts.clone().any(|(.., r)| *r == Some(Input::Gamepad)),
            _ => first.is_some_and(|(.., r)| *r == Some(kind)),
        };
        let Some((_, _, name, _)) = first.filter(|_| is) else {
            continue;
        };
        let name = tidy(name);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// The kernel joins the maker and product strings, which often repeats the
/// maker: "SteelSeries SteelSeries Rival 3".
pub fn tidy(name: &str) -> String {
    let mut words = name.split_whitespace();
    match (words.next(), words.next()) {
        (Some(a), Some(b)) if a.eq_ignore_ascii_case(b) => name[a.len()..].trim_start().to_string(),
        _ => name.to_string(),
    }
}

fn cameras() -> Vec<Vars> {
    let mut names: Vec<String> = Vec::new();
    for dev in entries("/sys/class/video4linux") {
        // Each camera has several nodes; the first one is the picture.
        if read(dev.join("index")).as_deref() != Some("0") {
            continue;
        }
        if let Some(name) = read(dev.join("name")) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names.into_iter().map(|n| vec![("name", n)]).collect()
}

fn btrfs(units: &Units) -> Vec<Vars> {
    let mb = |bytes: u64| bytes / (1024 * 1024);
    entries("/sys/fs/btrfs")
        .into_iter()
        .filter(|p| p.join("allocation").is_dir())
        .filter_map(|fs| {
            let used: u64 = ["data", "metadata", "system"]
                .iter()
                .filter_map(|k| {
                    read(fs.join("allocation").join(k).join("bytes_used"))?
                        .parse::<u64>()
                        .ok()
                })
                .sum();
            let devices = entries(fs.join("devices"));
            // Device sizes are in 512-byte sectors.
            let total: u64 = devices
                .iter()
                .filter_map(|d| read(d.join("size"))?.parse::<u64>().ok())
                .sum::<u64>()
                * 512;
            if total == 0 {
                return None;
            }
            let uuid = fs.file_name()?.to_string_lossy().into_owned();
            let label =
                read(fs.join("label")).unwrap_or_else(|| uuid[..8.min(uuid.len())].to_string());
            let profile = entries(fs.join("allocation/data"))
                .into_iter()
                .filter(|p| p.is_dir())
                .find_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
            let mut v = vec![
                ("label", label),
                ("used", units.size(mb(used))),
                ("total", units.size(mb(total))),
                ("percent", (used * 100 / total).to_string()),
                ("devices", devices.len().to_string()),
            ];
            if let Some(profile) = profile {
                v.push(("profile", profile));
            }
            Some(v)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    #[test]
    fn input_devices_are_told_apart() {
        let devices = [
            (
                "AT Translated Set 2 keyboard",
                "isa0060/serio0/input0",
                "sysrq kbd event0 leds",
                "120013",
            ),
            ("Power Button", "LNXPWRBN/button/input0", "kbd event1", "3"),
            (
                "Microsoft Vmbus HID-compliant Mouse",
                "",
                "mouse0 event2 js0",
                "1f",
            ),
            ("Rival 3", "usb-1/input0", "mouse1 event3", "17"),
            ("Rival 3", "usb-1/input1", "sysrq kbd event4 leds", "120013"),
            (
                "Wireless Controller",
                "usb-2/input3",
                "event5 js1",
                "20000b",
            ),
            (
                "Wireless Controller Touchpad",
                "usb-2/input3",
                "mouse2 event6",
                "b",
            ),
        ];
        let list = devices
            .map(|(name, phys, handlers, events)| {
                format!(
                    "N: Name=\"{name}\"\nP: Phys={phys}\nH: Handlers={handlers}\nB: EV={events}"
                )
            })
            .join("\n\n");
        assert_eq!(
            input_names(&list, Input::Keyboard),
            ["AT Translated Set 2 keyboard"]
        );
        assert_eq!(
            input_names(&list, Input::Mouse),
            ["Microsoft Vmbus HID-compliant Mouse", "Rival 3"]
        );
        assert_eq!(input_names(&list, Input::Gamepad), ["Wireless Controller"]);
    }

    #[test]
    fn repeated_maker() {
        assert_eq!(
            tidy("SteelSeries SteelSeries Rival 3"),
            "SteelSeries Rival 3"
        );
        assert_eq!(tidy("SONiX Draconic"), "SONiX Draconic");
    }

    #[test]
    fn efi_load_option() {
        let mut node = vec![4, 4];
        let path = utf16(r"\EFI\fedora\shimx64.efi");
        node.extend(((path.len() + 4) as u16).to_le_bytes());
        node.extend(&path);
        let mut paths = vec![2, 1, 4, 0];
        paths.extend(&node);
        paths.extend([0x7f, 0xff, 4, 0]);

        let mut option = 1u32.to_le_bytes().to_vec();
        option.extend((paths.len() as u16).to_le_bytes());
        option.extend(utf16("Fedora"));
        option.extend(&paths);
        assert_eq!(
            load_option(&option),
            Some(("Fedora".into(), Some("shimx64.efi".into())))
        );
    }
}
