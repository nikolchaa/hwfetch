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
shell, desktop, terminal, CPU, GPU, memory, swap, disk, displays, battery).
Pixel-art logos and a config file for colours, labels and layout are next.

## Building

```sh
cargo install --git https://github.com/nikolchaa/hwfetch
```

Linux is where it's most at home today; macOS and Windows build and run, with
fewer details for now.

## License

MIT
