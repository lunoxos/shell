# Settings

Schema `org.lunox.lushell`, path `/org/lunox/lushell/`, file `plugins/wallpaper/data/org.lunox.lushell.gschema.xml`. It belongs to the wallpaper plugin: its `build.rs` compiles it with `--strict`; `plugins/wallpaper/src/settings.rs` writes the compiled copy to `$XDG_RUNTIME_DIR/lushell-schemas-<hash>/` and loads it from there. Wallpaper keys are watched with `ShellSettings::connect_changed` in `plugins/wallpaper/src/main.rs`. `make install` in `plugins/` installs the schema.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `wallpaper-file` | string | `''` | Image used as the wallpaper on every monitor without its own. Empty shows no image. |
| `wallpaper-mode` | string | `'fill'` | How the image fits the monitor: `center` (original size, shrunk only if larger than the monitor), `fill` (covers the monitor, cropping), `fit` (whole image, with bars), `stretch` (distorts to the monitor size). |
| `monitor-wallpapers` | string map | `{}` | Per-monitor images, keyed by connector name such as `DP-1` or `HDMI-A-1`. |
| `monitor-wallpaper-modes` | string map | `{}` | Per-monitor fit modes, keyed the same way. |
| `scroll-fade` | boolean | `true` | Fade lists at their scrollable edges. Not used yet. |

Theme, icons and fonts come from `org.gnome.desktop.interface`, as for every GTK app.

## Adding a key

1. Add it to `plugins/wallpaper/data/org.lunox.lushell.gschema.xml` with default, summary and choices or range.
2. Read it through `ShellSettings` in `plugins/wallpaper/src/settings.rs`; connect to changes with `ShellSettings::connect_changed` where it is used.
3. Add a test in `plugins/wallpaper/tests/settings.rs` and a row on this page.
