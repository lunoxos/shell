# The shell

`lushell` is an ordinary GTK4 application that loads plugins. Each part of the desktop (wallpaper, panel, clock, menus, window switcher) is a plugin: a `.ui` file that `lushell` draws on `wlr-layer-shell` surfaces, plus a small program that drives it. See [Plugins](../plugins.md).

## What it shows

| Plugin | Built from | Data from |
|---|---|---|
| `wallpaper` | One layer-shell surface per monitor, in the background layer, with a slot for desktop plugins | `org.lunox.lushell` wallpaper keys, per monitor or shared |
| `panel` | A layer-shell surface anchored to the bottom edge, reserving its height, with slots `left`, `middle`, `right` | — (no program) |
| `app-menu` | A searchable list of installed apps | `GAppInfo`, the same desktop files every desktop uses; hidden entries are skipped |
| `taskbar` | One button per window | `wlr-foreign-toplevel-management`, through the shell's `windows` service |
| `workspaces` | One button per workspace | `ext-workspace-v1` |
| `clock` | A label | Local time |
| `switcher` | An overlay list shown while Alt is held, and the volume and brightness popup | The compositor's switcher socket |

Taskbar buttons: clicking a background window activates it, clicking the active window minimizes it, clicking a minimized window restores it.

## Why plugins run in their own processes

A bug in one plugin's program should not take the desktop down. The widgets live in `lushell`, but all the logic (timers, Wayland clients, sockets, app launching) runs in the plugin's own process. If it crashes, only its widgets freeze; `lushell` restarts it and the rest of the desktop keeps working. The `.ui` file cannot run code, so a broken layout gives a load error, not a crash.

This is the same split as Waybar's custom modules (the bar draws, a process supplies the data), with GtkBuilder files instead of JSON so a plugin can have any GTK layout. COSMIC isolates applets differently: each applet draws its own surface, and `cosmic-panel` is a small nested compositor that places them. Lunox avoids a second compositor.

## Why a separate program

- **Crash isolation.** If the panel crashes, windows stay open; the compositor restarts the shell after 1 s, then 2 s, up to 30 s.
- **A real toolkit.** Panels and menus are ordinary UI. GTK4 gives text rendering, input methods, accessibility, theming and translations that a compositor should not reimplement.
- **Replaceable.** Everything except Alt+Tab uses public protocols, so another panel (Waybar, a custom GTK app) can replace lushell. Single plugins can be replaced too: a plugin in `~/.local/share/lunox/plugins/<id>/` hides the system one.

## Why GTK4 here but GTK3 for titlebars

The shell is new UI with no legacy look to match, so it uses the current toolkit. Titlebars must match apps' traditional GTK3 titlebars exactly, so they are painted by GTK3. See [The titlebar painter](painter.md).

## Why UI files

Layouts live in each plugin's `.ui` GtkBuilder file, read when `lushell` starts. Programs only send what changes.

## Why Alt+Tab uses a private socket

The switcher needs the windows in most-recently-used order, and it must commit or cancel in step with the compositor's own handling of the Alt key. No standard protocol offers that. The socket protocol is a few text lines; see [Switcher protocol](../switcher-protocol.md).

## Settings

The wallpaper plugin embeds its schema and loads it from `$XDG_RUNTIME_DIR/lushell-schemas-<hash>/`, for the same reason as the compositor: an installed copy can be stale. See [Settings](../settings.md).
