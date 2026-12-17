<p align="center">
  <img src="assets/cover.png" alt="hwfetch: system info at the speed of a keypress">
</p>

<p align="center">
  A system fetch for Linux, macOS and Windows that is faster than the rest,<br>
  precise about your hardware, and yours to restyle down to the last colour.
</p>

<p align="center">
  <a href="#-speed">Speed</a> ·
  <a href="#-install">Install</a> ·
  <a href="#-usage">Usage</a> ·
  <a href="#-modules">Modules</a> ·
  <a href="#-configuration">Configuration</a> ·
  <a href="#-logos">Logos</a>
</p>

## ⚡ Speed

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks-dark.svg">
  <img src="assets/benchmarks-light.svg" alt="Benchmarks: hwfetch takes 2.2 ms on Linux, 18.2 ms on macOS and 12.9 ms on Windows, ahead of fastfetch, macchina, neofetch, rustfetch and winfetch">
</picture>

Every tool as it ships, logo and default lines included, timed with
[hyperfine](https://github.com/sharkdp/hyperfine) over 300 runs on GitHub's
hosted runners in December 2026. The tools that don't run everywhere say so:
[rustfetch](https://github.com/lemuray/rustfetch) builds on Linux only,
[neofetch](https://github.com/dylanaraps/neofetch) reads Windows through `wmic`,
which current Windows no longer has, and
[winfetch](https://github.com/lptstr/winfetch) is a PowerShell script for
Windows.

Showing the same lines as fastfetch, without logos:

| | hwfetch | fastfetch | |
|---|---:|---:|---|
| Linux | **2.2 ms** | 11.0 ms | 5.0× faster |
| macOS | **13.2 ms** | 35.3 ms | 2.7× faster |
| Windows | **11.5 ms** | 15.8 ms | 1.4× faster |

hwfetch never runs another program to find something out. It reads `/proc`
and `/sys`, the package databases and dconf on Linux, the I/O Registry on
macOS, and the SMBIOS table, the registry and the kernel's graphics interface
on Windows, all through [hwinfo-core](https://crates.io/crates/hwinfo-core),
the engine behind
[tauri-plugin-hwinfo](https://github.com/nikolchaa/tauri-plugin-hwinfo). Each
part of the system is read on its own thread, and anything that would wait,
like a network request, only runs when you ask for it. `hwfetch --stat` shows
where the time went on your machine.

The benchmark is a [workflow](.github/workflows/benchmark.yml) anyone can run
from the Actions tab. Shared runners are noisy, so compare tools within one
run rather than across runs.

## 📦 Install

```sh
cargo install --git https://github.com/nikolchaa/hwfetch
```

## 🚀 Usage

```sh
hwfetch                         # the default set
hwfetch -s os,cpu,gpu,memory    # just these
hwfetch --json                  # every value, for scripts
hwfetch --doctor                # what was found, what wasn't, and why
hwfetch --stat                  # how long each part took
hwfetch --watch 2               # redraw every two seconds
```

Out of the box it shows the same lines as fastfetch: OS, host, kernel, uptime,
packages, shell, displays, desktop, window manager and its theme, GTK/Qt theme,
icons, font, cursor, terminal and its font, CPU, GPU, memory, swap, disk, local
IP, battery, power adapter and locale. Package counts come straight from the
package databases and are kept until they change.

## 🧩 Modules

`hwfetch --list-modules` prints them all. Besides the defaults there are:

| | |
|---|---|
| System | `loadavg`, `processes`, `users`, `datetime`, `init`, `editor`, `dns`, `login_manager`, `bootmgr`, `tpm`, `version` |
| Hardware | `bios`, `board`, `chassis`, `cpu_cache`, `brightness`, `sound`, `bluetooth`, `keyboard`, `mouse`, `gamepad`, `camera`, `btrfs`, and `{temp}` for `cpu` and `gpu` |
| Desktop | `wallpaper`, `terminal_size`, `media` (MPRIS), `wifi` (NetworkManager) |
| Sampled | `cpu_usage`, `disk_io`, `net_io` (wait for `interval` ms, 200 by default) |
| Network | `public_ip`, `weather` (one HTTP request, up to `timeout` ms) |
| Graphics | `vulkan`, `opengl`, `opencl` (load the graphics driver, 10-50 ms) |
| Deeper | `physical_disk`, `physical_memory` (a fuller hardware scan), `terminal_theme` (asks the terminal for its colours) |

A module that isn't listed costs nothing; the last four groups take real
time when they are, which is why they're not on by default. A table of your
own can also run a `command`, and each line it prints becomes a line of
hwfetch's.

## 🎨 Configuration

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

[module.memory]
format = "{bar} {used} / {total} ({percent}%)"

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
- **Usage colours:** `{percent}` and `{temp}` turn green, yellow or red as
  they climb (battery and Wi-Fi signal the other way), and `{bar}` draws a
  meter for memory, swap, disks, battery, CPU usage, brightness and Wi-Fi.
  The `[usage]` table sets the colours, the levels and the bar's characters.
- **Your own lines:** add a name to `modules` and give it a
  `[module.<name>]` table with a `label` and `format`.

## 🖼️ Logos

hwfetch draws its logos with half blocks, so every character cell holds two
square pixels. The one for your system is picked from `/etc/os-release` (with
`ID_LIKE` as a fallback), the Windows build number, or the platform. Kubuntu,
Xubuntu and Lubuntu get their own, told apart from Ubuntu by the install they
came from. A Linux distro without a logo of its own gets Tux; anything else
gets the hwfetch mark.

```sh
hwfetch --logos          # show all of them
hwfetch --logo arch      # use a specific one
hwfetch --logo none      # text only
```

Each logo is a small text file in [`logos/`](logos): a `colors:` line, an
optional `match:` line with os-release IDs, and a grid where `.` is empty and
`1`-`9` pick a colour. The first colour is also the accent for the labels.

```
colors: #1793d1
match: arch archarm archlinux

.............11
............1111
```

A logo can also be ASCII art: any text where `$1`-`$9` switch to a colour
from the `colors:` line (or the terminal's own palette without one) and `$$`
is a dollar sign.

```
colors: #f067d8 #4cc9f0

$1  /\_/\
$1 ( $2o.o$1 )
$1  > ^ <
```

Or show a picture instead:

```toml
[logo]
image = "~/Pictures/logo.png"
width = 30
```

kitty, Ghostty, WezTerm and Konsole draw it with the kitty protocol, iTerm2
with its own, and foot, Windows Terminal and mlterm with sixels. Any other
terminal gets the PNG as half blocks, like the built-in logos.

Logos you put in `~/.config/hwfetch/logos/` work like built-in ones: pick them
by name, or give them a `match:` line and they're chosen automatically. In the
config, `[logo]` sets the logo, replaces its colours and moves it above the
text.

Missing yours? PRs are welcome.

## 🐚 Shell completions and man page

`completions/` has completions for bash, zsh and fish, and `man/hwfetch.1` is
the manual page. Packages install them in the usual places.

## 📄 License

MIT
