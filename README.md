<p align="center">
  <img src="assets/logo-128.png" width="96" alt="hwfetch logo">
</p>

# hwfetch

A system fetch tool in the spirit of neofetch and fastfetch, built on
[hwinfo-core](https://crates.io/crates/hwinfo-core), the engine behind
[tauri-plugin-hwinfo](https://github.com/nikolchaa/tauri-plugin-hwinfo).

The goal is simple: be faster than everything else out there, report hardware
precisely, and let you change every part of how it looks.

It's early days. Right now it prints the usual set (OS, host, kernel, uptime,
packages, shell, desktop, window manager, theme, icons, font, cursor, terminal,
CPU, GPU, memory, swap, disk, displays, battery) next to a pixel-art logo for
your system, and every part of it can be changed from a config file. Locale,
local IP and the window manager theme are there too, off by default.

Nothing is read by running other programs: package counts come straight from
the package databases (and are cached until they change), GTK and GNOME
settings from dconf, and anything slow runs alongside the hardware scan.

## Building

```sh
cargo install --git https://github.com/nikolchaa/hwfetch
```

Linux is where it's most at home today; macOS and Windows build and run, with
fewer details for now.

## Configuration

hwfetch reads `~/.config/hwfetch/config.toml` (`%APPDATA%\hwfetch\config.toml`
on Windows). Every option has a default, so you only write what you want to
change:

```toml
modules = ["title", "underline", "os", "cpu", "memory", "uptime"]

[general]
separator = " → "
size_unit = "decimal"

[colors]
key = "bold #7aa2f7"

[module.cpu]
label = "Processor"
format = "{vendor} {cores}c/{threads}t[ @ {freq}]"
```

`hwfetch --gen-config` writes the full default config with every option and
placeholder listed, and `hwfetch --print-config` prints it.

- **Modules** are shown in the order you list them. Anything that isn't listed
  isn't scanned either, so a shorter list is also a faster run.
- **Formats** use `{placeholders}`. Text in `[ ]` disappears when a placeholder
  inside it has no value, so `"{model}[ @ {freq}]"` drops the frequency on
  machines that don't report one.
- **Colours** can be names (`red`, `bright-blue`), palette numbers (`0`-`255`),
  hex (`#f067d8`) or `accent`, which follows the logo. Add `bold`, `dim`,
  `italic` or `underline`.
- **Your own lines:** add a name to `modules` and give it a
  `[module.<name>]` table with a `label` and `format`.


hwfetch draws its logos with half blocks, so every character cell holds two
square pixels. The one for your system is picked from `/etc/os-release` (with
`ID_LIKE` as a fallback), the Windows build number, or the platform. A Linux
distro without its own logo gets Tux; anything else gets the hwfetch mark.

```sh
hwfetch --logos          # show all of them
hwfetch --logo arch      # use a specific one
hwfetch --logo none      # text only
```

Each logo is a small text file in [`logos/`](logos): a `colors:` line, an
optional `match:` line with os-release IDs, and a grid where `.` is empty and
`1`-`9` pick a colour.

```
colors: #1793d1
match: arch archarm archlinux

.............11
............1111
```

Logos you put in `~/.config/hwfetch/logos/` work like built-in ones: pick them
by name, or give them a `match:` line and they're chosen automatically. In the
config, `[logo]` sets the logo, replaces its colours and moves it above the
text.

Missing yours? PRs are welcome.

## License

MIT
