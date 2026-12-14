# Building and running

## Dependencies

Fedora:

```bash
sudo dnf install git gcc rust cargo pkgconf-pkg-config wayland-devel glib2-devel \
    gtk4-devel gtk4-layer-shell-devel gtk3-devel gtk-layer-shell-devel
```

`glib-compile-schemas` must be in `PATH`; the wallpaper plugin's `build.rs` compiles `plugins/wallpaper/data/org.lunox.lushell.gschema.xml` with `--strict`.

## Building

```bash
cargo build                                     # lushell
cargo build --manifest-path frames/Cargo.toml   # lunox-frames
cargo build --manifest-path plugins/Cargo.toml  # the plugins
```

Release builds and installation of `lushell` and `lunox-frames` go through the compositor's Makefile (`make`, `sudo make install` in `../compositor`). See the compositor's [Building](https://github.com/lunoxos/compositor/blob/master/docs/building.md).

The plugins are installed separately, the way a package manager would:

```bash
cd plugins
make
sudo make install
```

This builds every plugin program, puts them in `/usr/libexec/lunox/plugins/`, puts each plugin's `.desktop`, `.ui` and `.css` files in `/usr/share/lunox/plugins/<id>/`, and installs the wallpaper schema. Running it again replaces the installed plugins. `sudo make uninstall` removes them. Without plugins, `lushell` shows nothing. After installing, restart the shell (log out and back in) to load them.

`lunox-frames` is a separate crate with its own `Cargo.lock` and is not part of a workspace with `lushell`; GTK3 and GTK4 bindings use different `glib` versions. `plugins/` is a third workspace with its own `Cargo.lock`; its programs use `glib` without GTK.

## Running `lushell`

`lushell` needs `wlr-layer-shell` and `wlr-foreign-toplevel-management`, and the workspaces plugin needs `ext-workspace-v1`, so run it under `lucompositor`. It loads the installed plugins. Nested, from the compositor checkout:

```bash
cargo run -- --command ../shell/target/debug/lushell
```

In an installed session, `make install-dev` in the compositor points `LUSHELL_BIN` at `target/debug/lushell`.

The switcher plugin connects to `$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY.switcher.sock`, retrying every 250 ms up to 20 times.

## Running `lunox-frames`

The compositor starts it as:

```
lunox-frames --serve $XDG_RUNTIME_DIR/<display>.frames.sock
```

`LUNOX_FRAMES_BIN` in the compositor's environment overrides the executable. Standalone, use preview mode (see [Debugging](debugging.md#painter-preview)).

## Tests

```bash
cargo test
cargo test --manifest-path frames/Cargo.toml
cargo test --manifest-path plugins/Cargo.toml
```

Unit tests are in `tests/unit/` (lushell), `frames/tests/` (painter) and `plugins/<plugin>/tests/` (plugins), attached to their modules with `#[path]`.
