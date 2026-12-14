# Painter protocol

Protocol between `lucompositor` and `lunox-frames` over the Unix stream socket `$XDG_RUNTIME_DIR/<display>.frames.sock`. The compositor listens and accepts one connection, from the same UID only (`SO_PEERCRED`). Implementations: `frames/src/protocol.rs` (painter), `src/frames/gtk_frames.rs` (compositor). Change both in the same pair of pull requests and update this page.

## Framing

Every message is a header line of space-separated ASCII tokens ending in `\n`, optionally followed by a binary or UTF-8 payload whose length the header states. There is no other framing.

Limits that make malformed input harmless:

| Limit | Value |
|---|---|
| Request header (to the painter) | 256 bytes |
| Reply header (to the compositor) | 512 bytes |
| Title, app name, monitor name | 4096 bytes |
| Reply pixel payload | 64 MiB |
| Titlebar width | 1–16384 logical pixels |
| Scale | 1–4 |

A message that breaks a limit or does not parse closes the connection. If painting fails, the painter logs to stderr and sends no reply for that id.

## Flags

| Bit | Name |
|---|---|
| `1` | active (focused) |
| `2` | maximized |
| `4` | tiled |

## Requests (compositor → painter)

### `RENDER`

```
RENDER <id> <width> <scale> <flags> <hovered> <pressed> <title-bytes>\n<title>
```

Paint a titlebar `width` logical pixels wide at integer `scale`. `hovered` and `pressed` are `close`, `maximize`, `minimize` or `none`. Answered with `FRAME`. The compositor keeps at most one `RENDER` per window unanswered; states that change meanwhile are skipped, and the newest one is sent once the answer arrives (or after 500 ms without one).

### `SHADOW`

```
SHADOW <id> <scale> <flags>
```

Paint the theme shadow for an active or inactive, tiled or floating window. Only flags `1` and `4` are used. Answered with `SHADOW`.

### `MENU`

```
MENU <id> <x> <y> <flags> <monitor-bytes>\n<monitor>
```

Open the window menu at output-local logical point (`x`, `y`) on the monitor whose model name is `monitor`. Flag `2` shows *Restore* instead of *Maximize*, *Move* and *Resize*. Flag `8` ticks *Always on Top*. Answered with `ACTION` when an item is picked or the menu is dismissed.

### `HANG`

```
HANG <id> <name-bytes>\n<app name>
```

Show the not-responding dialog for an app. Answered with `ACTION`.

### `CLOSE`

```
CLOSE <id>
```

Close the not-responding dialog `id` without an answer.

## Replies (painter → compositor)

### `FRAME`

```
FRAME <id> <width-px> <height-px> <logical-height> <pixel-bytes> [<button> <x> <y> <w> <h>]…\n<pixels>
```

The titlebar image, `width-px` × `height-px` device pixels, followed by one rectangle per visible button (`close`, `maximize`, `minimize`) in logical pixels relative to the titlebar's top-left corner. `logical-height` is the titlebar height the theme produced.

### `SHADOW`

```
SHADOW <id> <width-px> <height-px> <left> <top> <right> <bottom> <corner> <pixel-bytes>\n<pixels>
```

The cropped shadow image. `left` to `bottom` are how far the shadow reaches beyond the window on each side; `corner` is the size of the corner pieces, in logical pixels.

### `ACTION`

```
ACTION <id> <action>
```

| For | Actions |
|---|---|
| `MENU` | `minimize`, `toggle-maximize`, `move`, `resize`, `toggle-above`, `close`, `none` (dismissed) |
| `HANG` | `wait`, `force-quit` |

Action names contain only ASCII letters, digits and `-`.

### `THEME`

```
THEME
```

The GTK theme, icon theme, font, decoration layout or dark preference changed. The compositor re-requests every titlebar and shadow.

## Pixels

Cairo `ARGB32`: 4 bytes per pixel, premultiplied alpha, native byte order (B, G, R, A on little-endian machines), rows packed with no padding.

## Ordering

Requests are answered in order, except that while a menu is open the painter holds all other requests and answers them once the menu closes.
