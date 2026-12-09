use gtk4::{Box as GtkBox, Button, CssProvider, gdk::Display, prelude::*};
use std::{
    cell::RefCell,
    os::fd::{AsFd, AsRawFd},
    rc::Rc,
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum,
    protocol::wl_registry::{self, WlRegistry},
};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1},
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1, State as WorkspaceState},
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};

const WORKSPACE_CSS: &str = "
.workspace-button {
    padding: 2px 8px;
    min-width: 20px;
    min-height: 20px;
    border-radius: 6px;
}
.workspace-button.active {
    background: rgba(53, 132, 228, 0.35);
    box-shadow: inset 0 -2px rgb(53, 132, 228);
}
";

struct Workspace {
    handle: ExtWorkspaceHandleV1,
    name: String,
    active: bool,
    coordinates: Vec<u32>,
}

#[derive(Default)]
struct ProtocolState {
    _registry: Option<WlRegistry>,
    manager: Option<ExtWorkspaceManagerV1>,
    group: Option<ExtWorkspaceGroupHandleV1>,
    workspaces: Vec<Workspace>,
    ready: bool,
}

struct WaylandClient {
    connection: Connection,
    queue: wayland_client::EventQueue<ProtocolState>,
    state: ProtocolState,
}

/// Build the workspace buttons for the taskbar. Returns an empty box when the
/// compositor does not advertise `ext_workspace_manager_v1`.
pub fn build() -> GtkBox {
    let container = GtkBox::new(gtk4::Orientation::Horizontal, 2);
    container.add_css_class("workspace-switcher");

    let Ok(connection) = Connection::connect_to_env() else {
        return container;
    };
    let mut queue = connection.new_event_queue();
    let queue_handle = queue.handle();
    let mut protocol_state = ProtocolState::default();
    protocol_state._registry = Some(connection.display().get_registry(&queue_handle, ()));
    if queue.roundtrip(&mut protocol_state).is_err() || protocol_state.manager.is_none() {
        return container;
    }
    // The bind happened while dispatching the registry globals above, so its
    // request is still queued. A second roundtrip flushes it and waits for the
    // initial workspace snapshot (`done`), which `refresh` needs to render.
    if queue.roundtrip(&mut protocol_state).is_err() {
        return container;
    }

    let client = Rc::new(RefCell::new(WaylandClient {
        connection,
        queue,
        state: protocol_state,
    }));

    install_css();
    refresh(&container, &client);

    let fd = client.borrow().connection.as_fd().as_raw_fd();
    let client_for_events = client.clone();
    let container_for_events = container.clone();
    gtk4::glib::source::unix_fd_add_local(
        fd,
        gtk4::glib::IOCondition::IN,
        move |_, condition| {
            if condition.intersects(gtk4::glib::IOCondition::ERR | gtk4::glib::IOCondition::HUP) {
                eprintln!("Lushell workspace connection closed");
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
                            eprintln!("Lushell workspace read failed: {error}");
                            return gtk4::glib::ControlFlow::Break;
                        }
                    }
                    queue.dispatch_pending(state).map(|_| ())
                } else {
                    result.map(|_| ())
                }
            };

            if let Err(error) = result {
                eprintln!("Lushell workspace dispatch failed: {error}");
                return gtk4::glib::ControlFlow::Break;
            }
            refresh(&container_for_events, &client_for_events);
            if let Err(error) = client_for_events.borrow().connection.flush() {
                eprintln!("Lushell workspace flush failed: {error}");
            }
            gtk4::glib::ControlFlow::Continue
        },
    );

    container
}

fn refresh(container: &GtkBox, client: &Rc<RefCell<WaylandClient>>) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    let client_state = client.borrow();
    if !client_state.state.ready {
        return;
    }
    let mut workspaces: Vec<_> = client_state
        .state
        .workspaces
        .iter()
        .map(|workspace| {
            (
                workspace.handle.clone(),
                workspace.name.clone(),
                workspace.active,
                workspace.coordinates.clone(),
            )
        })
        .collect();
    drop(client_state);

    workspaces.sort_by_key(|(_, _, _, coordinates)| {
        coordinates.first().copied().unwrap_or(u32::MAX)
    });

    for (handle, name, active, _) in workspaces {
        let button = Button::with_label(&name);
        button.add_css_class("workspace-button");
        if active {
            button.add_css_class("active");
        }

        let client = client.clone();
        button.connect_clicked(move |_| {
            handle.activate();
            if let Err(error) = client.borrow().connection.flush() {
                eprintln!("failed to activate workspace: {error}");
            }
        });
        container.append(&button);
    }
}

