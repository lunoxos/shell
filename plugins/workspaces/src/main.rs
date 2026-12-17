use lunox_plugin::{Event, Shell, Target, copy_name, glib};
use std::{
    cell::RefCell,
    error::Error,
    io,
    os::fd::{AsFd, AsRawFd},
    rc::Rc,
};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, WEnum,
    backend::WaylandError,
    protocol::wl_registry::{self, WlRegistry},
};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1},
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1, State as WorkspaceState},
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};

const TEMPLATE: &str = "workspace";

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

struct Pager {
    connection: Connection,
    queue: EventQueue<ProtocolState>,
    state: ProtocolState,
    buttons: Vec<ExtWorkspaceHandleV1>,
    shown: Vec<(String, bool)>,
    made: u32,
    hide_when_single: bool,
    visible: Option<bool>,
}

pub fn shows_buttons(hide_when_single: bool, workspaces: usize) -> bool {
    !(hide_when_single && workspaces <= 1)
}

pub fn order(coordinates: &[Vec<u32>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..coordinates.len()).collect();
    order.sort_by_key(|index| coordinates[*index].first().copied().unwrap_or(u32::MAX));
    order
}

fn connect() -> Result<Pager, Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let mut queue = connection.new_event_queue();
    let queue_handle = queue.handle();
    let mut state = ProtocolState {
        _registry: Some(connection.display().get_registry(&queue_handle, ())),
        ..ProtocolState::default()
    };
    queue.roundtrip(&mut state)?;
    if state.manager.is_none() {
        return Err(io::Error::other("the compositor does not offer ext-workspace-v1").into());
    }
    queue.roundtrip(&mut state)?;
    Ok(Pager {
        connection,
        queue,
        state,
        buttons: Vec::new(),
        shown: Vec::new(),
        made: 0,
        hide_when_single: false,
        visible: None,
    })
}

fn dispatch(pager: &mut Pager) -> Result<(), Box<dyn Error>> {
    pager.queue.dispatch_pending(&mut pager.state)?;
    if let Some(guard) = pager.queue.prepare_read() {
        match guard.read() {
            Ok(_) => {}
            Err(WaylandError::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error.into()),
        }
    }
    pager.queue.dispatch_pending(&mut pager.state)?;
    Ok(())
}

fn refresh(pager: &mut Pager) {
    let workspaces = if pager.state.ready { pager.state.workspaces.as_slice() } else { &[] };
    let coordinates: Vec<Vec<u32>> = workspaces.iter().map(|workspace| workspace.coordinates.clone()).collect();
    let order = order(&coordinates);
    let wanted: Vec<(String, bool)> = order
        .iter()
        .map(|index| (workspaces[*index].name.clone(), workspaces[*index].active))
        .collect();
    pager.buttons = order.iter().map(|index| workspaces[*index].handle.clone()).collect();
    let shell = Shell;
    let visible = shows_buttons(pager.hide_when_single, wanted.len());
    if pager.visible != Some(visible) {
        shell.set("root", "visible", visible);
        pager.visible = Some(visible);
    }
    if wanted == pager.shown {
        return;
    }

    for (position, (name, active)) in wanted.iter().enumerate() {
        let number = position as u32 + 1;
        let button = copy_name(TEMPLATE, number);
        if number > pager.made {
            shell.copy(TEMPLATE, number);
            pager.made = number;
        }
        if pager.shown.get(position) == Some(&(name.clone(), *active)) {
            continue;
        }
        shell.set(&button, "label", name);
        shell.set(&button, "tooltip-text", if *active { "Active workspace" } else { "" });
        shell.toggle_class(&button, "active", *active);
        shell.set(&button, "visible", true);
    }
    for number in wanted.len() as u32 + 1..=pager.made {
        if (number as usize) <= pager.shown.len() {
            shell.set(&copy_name(TEMPLATE, number), "visible", false);
        }
    }
    pager.shown = wanted;
}

fn activate(pager: &Pager, number: u32) {
    let Some(handle) = number.checked_sub(1).and_then(|index| pager.buttons.get(index as usize)) else {
        return;
    };
    handle.activate();
    if let Err(error) = pager.connection.flush() {
        eprintln!("lunox-workspaces: could not switch workspace: {error}");
    }
}

fn main() {
    let pager = match connect() {
        Ok(pager) => Rc::new(RefCell::new(pager)),
        Err(error) => {
            eprintln!("lunox-workspaces: {error}");
            std::process::exit(0);
        }
    };
    Shell.listen(TEMPLATE, "clicked");
    refresh(&mut pager.borrow_mut());

    let fd = pager.borrow().connection.as_fd().as_raw_fd();
    let watched = pager.clone();
    glib::source::unix_fd_add_local(fd, glib::IOCondition::IN, move |_, condition| {
        if condition.intersects(glib::IOCondition::ERR | glib::IOCondition::HUP) {
            eprintln!("lunox-workspaces: the Wayland connection closed");
            std::process::exit(1);
        }
        let mut pager = watched.borrow_mut();
        if let Err(error) = dispatch(&mut pager) {
            eprintln!("lunox-workspaces: {error}");
            std::process::exit(1);
        }
        refresh(&mut pager);
        if let Err(error) = pager.connection.flush() {
            eprintln!("lunox-workspaces: {error}");
        }
        glib::ControlFlow::Continue
    });

    lunox_plugin::run(move |event| match event {
        Event::Signal { target, signal, .. } if signal == "clicked" => {
            if let Some(number) = Target::parse(&target).copy_number() {
                activate(&pager.borrow(), number);
            }
        }
        Event::Setting { key, value } if key == "vertical" => {
            let vertical = lunox_plugin::variant(&value).and_then(|value| value.get::<bool>()).unwrap_or(false);
            Shell.set("root", "orientation", if vertical { "vertical" } else { "horizontal" });
        }
        Event::Setting { key, value } if key == "hide-when-single" => {
            let hide = lunox_plugin::variant(&value).and_then(|value| value.get::<bool>()).unwrap_or(false);
            let mut pager = pager.borrow_mut();
            pager.hide_when_single = hide;
            refresh(&mut pager);
        }
        _ => {}
    });
}

impl Dispatch<WlRegistry, ()> for ProtocolState {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _connection: &Connection,
        queue_handle: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, version } = event
            && interface == "ext_workspace_manager_v1"
            && state.manager.is_none()
        {
            state.manager = Some(registry.bind::<ExtWorkspaceManagerV1, _, _>(name, version.min(1), queue_handle, ()));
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
            ext_workspace_manager_v1::Event::Done => state.ready = true,
            ext_workspace_manager_v1::Event::Finished => {
                state.manager = None;
                state.ready = false;
            }
            _ => {}
        }
    }

    wayland_client::event_created_child!(ProtocolState, ExtWorkspaceManagerV1, [
        ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => (ExtWorkspaceGroupHandleV1, ()),
        ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => (ExtWorkspaceHandleV1, ())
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
        ext_workspace_group_handle_v1::EVT_WORKSPACE_ENTER_OPCODE => (ExtWorkspaceHandleV1, ())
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
        let Some(workspace) = state.workspaces.iter_mut().find(|entry| entry.handle == *handle) else {
            return;
        };
        match event {
            ext_workspace_handle_v1::Event::Name { name } => workspace.name = name,
            ext_workspace_handle_v1::Event::State { state: flags } => {
                workspace.active = matches!(flags, WEnum::Value(value) if value.contains(WorkspaceState::Active));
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

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
