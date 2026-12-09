use crate::{app_menu, clock, workspaces};
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Label, Orientation,
    gdk::Display, pango::EllipsizeMode, prelude::*,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::{
    cell::RefCell,
    error::Error,
    io,
    os::fd::{AsFd, AsRawFd},
    rc::Rc,
};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{wl_callback, wl_registry::{self, WlRegistry}, wl_seat::WlSeat},
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{
        self, ZwlrForeignToplevelHandleV1,
    },
    zwlr_foreign_toplevel_manager_v1::{
        self, ZwlrForeignToplevelManagerV1,
    },
};

struct Toplevel {
    handle: ZwlrForeignToplevelHandleV1,
    title: String,
    app_id: String,
    minimized: bool,
    activated: bool,
    /// The compositor ends each batch of property events with `done`.
    /// A window is only shown once its first batch is complete.
    ready: bool,
}

#[derive(Default)]
struct ProtocolState {
    _registry: Option<WlRegistry>,
    manager: Option<ZwlrForeignToplevelManagerV1>,
    seat: Option<WlSeat>,
    toplevels: Vec<Toplevel>,
}

struct WaylandClient {
    connection: Connection,
    queue: wayland_client::EventQueue<ProtocolState>,
    state: ProtocolState,
}

// shortcut: fixed accent colour until the theming work lands.
const TASKBAR_CSS: &str = "
.clock { padding: 0 12px; }
.taskbar-button.minimized { opacity: 0.6; }
.taskbar-button.active {
    background: rgba(53, 132, 228, 0.35);
    box-shadow: inset 0 -3px rgb(53, 132, 228);
}
";

#[derive(Debug, PartialEq, Eq)]
enum ClickAction {
    Minimize,
    Restore,
    Activate,
}

/// Mint-style window button: restore a minimized window, minimize the active one,
/// otherwise bring the window forward.
fn click_action(minimized: bool, activated: bool) -> ClickAction {
    if minimized {
        ClickAction::Restore
    } else if activated {
        ClickAction::Minimize
    } else {
        ClickAction::Activate
    }
}

fn display_title(title: &str, app_id: &str) -> String {
    [title, app_id, "Unnamed application"]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or_default()
        .to_string()
}

fn has_state(states: &[u8], wanted: zwlr_foreign_toplevel_handle_v1::State) -> bool {
    states
        .chunks_exact(4)
        .any(|bytes| u32::from_ne_bytes(bytes.try_into().unwrap()) == wanted as u32)
}

