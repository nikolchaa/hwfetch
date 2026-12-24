use hwinfo_core::{BatteryState, DiskKind, Gpu, GpuKind, Section};

use crate::config::{Config, GpuType, Module, SizeUnit};
use crate::info::Info;

pub type Vars = Vec<(&'static str, String)>;

pub const BUILTIN: &[&str] = &[
    "title",
    "underline",
    "break",
    "palette",
    "os",
    "host",
    "kernel",
    "uptime",
    "packages",
    "shell",
    "display",
    "de",
    "wm",
    "wm_theme",
    "theme",
    "icons",
    "font",
    "cursor",
    "terminal",
    "terminal_font",
    "cpu",
    "gpu",
    "memory",
    "swap",
    "disk",
    "battery",
    "power_adapter",
    "locale",
    "local_ip",
    "loadavg",
    "processes",
    "users",
    "datetime",
    "terminal_size",
    "init",
    "editor",
    "dns",
    "brightness",
    "sound",
    "bluetooth",
    "bios",
    "board",
    "chassis",
    "cpu_cache",
    "wallpaper",
    "media",
    "wifi",
    "cpu_usage",
    "disk_io",
    "net_io",
    "public_ip",
    "weather",
    "vulkan",
    "opengl",
    "opencl",
    "physical_disk",
    "physical_memory",
    "tpm",
    "bootmgr",
    "login_manager",
    "keyboard",
    "mouse",
    "gamepad",
    "camera",
    "btrfs",
    "terminal_theme",
    "version",
];

pub fn section(module: &str) -> Option<Section> {
    Some(match module {
        "os" | "kernel" | "uptime" => Section::Os,
        "host" | "bios" | "board" | "chassis" => Section::Board,
        "cpu" | "cpu_cache" => Section::Cpu,
        "gpu" => Section::Gpu,
        "memory" | "swap" => Section::Memory,
        "disk" => Section::Storage,
        "display" => Section::Display,
        "battery" => Section::Battery,
        "physical_disk" => Section::Storage,
        "physical_memory" => Section::Memory,
        _ => return None,
    })
}

/// Modules whose section has to be scanned at full detail.
pub fn full_detail(module: &str) -> bool {
    matches!(module, "physical_disk" | "physical_memory")
}

/// Which way a module's percentage gets worse, for usage colours.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Worse {
    Higher,
    Lower,
    Neither,
}

/// The value a module's `{bar}` and usage colour follow.
pub fn gauge(module: &str) -> Option<(&'static str, Worse)> {
    Some(match module {
        "memory" | "swap" | "disk" | "cpu_usage" | "btrfs" => ("percent", Worse::Higher),
        "battery" => ("percent", Worse::Lower),
        "wifi" => ("signal", Worse::Lower),
        "brightness" => ("percent", Worse::Neither),
        _ => return None,
    })
}

pub struct Units {
    unit: SizeUnit,
    precision: usize,
    bar_width: usize,
    bar_full: String,
    bar_empty: String,
}

impl Units {
    pub fn new(cfg: &Config) -> Units {
        Units {
            unit: cfg.general.size_unit,
            precision: cfg.general.precision,
            bar_width: cfg.usage.bar_width,
            bar_full: cfg.usage.bar_full.clone(),
            bar_empty: cfg.usage.bar_empty.clone(),
        }
    }

    /// The filled and empty parts of `{bar}` at `percent`.
    pub fn bar(&self, percent: f64) -> (String, String) {
        let full = ((percent.clamp(0.0, 100.0) * self.bar_width as f64 / 100.0).round() as usize)
            .min(self.bar_width);
        (
            self.bar_full.repeat(full),
            self.bar_empty.repeat(self.bar_width - full),
        )
    }

    pub fn size(&self, mb: u64) -> String {
        let (value, unit) = match self.unit {
            SizeUnit::Binary => (mb as f64 / 1024.0, "GiB"),
            SizeUnit::Decimal => (mb as f64 * 1.048576 / 1000.0, "GB"),
        };
        format!("{value:.0$} {unit}", self.precision)
    }

