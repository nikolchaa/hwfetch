use hwinfo_core::{
    Battery, Board, Cpu, Display, Gpu, Memory, Os, ScanOptions, Section, SystemInfo, Volume,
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
    pub displays: Vec<Display>,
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
    pub slow: Vec<(&'static str, Vec<crate::modules::Vars>)>,
    pub warnings: Vec<String>,
}

pub fn gather(sections: &[Section], stat: bool) -> Info {
    let mut info = Info::default();
    let start = Instant::now();
    info.user = env::user();
    info.host = env::host();
    info.timings.push(("user, host".into(), start.elapsed()));

    for (section, scan, took) in scan(sections, stat) {
        info.warnings.extend(scan.scan.warnings.iter().cloned());
        merge(&mut info, scan);
        info.timings.push((section, took));
    }
    info
}

/// The engine runs sections one after another. On Linux every section is a
/// handful of `/proc` and `/sys` reads, so running them side by side is free
/// time; elsewhere the backends share per-thread state (WMI connections,
/// `system_profiler` output) and are left in one scan.
/// `--stat` scans one section at a time on other platforms too, so each gets
/// its own figure.
fn scan(sections: &[Section], stat: bool) -> Vec<(String, SystemInfo, Duration)> {
    let timed = |sections: &[Section]| {
        let start = Instant::now();
        let info =
            hwinfo_core::scan_blocking(ScanOptions::new().sections(sections.iter().copied()));
        let name = match sections {
            [one] => format!("{one:?}").to_lowercase(),
            _ => "scan".to_string(),
        };
        (name, info, start.elapsed())
    };
    if sections.is_empty() {
        return Vec::new();
    }
    if !cfg!(target_os = "linux") || sections.len() == 1 {
        if stat {
            return sections.chunks(1).map(timed).collect();
        }
        return vec![timed(sections)];
    }

    std::thread::scope(|s| {
        let handles: Vec<_> = sections
            .chunks(1)
            .map(|one| s.spawn(move || timed(one)))
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    })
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
    if has("locale") {
        info.locale = env::locale();
    }
    if has("local_ip") {
        let start = Instant::now();
        info.local_ip = env::local_ip();
        info.timings.push(("local ip".into(), start.elapsed()));
    }
}
