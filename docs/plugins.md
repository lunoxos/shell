# Plugins

Everything `lushell` shows is a plugin: wallpaper, panel, clock, workspaces, taskbar, app menu, window switcher and OSD. `lushell` itself only loads plugins, builds their widgets and runs their programs. The polkit password dialog and the screen-share picker are not plugins and stay in `lushell`.

A plugin is split in two:

- **Layout:** a GtkBuilder `.ui` file. `lushell` builds it inside its own process, so the widgets live in the shell.
- **Logic:** an optional program. It runs as its own process and changes its widgets by sending lines to `lushell` on stdout. If it crashes, its widgets stay where they are, greyed out, until it restarts.

## Files

```
/usr/share/lunox/plugins/<id>/            system plugins (sudo make install in plugins/)
~/.local/share/lunox/plugins/<id>/        the user's own plugins
├── <id>.desktop     required
├── <id>.ui          the layout, named by X-Lunox-Ui
└── style.css        optional, named by X-Lunox-Css
/usr/libexec/lunox/plugins/lunox-<id>     the program, named by Exec
```

Folders are searched in `$XDG_DATA_HOME`, then each of `$XDG_DATA_DIRS`, each with `lunox/plugins` appended. The first folder with a given id wins, so a user's plugin replaces the system one with the same id. A user's `<id>.desktop` that only says `Hidden=true` turns the system plugin off.

## `<id>.desktop`