    fn usage(&self, vars: &mut Vars, used: u64, total: u64, available: Option<u64>) {
        vars.push(("used", self.size(used)));
        vars.push(("total", self.size(total)));
        vars.push((
            "percent",
            (used * 100).checked_div(total).unwrap_or(0).to_string(),
        ));
        if let Some(a) = available {
            vars.push(("available", self.size(a)));
        }
    }
}

fn opt(vars: &mut Vars, key: &'static str, value: Option<impl ToString>) {
    if let Some(v) = value {
        vars.push((key, v.to_string()));
    }
}

fn ghz(mhz: u32) -> String {
    format!("{:.2} GHz", mhz as f64 / 1000.0)
}

/// One entry per line the module prints; empty when there's nothing to show.
pub fn collect(name: &str, info: &Info, module: &Module, units: &Units) -> Vec<Vars> {
    let mut lines = values(name, info, module, units);
    if let Some((key, _)) = gauge(name) {
        for vars in &mut lines {
            let percent = vars
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.parse::<f64>());
            if let Some(Ok(p)) = percent {
                let (full, empty) = units.bar(p);
                vars.push(("bar", full + &empty));
            }
        }
    }
    lines
}

fn values(name: &str, info: &Info, module: &Module, units: &Units) -> Vec<Vars> {
    let mut out = Vec::new();
    match name {
        "title" => out.push(vec![
            ("user", info.user.clone().unwrap_or_default()),
            ("host", info.host.clone().unwrap_or_default()),
        ]),
        "os" => {
            if let Some(os) = &info.os {
                let name = match crate::logo::ubuntu_flavour(os) {
                    Some((_, flavour)) => os.name.replacen("Ubuntu", flavour, 1),
                    None => os.name.clone(),
                };
                // Windows 11 still reports version 10.0; its product name knows.
                let (version, edition) = match os.long_version.as_deref().and_then(windows_release)
                {
                    Some((version, edition)) => (version, Some(edition)),
                    None => (os.version.as_str(), os.edition.as_deref()),
                };
                let mut v = vec![
                    ("name", name),
                    ("version", version.to_string()),
                    ("arch", os.architecture.clone()),
                ];
                opt(&mut v, "edition", edition.filter(|e| !e.is_empty()));
                opt(&mut v, "codename", os.codename.as_ref());
                opt(&mut v, "build", os.build.as_ref());
                opt(&mut v, "id", os.distribution_id.as_ref());
                opt(&mut v, "kernel", os.kernel_version.as_ref());
                out.push(v);
            }
        }
        "host" => {
            if let Some(b) = &info.board {
                let s = &b.system;
                let mut v = Vars::new();
                opt(
                    &mut v,
                    "vendor",
                    s.manufacturer.as_ref().or(b.manufacturer.as_ref()),
                );
                opt(&mut v, "product", s.product.as_ref().or(b.product.as_ref()));
                opt(&mut v, "version", s.version.as_ref());
                opt(&mut v, "board", b.product.as_ref());
                out.push(v);
            }
        }
        "kernel" => {
            if let Some(release) = info.os.as_ref().and_then(|o| o.kernel_version.clone()) {
                out.push(vec![("release", release)]);
            }
        }
        "uptime" => {
            if let Some(os) = &info.os {
                let s = os.uptime_secs;
                out.push(vec![
                    ("pretty", uptime(s)),
                    ("days", (s / 86400).to_string()),
                    ("hours", (s % 86400 / 3600).to_string()),
                    ("minutes", (s % 3600 / 60).to_string()),
                    ("seconds", (s % 60).to_string()),
                ]);
            }
        }
        "shell" => {
            if let Some(s) = &info.shell {
                let mut v = vec![("name", s.name.clone())];
                opt(&mut v, "version", s.version.as_ref());
                out.push(v);
            }
        }
        "de" => match (&info.desktop, &info.session) {
            (Some(d), s) => {
                let mut v = vec![("name", d.clone())];
                opt(&mut v, "session", s.as_ref());
                opt(&mut v, "version", info.desktop_version.as_ref());
                out.push(v);
            }
            (None, Some(s)) => out.push(vec![("name", s.clone())]),
            _ => {}
        },
        "packages" => {
            if !info.packages.is_empty() {
                let pretty = info
                    .packages
                    .iter()
                    .map(|(name, n)| format!("{n} ({name})"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let total: u64 = info.packages.iter().map(|(_, n)| n).sum();
                let mut v = vec![("pretty", pretty), ("total", total.to_string())];
                for (name, n) in &info.packages {
                    v.push((name, n.to_string()));
                }
                out.push(v);
            }
        }
        "wm" => {
            if let Some(wm) = &info.wm {
                let mut v = vec![("name", wm.clone())];
                opt(&mut v, "session", info.session.as_ref());
                out.push(v);
            }
        }
        "wm_theme" | "theme" | "icons" | "font" | "cursor" => {
            let Some(look) = &info.look else { return out };
            let toolkit = look.toolkit.map(str::to_string);
            let v = match name {
                "wm_theme" => look.wm_theme.clone().map(|n| vec![("name", n)]),
                "theme" => look.theme.clone().map(|n| vec![("name", n)]),
                "icons" => look.icons.clone().map(|n| vec![("name", n)]),
                "font" => look.font.as_ref().map(|f| {
                    let (name, size) = f.split_once('|').unwrap_or((f, ""));
                    vec![("name", name.to_string()), ("size", size.to_string())]
                }),
                _ => look.cursor.clone().map(|n| {
                    let mut v = vec![("name", n)];
                    opt(&mut v, "size", look.cursor_size.as_ref());
                    v
                }),
            };
            if let Some(mut v) = v {
                opt(&mut v, "toolkit", toolkit);
                out.push(v);
            }
        }
        "locale" => {
            if let Some(l) = &info.locale {
                out.push(vec![("name", l.clone())]);
            }
        }
        "local_ip" => {
            if let Some(ip) = &info.local_ip {
                out.push(vec![
                    ("interface", ip.interface.clone()),
                    ("ip", ip.address.clone()),
                    ("prefix", ip.prefix.to_string()),
                ]);
            }
        }
        "terminal" => {
            if let Some(t) = &info.terminal {
                out.push(vec![("name", t.clone())]);
            }
        }
        "cpu" => {
            for cpu in &info.cpu {
                let mut v = vec![
                    ("model", cpu.model.clone()),
                    ("vendor", vendor(&cpu.manufacturer).to_string()),
                    ("threads", cpu.threads.to_string()),
                    ("arch", cpu.architecture.clone()),
                ];
                opt(&mut v, "cores", cpu.physical_cores);
                if cpu.max_frequency > 0 {
                    v.push(("freq", ghz(cpu.max_frequency)));
                }
                opt(&mut v, "base_freq", cpu.base_frequency.map(ghz));
                if uses(module, "temp") {
                    opt(&mut v, "temp", crate::extra::cpu_temp());
                }
                out.push(v);
            }
        }
        "gpu" => {
            for gpu in gpus(&info.gpu, module.kinds.as_deref().unwrap_or(&[])) {
                let kind = match gpu.kind {
                    GpuKind::Discrete => "Discrete",
                    GpuKind::Integrated => "Integrated",
                    GpuKind::Virtual => "Virtual",
                    GpuKind::Cpu => "Software",
                    _ => "",
                };
                let mut v = vec![
                    ("model", gpu.model.clone()),
                    ("vendor", gpu.manufacturer.clone()),
                    ("kind", kind.to_string()),
                ];
                opt(
                    &mut v,
                    "vram",
                    gpu.vram_mb.filter(|&m| m > 0).map(|m| units.size(m)),
                );
                opt(&mut v, "driver", gpu.driver_version.as_ref());
                if uses(module, "temp") {
                    opt(
                        &mut v,
                        "temp",
                        crate::extra::gpu_temp(gpu.pci_bus.as_deref()),
                    );
                }
                out.push(v);
            }
        }
        "memory" => {
            if let Some(m) = &info.memory {
                let mut v = Vars::new();
                units.usage(&mut v, m.used_mb, m.total_mb, Some(m.available_mb));
                out.push(v);
            }
        }
        "swap" => {
            if let Some(m) = info.memory.as_ref().filter(|m| m.swap_total_mb > 0) {
                let mut v = Vars::new();
                units.usage(&mut v, m.swap_used_mb, m.swap_total_mb, None);
                out.push(v);
            }
        }
        "disk" => {
            let mounts = module.mounts.as_deref().unwrap_or(&[]);
            let all = mounts.iter().any(|m| m == "*");
            let mut seen = Vec::new();
            for vol in &info.volumes {
                if !all && !mounts.contains(&vol.mount_point) {
                    continue;
                }
                if let Some(id) = &vol.filesystem_id {
                    if seen.contains(&id) {
                        continue;
                    }
                    seen.push(id);
                }
                let mut v = vec![("mount", vol.mount_point.clone())];
                units.usage(&mut v, vol.used_mb, vol.total_mb, Some(vol.available_mb));
                opt(&mut v, "fs", vol.file_system.as_ref());
                opt(&mut v, "name", vol.name.as_ref());
                out.push(v);
            }
        }
        "display" => {
            for d in &info.displays {
                let r = &d.resolution;
                let mut v = vec![
                    ("width", r.width.to_string()),
                    ("height", r.height.to_string()),
                ];
                opt(&mut v, "name", d.model.as_ref());
                opt(&mut v, "vendor", d.manufacturer.as_ref());
                opt(
                    &mut v,
                    "refresh",
                    r.refresh_rate_hz.map(|hz| format!("{}", hz.round())),
                );
                opt(
                    &mut v,
                    "inches",
                    d.diagonal_inches.map(|i| format!("{}", i.round())),
                );
                opt(
                    &mut v,
                    "ppi",
                    d.diagonal_inches.filter(|&i| i > 0.0).map(|i| {
                        let pixels = (r.width as f64).hypot(r.height as f64);
                        format!("{:.0}", pixels / i)
                    }),
                );
                let internal = d.is_internal.or_else(|| {
                    let connector = d.name.as_deref()?;
                    Some(
                        ["eDP", "LVDS", "DSI"]
                            .iter()
                            .any(|p| connector.starts_with(p)),
                    )
                });
                opt(
                    &mut v,
                    "kind",
                    internal.map(|i| if i { "Built-in" } else { "External" }),
                );
                if d.scale_factor > 0.0 && d.scale_factor != 1.0 {
                    v.push(("scale", format!("{}x", d.scale_factor)));
                }
                opt(&mut v, "year", d.manufacture_year);
                opt(&mut v, "connection", d.name.as_deref().and_then(connection));
                // What the desktop knows fills the gaps, then the output's name.
                let screen = info
                    .screens
                    .iter()
                    .find(|(name, _)| Some(name) == d.name.as_ref());
                let more = screen.into_iter().flat_map(|(_, vars)| vars.clone());
                for (key, value) in more.chain(d.name.clone().map(|n| ("name", n))) {
                    if v.iter().all(|(k, _)| *k != key) {
                        v.push((key, value));
                    }
                }
                out.push(v);
            }
        }
        "battery" => {
            for b in &info.batteries {
                let state = match b.state {
                    BatteryState::Charging => "Charging",
                    BatteryState::Discharging => "Discharging",
                    BatteryState::Full => "Full",
                    _ => "",
                };
                let mut v = vec![
                    ("percent", format!("{:.0}", b.charge_percent)),
                    ("state", state.to_string()),
                ];
                opt(&mut v, "model", b.model.as_ref());
                opt(&mut v, "vendor", b.vendor.as_ref());
                opt(
                    &mut v,
                    "health",
                    b.health_percent.map(|h| format!("{h:.0}%")),
                );
                opt(&mut v, "cycles", b.cycle_count);
                out.push(v);
            }
        }
        "physical_disk" => {
            for d in &info.disks {
                let mut v = vec![("device", d.device.clone())];
                opt(&mut v, "model", d.model.as_ref().or(d.vendor.as_ref()));
                opt(&mut v, "vendor", d.vendor.as_ref());
                opt(&mut v, "size", d.size_mb.map(|mb| units.size(mb)));
                opt(
                    &mut v,
                    "kind",
                    match d.kind {
                        DiskKind::Ssd => Some("SSD"),
                        DiskKind::Hdd => Some("HDD"),
                        _ => None,
                    },
                );
                opt(&mut v, "bus", d.bus.as_ref());
                opt(&mut v, "table", d.partition_table.as_ref());
                opt(&mut v, "firmware", d.firmware_revision.as_ref());
                if d.is_removable == Some(true) {
                    v.push(("removable", "Removable".into()));
                }
                out.push(v);
            }
        }
        "physical_memory" => {
            if let Some(m) = &info.memory {
                for module in &m.modules {
                    let mut v = Vars::new();
                    opt(&mut v, "size", module.capacity_mb.map(|mb| units.size(mb)));
                    opt(&mut v, "type", module.memory_type.as_ref());
                    opt(
                        &mut v,
                        "speed",
                        module.configured_speed_mts.or(module.speed_mts),
                    );
                    opt(&mut v, "rated_speed", module.speed_mts);
                    opt(&mut v, "vendor", module.manufacturer.as_ref());
                    opt(&mut v, "part", module.part_number.as_ref());
                    opt(&mut v, "slot", module.slot.as_ref());
                    opt(&mut v, "form", module.form_factor.as_ref());
                    out.push(v);
                }
            }
        }
        _ => {
            if let Some((_, lines)) = info.slow.iter().find(|(n, _)| *n == name) {
                return lines.clone();
            }
            if crate::slow::PROBES.iter().any(|(n, _)| *n == name) {
                return out;
            }
            match crate::extra::inline(name, info, module, units) {
                Some(lines) => return lines,
                None => out.push(Vars::new()),
            }
        }
    }
    out
}

/// Whether the module's label or format mentions `{name}`, for values that
/// cost something to read.
fn uses(module: &Module, name: &str) -> bool {
    let needle = format!("{{{name}}}");
    [&module.format, &module.label]
        .iter()
        .any(|f| f.as_deref().is_some_and(|f| f.contains(&needle)))
}

/// How a screen is plugged in, from its Linux connector: "HDMI" for "HDMI-A-1".
fn connection(connector: &str) -> Option<&'static str> {
    Some(match connector.split_once('-')?.0 {
        "HDMI" => "HDMI",
        "DP" => "DisplayPort",
        "DVI" => "DVI",
        "VGA" => "VGA",
        "eDP" => "eDP",
        "LVDS" => "LVDS",
        "DSI" => "DSI",
        "Virtual" => "Virtual",
        _ => return None,
    })
}

/// The release and edition in a Windows product name: "11" and "Pro" for
/// "Windows 11 Pro", "Server 2022" and "Datacenter" for that server.
fn windows_release(product: &str) -> Option<(&str, &str)> {
    let rest = product.strip_prefix("Windows ")?;
    let number = rest.find(|c: char| c.is_ascii_digit())?;
    let end = rest[number..].find(' ').map_or(rest.len(), |i| number + i);
    Some((&rest[..end], rest[end..].trim_start()))
}

/// The GPUs of the listed kinds, in the order the kinds are listed. With none
/// listed, every real GPU as the system orders them. Windows always adds its
/// software renderer to those, so it only counts when there's nothing else.
fn gpus<'a>(all: &'a [Gpu], kinds: &[GpuType]) -> Vec<&'a Gpu> {
    if kinds.is_empty() {
        let any_real = all.iter().any(|g| g.kind != GpuKind::Cpu);
        return all
            .iter()
            .filter(|g| !any_real || g.kind != GpuKind::Cpu)
            .collect();
    }
    let place = |g: &Gpu| kinds.iter().position(|&k| k == gpu_type(g.kind));
    let mut shown: Vec<&Gpu> = all.iter().filter(|g| place(g).is_some()).collect();
    shown.sort_by_key(|g| place(g));
    shown
}

