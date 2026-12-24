# Configuration

hwfetch reads one TOML file:

| System | Path |
|---|---|
| Linux, macOS | `$XDG_CONFIG_HOME/hwfetch/config.toml`, or `~/.config/hwfetch/config.toml` |
| Windows | `%APPDATA%\hwfetch\config.toml` |

There's no file until you make one, and hwfetch runs on its defaults until
then. Every option has a default, so a config only needs the lines you want to
change:

```toml
[logo]
image = "~/Pictures/logo.png"
```

`hwfetch --gen-config` writes the whole default config, with every option and
placeholder explained, to that path. `hwfetch --print-config` prints it
instead, and `--config <path>` reads a different file.

Your file is laid over the defaults: tables are merged key by key, and any
other value, a list included, replaces the default outright. An option
hwfetch doesn't know is an error, so typos are caught rather than ignored.

## `modules`

The lines to show, top to bottom:

```toml
modules = [
    "title", "underline",
    "os", "kernel", "uptime", "cpu", "gpu", "memory",
    "break", "palette",
]
```

Every module is described in [the module list](modules.md). `break` is an
empty line. Any other name, given a `[module.<name>]` table with a `format`,
becomes a line of your own (see [your own lines](#your-own-lines)).

Modules that aren't listed aren't read, so leaving one out also makes hwfetch
faster.

## `[general]`

| Key | Default | |
|---|---|---|
| `separator` | `": "` | Between a label and its value. |
| `accent` | `"auto"` | The colour `accent` stands for in styles. `auto` takes the logo's first colour, `system` your desktop's accent colour. |
| `size_unit` | `"binary"` | `binary` for GiB, MiB…, `decimal` for GB, MB… |
| `precision` | `2` | Decimal places in sizes. |

## `[logo]`

| Key | Default | |
|---|---|---|
| `name` | `"auto"` | `auto`, a built-in name, the name of a file in your logo folder, a path, or `none`. |
| `colors` | `[]` | Replaces the logo's colours in order: `["#ff0000", "blue"]`. |
| `tint` | `""` | Recolours the logo around a new accent: `system` for your desktop's, or a colour. |
| `position` | `"left"` | `left` or `top`. |
| `gap` | `3` | Spaces between the logo and the text. |
| `image` | `""` | A picture to show instead of the logo. |
| `protocol` | `"auto"` | How the picture is drawn: `auto`, `kitty`, `iterm`, `sixel`, `quarters` or `blocks`. |
| `width` | `40` | Columns the picture takes. |

Logos, your own logo files and pictures have [a page of their own](logos.md).

## `[colors]`

The style of each part of a line:

| Key | Default |
|---|---|
| `title` | `"bold accent"` |
| `underline` | `"default"` |
| `key` | `"bold accent"` |
| `separator` | `"default"` |
| `value` | `"default"` |

A style is a list of words: at most one colour, and any of `bold`, `dim`,
`italic` and `underline`. A colour can be:

- a name: `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`,
  `white`, or the same with `bright-` in front;
- a number from the terminal's palette, `0`–`255`;
- hex, `#f067d8` or `#f6d`;
- `accent`, which follows `general.accent`;
- `default` or `none` for the terminal's own colour.

Each module can also set its own `key_color` and `value_color`.

## `[usage]`

`{percent}`, `{temp}` and `{bar}` show how full or hot something is in colour:

| Key | Default | |
|---|---|---|
| `colors` | `["green", "yellow", "red"]` | Low, from the first level, and from the second. `[]` leaves them plain. |
| `levels` | `[50, 80]` | The percentages where the second and third colours start. |
| `temp_levels` | `[60, 80]` | The same in degrees Celsius, for `{temp}`. |
| `bar_width` | `10` | Characters in `{bar}`. |
| `bar_full` | `"━"` | The filled part of a bar. |
| `bar_empty` | `"─"` | The rest of it. |

Battery charge and Wi-Fi signal count the other way, so they turn red when they
run low. A `%` or `°C` right after the value takes its colour too.

`{bar}` is there for memory, swap, disks, btrfs, battery, CPU usage, brightness
and Wi-Fi:

```toml
[module.memory]
format = "{bar} {used} / {total} ({percent}%)"
```

## `[module.<name>]`

Every module has a table. These keys work in all of them:

| Key | |
|---|---|
| `label` | The text before the separator. Placeholders work here too: `"Disk ({mount})"`. An empty label leaves the separator out. |
| `format` | The value. |
| `key_color` | The label's style, instead of `colors.key`. |
| `value_color` | The value's style, instead of `colors.value`. |

Some modules have keys of their own:

| Key | Module | |
|---|---|---|
| `mounts` | `disk` | Mount points to show: `["/", "/home"]`. `["*"]` shows every volume once. |
| `kinds` | `gpu` | Which GPUs to show, and in what order: `["discrete", "integrated"]`. The other kinds are `virtual`, `software` and `unknown`. `[]`, the default, shows every real GPU in the system's order. |
| `char` | `underline` | The character the line is drawn with. |
| `symbol` | `palette` | What each colour square is made of, three spaces by default. |
| `interval` | `cpu_usage`, `disk_io`, `net_io` | How long to sample, in milliseconds. 200 by default. |
| `timeout` | `public_ip`, `weather`, `terminal_theme`, your own commands | How long to wait, in milliseconds. |
| `url` | `public_ip` | Where to ask. Plain HTTP; it has to answer with the address. |
| `location` | `weather` | A place for wttr.in. Empty asks it to guess from your address. |
| `command` | your own lines | A shell command to run. |

## Formats

A format is text with `{placeholders}` in it. Each module's placeholders are in
[the module list](modules.md), and `hwfetch --json` shows the values your
system has.

- `{name}` inserts a value.
- `[ ... ]` is left out when a placeholder inside it has no value, so
  `"{model}[ @ {freq}]"` drops the frequency on machines that don't report one.
  Groups can nest.
- A placeholder outside every `[ ]` is required: when it has no value, the whole
  line is hidden.
- A backslash makes the next character literal: `'\[{kind}\]'` prints the
  brackets. Use single quotes in TOML so the backslash reaches hwfetch.

## Your own lines

Add a name to `modules` and give it a table. A plain format becomes a line of
text:

```toml
modules = ["title", "underline", "os", "motto"]

[module.motto]
label = "Motto"
format = "fast, or it didn't happen"
```

With a `command`, each line it prints becomes a line here, as `{output}`:

```toml
[module.updates]
label = "Updates"
command = "dnf -q check-update | wc -l"
format = "{output}"
timeout = 2000
```

Commands run through `sh -c` (`cmd /C` on Windows) at the same time as
everything else, and are given up on after `timeout` milliseconds, 1000 by
default. A command that prints nothing hides its line.

## Files hwfetch keeps

| Path | |
|---|---|
| `~/.config/hwfetch/logos/` | Your logos (see [logos](logos.md)). |
| `~/.cache/hwfetch/` | Package counts, your shell's version and the last picture drawn, kept until their source changes. On macOS this is `~/Library/Caches/hwfetch/`, on Windows `%LOCALAPPDATA%\hwfetch\`, and `$XDG_CACHE_HOME/hwfetch/` when that is set. |

The cache can be deleted at any time.
