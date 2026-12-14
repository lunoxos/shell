# Switcher protocol

Protocol between `lucompositor` and the window switcher plugin (`lunox-switcher`) over the Unix stream socket `$XDG_RUNTIME_DIR/<display>.switcher.sock`. The compositor listens and accepts same-UID peers only. Messages are UTF-8 lines of at most 4096 bytes (`MAX_SWITCHER_LINE`). Implementations: `src/compositor/switcher.rs` (compositor), `plugins/switcher/src/main.rs` (shell plugin).

## Compositor → shell

When the user presses Alt+Tab (or Super+Tab), and on every further Tab:

```
SHOW <selected>
ITEM <minimized>\t<app-id>\t<title>
…
END
```

`selected` is the zero-based index of the highlighted item. Items are in most-recently-used order. `\t` is a tab character. `minimized` is `0` or `1`. Tabs and line breaks inside `app-id` and `title` are replaced with spaces.

When the user releases Alt or presses Escape, the compositor commits or cancels by itself and sends:

```
HIDE
```

After a volume, microphone or brightness key changes a level:

```
OSD <kind> <percent> <muted>
```

`kind` is `volume`, `microphone` or `brightness`. `percent` is 0–150 (volume can be above 100). `muted` is `0` or `1`. The shell shows the level in a small popup at the bottom of the screen for 2 seconds (`src/osd.rs`); a new message restarts the 2 seconds.

When an app sets its window icon (`xdg-toplevel-icon-v1`), and again for every known icon when the shell connects:

```
ICON <app-id>\t<icon>
```

`icon` is an icon theme name, or the absolute path of a PNG file Lunox saved from the icon's pixels. Windows without an app id are not reported. The current shell ignores this line; the taskbar is meant to prefer it over the icon from the app's `.desktop` file.

## Shell → compositor

If the user clicks an item:

```
SELECT <index>
```

The compositor also accepts `CANCEL`, which closes the switcher without switching. The current shell does not send it.

## Ownership

The compositor owns selection and commit: it sees the modifier release first, so a fast Alt+Tab commits even if the shell has not drawn the list yet. The shell only renders and reports clicks.