fn gpu_type(kind: GpuKind) -> GpuType {
    match kind {
        GpuKind::Discrete => GpuType::Discrete,
        GpuKind::Integrated => GpuType::Integrated,
        GpuKind::Virtual => GpuType::Virtual,
        GpuKind::Cpu => GpuType::Software,
        _ => GpuType::Unknown,
    }
}

fn vendor(raw: &str) -> &str {
    match raw {
        "AuthenticAMD" | "AMDisbetter!" => "AMD",
        "GenuineIntel" | "GenuineIotel" => "Intel",
        "CentaurHauls" => "Centaur",
        "HygonGenuine" => "Hygon",
        "  Shanghai  " => "Zhaoxin",
        other => other.trim(),
    }
}

fn uptime(secs: u64) -> String {
    let (days, hours, mins) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60);
    let unit = |n: u64, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    let mut parts = Vec::new();
    if days > 0 {
        parts.push(unit(days, "day"));
    }
    if hours > 0 {
        parts.push(unit(hours, "hour"));
    }
    parts.push(unit(mins, "min"));
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use hwinfo_core::GpuApiSupport;

    #[test]
    fn windows_releases() {
        let cases = [
            ("Windows 11 Pro", Some(("11", "Pro"))),
            (
                "Windows 10 Enterprise LTSC 2021",
                Some(("10", "Enterprise LTSC 2021")),
            ),
            (
                "Windows Server 2022 Datacenter",
                Some(("Server 2022", "Datacenter")),
            ),
            ("Windows 11", Some(("11", ""))),
            ("Ubuntu 24.04 LTS", None),
        ];
        for (product, release) in cases {
            assert_eq!(windows_release(product), release, "{product}");
        }
    }

    const NVIDIA: (&str, GpuKind) = ("RTX 4060", GpuKind::Discrete);
    const INTEL: (&str, GpuKind) = ("UHD Graphics", GpuKind::Integrated);
    const VIRTIO: (&str, GpuKind) = ("Virtio GPU", GpuKind::Virtual);
    const NOUVEAU: (&str, GpuKind) = ("GeForce GTX 1060", GpuKind::Unknown);
    const SOFTWARE: (&str, GpuKind) = ("Basic Render Driver", GpuKind::Cpu);

    /// The value of `key` in each line when the scan lists `adapters` and the
    /// module's table holds `config`.
    fn gpu_lines(key: &str, adapters: &[(&str, GpuKind)], config: &str) -> Vec<String> {
        let gpu = |&(model, kind): &(&str, GpuKind)| -> Gpu {
            serde_json::from_value(serde_json::json!({
                "manufacturer": "",
                "model": model,
                "kind": kind,
                "api": GpuApiSupport::default(),
            }))
            .unwrap()
        };
        let info = Info {
            gpu: adapters.iter().map(gpu).collect(),
            ..Info::default()
        };
        let module: Module = toml::from_str(config).unwrap();
        let units = Units::new(&crate::config::defaults());
        collect("gpu", &info, &module, &units)
            .iter()
            .filter_map(|vars| vars.iter().find(|(k, _)| *k == key))
            .map(|(_, value)| value.clone())
            .collect()
    }

    #[test]
    fn software_gpus_show_only_without_a_real_one() {
        let models = |adapters: &[(&str, GpuKind)]| gpu_lines("model", adapters, "");

        assert_eq!(models(&[NVIDIA, INTEL, SOFTWARE]), [NVIDIA.0, INTEL.0]);
        assert_eq!(models(&[SOFTWARE, VIRTIO]), [VIRTIO.0]);
        assert_eq!(models(&[SOFTWARE, NOUVEAU]), [NOUVEAU.0]);
        assert_eq!(models(&[SOFTWARE]), [SOFTWARE.0]);
        assert!(models(&[]).is_empty());
    }

    #[test]
    fn kinds_pick_the_gpus_and_their_order() {
        let arc = ("Arc A770", GpuKind::Discrete);
        let all = [INTEL, NVIDIA, arc, NOUVEAU, SOFTWARE];
        let models = |config| gpu_lines("model", &all, config);

        assert_eq!(models("kinds = []"), [INTEL.0, NVIDIA.0, arc.0, NOUVEAU.0]);
        assert_eq!(
            models(r#"kinds = ["discrete", "integrated"]"#),
            [NVIDIA.0, arc.0, INTEL.0]
        );
        assert_eq!(models(r#"kinds = ["integrated"]"#), [INTEL.0]);
        assert_eq!(
            models(r#"kinds = ["software", "unknown", "software"]"#),
            [SOFTWARE.0, NOUVEAU.0]
        );
        assert!(models(r#"kinds = ["virtual"]"#).is_empty());
        assert!(toml::from_str::<Module>(r#"kinds = ["dedicated"]"#).is_err());
    }

    #[test]
    fn every_gpu_kind_but_unknown_has_a_name() {
        let all = [NVIDIA, INTEL, VIRTIO, SOFTWARE, NOUVEAU];
        let kinds = r#"kinds = ["discrete", "integrated", "virtual", "software", "unknown"]"#;
        assert_eq!(
            gpu_lines("kind", &all, kinds),
            ["Discrete", "Integrated", "Virtual", "Software", ""]
        );
    }

    #[test]
    fn displays_take_what_the_scan_lacks_from_the_desktop() {
        let display = |name: &str, model: Option<&str>| -> hwinfo_core::Display {
            serde_json::from_value(serde_json::json!({
                "name": name,
                "model": model,
                "resolution": { "width": 1920, "height": 1200 },
                "scaleFactor": 1.0,
                "positionX": 0,
                "positionY": 0,
                "isPrimary": true,
                "manufactureYear": 2022,
            }))
            .unwrap()
        };
        let screen = |output: &str| {
            let vars = vec![("name", "NE160WUM-NX6".into()), ("scale", "1.25x".into())];
            (output.to_string(), vars)
        };
        let info = Info {
            displays: vec![
                display("DISPLAY1", None),
                display("DISPLAY2", Some("M34WQ")),
                display("HDMI-A-1", None),
            ],
            screens: vec![screen("DISPLAY2"), screen("DISPLAY1")],
            ..Info::default()
        };
        let units = Units::new(&crate::config::defaults());
        let lines = collect("display", &info, &Module::default(), &units);
        let values = |key: &str| -> Vec<Option<&str>> {
            lines
                .iter()
                .map(|vars| {
                    let mut found = vars.iter().filter(|(k, _)| *k == key);
                    let value = found.next().map(|(_, v)| v.as_str());
                    assert!(found.next().is_none(), "{key} is there twice");
                    value
                })
                .collect()
        };
        assert_eq!(
            values("name"),
            [Some("NE160WUM-NX6"), Some("M34WQ"), Some("HDMI-A-1")]
        );
        assert_eq!(values("scale"), [Some("1.25x"), Some("1.25x"), None]);
        assert_eq!(values("connection"), [None, None, Some("HDMI")]);
        assert_eq!(values("year"), [Some("2022"); 3]);
    }

    #[test]
    fn uptime_words() {
        assert_eq!(uptime(59), "0 mins");
        assert_eq!(uptime(3660), "1 hour, 1 min");
        assert_eq!(uptime(2 * 86400 + 5 * 60), "2 days, 5 mins");
    }
}
