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
    pub terminal: Option<String>,
    pub timings: Vec<(String, Duration)>,
}

pub fn gather(sections: &[Section], stat: bool) -> Info {
    let mut info = Info::default();
    let start = Instant::now();
    info.user = env::user();
    info.host = env::host();
    info.timings.push(("user, host".into(), start.elapsed()));

    for (section, scan, took) in scan(sections, stat) {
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

pub fn software(info: &mut Info, shell: bool, desktop: bool, terminal: bool) {
    let mut time = |name: &str, run: &mut dyn FnMut(&mut Info)| {
        let start = Instant::now();
        run(info);
        info.timings.push((name.into(), start.elapsed()));
    };
    if shell {
        time("shell", &mut |i| i.shell = env::shell());
    }
    if desktop {
        time("de", &mut |i| (i.desktop, i.session) = env::desktop());
    }
    if terminal {
        time("terminal", &mut |i| i.terminal = env::terminal());
    }
}
