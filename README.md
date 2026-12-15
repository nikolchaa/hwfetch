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
shell, desktop, terminal, CPU, GPU, memory, swap, disk, displays, battery)
next to a pixel-art logo for your system. A config file for colours, labels and
layout is next.

## Building

```sh
cargo install --git https://github.com/nikolchaa/hwfetch
```

Linux is where it's most at home today; macOS and Windows build and run, with
fewer details for now.

## Logos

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

Missing yours? PRs are welcome.

## License

MIT
