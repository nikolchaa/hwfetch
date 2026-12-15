use hwinfo_core::{
    Battery, Board, Cpu, Display, Gpu, Memory, Os, ScanOptions, Section, SystemInfo, Volume,
};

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
    pub terminal: Option<String>,
}

pub fn gather(sections: &[Section]) -> Info {
    let mut info = Info {
        user: env::user(),
        host: env::host(),
        ..Default::default()
    };

    for scan in scan(sections) {
        merge(&mut info, scan);
    }
    info
}

/// The engine runs sections one after another. On Linux every section is a
/// handful of `/proc` and `/sys` reads, so running them side by side is free
/// time; elsewhere the backends share per-thread state (WMI connections,
/// `system_profiler` output) and are left in one scan.
fn scan(sections: &[Section]) -> Vec<SystemInfo> {
    if sections.is_empty() {
        return Vec::new();
    }
    if !cfg!(target_os = "linux") || sections.len() == 1 {
        return vec![hwinfo_core::scan_blocking(
            ScanOptions::new().sections(sections.iter().copied()),
        )];
    }

    std::thread::scope(|s| {
        let handles: Vec<_> = sections
            .iter()
            .map(|&section| {
                s.spawn(move || hwinfo_core::scan_blocking(ScanOptions::new().sections([section])))
            })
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
    if shell {
        info.shell = env::shell();
    }
    if desktop {
        (info.desktop, info.session) = env::desktop();
    }
    if terminal {
        info.terminal = env::terminal();
    }
}
