mod config;
#[cfg(unix)]
mod dbus;
mod desktop;
mod env;
mod format;
mod gvdb;
mod info;
mod logo;
mod modules;
mod packages;
mod style;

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
      --color <when>    auto, always or never
      --stat            Show how long each part took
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
            Long("color") | Long("colour") => args.color = Some(parser.value()?.string()?),
            Long("print-config") => args.print_config = true,
            Long("gen-config") => args.gen_config = true,
            Long("stat") => args.stat = true,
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
    if let Some(name) = args.logo {
        cfg.logo.name = name;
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

    let plan = Plan::compile(&cfg)?;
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
    let background = Background::start(&has);
    let mut info = info::gather(&sections, args.stat);
    let scan_wall = mark.elapsed();
    info::software(&mut info, &has);
    background.finish(&mut info);

    let mark = Instant::now();
    let mut logo = logo::resolve(&cfg.logo.name, info.os.as_ref(), logo_dir.as_deref())?;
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
    }
    let accent = match cfg.general.accent.as_str() {
        "auto" => logo.as_ref().map_or(logo::ACCENT, Logo::accent),
        spec => {
            Color::parse(spec).ok_or_else(|| format!("general.accent: `{spec}` is not a colour"))?
        }
    };

    let text = plan.lines(&cfg, &info, accent, mode)?;
    let mut out = layout(&cfg, logo.as_ref(), &text, mode);
    if args.stat {
        let mut rows = vec![("config".to_string(), setup)];
        rows.extend(info.timings.iter().cloned());
        rows.push(("scan, wall time".into(), scan_wall));
        rows.push(("logo, layout".into(), mark.elapsed()));
        rows.push(("total".into(), start.elapsed()));
        out.push('\n');
        for (name, took) in rows {
            out.push_str(&format!(
                "{name:>16}  {:>7.3} ms\n",
                took.as_secs_f64() * 1000.0
            ));
        }
    }
    let _ = std::io::stdout().lock().write_all(out.as_bytes());
    Ok(())
}

type Job<T> = Option<std::thread::JoinHandle<(T, std::time::Duration)>>;

/// Software probes that only read files or a socket, run beside the scan.
struct Background {
    de_version: Job<Option<String>>,
    look: Job<desktop::Look>,
    packages: Job<Vec<(&'static str, u64)>>,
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
    fn start(has: &dyn Fn(&str) -> bool) -> Background {
        Background {
            de_version: job(has("de"), env::desktop_version),
            look: job(
                cfg!(unix)
                    && ["theme", "icons", "font", "cursor", "wm_theme"]
                        .iter()
                        .any(|m| has(m)),
                desktop::look,
            ),
            packages: job(has("packages"), packages::counts),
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

impl Plan {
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
                        let get =
                            |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
                        let Some(text) = step.format.as_ref().and_then(|f| f.render(&get)) else {
                            continue;
                        };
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
    let art = logo.map(|l| l.render(mode)).unwrap_or_default();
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
    let width = logo.map_or(0, Logo::width);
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
