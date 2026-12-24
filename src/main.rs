mod config;
#[cfg(unix)]
mod dbus;
mod desktop;
#[cfg(windows)]
mod devices;
mod env;
mod extra;
mod format;
mod gvdb;
mod info;
mod logo;
#[cfg(target_os = "macos")]
mod macos;
mod modules;
mod packages;
mod picture;
#[cfg(any(target_os = "macos", test))]
mod plist;
#[cfg(windows)]
mod screens;
mod slow;
mod style;
mod system;
mod tint;
mod tty;
mod usage;
#[cfg(windows)]
mod windows;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use config::{Config, Position};
use format::Template;
use logo::Logo;
use style::{Color, ColorMode, Style};
use unicode_width::UnicodeWidthStr;

const HELP: &str = "\
Usage: hwfetch [options]

Options:
  -c, --config <path>   Read this config instead of the default one
  -l, --logo <name>     Use this logo (a built-in name, a file, or `none`)
      --logos           Show every available logo and exit
      --list-logos      Print the logo names, one per line
      --list-modules    Print the module names, one per line
  -s, --modules <list>  Show only these modules, e.g. cpu,gpu,memory
      --json            Print the values as JSON instead
      --doctor          Explain what was found, what wasn't and why
      --color <when>    auto, always or never
      --stat            Show how long each part took
      --watch <seconds> Redraw every few seconds until interrupted
      --print-config    Print the default config with every option
      --gen-config      Write the default config to the config path
  -h, --help            Print this help
  -V, --version         Print the version
";

#[derive(Default)]
struct Args {
    config: Option<PathBuf>,
    logo: Option<String>,
    gallery: bool,
    color: Option<String>,
    print_config: bool,
    gen_config: bool,
    stat: bool,
    modules: Option<String>,
    json: bool,
    doctor: bool,
    watch: Option<std::time::Duration>,
}