fn install_css() {
    let Some(display) = Display::default() else {
        return;
    };
    let provider = CssProvider::new();
    provider.load_from_data(TASKBAR_CSS);
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

pub fn start(app: &Application) -> Result<(), Box<dyn Error>> {
    if !gtk4_layer_shell::is_supported() {
        return Err(io::Error::other(
            "taskbar requires a Wayland compositor with layer-shell support",
        )
        .into());
    }

    let connection = Connection::connect_to_env()?;
    let mut queue = connection.new_event_queue();
    let queue_handle = queue.handle();
    let mut protocol_state = ProtocolState::default();
    protocol_state._registry = Some(connection.display().get_registry(&queue_handle, ()));
    queue.roundtrip(&mut protocol_state)?;
    if protocol_state.manager.is_none() || protocol_state.seat.is_none() {
        return Err(io::Error::other(
            "compositor does not provide foreign-toplevel management or a Wayland seat",
        )
        .into());
    }
    queue.roundtrip(&mut protocol_state)?;

    let client = Rc::new(RefCell::new(WaylandClient {
        connection,
        queue,
        state: protocol_state,
    }));

    install_css();

    // Menu at the start edge, windows filling the middle, clock at the end edge.
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.set_hexpand(true);
    let panel = GtkBox::new(Orientation::Horizontal, 8);
    panel.set_margin_top(4);
    panel.set_margin_bottom(4);
    panel.append(&app_menu::build());
    panel.append(&workspaces::build());
    panel.append(&row);
    panel.append(&clock::build());
    let empty_label = Label::new(Some("No open windows"));
    empty_label.add_css_class("dim-label");
    row.append(&empty_label);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Lushell Taskbar")
        .decorated(false)
        .child(&panel)
        .build();
    window.init_layer_shell();
    window.set_layer(Layer::Top);
    window.set_namespace(Some("lushell-taskbar"));
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Top, false);
    window.set_exclusive_zone(48);
    window.set_default_size(640, 48);
    window.present();
    refresh_buttons(&row, &empty_label, &client);

    let fd = client.borrow().connection.as_fd().as_raw_fd();
    let client_for_events = client.clone();
    let row_for_events = row.clone();
    let empty_for_events = empty_label.clone();
    gtk4::glib::source::unix_fd_add_local(
        fd,
        gtk4::glib::IOCondition::IN,
        move |_, condition| {
            if condition.intersects(gtk4::glib::IOCondition::ERR | gtk4::glib::IOCondition::HUP) {
                eprintln!("Lushell Wayland connection closed");
                return gtk4::glib::ControlFlow::Break;
            }
            if !condition.contains(gtk4::glib::IOCondition::IN) {
                return gtk4::glib::ControlFlow::Continue;
            }

            let result = {
                let mut client = client_for_events.borrow_mut();
                let WaylandClient { queue, state, .. } = &mut *client;
                let result = queue.dispatch_pending(state);
                if result.is_ok() {
                    if let Some(read_guard) = queue.prepare_read() {
                        if let Err(error) = read_guard.read() {
                            eprintln!("Lushell Wayland read failed: {error}");
                            return gtk4::glib::ControlFlow::Break;
                        }
                    }
                    queue.dispatch_pending(state).map(|_| ())
                } else {
                    result.map(|_| ())
                }
            };

            if let Err(error) = result {
                eprintln!("Lushell Wayland dispatch failed: {error}");
                return gtk4::glib::ControlFlow::Break;
            }
            refresh_buttons(&row_for_events, &empty_for_events, &client_for_events);
            // Requests made while dispatching (destroying closed handles) need flushing.
            if let Err(error) = client_for_events.borrow().connection.flush() {
                eprintln!("Lushell Wayland flush failed: {error}");
            }
            gtk4::glib::ControlFlow::Continue
        }
    );

    Ok(())
}