A [Desktop Entry](https://specifications.freedesktop.org/desktop-entry-spec/latest/) file. It lives outside `applications/`, so app menus do not list it.

| Key | Meaning |
|---|---|
| `Name`, `Comment`, `Icon` | Shown by a future plugin manager. |
| `Exec` | The program. A relative path is taken from the plugin folder. Optional: a plugin without one is layout only, like the panel. |
| `X-Lunox-Plugin=true` | Required. |
| `X-Lunox-Ui` | The `.ui` file, relative to the plugin folder. Required unless the plugin is a program with no widgets. |
| `X-Lunox-Css` | A GTK CSS file. It applies to the whole shell, so start each selector with a style class of your own. |
| `X-Lunox-Slot=<plugin>:<widget>` | Put this plugin inside another plugin: in the `GtkBox` with id `<widget>` in `<plugin>`'s `.ui` file. |
| `X-Lunox-Order` | Sorts plugins that share a slot, lowest first. Default 0, then by id. |
| `X-Lunox-Services=windows;` | Receive the window list and manage windows (see below). |
| `Hidden=true` | Ignore this plugin. |

A plugin either goes into a slot or has its own windows, never both.

### Windows

Each `[X-Lunox Window <id>]` group turns the `GtkWindow` with that id in the `.ui` file into a layer-shell surface.

| Key | Values | Default |
|---|---|---|
| `Layer` | `background`, `bottom`, `top`, `overlay` | `top` |
| `Anchor` | list of `top`, `bottom`, `left`, `right` | none: centered |
| `MarginTop`, `MarginBottom`, `MarginLeft`, `MarginRight` | pixels | 0 |
| `ExclusiveZone` | pixels, `-1`, or `auto` | 0 |
| `Keyboard` | `none`, `on-demand`, `exclusive` | `none` |
| `Monitors` | `one` (the compositor picks), `all` (one copy per monitor) | `one` |
| `Namespace` | layer-shell namespace | `lunox-<plugin>-<window>` |
| `Show` | `false` keeps the window hidden until the program sets `visible` | `true` |

If any window of a plugin has `Monitors=all`, all its windows are built once per monitor.

## `.ui` file

- A slot plugin's top widget has id `root`.
- Any `GtkBox` with an id can be a slot for other plugins.
- Signal handlers in the file are refused: logic belongs in the program.
- A widget that the program copies (a template) must be inside a `GtkBox`. Templates are usually `visible=false`; the program shows each copy.

## Names

Every widget with an id can be named by the program.

- `clock`: the widget with id `clock`.
- `workspace#3`: copy 3 of the template `workspace`. Widgets with an id inside a copy get the same number: the label `title` inside copy `window#7` is `title#7`.
- `picture@HDMI-A-1`: only the copy built for that monitor. Without `@`, a command applies to every monitor, and also to monitors that appear later.

## Protocol

One message per line. Fields are separated by tabs; a tab, newline, carriage return or backslash inside a field is written `\t`, `\n`, `\r`, `\\`. `plugins/api/src/protocol.rs` encodes and parses every message, and the `lunox-plugin` crate wraps it for Rust programs.

### Program to shell (stdout)

| Message | Effect |
|---|---|
| `set <name> <property> <value>` | Sets a GObject property. The value is text, converted to the property's type: string, `true`/`false`, number, enum nick (`cover`, `end`), a path or URI for `GFile`, an image path for `GdkPaintable` (loaded by the shell, so every format GTK and gdk-pixbuf read works, `.webp` included), a `GIcon` string. An empty value clears a file, image or icon. |
| `add-class <name> <class>` / `remove-class <name> <class>` | Adds or removes a CSS style class. |
| `copy <template> <number>` | Builds the template again from the `.ui` file as `<template>#<number>` and inserts it after the template's last copy. Does nothing if that copy exists. |
| `remove <template>#<number>` | Removes a copy. |
| `listen <name> <signal> [<property>]` | Reports the signal from now on, with the property's value if one is named. Listening to a template also listens to all its copies. Only signals that expect no answer can be listened to. |
| `focus <name>` | Moves keyboard focus to the widget. |
| `window-activate <id>`, `window-minimize <id>`, `window-restore <id>` | Needs `X-Lunox-Services=windows`. |
| `window-button <id> <name>` | Tells the compositor that this widget stands for window `<id>`, so minimizing flies the window to it. |

A message the shell cannot carry out is logged with the plugin's id and ignored.

### Shell to program (stdin)

| Message | Meaning |
|---|---|
| `scope-added <monitor>` / `scope-removed <monitor>` | A per-monitor copy of the plugin was built or removed. |
| `signal <name> <signal> [<value>]` | A signal the program listens to. `<name>` includes the copy number and monitor, for example `workspace#2@DP-1`. |
| `window <id> <app-id> <title> <minimized> <activated>` | A window opened or changed. The last two fields are `0` or `1`. |
| `window-closed <id>` | A window closed. |

When stdin closes, the program should exit: the shell is stopping it.

## Lifecycle

- **Start:** the shell builds every plugin's widgets, then starts each program. A plugin whose slot does not exist is not started.
- **Crash** (any exit other than status 0, or a signal): the plugin's widgets are greyed out. The program restarts after 1 s, then 2 s, 4 s, up to 30 s; after 60 s without crashing it starts again at 1 s. On restart its widgets are built again from the `.ui` file, and the program sends its state from the start. Plugins in its slots keep their widgets and their programs; they are moved into the new slots.
- **Quit** (exit status 0): the plugin is gone until the shell restarts. Its widgets are removed and the plugins in its slots are stopped.
- **A program that stops reading its stdin, or sends a line over 1 MiB,** is killed and restarted.
- **The shell exits or crashes:** every program receives `SIGTERM` (`PR_SET_PDEATHSIG`), and the compositor restarts the shell.

## Writing a plugin in Rust

```rust
use lunox_plugin::{Event, Shell};

fn main() {
    Shell.listen("root", "clicked");
    Shell.set("root", "label", "Hello");
    lunox_plugin::run(|event| {
        if let Event::Signal { .. } = event {
            Shell.set("root", "label", "Clicked");
        }
    });
}
```

`lunox_plugin::run` runs a GLib main loop, so `glib` timers and file descriptor watches work beside it. A program in another language only needs to read and write the lines above.
