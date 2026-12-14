# Code overview

## `lushell`

Library crate (`src/lib.rs`) plus the `lushell` binary. One `gtk4::Application` (`org.lunox.Lushell`); everything runs on the GTK main thread. `lushell` loads plugins and draws their widgets; what it shows comes from the plugins in `plugins/` (see [Plugins](plugins.md)).

```
src/
├── main.rs            --pick-source, else lushell::run()
├── lib.rs             run(): holds the application, starts polkit, then plugins::start on activate
├── plugins/
│   ├── mod.rs         the host: builds plugin widgets, runs programs, applies their messages
│   ├── catalog.rs     finds plugin folders and parses <id>.desktop
│   ├── widgets.rs     GtkBuilder without signal handlers, property text conversion, signal hookup
│   └── journal.rs     the latest unscoped state of a plugin, replayed on a new monitor
├── isolator.rs        starts a plugin program, restarts it after a crash, kills it with the shell
├── windows.rs         the "windows" service: wlr-foreign-toplevel on GTK's connection
├── polkit.rs          polkit authentication agent: password dialog (see below)
├── source_picker.rs   lushell --pick-source
└── wayland.rs         shared wayland-client helpers
plugins/
├── api/               lunox-plugin crate; src/protocol.rs is also compiled into lushell
├── panel/             layout only: the bottom bar with slots left, middle, right
├── wallpaper/         one background window per monitor, slot desktop on top; owns the GSettings schema
├── clock/  workspaces/  taskbar/  app-menu/  switcher/
└── Makefile           make, sudo make install
tests/unit/            unit tests
```

### Start-up

`run()` keeps the application alive with `hold()` (the shell has work to do even with no window: polkit), starts the polkit agent, then calls `plugins::start`:

1. `catalog::discover` reads `$XDG_DATA_HOME/lunox/plugins` and each `$XDG_DATA_DIRS/lunox/plugins`. The first folder with an id wins; broken plugins are logged and skipped.
2. Each plugin's `.ui` text is read once and its CSS is added to the display.
3. If a plugin asks for `X-Lunox-Services=windows`, `windows::start` binds `zwlr_foreign_toplevel_manager_v1` on GTK's connection.
4. Per-monitor plugins get one instance per `GdkMonitor`, following `items-changed`; other plugins with windows get one instance. Building an instance builds the `.ui` file, makes each `[X-Lunox Window]` a layer surface, then builds every plugin whose slot is in it, recursively, sorted by order.
5. Each program is started from an idle callback through `isolator::Isolated`, so start callbacks never run while the host is borrowed.

### Host state

`Host` (`Rc<RefCell<…>>`) holds one `Plugin` per descriptor, in a fixed order, so a plugin is named by its index everywhere. A `Plugin` has its instances (one per monitor scope, `""` when not per monitor), the signals it listens to, its journal, its process and its stdin.

- **Instance:** the objects built from the `.ui` file by id (copies as `id#n`), which keys each copy made, the layer-shell windows, and for a slot plugin its `root` widget.
- **Outbox:** signal handlers and the window list never touch the host directly. They queue events in `Outbox`, which an idle callback delivers. A GTK signal can fire while a command is being applied (`set search text ""` emits `search-changed`), and this keeps the `RefCell` from being borrowed twice.
- **Generation:** each start and exit of a program bumps its generation; the stdout reader of an older process stops when it sees a newer one.

### Messages

`plugin_protocol` (the file `plugins/api/src/protocol.rs`, included with `#[path]`) parses lines. `Host::apply` resolves names to objects in every instance (or one, with `@scope`) and:

- `set` checks the property exists and is writable, converts the text in `widgets::value_from_text`, and calls `g_object_set_property` directly: glib-rs' `set_property_from_value` panics on an out-of-range value, and a plugin must never be able to crash the shell.
- `copy` builds the template alone with `add_objects_from_string`, renames its ids with `#n`, inserts it after the template's last copy, and hooks the template's listeners on it.
- `listen` resolves the signal with `g_signal_parse_name` and refuses signals that return a value, since an answer cannot come back from another process.
- Commands without `@scope` are recorded in the journal (last value per property and class, live copies), so an instance built later for a new monitor gets the same state.

Writes to a program's stdin are non-blocking. A program that does not read, or sends a line over 1 MiB, is killed and restarted.

### Crashes

`isolator::Isolated` sets `PR_SET_PDEATHSIG` to `SIGTERM` in the child, restarts it with 1 s, 2 s … 30 s delays (reset after 60 s of uptime), and reports each end. On a crash the host greys out the plugin's widgets; on the restart it builds each instance again, puts the new `root` where the old one was, and moves the roots of plugins in its slots into the new slot boxes. On exit status 0 the host removes the plugin's instances and stops the plugins in its slots.

### Window list

`windows.rs` numbers toplevels in announcement order and sends `window` / `window-closed` only for changes. `window-button` records a widget per toplevel; after each paint of a plugin window, rectangles that moved are sent with `set_rectangle` against that window's `wl_surface`, so the compositor can fly a minimized window to its button.

### Screen-sharing picker

