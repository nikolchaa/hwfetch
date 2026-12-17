use crate::config::Usage;
use crate::modules::{gauge, Units, Vars, Worse};
use crate::style::{Color, ColorMode, Style};

/// Where a coloured value ends, until the line is finished.
const END: char = '\u{e000}';

/// Colours `{percent}`, `{temp}` and `{bar}` by level.
pub struct Levels {
    styles: Vec<Style>,
    usage: [u8; 2],
    temp: [u8; 2],
}

impl Levels {
    pub fn new(cfg: &Usage, accent: Color) -> Result<Levels, String> {
        let styles = cfg
            .colors
            .iter()
            .map(|s| Style::parse(s, accent))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("usage.colors: {e}"))?;
        if !matches!(styles.len(), 0 | 3) {
            return Err("usage.colors takes three colours, from low to high, or none".into());
        }
        Ok(Levels {
            styles,
            usage: cfg.levels,
            temp: cfg.temp_levels,
        })
    }

    fn pick(&self, value: f64, [warn, high]: [u8; 2]) -> Style {
        let i = usize::from(value >= f64::from(warn)) + usize::from(value >= f64::from(high));
        self.styles[i]
    }

    /// Coloured stand-ins for a line's level values; `finish` closes them.
    pub fn paint(&self, module: &str, vars: &Vars, units: &Units, mode: ColorMode) -> Vars {
        let mut out = Vars::new();
        if self.styles.is_empty() || mode == ColorMode::Off {
            return out;
        }
        let get = |key: &str| {
            vars.iter()
                .find(|(k, _)| *k == key)
                .and_then(|(_, v)| Some((v, v.parse::<f64>().ok()?)))
        };
        let colored = |style: Style, text: &str| {
            let mut s = String::new();
            style.start(mode, &mut s);
            s.push_str(text);
            s.push(END);
            s
        };
        if let Some((key, worse)) = gauge(module).filter(|(_, w)| *w != Worse::Neither) {
            if let Some((raw, p)) = get(key) {
                let style = self.pick(
                    if worse == Worse::Lower { 100.0 - p } else { p },
                    self.usage,
                );
                out.push((key, colored(style, raw)));
                if vars.iter().any(|(k, _)| *k == "bar") {
                    let (full, empty) = units.bar(p);
                    out.push(("bar", colored(style, &full) + &empty));
                }
            }
        }
        if let Some((raw, t)) = get("temp") {
            out.push(("temp", colored(self.pick(t, self.temp), raw)));
        }
        out
    }

    /// Ends each coloured value, taking a `%` or `°C` right after it along,
    /// and goes back to the line's own style.
    pub fn finish(&self, text: String, value: Style, mode: ColorMode) -> String {
        if !text.contains(END) {
            return text;
        }
        let mut back = String::from("\x1b[0m");
        value.start(mode, &mut back);
        let mut out = String::with_capacity(text.len() + 16);
        let mut rest = text.as_str();
        while let Some(i) = rest.find(END) {
            out.push_str(&rest[..i]);
            rest = &rest[i + END.len_utf8()..];
            if let Some(unit) = ["%", "°C"].into_iter().find(|u| rest.starts_with(u)) {
                out.push_str(unit);
                rest = &rest[unit.len()..];
            }
            out.push_str(&back);
        }
        out.push_str(rest);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels() -> Levels {
        Levels {
            styles: ["green", "yellow", "red"]
                .map(|c| Style::parse(c, Color::Ansi(5)).unwrap())
                .to_vec(),
            usage: [50, 80],
            temp: [60, 80],
        }
    }

    fn units() -> Units {
        let mut cfg = crate::config::defaults();
        cfg.usage.bar_width = 4;
        cfg.usage.bar_full = "#".into();
        cfg.usage.bar_empty = ".".into();
        Units::new(&cfg)
    }

    fn line(module: &str, vars: &[(&'static str, &str)]) -> String {
        let vars: Vars = vars.iter().map(|(k, v)| (*k, v.to_string())).collect();
        let l = levels();
        let painted = l.paint(module, &vars, &units(), ColorMode::Truecolor);
        let get = |k: &str| {
            painted
                .iter()
                .chain(&vars)
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.clone())
        };
        let text = format!(
            "{}% {}",
            get("percent").or_else(|| get("signal")).unwrap_or_default(),
            get("bar").unwrap_or_default()
        );
        l.finish(text, Style::default(), ColorMode::Truecolor)
    }

    #[test]
    fn usage_climbs_and_charge_falls() {
        assert_eq!(
            line("memory", &[("percent", "35"), ("bar", "")]),
            "\x1b[32m35%\x1b[0m \x1b[32m#\x1b[0m..."
        );
        assert_eq!(
            line("disk", &[("percent", "80"), ("bar", "")]),
            "\x1b[31m80%\x1b[0m \x1b[31m###\x1b[0m."
        );
        assert_eq!(
            line("battery", &[("percent", "15"), ("bar", "")]),
            "\x1b[31m15%\x1b[0m \x1b[31m#\x1b[0m..."
        );
        assert_eq!(line("wifi", &[("signal", "40")]), "\x1b[33m40%\x1b[0m ");
        assert_eq!(line("brightness", &[("percent", "90")]), "90% ");
    }

    #[test]
    fn temperatures_take_their_own_levels() {
        let vars: Vars = vec![("temp", "71".into())];
        let l = levels();
        let painted = l.paint("cpu", &vars, &units(), ColorMode::Truecolor);
        let text = l.finish(
            format!("CPU ({}°C)", painted[0].1),
            Style::default(),
            ColorMode::Truecolor,
        );
        assert_eq!(text, "CPU (\x1b[33m71°C\x1b[0m)");
    }

    #[test]
    fn plain_when_off() {
        assert!(levels()
            .paint(
                "memory",
                &vec![("percent", "99".into())],
                &units(),
                ColorMode::Off
            )
            .is_empty());
    }
}