fn install_css() {
    let Some(display) = Display::default() else {
        return;
    };
    let provider = CssProvider::new();
    provider.load_from_data(WORKSPACE_CSS);
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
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
            && interface == "ext_workspace_manager_v1"
            && state.manager.is_none()
        {
            state.manager = Some(registry.bind::<ExtWorkspaceManagerV1, _, _>(
                name,
                version.min(1),
                queue_handle,
                (),
            ));
        }
    }
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for ProtocolState {
    fn event(
        state: &mut Self,
        _manager: &ExtWorkspaceManagerV1,
        event: ext_workspace_manager_v1::Event,
        _data: &(),
        _connection: &Connection,
        _queue_handle: &QueueHandle<Self>,
    ) {
        match event {
            ext_workspace_manager_v1::Event::WorkspaceGroup { workspace_group } => {
                state.group = Some(workspace_group);
            }
            ext_workspace_manager_v1::Event::Done => {
                state.ready = true;
            }
            ext_workspace_manager_v1::Event::Finished => {
                state.manager = None;
                state.ready = false;
            }
            _ => {}
        }
    }

    wayland_client::event_created_child!(ProtocolState, ExtWorkspaceManagerV1, [
        ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE =>
            (ExtWorkspaceGroupHandleV1, ()),
        ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE =>
            (ExtWorkspaceHandleV1, ())
    ]);
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for ProtocolState {
    fn event(
        state: &mut Self,
        _group: &ExtWorkspaceGroupHandleV1,
        event: ext_workspace_group_handle_v1::Event,
        _data: &(),
        _connection: &Connection,
        _queue_handle: &QueueHandle<Self>,
    ) {
        match event {
            ext_workspace_group_handle_v1::Event::WorkspaceEnter { workspace } => {
                state.workspaces.push(Workspace {
                    handle: workspace,
                    name: String::new(),
                    active: false,
                    coordinates: Vec::new(),
                });
            }
            ext_workspace_group_handle_v1::Event::WorkspaceLeave { workspace } => {
                state.workspaces.retain(|entry| entry.handle != workspace);
            }
            ext_workspace_group_handle_v1::Event::Removed => {
                state.group = None;
                state.workspaces.clear();
            }
            _ => {}
        }
    }

    wayland_client::event_created_child!(ProtocolState, ExtWorkspaceGroupHandleV1, [
        ext_workspace_group_handle_v1::EVT_WORKSPACE_ENTER_OPCODE =>
            (ExtWorkspaceHandleV1, ())
    ]);
}

impl Dispatch<ExtWorkspaceHandleV1, ()> for ProtocolState {
    fn event(
        state: &mut Self,
        handle: &ExtWorkspaceHandleV1,
        event: ext_workspace_handle_v1::Event,
        _data: &(),
        _connection: &Connection,
        _queue_handle: &QueueHandle<Self>,
    ) {
        if matches!(&event, ext_workspace_handle_v1::Event::Removed) {
            state.workspaces.retain(|entry| entry.handle != *handle);
            return;
        }

        let Some(workspace) = state
            .workspaces
            .iter_mut()
            .find(|entry| entry.handle == *handle)
        else {
            return;
        };

        match event {
            ext_workspace_handle_v1::Event::Name { name } => {
                workspace.name = name;
            }
            ext_workspace_handle_v1::Event::State { state: flags } => {
                workspace.active = matches!(
                    flags,
                    WEnum::Value(value) if value.contains(WorkspaceState::Active)
                );
            }
            ext_workspace_handle_v1::Event::Coordinates { coordinates } => {
                workspace.coordinates = coordinates
                    .chunks_exact(4)
                    .map(|bytes| u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                    .collect();
            }
            _ => {}
        }
    }
}
