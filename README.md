<p align="center">
  <img src="assets/logo-128.png" width="96" alt="hwfetch logo">
</p>

# hwfetch

A system fetch tool in the spirit of neofetch and fastfetch, built on
[hwinfo-core](https://crates.io/crates/hwinfo-core), the engine behind
[tauri-plugin-hwinfo](https://github.com/nikolchaa/tauri-plugin-hwinfo).

The goal is simple: be faster than everything else out there, report hardware
precisely, and let you change every part of how it looks.

Out of the box it shows the same lines as fastfetch (OS, host, kernel, uptime,
packages, shell, displays, desktop, window manager and its theme, GTK/Qt theme,
icons, font, cursor, terminal and its font, CPU, GPU, memory, swap, disk,
battery, power adapter, locale) next to a pixel-art logo for your system, and
every part of it can be changed from a config file.

Nothing is read by running other programs: package counts come straight from
the package databases (and are cached until they change), GTK and GNOME
settings from dconf, and anything slow runs alongside the hardware scan.

## Building

```sh
cargo install --git https://github.com/nikolchaa/hwfetch
```

Linux is where it's most at home today; macOS and Windows build and run, with
fewer details for now.

## Usage

```sh
hwfetch                         # the default set
hwfetch -s os,cpu,gpu,memory    # just these
hwfetch --json                  # every value, for scripts
hwfetch --doctor                # what was found, what wasn't, and why
hwfetch --stat                  # how long each part took
hwfetch --watch 2               # redraw every two seconds
```

## Modules

`hwfetch --list-modules` prints them all. Besides the defaults there are:

| | |
|---|---|
| System | `local_ip`, `loadavg`, `processes`, `users`, `datetime`, `init`, `editor`, `dns` |
| Hardware | `bios`, `board`, `chassis`, `cpu_cache`, `brightness`, `sound`, `bluetooth`, and `{temp}` for `cpu` and `gpu` |
| Desktop | `wallpaper`, `terminal_size`, `media` (MPRIS), `wifi` (NetworkManager) |
| Sampled | `cpu_usage`, `disk_io`, `net_io` (wait for `interval` ms, 200 by default) |
| Network | `public_ip`, `weather` (one HTTP request, up to `timeout` ms) |
| Graphics | `vulkan`, `opengl` (load the graphics driver, 10-50 ms) |

A module that isn't listed costs nothing; the last three groups take real
time when they are, which is why they're not on by default.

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

Terminals that can draw pictures (kitty, Ghostty, WezTerm, Konsole and iTerm2)
can show an image instead:

```toml
[logo]
image = "~/Pictures/logo.png"
width = 30
```

Logos you put in `~/.config/hwfetch/logos/` work like built-in ones: pick them
by name, or give them a `match:` line and they're chosen automatically. In the
config, `[logo]` sets the logo, replaces its colours and moves it above the
text.

Missing yours? PRs are welcome.

## Shell completions and man page

`completions/` has completions for bash, zsh and fish, and `man/hwfetch.1` is
the manual page. Packages install them in the usual places.

## License

MIT
