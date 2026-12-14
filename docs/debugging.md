# Debugging

## Logs

Both programs print to stderr; in an installed session that is the journal:

```bash
journalctl -b -f _COMM=lushell
journalctl -b -f _COMM=lunox-frames
journalctl -b -f _COMM=lunox-clock
```

Plugin programs prefix their messages with their binary name. `lushell` logs plugin crashes, restarts and every message it could not carry out, with the plugin's id.

`lunox-frames` prefixes its messages with `lunox-frames:`. The compositor logs the painter connection, restarts and protocol errors under `lucompositor`.

## GTK

Plugin widgets live in `lushell`, so `GTK_DEBUG=interactive` for `lushell` (in `~/.config/lunox/session.env`) opens the GTK Inspector on all of them.

To see what a plugin program sends, run it by hand and type the shell's side yourself:

```bash
/usr/libexec/lunox/plugins/lunox-clock
```

It prints `set` lines on stdout; type `signal\troot\tclicked` (with real tabs) to send it an event.

## Wayland

```bash
WAYLAND_DEBUG=1 ../shell/target/debug/lushell
```

The window list (`src/windows.rs`) uses GTK's own connection with its own event queue, so its traffic appears in this trace. The workspaces plugin has its own connection: run `WAYLAND_DEBUG=1 /usr/libexec/lunox/plugins/lunox-workspaces` to trace it.

## Painter preview

`lunox-frames --preview` renders without a compositor. It needs any display (Wayland or X11).

```bash
lunox-frames --preview /tmp/t.png --title Files --width 800
lunox-frames --preview /tmp/t.png --backdrop --maximized
lunox-frames --preview /tmp/t.png --hover close --scale 2
lunox-frames --preview /tmp/s.png --shadow
GTK_THEME=Adwaita:dark lunox-frames --preview /tmp/t.png
```

| Option | Meaning |
|---|---|
| `--title TEXT` | Title. |
| `--width PX` | Logical width. |
| `--scale N` | 1–4. |
| `--backdrop` | Unfocused. |
| `--maximized`, `--tiled` | Window state. |
| `--hover B`, `--pressed B` | `close`, `maximize`, `minimize`. |
| `--shadow` | Render the cropped shadow and print its insets. |

It prints the GTK theme it used. If the preview is right but the titlebar in the session is wrong, the problem is on the compositor side (`frames/gtk_frames.rs`, `frames/decoration/`).

## Painter protocol traffic

There is no built-in message trace. Headers are plain text, so `strace` shows them:

```bash
strace -f -e trace=read,write,recvfrom,sendto -s 200 -p "$(pgrep -x lunox-frames)"
```

Compositor-side messages about the painter (all `warn` or `info`): `started the GTK titlebar painter`, `the GTK titlebar painter exited`, `the GTK titlebar painter keeps crashing; not restarting it this session`, `cannot start lunox-frames; windows use their own titlebars`, `the GTK window shadow has the wrong size`.

See [Painter protocol](painter-protocol.md).

## Painter crashes

The compositor restarts `lunox-frames` 1 s after it exits and stops after 3 exits within 60 s; windows then switch to client-side decorations for the rest of that compositor run. `coredumpctl gdb lunox-frames` for core dumps.
