use hwinfo_core::{
    Battery, Board, Cpu, DetailLevel, Disk, Display, Gpu, Memory, Os, ScanOptions, Section,
    SystemInfo, Volume,
};

use std::time::{Duration, Instant};

use crate::env;

#[derive(Default)]
pub struct Info {
    pub user: Option<String>,
    pub host: Option<String>,
    pub os: Option<Os>,
    pub board: Option<Board>,
    pub cpu: Vec<Cpu>,
    pub gpu: Vec<Gpu>,
    pub memory: Option<Memory>,
    pub volumes: Vec<Volume>,
    pub disks: Vec<Disk>,
    pub displays: Vec<Display>,
    /// More `display` values, by the display's name in the scan.
    pub screens: Vec<(String, crate::modules::Vars)>,
    pub batteries: Vec<Battery>,
    pub shell: Option<env::Shell>,
    pub desktop: Option<String>,
    pub session: Option<String>,
    pub desktop_version: Option<String>,
    pub wm: Option<String>,
    pub look: Option<crate::desktop::Look>,
    pub packages: Vec<(&'static str, u64)>,
    pub locale: Option<String>,
    pub local_ip: Option<env::LocalIp>,
    pub terminal: Option<String>,
    pub timings: Vec<(String, Duration)>,
    pub slow: Vec<(String, Vec<crate::modules::Vars>)>,
    pub warnings: Vec<String>,
}

/// Scans `sections`, the ones in `full` at full detail.
pub fn gather(sections: &[Section], full: &[Section]) -> Info {
    let mut info = Info::default();
    let start = Instant::now();
    info.user = env::user();
    info.host = env::host();
    info.timings.push(("user, host".into(), start.elapsed()));

    for (section, scan, took) in scan(sections, full) {
        info.warnings.extend(scan.scan.warnings.iter().cloned());
        merge(&mut info, scan);
        info.timings.push((section, took));
    }
    info
}

/// The engine runs sections one after another; each of them is a handful of
/// direct reads, so running them side by side is free time.
fn scan(sections: &[Section], full: &[Section]) -> Vec<(String, SystemInfo, Duration)> {
    let timed = |sections: &[Section]| {
        let start = Instant::now();
        let detail = if sections.iter().any(|s| full.contains(s)) {
            DetailLevel::Full
        } else {
            DetailLevel::Summary
        };
        let info = hwinfo_core::scan_blocking(
            ScanOptions::new()
                .detail(detail)
                .sections(sections.iter().copied()),
        );
        let name = match sections {
            [one] => format!("{one:?}").to_lowercase(),
            _ => "scan".to_string(),
        };
        (name, info, start.elapsed())
    };
    match sections {
        [] => Vec::new(),
        [_] => vec![timed(sections)],
        _ => std::thread::scope(|s| {
            let handles: Vec<_> = sections
                .chunks(1)
                .map(|one| s.spawn(move || timed(one)))
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        }),
    }
}

fn merge(info: &mut Info, scan: SystemInfo) {
    if let Some(os) = scan.os {
        info.os = Some(os);
    }
    if let Some(board) = scan.board {
        info.board = Some(board);
    }
    if let Some(cpu) = scan.cpu {
        info.cpu = cpu;
    }
    if let Some(gpu) = scan.gpu {
        info.gpu = gpu;
    }
    if let Some(memory) = scan.memory {
        info.memory = Some(memory);
    }
    if let Some(storage) = scan.storage {
        info.volumes = storage.volumes;
        info.disks = storage.disks;
    }
    if let Some(display) = scan.display {
        info.displays = display;
    }
    if let Some(battery) = scan.battery {
        info.batteries = battery;
    }
}

pub fn software(info: &mut Info, has: &dyn Fn(&str) -> bool) {
    let mut time = |name: &str, run: &mut dyn FnMut(&mut Info)| {
        let start = Instant::now();
        run(info);
        info.timings.push((name.into(), start.elapsed()));
    };
    if has("shell") {
        time("shell", &mut |i| i.shell = env::shell());
    }
    if has("de") || has("wm") {
        time("de", &mut |i| (i.desktop, i.session) = env::desktop());
    }
    if cfg!(unix) && has("wm") {
        time("wm", &mut |i| i.wm = crate::desktop::wm());
    }
    if has("terminal") {
        time("terminal", &mut |i| i.terminal = env::terminal());
    }
    #[cfg(windows)]
    if has("display") {
        time("display details", &mut |i| {
            i.screens = crate::screens::details()
        });
    }
    if has("locale") {
        info.locale = env::locale();
    }
}
