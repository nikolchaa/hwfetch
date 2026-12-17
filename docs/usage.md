# Usage

```
hwfetch [options]
```

With no options, hwfetch prints the modules from your config (or the defaults)
beside the logo for your system.

| Option | |
|---|---|
| `-c`, `--config <path>` | Read this config instead of the default one. The file has to exist. |
| `-l`, `--logo <name>` | Use this logo: a built-in name, a name from your logo folder, a file path, or `none`. |
| `--logos` | Draw every available logo, yours included, and exit. |
| `--list-logos` | Print the logo names, one per line. |
| `--list-modules` | Print the module names, one per line. |
| `-s`, `--modules <list>` | Show only these modules, separated by commas or colons: `-s os,cpu,gpu`. |
| `--json` | Print every line as JSON instead. |
| `--doctor` | Explain which config and logo were used, and why each empty module is empty. |
| `--color <when>` | `auto` (the default), `always` or `never`. |
| `--stat` | Add how long each part of the run took. |
| `--watch <seconds>` | Redraw every few seconds until you press Ctrl+C. |
| `--print-config` | Print the default config, with every option and placeholder. |
| `--gen-config` | Write the default config to the config path. It won't overwrite a file that's there. |
| `-h`, `--help` | Print a short help. |
| `-V`, `--version` | Print the version. |

## JSON

`--json` prints one object per line hwfetch would show, with the line's label,
its text and every value the module found, so scripts don't have to parse the
pretty output:

```sh
hwfetch --json -s gpu | jq -r '.[].values.model'
```

```json
[
  {
    "label": "GPU",
    "module": "gpu",
    "text": "AMD Radeon RX 6950 XT [Discrete]",
    "values": {
      "driver": "7.3.8-300.fc45.x86_64",
      "kind": "Discrete",
      "model": "AMD Radeon RX 6950 XT",
      "vendor": "Advanced Micro Devices, Inc.",
      "vram": "15.98 GiB"
    }
  }
]
```

A module that prints several lines, like `disk` with more than one mount,
gives several objects. Values are always strings, already formatted the way the
config asks (sizes in GiB or GB, and so on).

## Finding out why something is missing

`hwfetch --doctor` lists every module with `ok`, `empty` or `hidden`:

- **empty** means the system didn't report it, and says what was looked for:
  `no backlight under /sys/class/backlight`, `not on Wi-Fi`, and so on.
- **hidden** means the module found something, but the format needs a
  placeholder this system doesn't have. Wrap that placeholder in `[ ]` to make
  it optional.

It also shows the time each module took and any warnings from the hardware
scan, such as SMBIOS tables that only root can read.

## Colour

Colour is on when the output is a terminal. `--color never` or a non-empty
`NO_COLOR` turns it off, and `--color always` keeps it on in pipes. 24-bit
colour is used unless the terminal is the Linux console or macOS's Terminal,
which get the nearest of 256 colours.

## Speed

`hwfetch --stat` breaks a run down: reading the config, each part of the
hardware scan (they run side by side), each background probe, and the final
layout. A module that isn't listed isn't read at all, so a shorter list is a
faster run. The modules that wait on something (sampling, the network, loading
a graphics driver) are marked in [the module list](modules.md).
