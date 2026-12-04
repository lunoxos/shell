use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, Label, Orientation, prelude::*,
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
    closed: bool,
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

    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.set_margin_start(10);
    row.set_margin_end(10);
    row.set_margin_top(4);
    row.set_margin_bottom(4);
    let empty_label = Label::new(Some("No minimized apps"));
    empty_label.add_css_class("dim-label");
    row.append(&empty_label);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Lushell Taskbar")
        .decorated(false)
        .resizable(false)
        .child(&row)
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
    let seat = client_state.state.seat.as_ref().unwrap().clone();
    let minimized: Vec<_> = client_state
        .state
        .toplevels
        .iter()
        .filter(|toplevel| toplevel.minimized && !toplevel.closed)
        .map(|toplevel| {
            (
                toplevel.handle.clone(),
                if toplevel.title.is_empty() {
                    toplevel.app_id.clone()
                } else {
                    toplevel.title.clone()
                },
            )
        })
        .collect();
    drop(client_state);

    if minimized.is_empty() {
        row.append(empty_label);
        return;
    }

    for (handle, title) in minimized {
        let button = Button::with_label(if title.is_empty() {
            "Unnamed application"
        } else {
            &title
        });
        button.connect_clicked({
            let client = client.clone();
            let seat = seat.clone();
            move |_| {
                handle.unset_minimized();
                handle.activate(&seat);
                if let Err(error) = client.borrow().connection.flush() {
                    eprintln!("failed to send Lushell restore request: {error}");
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
                    closed: false,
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
        let Some(toplevel) = state
            .toplevels
            .iter_mut()
            .find(|toplevel| toplevel.handle == *handle)
        else {
            return;
        };
        match event {
            zwlr_foreign_toplevel_handle_v1::Event::Title { title } => {
                toplevel.title = title;
            }
            zwlr_foreign_toplevel_handle_v1::Event::AppId { app_id } => {
                toplevel.app_id = app_id;
            }
            zwlr_foreign_toplevel_handle_v1::Event::State { state } => {
                toplevel.minimized = state.chunks_exact(4).any(|bytes| {
                    u32::from_ne_bytes(bytes.try_into().unwrap()) == 1
                });
            }
            zwlr_foreign_toplevel_handle_v1::Event::Closed => {
                toplevel.closed = true;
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
