# Modules

`hwfetch --list-modules` prints them all. List the ones you want in
[`modules`](configuration.md#modules), and change any line through its
[`[module.<name>]` table](configuration.md#modulename). The placeholders below
are what a format can use; `hwfetch --json -s <module>` shows the values your
system has, and `hwfetch --doctor` says why a module came back empty.

**Systems:** L is Linux, M is macOS, W is Windows. A module that doesn't work on
a system prints nothing there.

## Shown by default

| Module | Shows | Placeholders | Systems |
|---|---|---|---|
| `title` | `user@host` | `{user}` `{host}` | L M W |
| `underline` | A line as wide as the title | | L M W |
| `os` | The OS and its version | `{name}` `{version}` `{edition}` `{arch}` `{id}` `{codename}` `{build}` `{kernel}` | L M W |
| `host` | The computer's make and model | `{vendor}` `{product}` `{version}` `{board}` | L M W |
| `kernel` | The kernel release | `{release}` | L M W |
| `uptime` | Time since boot | `{pretty}` `{days}` `{hours}` `{minutes}` `{seconds}` | L M W |
| `packages` | Installed packages, per manager | `{pretty}` `{total}`, and one per manager: `{rpm}` `{dpkg}` `{pacman}` `{apk}` `{xbps}` `{emerge}` `{flatpak}` `{snap}` `{brew}` `{macports}` `{scoop}` `{choco}` | L M W |
| `shell` | The login shell, or on Windows the one hwfetch runs in, and its version | `{name}` `{version}` | L M W |
| `display` | Each display's resolution and refresh rate | `{width}` `{height}` `{refresh}` `{name}` `{vendor}` `{inches}` `{ppi}` `{kind}` `{scale}` `{connection}` `{year}` `{depth}` `{hdr}` | L M W |
| `de` | The desktop environment | `{name}` `{version}` `{session}` | L M |
| `wm` | The window manager or compositor | `{name}` `{session}` | L |
| `wm_theme` | The window manager's theme | `{name}` | L |
| `theme` | The interface theme | `{name}` `{toolkit}` | L M W |
| `icons` | The icon theme | `{name}` `{toolkit}` | L |
| `font` | The interface font | `{name}` `{size}` `{toolkit}` | L M W |
| `cursor` | The cursor theme and size | `{name}` `{size}` `{toolkit}` | L M W |
| `terminal` | The terminal hwfetch runs in | `{name}` | L M W |
| `terminal_font` | That terminal's font | `{name}` `{size}` | L M W |
| `cpu` | Each processor | `{model}` `{threads}` `{freq}` `{vendor}` `{cores}` `{base_freq}` `{arch}` `{temp}` | L M W |
| `gpu` | Each graphics card | `{model}` `{kind}` `{vendor}` `{vram}` `{driver}` `{temp}` | L M W |
| `memory` | Memory in use | `{used}` `{total}` `{percent}` `{available}` `{bar}` | L M W |
| `swap` | Swap in use | `{used}` `{total}` `{percent}` `{bar}` | L M W |
| `disk` | Each mounted volume in `mounts` | `{mount}` `{used}` `{total}` `{percent}` `{fs}` `{available}` `{name}` `{bar}` | L M W |
| `local_ip` | The IPv4 address of the interface the default route uses | `{interface}` `{ip}` `{prefix}` | L M W |
| `battery` | Each battery | `{percent}` `{state}` `{model}` `{vendor}` `{health}` `{cycles}` `{bar}` | L M W |
| `power_adapter` | Whether the charger is plugged in | `{state}` `{watts}` `{name}` | L M W |
| `locale` | The language and region | `{name}` | L M W |
| `palette` | The terminal's 16 colours | | L M W |

Some notes on these:

- **Theme, icons, font and cursor** come from GNOME, KDE, Cinnamon and MATE
  settings, or from GTK's settings files for anything else, on Linux; from the
  preference files on macOS (the theme is the appearance and accent colour);
  and from the registry on Windows.
- **Terminal font** knows kitty, Alacritty, foot, Konsole, Ptyxis and GNOME
  Terminal on Linux; iTerm2, Terminal.app, kitty and Alacritty on macOS; and
  Windows Terminal and the console on Windows.
- **`display`** can say how each screen is plugged in, like HDMI, with
  `{connection}` on Linux and Windows. `{depth}`, its bits per colour, and
  `{hdr}`, which says HDR while that is on, are read on Windows.
- **`gpu`** shows every real GPU, in the order the system lists them.
  `kinds = ["discrete", "integrated"]` shows just those, in that order.
  `software` is a renderer like Windows' Microsoft Basic Render Driver, which
  otherwise only shows when there is no real GPU. `unknown` is a card whose
  driver doesn't say, like an NVIDIA one on nouveau.
- **`{temp}`** for `cpu` and `gpu` is read from Linux's sensors, and only when
  the format or label asks for it.
- **`{watts}`** is shown on Linux and macOS.
- **`disk`** shows `/` and `C:\` by default. `mounts = ["*"]` shows every
  volume, each filesystem once.

## More, off by default

None of these take noticeable time.

| Module | Shows | Placeholders | Systems |
|---|---|---|---|
| `loadavg` | Load averages | `{1m}` `{5m}` `{15m}` | L M |
| `processes` | Running processes | `{count}` `{threads}` (not on macOS) | L M W |
| `users` | Logged-in users | `{names}` `{count}` | L M W |
| `datetime` | The date and time | `{year}` `{month}` `{day}` `{hour}` `{minute}` `{second}` `{weekday}` | L M W |
| `terminal_size` | The terminal's size | `{columns}` `{rows}` `{width}` `{height}` (pixels, L and M) | L M W |
| `init` | The init system | `{name}` `{version}` | L M |
| `editor` | `$VISUAL` or `$EDITOR` | `{name}` `{path}` | L M W |
| `dns` | The DNS servers | `{servers}` | L M W |
| `login_manager` | The display manager | `{name}` `{session}` | L |
| `bootmgr` | The UEFI boot entry this boot came from | `{name}` `{file}` | L |
| `tpm` | The TPM's version | `{version}` `{state}` | L W |
| `version` | hwfetch's own version | `{name}` `{version}` | L M W |
| `bios` | Firmware version and date | `{version}` `{date}` `{mode}` `{vendor}` `{secure_boot}` | L M W |
| `board` | The motherboard | `{vendor}` `{product}` `{version}` | L M W |
| `chassis` | The case type | `{kind}` `{vendor}` `{version}` | L M W |
| `cpu_cache` | Cache sizes | `{l1d}` `{l1i}` `{l2}` `{l3}` | L M W |
| `brightness` | The built-in screen's brightness | `{percent}` `{name}` `{bar}` | L M W |
| `sound` | Sound cards (L), or the default output (M, W) | `{name}` `{active}` (L: a card that's playing) | L M W |
| `bluetooth` | Each Bluetooth adapter | `{state}` `{name}` | L M W |
| `keyboard` | Each keyboard | `{name}` | L W |
| `mouse` | Each mouse or touchpad | `{name}` | L W |
| `gamepad` | Each game controller | `{name}` | L W |
| `camera` | Each camera | `{name}` | L W |
| `btrfs` | Each btrfs filesystem's space | `{label}` `{used}` `{total}` `{percent}` `{profile}` `{devices}` `{bar}` | L |
| `wallpaper` | The wallpaper's file | `{name}` | L M (14 and later) W |
| `media` | What's playing, through MPRIS | `{title}` `{artist}` `{album}` `{status}` `{player}` | L |
| `wifi` | The Wi-Fi network | `{ssid}` `{signal}` `{interface}` `{bar}` | L (NetworkManager), W |

On recent Windows, the Wi-Fi network's name needs the terminal to have location
access, so `wifi` can stay empty there.

## Off by default, and slower

These wait on something, so they add time when listed. Each one runs beside
everything else, so its time doesn't add to the others'.

| Module | Shows | Placeholders | Waits for | Systems |
|---|---|---|---|---|
| `cpu_usage` | CPU usage | `{percent}` `{bar}` | `interval`, 200 ms by default | L W |
| `disk_io` | Disk reads and writes per second | `{read}` `{write}` | `interval` | L W |
| `net_io` | Network traffic per second | `{down}` `{up}` `{interface}` | `interval` | L W |
| `public_ip` | Your public address | `{ip}` | one HTTP request, up to `timeout` | L M W |
| `weather` | The weather, from wttr.in | `{condition}` `{temp}` `{location}` | one HTTP request, up to `timeout` | L M W |
| `vulkan` | Each Vulkan device | `{device}` `{api}` `{driver}` `{driver_info}` | loading the Vulkan driver | L M W |
| `opengl` | The OpenGL version | `{version}` `{renderer}` `{vendor}` `{glsl}` | loading the OpenGL driver | L |
| `opencl` | Each OpenCL platform | `{name}` `{version}` | loading the OpenCL drivers | L M W |
| `physical_disk` | Each drive, rather than each volume | `{model}` `{size}` `{kind}` `{device}` `{vendor}` `{bus}` `{table}` `{firmware}` `{removable}` | a fuller hardware scan | L M W |
| `physical_memory` | Each memory module | `{size}` `{type}` `{speed}` `{vendor}` `{rated_speed}` `{part}` `{slot}` `{form}` | a fuller hardware scan | L (as root), M (Intel), W |
| `terminal_theme` | The terminal's own colours | `{fg}` `{bg}` `{mode}` | the terminal's answer, up to `timeout` | L M |

`public_ip` and `weather` send your address to the service they ask, which is
why they're off unless you list them. On macOS, `physical_disk` and
`physical_memory` read `system_profiler`'s report, the only time hwfetch runs
another program apart from asking your shell its version once.

## Layout

| Module | |
|---|---|
| `break` | An empty line. |
| `underline` | Draws `char` as wide as the title. |
| `palette` | Two rows of the terminal's colours, drawn with `symbol`. |

And any other name, given a table with a `format` or a `command`, is a line of
your own (see [your own lines](configuration.md#your-own-lines)).