`lushell --pick-source` is the chooser xdg-desktop-portal-wlr runs when an app asks to record the screen (`chooser_type=dmenu`). It reads the portal's lines from stdin (`Monitor: <name> <description>`, `Window: <title> (<identifier>)`), shows them as Screens and Windows in a GTK dialog (`source_picker.rs`), and prints the chosen line unchanged on stdout. Closing or cancelling prints nothing, which the portal treats as a refusal.

## `lunox-frames`

Binary crate in `frames/`, GTK3. Single-threaded on the GTK main loop.

```
frames/src/
├── main.rs       --serve / --preview dispatch
├── options.rs    argument parsing, Frame, Button
├── serve.rs      socket client, Painter (request queue), theme notifications
├── protocol.rs   take_request, encode_frame, encode_shadow, encode_action
├── render.rs     init_gtk, render_titlebar, render_shadow, tight_pixels
├── shadow.rs     crop a rendered shadow to its visible extent
├── menu.rs       window menu on a gtk-layer-shell anchor
└── hang.rs       not-responding dialog
frames/tests/     unit tests
```

### Serve loop

1. `init_gtk` (disables GTK animations), connect to the socket given to `--serve` (the compositor is the listener).
2. Connect `GtkSettings` notifications for theme, icon theme, font, decoration layout and dark preference; each sends `THEME`.
3. `unix_fd_add_local` on the socket; incoming bytes are appended to a buffer and parsed with `protocol::take_request` until it returns `None`.
4. `answer` handles each request. While `menu_open` is set, requests are pushed to `held` and replayed when the menu closes.
5. A write error or protocol error ends the GTK main loop and the process exits; the compositor restarts it.

### Rendering

`render_titlebar` builds a `GtkHeaderBar` with classes `titlebar default-decoration` in a `GtkOffscreenWindow`, applies `maximized`/`tiled` window classes, backdrop state, the restore icon and button hover/active flags, runs pending GTK events and forces layout with `check_resize` (falling back to waiting `RENDER_SETTLE`, 20 ms, only if GTK gave no size), records button rectangles with `translate_coordinates`, and draws into a Cairo `ARgb32` surface with device scale. `tight_pixels` strips the stride.

`render_shadow` draws a decorated box of `BOX` (98) px plus margins, and `shadow::crop` trims it to where alpha reaches zero, keeping `CORNER` (48) px corners.

### Menu and dialog

`menu.rs` creates a 1×1 `Layer::Overlay` window anchored top-left at the requested point on the monitor whose model matches the request (falling back to the primary monitor), and pops up a `GtkMenu` from it. Labels: `dgettext("gtk30", …)`. Items: `menu_items(maximized)`.

`hang.rs` builds a `GtkMessageDialog` with strings from `dgettext("mutter", …)` and *Wait* / *Force Quit* responses, keyed by request id so `CLOSE` can destroy it.

## Shared rules

Coding style, commit format and test requirements are the compositor's: [Coding style](https://github.com/lunoxos/compositor/blob/master/docs/coding-style.md), [Git conventions](https://github.com/lunoxos/compositor/blob/master/docs/git-conventions.md), [Testing](https://github.com/lunoxos/compositor/blob/master/docs/testing.md).

## Password dialog (polkit agent)

`polkit.rs` makes lushell the session's polkit authentication agent, like GNOME Shell's built-in agent.

- **Registration:** the object `/org/freedesktop/PolicyKit1/AuthenticationAgent` on the system bus implements `org.freedesktop.PolicyKit1.AuthenticationAgent`, and `RegisterAuthenticationAgent` is called for the `unix-session` subject from `polkit_unix_session_new_for_process_sync` (falling back to `XDG_SESSION_ID`). If another agent already owns the session, registration fails and is logged.
- **Who may call:** besides the bus policy shipped with polkit, every call is checked against the current owner of `org.freedesktop.PolicyKit1`; anything else gets `org.freedesktop.PolicyKit1.Error.Failed`.
- **The password never passes through lushell's own code beyond the entry:** each attempt is a `PolkitAgentSession` from `libpolkit-agent-1` (linked as `libpolkit-agent-1.so.0`), which runs polkit's own helper (`/run/polkit/agent-helper.socket` or the setuid `polkit-agent-helper-1`) and does the PAM conversation. The entry is cleared after every answer, is invisible unless PAM asks for visible input, and cannot be copied from. Nothing about the answer is logged.
- **Users:** only `unix-user` identities polkit sends (it expands groups itself), each once; the logged-in user is preselected, else `root`, else the first. Changing the user starts a new session.
- **Dialog:** a layer-shell overlay with exclusive keyboard focus, so typing cannot go to another window while it is shown, and Flatpak apps cannot draw one (layer shell is restricted). Message text is plain text, never markup. Escape or Cancel answers `org.freedesktop.PolicyKit1.Error.Cancelled`.
- **Several requests** queue and are shown one after another; `CancelAuthentication` removes the matching one, shown or queued.
- **Wrong password:** PAM's own error if it gave one, else "Sorry, that didn’t work. Please try again.", and a new attempt starts; PAM decides lockouts.
- **Locked screen:** the compositor does not give the keyboard to the dialog while locked; it does after unlocking.