fn parse_args() -> Result<Option<Args>, lexopt::Error> {
    use lexopt::prelude::*;

    let mut args = Args::default();
    let mut parser = lexopt::Parser::from_env();
    while let Some(arg) = parser.next()? {
        match arg {
            Short('c') | Long("config") => args.config = Some(parser.value()?.into()),
            Short('l') | Long("logo") => args.logo = Some(parser.value()?.string()?),
            Long("logos") => args.gallery = true,
            Long("list-logos") => {
                let dir = config::config_dir().map(|d| d.join("logos"));
                for name in Logo::names() {
                    println!("{name}");
                }
                for logo in logo::user_logos(dir.as_deref()) {
                    println!("{}", logo.name);
                }
                return Ok(None);
            }
            Long("list-modules") => {
                for name in modules::BUILTIN {
                    println!("{name}");
                }
                return Ok(None);
            }
            Long("color") | Long("colour") => args.color = Some(parser.value()?.string()?),
            Long("print-config") => args.print_config = true,
            Long("gen-config") => args.gen_config = true,
            Long("stat") => args.stat = true,
            Short('s') | Long("modules") | Long("structure") => {
                args.modules = Some(parser.value()?.string()?)
            }
            Long("json") => args.json = true,
            Long("doctor") => args.doctor = true,
            Long("watch") => {
                let secs: f64 = parser.value()?.parse()?;
                args.watch = Some(std::time::Duration::from_secs_f64(secs.max(0.1)));
            }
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

#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hwfetch: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let start = Instant::now();
    let Some(args) = parse_args().map_err(|e| e.to_string())? else {
        return Ok(());
    };
    if args.print_config {
        print!("{}", config::DEFAULT);
        return Ok(());
    }
    if args.gen_config {
        return gen_config(args.config);
    }

    let mut cfg = config::load(args.config.as_deref())?;
    if let Some(name) = &args.logo {
        cfg.logo.name = name.clone();
    }
    if let Some(list) = &args.modules {
        cfg.modules = list
            .split([',', ':'])
            .map(|m| m.trim().to_ascii_lowercase())
            .filter(|m| !m.is_empty())
            .collect();
    }
    let mode = match args.color.as_deref() {
        None | Some("auto") => ColorMode::detect(),
        Some("always") => match ColorMode::detect() {
            ColorMode::Off => ColorMode::Truecolor,
            m => m,
        },
        Some("never") => ColorMode::Off,
        Some(other) => {
            return Err(format!(
                "--color takes auto, always or never, not `{other}`"
            ))
        }
    };
    let logo_dir = config::config_dir().map(|d| d.join("logos"));

    if args.gallery {
        let mut logos: Vec<Logo> = Logo::names().filter_map(Logo::builtin).collect();
        logos.extend(logo::user_logos(logo_dir.as_deref()));
        let text = logo::gallery(&logos, mode, logo::terminal_columns());
        let _ = std::io::stdout().lock().write_all(text.as_bytes());
        return Ok(());
    }

    let mut start = start;
    loop {
        let out = fetch(&cfg, &args, mode, logo_dir.as_deref(), start)?;
        let Some(every) = args.watch else {
            let _ = std::io::stdout().lock().write_all(out.as_bytes());
            return Ok(());
        };
        let _ = std::io::stdout()
            .lock()
            .write_all(format!("\x1b[H\x1b[2J{out}").as_bytes());
        let _ = std::io::stdout().flush();
        std::thread::sleep(every);
        start = Instant::now();
    }
}

fn fetch(
    cfg: &Config,
    args: &Args,
    mode: ColorMode,
    logo_dir: Option<&std::path::Path>,
    start: Instant,
) -> Result<String, String> {
    let plan = Plan::compile(cfg)?;
    let mut sections = Vec::new();
    let wanted = cfg.modules.iter().filter_map(|m| modules::section(m));
    let logo_os = (cfg.logo.name == "auto").then_some(hwinfo_core::Section::Os);
    for section in wanted.chain(logo_os) {
        if !sections.contains(&section) {
            sections.push(section);
        }
    }

    let setup = start.elapsed();
    let mark = Instant::now();
    let has = |m: &str| cfg.modules.iter().any(|x| x == m);
    let background = Background::start(cfg, &has);
    let full: Vec<_> = cfg
        .modules
        .iter()
        .filter(|m| modules::full_detail(m))
        .filter_map(|m| modules::section(m))
        .collect();
    let mut info = info::gather(&sections, &full);
    let scan_wall = mark.elapsed();
    info::software(&mut info, &has);
    background.finish(&mut info);

    let mark = Instant::now();
    let mut logo = logo::resolve(&cfg.logo.name, info.os.as_ref(), logo_dir)?;
    if let Some(logo) = &mut logo {
        let colors = cfg
            .logo
            .colors
            .iter()
            .map(|c| {
                let text = c.as_text();
                Color::parse(&text).ok_or_else(|| format!("logo.colors: `{text}` is not a colour"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        logo.recolor(&colors);
        let tint = match cfg.logo.tint.as_str() {
            "" | "none" => None,
            "system" => desktop::accent(),
            spec => Some(
                Color::parse(spec).ok_or_else(|| format!("logo.tint: `{spec}` is not a colour"))?,
            ),
        };
        if let Some(target) = tint {
            logo.tint(target);
        }
    }
    let from_logo = || logo.as_ref().map_or(logo::ACCENT, Logo::accent);
    let accent = match cfg.general.accent.as_str() {
        "auto" => from_logo(),
        "system" => desktop::accent().unwrap_or_else(from_logo),
        spec => {
            Color::parse(spec).ok_or_else(|| format!("general.accent: `{spec}` is not a colour"))?
        }
    };

    if args.json {
        return Ok(plan.json(cfg, &info) + "\n");
    }
    if args.doctor {
        let config_path = args.config.clone().or_else(config::default_path);
        return Ok(plan.doctor(
            cfg,
            &info,
            logo.as_ref(),
            mode,
            accent,
            config_path.as_deref(),
        ));
    }

    let text = plan.lines(cfg, &info, accent, mode)?;
    let mut out = layout(cfg, logo.as_ref(), &text, mode);
    if args.stat {
        let mut rows = vec![("config".to_string(), setup)];
        rows.extend(info.timings.iter().cloned());
        rows.push(("scan, wall time".into(), scan_wall));
        rows.push(("modules, layout".into(), mark.elapsed()));
        rows.push(("total".into(), start.elapsed()));
        out.push('\n');
        for (name, took) in rows {
            out.push_str(&format!(
                "{name:>16}  {:>7.3} ms\n",
                took.as_secs_f64() * 1000.0
            ));
        }
    }
    Ok(out)
}

type Job<T> = Option<std::thread::JoinHandle<(T, std::time::Duration)>>;

type SlowJob = (
    String,
    std::thread::JoinHandle<(Vec<modules::Vars>, std::time::Duration)>,
);

/// Software probes that only read files or a socket, run beside the scan.
struct Background {
    de_version: Job<Option<String>>,
    look: Job<desktop::Look>,
    packages: Job<Vec<(&'static str, u64)>>,
    local_ip: Job<Option<env::LocalIp>>,
    slow: Vec<SlowJob>,
}

fn job<T: Send + 'static>(on: bool, f: fn() -> T) -> Job<T> {
    on.then(|| {
        std::thread::spawn(move || {
            let start = Instant::now();
            (f(), start.elapsed())
        })
    })
}

impl Background {
    fn start(cfg: &Config, has: &dyn Fn(&str) -> bool) -> Background {
        let spawn = |name: &str, probe: slow::Probe| {
            let module = cfg.module.get(name).cloned().unwrap_or_default();
            let handle = std::thread::spawn(move || {
                let start = Instant::now();
                (probe(&module), start.elapsed())
            });
            (name.to_string(), handle)
        };
        let mut slow: Vec<SlowJob> = slow::PROBES
            .iter()
            .filter(|(name, _)| has(name))
            .map(|&(name, probe)| spawn(name, probe))
            .collect();
        for name in &cfg.modules {
            let custom = !modules::BUILTIN.contains(&name.as_str());
            let runs = cfg.module.get(name).is_some_and(|m| m.command.is_some());
            if custom && runs && !slow.iter().any(|(n, _)| n == name) {
                slow.push(spawn(name, slow::command));
            }
        }
        Background {
            slow,
            de_version: job(has("de"), env::desktop_version),
            look: job(
                ["theme", "icons", "font", "cursor", "wm_theme", "wallpaper"]
                    .iter()
                    .any(|m| has(m)),
                desktop::look,
            ),
            packages: job(has("packages"), packages::counts),
            local_ip: job(has("local_ip"), env::local_ip),
        }
    }

    fn finish(self, info: &mut info::Info) {
        fn take<T>(job: Job<T>, name: &str, info: &mut info::Info) -> Option<T> {
            let (value, took) = job?.join().ok()?;
            info.timings.push((name.into(), took));
            Some(value)
        }
        info.desktop_version = take(self.de_version, "de version", info).flatten();
        info.look = take(self.look, "theme, icons, font", info);
        info.packages = take(self.packages, "packages", info).unwrap_or_default();
        info.local_ip = take(self.local_ip, "local ip", info).flatten();
        for (name, handle) in self.slow {
            if let Ok((lines, took)) = handle.join() {
                info.timings.push((name.clone(), took));
                info.slow.push((name, lines));
            }
        }
    }
}

fn gen_config(path: Option<PathBuf>) -> Result<(), String> {
    let path = path
        .or_else(config::default_path)
        .ok_or("no config directory; pass --config <path>")?;
    if path.exists() {
        return Err(format!("{} already exists", path.display()));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&path, config::DEFAULT).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("wrote {}", path.display());
    Ok(())
}

struct Step {
    name: String,
    label: Option<Template>,
    format: Option<Template>,
    module: config::Module,
}

struct Plan(Vec<Step>);

/// One printed line before styling.
struct Line {
    label: Option<String>,
    text: Option<String>,
    values: modules::Vars,
    missing: Option<String>,
}

const LAYOUT: [&str; 3] = ["break", "underline", "palette"];

/// Why a module came back empty, for `--doctor`.
fn empty_reason(module: &str) -> &'static str {
    match module {
        "keyboard" | "mouse" | "gamepad" if cfg!(windows) => "none is connected",
        "camera" if cfg!(windows) => "none is connected and switched on",
        "loadavg" | "init" | "login_manager" | "wm_theme" | "icons" if cfg!(windows) => {
            "Windows has nothing like this"
        }
        "btrfs" | "bootmgr" | "login_manager" | "media" | "opengl" | "wm_theme" | "icons"
            if !cfg!(target_os = "linux") =>
        {
            "hwfetch only reads this on Linux so far"
        }
        "wifi" if cfg!(windows) => "not on Wi-Fi, or the terminal has no location access",
        "wifi" | "cpu_usage" | "disk_io" | "net_io" | "keyboard" | "mouse" | "gamepad"
        | "camera"
            if cfg!(target_os = "macos") =>
        {
            "hwfetch only reads this on Linux and Windows so far"
        }
        "terminal_theme" if cfg!(windows) => "hwfetch doesn't read this on Windows yet",
        "host" | "bios" | "board" | "chassis" => {
            "no DMI information (common in containers and some VMs)"
        }
        "packages" => "no supported package database was found",
        "battery" => "no battery reported",
        "power_adapter" if cfg!(target_os = "linux") => {
            "no mains adapter under /sys/class/power_supply"
        }
        "power_adapter" => "no power adapter, or no battery that would need one",
        "brightness" if cfg!(target_os = "linux") => "no backlight under /sys/class/backlight",
        "brightness" => "no built-in display whose brightness can be read",
        "wifi" => "NetworkManager reports no active Wi-Fi connection",
        "media" => "no MPRIS media player is running",
        "shell" if cfg!(windows) => "not started from a shell hwfetch knows",
        "shell" => "$SHELL isn't set",
        "terminal" => "not run in a terminal hwfetch knows",
        "terminal_font" => "the terminal isn't one hwfetch knows, or its config couldn't be read",
        "theme" | "icons" | "font" | "cursor" | "wm_theme" | "wallpaper"
            if cfg!(target_os = "linux") =>
        {
            "no settings found for this desktop ($XDG_CURRENT_DESKTOP)"
        }
        "theme" | "font" | "cursor" | "wallpaper" => "the setting couldn't be read",
        "de" if cfg!(windows) => "Windows has no desktop environment to name",
        "de" => "$XDG_CURRENT_DESKTOP isn't set",
        "wm" => "no known window manager for this desktop",
        "swap" => "no swap is configured",
        "display" => "no connected display was found",
        "gpu" => "no GPU was found",
        "vulkan" => "no Vulkan loader or driver is installed",
        "opengl" => "no EGL/OpenGL driver could be loaded",
        "public_ip" | "weather" => "the request failed or timed out",
        "local_ip" => "no interface that is up has an IPv4 address",
        "editor" => "neither $VISUAL nor $EDITOR is set",
        "net_io" => "no interface has the default route",
        "terminal_size" => "standard output isn't a terminal",
        "users" if cfg!(target_os = "linux") => "logind reports no sessions",
        "users" => "no logged-in users were found",
        "sound" if cfg!(target_os = "linux") => "no sound cards in /proc/asound",
        "sound" => "no sound output device was found",
        "bluetooth" => "no Bluetooth adapter",
        "opencl" => "no OpenCL loader or platform is installed",
        "physical_disk" => "no drives were reported",
        "physical_memory" if cfg!(target_os = "linux") => {
            "the memory modules couldn't be read (Linux needs root for them)"
        }
        "physical_memory" => "no separate memory modules were reported",
        "tpm" => "no TPM was found",
        "bootmgr" => "not booted through UEFI, or its variables aren't readable",
        "login_manager" => "no display-manager.service is enabled",
        "keyboard" | "mouse" | "gamepad" => "none in /proc/bus/input/devices",
        "camera" => "no video devices in /sys/class/video4linux",
        "btrfs" => "no btrfs filesystem is mounted",
        "terminal_theme" => "the terminal didn't answer, or this isn't a terminal",
        _ => "this system doesn't report it",
    }
}

impl Plan {
    fn entries(&self, step: &Step, info: &info::Info, units: &modules::Units) -> Vec<Line> {
        modules::collect(&step.name, info, &step.module, units)
            .into_iter()
            .map(|values| {
                let get = |k: &str| {
                    values
                        .iter()
                        .find(|(n, _)| *n == k)
                        .map(|(_, v)| v.as_str())
                };
                let text = step.format.as_ref().and_then(|f| f.render(&get));
                let label = step
                    .label
                    .as_ref()
                    .and_then(|l| l.render(&get))
                    .filter(|l| !l.is_empty());
                let missing = match (&text, &step.format) {
                    (None, Some(f)) => f
                        .required()
                        .into_iter()
                        .find(|k| get(k).is_none_or(str::is_empty))
                        .map(str::to_string),
                    _ => None,
                };
                Line {
                    label,
                    text,
                    values,
                    missing,
                }
            })
            .collect()
    }

    fn json(&self, cfg: &Config, info: &info::Info) -> String {
        use serde_json::{json, Map, Value};
        let units = modules::Units::new(cfg);
        let mut out = Vec::new();
        for step in self.0.iter().filter(|s| !LAYOUT.contains(&s.name.as_str())) {
            for line in self.entries(step, info, &units) {
                let values: Map<String, Value> = line
                    .values
                    .iter()
                    .map(|(k, v)| (k.to_string(), Value::String(v.clone())))
                    .collect();
                out.push(json!({
                    "module": step.name,
                    "label": line.label,
                    "text": line.text,
                    "values": values,
                }));
            }
        }
        serde_json::to_string_pretty(&out).unwrap_or_default()
    }

    fn doctor(
        &self,
        cfg: &Config,
        info: &info::Info,
        logo: Option<&Logo>,
        mode: ColorMode,
        accent: Color,
        config: Option<&std::path::Path>,
    ) -> String {
        let units = modules::Units::new(cfg);
        let mut out = String::new();
        let mut row = |a: &str, b: &str| out.push_str(&format!("{a:<10}{b}\n"));
        row(
            "config",
            &match config {
                Some(p) if p.exists() => p.display().to_string(),
                Some(p) => format!("{} (not there, using the defaults)", p.display()),
                None => "no config directory, using the defaults".into(),
            },
        );
        let logo_note = match (logo, cfg.logo.name.as_str()) {
            (Some(l), "auto") => format!(
                "{} (picked for {})",
                l.name,
                info.os
                    .as_ref()
                    .map(|o| o
                        .distribution_id
                        .clone()
                        .unwrap_or_else(|| o.family.clone()))
                    .unwrap_or_else(|| "an unknown OS".into())
            ),
            (Some(l), _) => l.name.clone(),
            (None, _) => "none".into(),
        };
        row("logo", &logo_note);
        row(
            "colours",
            match mode {
                ColorMode::Truecolor => "24-bit",
                ColorMode::Ansi256 => "256 colours",
                ColorMode::Off => "off",
            },
        );
        let system = desktop::accent();
        let source = match cfg.general.accent.as_str() {
            "auto" => "the logo".to_string(),
            "system" if system.is_some() => "the desktop".to_string(),
            "system" => "the logo; the desktop doesn't set one".to_string(),
            _ => "the config".to_string(),
        };
        row("accent", &format!("{} (from {source})", accent.describe()));
        if let Some(c) = system {
            row("desktop", &format!("accent {}", c.describe()));
        }
        out.push_str("\nmodules\n");
        let timing = |name: &str| {
            info.timings
                .iter()
                .find(|(n, _)| n == name || n.starts_with(&format!("{name} ")))
                .map(|(_, t)| format!(" [{:.2} ms]", t.as_secs_f64() * 1000.0))
                .unwrap_or_default()
        };
        for step in self.0.iter().filter(|s| !LAYOUT.contains(&s.name.as_str())) {
            let lines = self.entries(step, info, &units);
            let shown = lines.iter().filter(|l| l.text.is_some()).count();
            let name = &step.name;
            let t = timing(name);
            if lines.is_empty() {
                let why = match step.module.command {
                    Some(_) => "the command printed nothing, failed or ran past its timeout",
                    None if name == "gpu" && !info.gpu.is_empty() => {
                        "none of the GPUs found is of a kind [module.gpu] lists"
                    }
                    None => empty_reason(name),
                };
                out.push_str(&format!("  empty   {name:<16}{why}{t}\n"));
            } else if shown == 0 {
                let why = lines
                    .iter()
                    .find_map(|l| l.missing.clone())
                    .map(|k| format!("the format needs {{{k}}}, which this system doesn't report"))
                    .unwrap_or_else(|| "the format produced nothing".into());
                out.push_str(&format!("  hidden  {name:<16}{why}{t}\n"));
            } else {
                let what = if lines.len() == 1 {
                    "1 line".into()
                } else {
                    format!("{shown} lines")
                };
                out.push_str(&format!("  ok      {name:<16}{what}{t}\n"));
            }
        }
        if !info.warnings.is_empty() {
            out.push_str("\nhardware scan\n");
            for w in &info.warnings {
                out.push_str(&format!("  - {w}\n"));
            }
        }
        out
    }

    fn compile(cfg: &Config) -> Result<Plan, String> {
        let mut steps = Vec::new();
        for name in &cfg.modules {
            let module = cfg.module.get(name).cloned().unwrap_or_default();
            let builtin = modules::BUILTIN.contains(&name.as_str());
            if !builtin && module.format.is_none() {
                return Err(format!(
                    "unknown module `{name}`; give it a [module.{name}] table with a format to make your own"
                ));
            }
            let compile = |field: &str, src: &Option<String>| {
                src.as_deref()
                    .map(Template::parse)
                    .transpose()
                    .map_err(|e| format!("module.{name}.{field}: {e}"))
            };
            steps.push(Step {
                name: name.clone(),
                label: compile("label", &module.label)?,
                format: compile("format", &module.format)?,
                module,
            });
        }
        Ok(Plan(steps))
    }

    fn lines(
        &self,
        cfg: &Config,
        info: &info::Info,
        accent: Color,
        mode: ColorMode,
    ) -> Result<Vec<String>, String> {
        let style = |field: &str, spec: &str| {
            Style::parse(spec, accent).map_err(|e| format!("{field}: {e}"))
        };
        let colors = &cfg.colors;
        let title = style("colors.title", &colors.title)?;
        let underline = style("colors.underline", &colors.underline)?;
        let separator = style("colors.separator", &colors.separator)?;
        let key_default = style("colors.key", &colors.key)?;
        let value_default = style("colors.value", &colors.value)?;
        let units = modules::Units::new(cfg);
        let levels = usage::Levels::new(&cfg.usage, accent)?;

        let mut lines = Vec::new();
        let mut title_width = 0;
        for step in &self.0 {
            let m = &step.module;
            let key = match &m.key_color {
                Some(spec) => style(&format!("module.{}.key_color", step.name), spec)?,
                None => key_default,
            };
            let value = match &m.value_color {
                Some(spec) => style(&format!("module.{}.value_color", step.name), spec)?,
                None => value_default,
            };
            match step.name.as_str() {
                "break" => lines.push(String::new()),
                "underline" => {
                    let ch = m.char.as_deref().unwrap_or("-");
                    let mut s = String::new();
                    underline.paint(&ch.repeat(title_width.max(1)), mode, &mut s);
                    lines.push(s);
                }
                "palette" => {
                    if mode != ColorMode::Off {
                        let symbol = m.symbol.as_deref().unwrap_or("   ");
                        for row in [0u8, 8] {
                            let mut s = String::new();
                            for i in row..row + 8 {
                                Color::Ansi(i).bg(mode, &mut s);
                                s.push_str(symbol);
                            }
                            s.push_str("\x1b[0m");
                            lines.push(s);
                        }
                    }
                }
                name => {
                    for vars in modules::collect(name, info, m, &units) {
                        let painted = levels.paint(name, &vars, &units, mode);
                        let get = |k: &str| {
                            painted
                                .iter()
                                .chain(&vars)
                                .find(|(n, _)| *n == k)
                                .map(|(_, v)| v.as_str())
                        };
                        let Some(text) = step.format.as_ref().and_then(|f| f.render(&get)) else {
                            continue;
                        };
                        let text = levels.finish(text, value, mode);
                        let mut s = String::new();
                        if name == "title" {
                            title_width = text.width();
                            title.paint(&text, mode, &mut s);
                        } else {
                            let label = step.label.as_ref().and_then(|l| l.render(&get));
                            if let Some(label) = label.filter(|l| !l.is_empty()) {
                                key.paint(&label, mode, &mut s);
                                separator.paint(&cfg.general.separator, mode, &mut s);
                            }
                            value.paint(&text, mode, &mut s);
                        }
                        lines.push(s);
                    }
                }
            }
        }
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        Ok(lines)
    }
}

fn layout(cfg: &Config, logo: Option<&Logo>, text: &[String], mode: ColorMode) -> String {
    let picture = (!cfg.logo.image.is_empty() && cfg.logo.name != "none")
        .then(|| logo::image(&cfg.logo.image, &cfg.logo.protocol, cfg.logo.width, mode))
        .flatten();
    let (art, width) = match picture {
        Some(logo::Picture::Escape(img)) => return beside_picture(cfg, &img, text),
        Some(logo::Picture::Blocks(lines, width)) => (lines, width),
        None => (
            logo.map(|l| l.render(mode)).unwrap_or_default(),
            logo.map_or(0, Logo::width),
        ),
    };
    let mut out = String::new();
    let mut push = |line: &str| {
        out.push_str(line.trim_end_matches(' '));
        out.push('\n');
    };
    if art.is_empty() || cfg.logo.position == Position::Top {
        for line in &art {
            push(line);
        }
        if !art.is_empty() && !text.is_empty() {
            push("");
        }
        for line in text {
            push(line);
        }
        return out;
    }
    let gap = " ".repeat(cfg.logo.gap);
    let blank = " ".repeat(width);
    for i in 0..art.len().max(text.len()) {
        let left = art.get(i).map_or(blank.as_str(), String::as_str);
        match text.get(i) {
            Some(t) => push(&format!("{left}{gap}{t}")),
            None => push(left),
        }
    }
    out
}

fn beside_picture(cfg: &Config, img: &logo::Image, text: &[String]) -> String {
    let mut out = String::new();
    match img.cursor {
        logo::Cursor::Stays => out.push_str(&img.escape),
        logo::Cursor::Below => {
            out.push_str(&img.escape);
            out.push_str(&format!("\r\x1b[{}A", img.rows));
        }
        logo::Cursor::Restored => {
            // Scrolling first, so the saved position still holds afterwards.
            out.push_str(&"\n".repeat(img.rows));
            out.push_str(&format!("\x1b[{}A\x1b7{}\x1b8", img.rows, img.escape));
        }
    }
    let gap = " ".repeat(cfg.logo.gap);
    for i in 0..img.rows.max(text.len()) {
        if let Some(t) = text.get(i) {
            out.push_str(&format!("\x1b[{}C{gap}{t}", img.columns));
        }
        out.push('\n');
    }
    out
}