fn refresh_buttons(row: &GtkBox, empty_label: &Label, client: &Rc<RefCell<WaylandClient>>) {
    while let Some(child) = row.first_child() {
        row.remove(&child);
    }

    let client_state = client.borrow();
    let Some(seat) = client_state.state.seat.clone() else {
        return;
    };
    let windows: Vec<_> = client_state
        .state
        .toplevels
        .iter()
        .filter(|toplevel| toplevel.ready)
        .map(|toplevel| {
            (
                toplevel.handle.clone(),
                display_title(&toplevel.title, &toplevel.app_id),
                toplevel.minimized,
                toplevel.activated,
            )
        })
        .collect();
    drop(client_state);

    if windows.is_empty() {
        row.append(empty_label);
        return;
    }

    for (handle, title, minimized, activated) in windows {
        let label = Label::new(Some(&title));
        label.set_ellipsize(EllipsizeMode::End);
        label.set_max_width_chars(24);
        let button = Button::new();
        button.set_child(Some(&label));
        button.add_css_class("taskbar-button");
        if minimized {
            button.add_css_class("minimized");
        } else if activated {
            button.add_css_class("active");
        }

        let action = click_action(minimized, activated);
        button.connect_clicked({
            let client = client.clone();
            let seat = seat.clone();
            move |_| {
                match action {
                    ClickAction::Minimize => handle.set_minimized(),
                    ClickAction::Restore => handle.unset_minimized(),
                    ClickAction::Activate => handle.activate(&seat),
                }
                if let Err(error) = client.borrow().connection.flush() {
                    eprintln!("failed to send Lushell window request: {error}");
                }
            }
        });
        row.append(&button);
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for ProtocolState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _connection: &Connection,
        queue_handle: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "zwlr_foreign_toplevel_manager_v1" if state.manager.is_none() => {
                    state.manager = Some(registry.bind::<ZwlrForeignToplevelManagerV1, _, _>(
                        name,
                        version.min(3),
                        queue_handle,
                        (),
                    ));
                }
                "wl_seat" if state.seat.is_none() => {
                    state.seat = Some(registry.bind::<WlSeat, _, _>(
                        name,
                        version.min(9),
                        queue_handle,
                        (),
                    ));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for ProtocolState {
    fn event(
        state: &mut Self,
        _manager: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _data: &(),
        _connection: &Connection,
        _queue_handle: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } => {
                state.toplevels.push(Toplevel {
                    handle: toplevel,
                    title: String::new(),
                    app_id: String::new(),
                    minimized: false,
                    activated: false,
                    ready: false,
                });
            }
            zwlr_foreign_toplevel_manager_v1::Event::Finished => {}
            _ => {}
        }
    }

    wayland_client::event_created_child!(ProtocolState, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE =>
            (ZwlrForeignToplevelHandleV1, ())
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for ProtocolState {
    fn event(
        state: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _data: &(),
        _connection: &Connection,
        _queue_handle: &QueueHandle<Self>,
    ) {
        let Some(index) = state
            .toplevels
            .iter()
            .position(|toplevel| toplevel.handle == *handle)
        else {
            return;
        };
        match event {
            zwlr_foreign_toplevel_handle_v1::Event::Title { title } => {
                state.toplevels[index].title = title;
            }
            zwlr_foreign_toplevel_handle_v1::Event::AppId { app_id } => {
                state.toplevels[index].app_id = app_id;
            }
            zwlr_foreign_toplevel_handle_v1::Event::State { state: flags } => {
                let toplevel = &mut state.toplevels[index];
                toplevel.minimized = has_state(&flags, zwlr_foreign_toplevel_handle_v1::State::Minimized);
                toplevel.activated = has_state(&flags, zwlr_foreign_toplevel_handle_v1::State::Activated);
            }
            zwlr_foreign_toplevel_handle_v1::Event::Done => {
                state.toplevels[index].ready = true;
            }
            // The protocol requires the client to destroy a handle once it is closed.
            zwlr_foreign_toplevel_handle_v1::Event::Closed => {
                state.toplevels.remove(index).handle.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for ProtocolState {
    fn event(
        _state: &mut Self,
        _seat: &WlSeat,
        _event: wayland_client::protocol::wl_seat::Event,
        _data: &(),
        _connection: &Connection,
        _queue_handle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for ProtocolState {
    fn event(
        _state: &mut Self,
        _callback: &wl_callback::WlCallback,
        _event: wl_callback::Event,
        _data: &(),
        _connection: &Connection,
        _queue_handle: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::{ClickAction, click_action, display_title, has_state};
    use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::State;

    fn encode(states: &[State]) -> Vec<u8> {
        states.iter().flat_map(|s| (*s as u32).to_ne_bytes()).collect()
    }

    #[test]
    fn clicking_toggles_like_the_mint_window_list() {
        assert_eq!(click_action(true, false), ClickAction::Restore);
        assert_eq!(click_action(false, true), ClickAction::Minimize);
        assert_eq!(click_action(false, false), ClickAction::Activate);
    }

    #[test]
    fn reads_state_flags_from_the_protocol_array() {
        let states = encode(&[State::Maximized, State::Activated]);
        assert!(has_state(&states, State::Activated));
        assert!(!has_state(&states, State::Minimized));
        assert!(!has_state(&[], State::Activated));
    }

    #[test]
    fn titles_fall_back_to_app_id_then_a_placeholder() {
        assert_eq!(display_title("Files", "nautilus"), "Files");
        assert_eq!(display_title("", "nautilus"), "nautilus");
        assert_eq!(display_title("", ""), "Unnamed application");
    }
}
