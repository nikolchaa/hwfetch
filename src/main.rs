mod env;
mod info;
mod logo;

use std::io::Write;
use std::process::ExitCode;

use hwinfo_core::{BatteryState, GpuKind, Section};
use info::Info;
use logo::{ColorMode, Logo};

const SECTIONS: [Section; 8] = [
    Section::Os,
    Section::Board,
    Section::Cpu,
    Section::Gpu,
    Section::Memory,
    Section::Storage,
    Section::Display,
    Section::Battery,
];

const HELP: &str = "\
Usage: hwfetch [options]

Options:
  -l, --logo <name>   Use this logo instead of the detected one (`none` hides it)
      --logos         Show every built-in logo and exit
  -h, --help          Print this help
  -V, --version       Print the version
";

#[derive(Default)]
struct Args {
    logo: Option<String>,
    gallery: bool,
}

fn parse_args() -> Result<Option<Args>, lexopt::Error> {
    use lexopt::prelude::*;

    let mut args = Args::default();
    let mut parser = lexopt::Parser::from_env();
    while let Some(arg) = parser.next()? {
        match arg {
            Short('l') | Long("logo") => args.logo = Some(parser.value()?.string()?),
            Long("logos") => args.gallery = true,
            Short('h') | Long("help") => {
                print!("{HELP}");
                return Ok(None);
            }
            Short('V') | Long("version") => {
                println!("hwfetch {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            _ => return Err(arg.unexpected()),
        }
    }
    Ok(Some(args))
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(Some(args)) => args,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hwfetch: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mode = ColorMode::detect();

    if args.gallery {
        let gallery = logo::gallery(mode, logo::terminal_columns());
        let _ = std::io::stdout().lock().write_all(gallery.as_bytes());
        return ExitCode::SUCCESS;
    }

    let logo = match args.logo.as_deref() {
        Some("none") => None,
        Some(name) => match Logo::builtin(name) {
            Some(logo) => Some(logo),
            None => {
                let names: Vec<_> = Logo::names().collect();
                eprintln!(
                    "hwfetch: no logo called `{name}`; try one of: {}",
                    names.join(", ")
                );
                return ExitCode::FAILURE;
            }
        },
        None => None,
    };

    let mut info = info::gather(&SECTIONS);
    info::software(&mut info, true, true, true);

    let logo = match args.logo {
        Some(_) => logo,
        None => Logo::builtin(logo::detect(info.os.as_ref())),
    };
    let accent = logo.as_ref().map_or(logo::Rgb(240, 103, 216), Logo::accent);
    let (key, reset) = match mode {
        ColorMode::Off => (String::new(), ""),
        _ => (format!("\x1b[1m{}", mode.fg(accent)), "\x1b[0m"),
    };

    let title = format!(
        "{}@{}",
        info.user.as_deref().unwrap_or("user"),
        info.host.as_deref().unwrap_or("host")
    );
    let mut text = vec![format!("{key}{title}{reset}"), "-".repeat(title.len())];
    for (name, value) in lines(&info) {
        text.push(format!("{key}{name}{reset}: {value}"));
    }

    let art = logo.as_ref().map(|l| l.render(mode)).unwrap_or_default();
    let width = logo.as_ref().map_or(0, Logo::width);
    let mut out = String::new();
    for i in 0..art.len().max(text.len()) {
        match art.get(i) {
            Some(line) => out.push_str(line),
            None => out.push_str(&" ".repeat(width)),
        }
        if let Some(line) = text.get(i) {
            if width > 0 {
                out.push_str("   ");
            }
            out.push_str(line);
        }
        let trimmed = out.trim_end_matches(' ').len();
        out.truncate(trimmed);
        out.push('\n');
    }
    let _ = std::io::stdout().lock().write_all(out.as_bytes());
    ExitCode::SUCCESS
}

fn lines(info: &Info) -> Vec<(String, String)> {
    let mut lines = Vec::new();
    let mut push = |key: &str, value: Option<String>| {
        if let Some(value) = value {
            lines.push((key.to_string(), value));
        }
    };

    push(
        "OS",
        info.os.as_ref().map(|os| {
            let mut name = format!("{} {}", os.name, os.version);
            if let Some(edition) = &os.edition {
                name.push_str(&format!(" ({edition})"));
            }
            format!("{name} {}", os.architecture)
        }),
    );
    push(
        "Host",
        info.board.as_ref().and_then(|b| {
            let s = &b.system;
            match (&s.manufacturer, &s.product) {
                (Some(m), Some(p)) => Some(format!("{m} {p}")),
                (None, Some(p)) => Some(p.clone()),
                _ => b.product.clone(),
            }
        }),
    );
    push(
        "Kernel",
        info.os.as_ref().and_then(|os| os.kernel_version.clone()),
    );
    push("Uptime", info.os.as_ref().map(|os| uptime(os.uptime_secs)));
    push(
        "Shell",
        info.shell.as_ref().map(|s| match &s.version {
            Some(v) => format!("{} {v}", s.name),
            None => s.name.clone(),
        }),
    );
    push(
        "DE",
        match (&info.desktop, &info.session) {
            (Some(d), Some(s)) => Some(format!("{d} ({s})")),
            (Some(d), None) => Some(d.clone()),
            (None, Some(s)) => Some(s.clone()),
            _ => None,
        },
    );
    push("Terminal", info.terminal.clone());
    for cpu in &info.cpu {
        let mut value = cpu.model.clone();
        value.push_str(&format!(" ({})", cpu.threads));
        if cpu.max_frequency > 0 {
            value.push_str(&format!(" @ {:.2} GHz", cpu.max_frequency as f64 / 1000.0));
        }
        push("CPU", Some(value));
    }
    for gpu in &info.gpu {
        let kind = match gpu.kind {
            GpuKind::Discrete => " [Discrete]",
            GpuKind::Integrated => " [Integrated]",
            GpuKind::Virtual => " [Virtual]",
            _ => "",
        };
        push("GPU", Some(format!("{}{kind}", gpu.model)));
    }
    if let Some(m) = &info.memory {
        push("Memory", Some(usage(m.used_mb, m.total_mb)));
        if m.swap_total_mb > 0 {
            push("Swap", Some(usage(m.swap_used_mb, m.swap_total_mb)));
        }
    }
    if let Some(root) = info
        .volumes
        .iter()
        .find(|v| v.mount_point == "/" || v.mount_point == "C:\\")
    {
        let fs = root
            .file_system
            .as_deref()
            .map(|f| format!(" - {f}"))
            .unwrap_or_default();
        push(
            &format!("Disk ({})", root.mount_point),
            Some(format!("{}{fs}", usage(root.used_mb, root.total_mb))),
        );
    }
    for d in &info.displays {
        let mut value = format!("{}x{}", d.resolution.width, d.resolution.height);
        if let Some(hz) = d.resolution.refresh_rate_hz {
            value.push_str(&format!(" @ {} Hz", hz.round()));
        }
        let key = match d.model.as_deref().or(d.name.as_deref()) {
            Some(name) => format!("Display ({name})"),
            None => "Display".to_string(),
        };
        push(&key, Some(value));
    }
    for b in &info.batteries {
        let state = match b.state {
            BatteryState::Charging => " [Charging]",
            BatteryState::Discharging => " [Discharging]",
            BatteryState::Full => " [Full]",
            _ => "",
        };
        push("Battery", Some(format!("{:.0}%{state}", b.charge_percent)));
    }
    lines
}

fn usage(used_mb: u64, total_mb: u64) -> String {
    let gib = |mb: u64| mb as f64 / 1024.0;
    let percent = (used_mb * 100).checked_div(total_mb).unwrap_or(0);
    format!(
        "{:.2} GiB / {:.2} GiB ({percent}%)",
        gib(used_mb),
        gib(total_mb)
    )
}

fn uptime(secs: u64) -> String {
    let (days, hours, mins) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60);
    let mut parts = Vec::new();
    if days > 0 {
        parts.push(format!("{days} day{}", if days == 1 { "" } else { "s" }));
    }
    if hours > 0 {
        parts.push(format!("{hours} hour{}", if hours == 1 { "" } else { "s" }));
    }
    parts.push(format!("{mins} min{}", if mins == 1 { "" } else { "s" }));
    parts.join(", ")
}
