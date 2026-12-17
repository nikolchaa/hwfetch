# Logos

```sh
hwfetch --logos              # draw every logo, yours included
hwfetch --logo arch          # use a built-in one
hwfetch --logo ~/my-logo.txt # or a file
hwfetch --logo none          # text only
```

In the config, `[logo] name` does the same as `--logo`.

## Built-in logos

hwfetch, Tux (`linux`), Arch, Debian, Fedora, Ubuntu, Kubuntu, Xubuntu,
Lubuntu, Mint, Pop!_OS, Zorin, elementary, Manjaro, EndeavourOS, CachyOS,
openSUSE, NixOS, Gentoo, Void, Alpine, Red Hat, CentOS, Rocky, AlmaLinux,
Raspberry Pi OS, FreeBSD, macOS, Windows 11, 10 and 7, and Android.
`hwfetch --list-logos` prints their names.

With `name = "auto"`, the logo is chosen like this:

1. a logo in your logo folder whose `match:` line has your system's ID;
2. on Linux, Kubuntu, Xubuntu or Lubuntu when the system was installed as one
   (from the installer's record, then the flavour's desktop package), whatever
   desktop runs now;
3. the built-in logo for the `ID` in `/etc/os-release`, then for each of its
   `ID_LIKE` entries;
4. on Windows, 11, 10 or 7 by build number;
5. Tux for any other Linux, and the hwfetch mark for anything else.

## Colours

The first colour of a logo is also the accent: `accent` in your styles stands
for it, unless `[general] accent` names a colour of its own.

`[logo] colors` replaces a logo's colours in order without touching the file:

```toml
[logo]
colors = ["#f067d8"]   # the first colour only
```

`[logo] tint` recolours a whole logo around a new accent instead:

```toml
[logo]
tint = "system"        # your desktop's accent colour, or any colour: "#ed5b00"
```

The logo's main colour (its first, or its most colourful when the first is
grey) becomes the new accent, and every other colour turns with it: shades and
edges keep their place between the accent and the colours beside it, while
white, black and greys stay as they are. The labels follow, since the accent is
the logo's first colour.

`system` reads the accent colour GNOME or KDE is set to on Linux, the one from
Personalization on Windows, and the one in System Settings on macOS. Without
one, the logo keeps its colours. `[general] accent = "system"` gives the labels
the desktop's colour without touching the logo, and `hwfetch --doctor` shows the
colour it found.

`position = "top"` puts the logo above the text, and `gap` sets the spaces
between them when it's on the left.

## Your own logos

A logo of your own is a text file in `~/.config/hwfetch/logos/` (or
`%APPDATA%\hwfetch\logos\` on Windows). Use it by its file name, without
`.txt`, or give it a `match:` line and it's picked automatically on those
systems, ahead of the built-in ones. A file named like a built-in logo, such as
`fedora.txt`, replaces that one wherever it would be used.

There are two kinds.

### Pixel art

The built-in logos are drawn this way. Each character of the grid is one pixel:
`.` (or a space) is empty and `1`–`9` pick a colour from the `colors:` line.
Two rows of pixels share a line of text, drawn with half blocks, so pixels come
out square. The built-in logos fit in 40×40 pixels, which is 40 columns by 20
lines, about the size of other fetch tools' logos; draw yours at that size to
match them.

```
colors: #1793d1
match: arch archarm archlinux

.............11
............1111
...........111111
```

- `colors:` lists up to nine colours: names, palette numbers or hex.
- `match:` (optional) lists `ID` and `ID_LIKE` values from os-release.

### ASCII art

Anything that isn't a grid of `.` and digits is drawn as text. `$1` to `$9`
switch to that colour, and `${c1}` to `${c9}` work too. A colour carries on to
the next line until another one is set, and `$$` is a dollar sign.

```
colors: #f067d8 #4cc9f0

$1  /\_/\
$1 ( $2o.o$1 )
$1  > ^ <
```

Without a `colors:` line, `$1` to `$9` use your terminal's own palette, so the
art follows your terminal's theme. Text before the first code is in the
terminal's default colour.

## Pictures

Any PNG can stand in for the logo:

```toml
[logo]
image = "~/Pictures/logo.png"
width = 40
```

`width` is the number of columns the picture takes, 40 by default to match the
logos. The height follows the picture's shape, so a square picture 40 columns
wide is about 20 lines tall, since a line is roughly twice as tall as a column
is wide.

How it's drawn depends on `protocol`:

| `protocol` | Terminals | Formats |
|---|---|---|
| `kitty` | kitty, Ghostty, WezTerm, Konsole | PNG |
| `iterm` | iTerm2, WezTerm | PNG, JPEG, GIF |
| `sixel` | foot, Windows Terminal, mlterm, Contour, and VTE-based terminals built with it | PNG |
| `quarters` | almost any terminal with colour | PNG |
| `blocks` | any terminal with colour | PNG |

`auto`, the default, picks the first of these that fits:

1. `kitty` when the terminal is one of those above;
2. `iterm` in iTerm2;
3. `sixel` in foot, mlterm, Contour and Windows Terminal, or in a terminal
   that says it can draw sixels when asked;
4. `quarters` everywhere else, or `blocks` in the Linux console and on Windows,
   where the characters `quarters` needs may be missing.

Inside tmux or screen, the outer terminal's variables are still set, but its
pictures rarely make it through, so `auto` only asks whether sixels work and
draws with characters otherwise.

The first three show the picture at full resolution. The last two draw it with
characters, so it's only as detailed as its size in columns:

- `blocks` uses half blocks, two pixels to a character, like the built-in logos.
  Every pixel keeps its colour, and 40 columns is 40 pixels across.
- `quarters` uses quarter blocks, four pixels to a character, so 40 columns is
  80 pixels across: twice as sharp, with edges that step half as far. A
  character can only hold two colours, so where three or four meet, the closest
  two are used.

Some things worth knowing:

- Transparent parts of a PNG stay see-through with `sixel`, `quarters` and
  `blocks`.
- Sixels and characters are worked out the first time and kept in the
  [cache](configuration.md#files-hwfetch-keeps) until the file, the width or
  the terminal changes, so even a large picture only slows the first run.
- `--logo none` turns the picture off along with the logo.
- Pictures are always on the left, except with `quarters` and `blocks`, which
  follow `position` like a logo does.
- The accent still comes from the logo hwfetch would have shown. Set
  `[general] accent` to a colour from your picture to match it.
