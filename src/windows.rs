use crate::{plugin_protocol::{Event, WindowInfo}, wayland};
use gtk4::{gdk, glib, prelude::*};
use std::{
    cell::RefCell,
    error::Error,
    io,
    os::fd::{AsFd, AsRawFd},
    rc::Rc,
};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, State, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

type Rectangle = (i32, i32, i32, i32);

struct Toplevel {
    id: u32,
    handle: ZwlrForeignToplevelHandleV1,
    title: String,
    app_id: String,
    minimized: bool,
    maximized: bool,
    activated: bool,
    ready: bool,
}

#[derive(Default)]
pub struct ProtocolState {
    _registry: Option<WlRegistry>,
    manager: Option<ZwlrForeignToplevelManagerV1>,
    seat: Option<WlSeat>,
    toplevels: Vec<Toplevel>,
    next_id: u32,
}

struct Button {
    window: u32,
    widget: glib::WeakRef<gtk4::Widget>,
    sent: Option<Rectangle>,
}

pub struct Windows {
    client: wayland::Client<ProtocolState>,
    buttons: Vec<Button>,
    reported: Vec<WindowInfo>,
}

pub type SharedWindows = Rc<RefCell<Windows>>;

pub fn has_state(states: &[u8], wanted: State) -> bool {
    states
        .chunks_exact(4)
        .any(|bytes| u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) == wanted as u32)
}

pub fn rectangle_to_send(bounds: Option<Rectangle>, sent: Option<Rectangle>) -> Option<Rectangle> {
    bounds.filter(|bounds| bounds.2 > 0 && bounds.3 > 0 && Some(*bounds) != sent)
}

pub fn window_changes(before: &[WindowInfo], after: &[WindowInfo]) -> Vec<Event> {
    let mut events: Vec<Event> = before
        .iter()
        .filter(|old| !after.iter().any(|new| new.id == old.id))
        .map(|old| Event::WindowClosed { window: old.id })
        .collect();
    events.extend(
        after
            .iter()
            .filter(|new| !before.contains(new))
            .map(|new| Event::Window(new.clone())),
    );
    events
}

pub fn start(on_events: impl Fn(Vec<Event>) + 'static) -> Result<SharedWindows, Box<dyn Error>> {
    let connection = wayland::gtk_connection()
        .ok_or_else(|| io::Error::other("the window list needs GTK to run on Wayland"))?;
    let mut queue = connection.new_event_queue();
    let queue_handle = queue.handle();
    let mut state = ProtocolState {
        _registry: Some(connection.display().get_registry(&queue_handle, ())),
        ..ProtocolState::default()
    };
    queue.roundtrip(&mut state)?;
    if state.manager.is_none() || state.seat.is_none() {
        return Err(io::Error::other(
            "the compositor does not offer foreign-toplevel management or a Wayland seat",
        )
        .into());
    }
    queue.roundtrip(&mut state)?;

    let windows = Rc::new(RefCell::new(Windows {
        client: wayland::Client { connection, queue, state },
        buttons: Vec::new(),
        reported: Vec::new(),
    }));
    let current = windows.borrow().current();
    windows.borrow_mut().reported = current;

    let fd = windows.borrow().client.connection.as_fd().as_raw_fd();
    let watched = windows.clone();
    glib::source::unix_fd_add_local(fd, glib::IOCondition::IN, move |_, condition| {
        if condition.intersects(glib::IOCondition::ERR | glib::IOCondition::HUP) {
            eprintln!("lushell: the window list lost its Wayland connection");
            return glib::ControlFlow::Break;
        }
        let events = {
            let mut windows = watched.borrow_mut();
            let wayland::Client { queue, state, .. } = &mut windows.client;
            if let Err(error) = wayland::dispatch(queue, state) {
                eprintln!("lushell: the window list stopped: {error}");
                return glib::ControlFlow::Break;
            }
            let current = windows.current();
            let events = window_changes(&windows.reported, &current);
            windows.reported = current;
            windows.flush();
            events
        };
        if !events.is_empty() {
            on_events(events);
        }
        glib::ControlFlow::Continue
    });

    Ok(windows)
}

impl Windows {
    fn current(&self) -> Vec<WindowInfo> {
        self.client
            .state
            .toplevels
            .iter()
            .filter(|toplevel| toplevel.ready)
            .map(|toplevel| WindowInfo {
                id: toplevel.id,
                app_id: toplevel.app_id.clone(),
                title: toplevel.title.clone(),
                minimized: toplevel.minimized,
                maximized: toplevel.maximized,
                activated: toplevel.activated,
            })
            .collect()
    }

    pub fn snapshot(&self) -> Vec<Event> {
        self.reported.iter().cloned().map(Event::Window).collect()
    }

    fn handle(&self, window: u32) -> Option<&ZwlrForeignToplevelHandleV1> {
        self.client
            .state
            .toplevels
            .iter()
            .find(|toplevel| toplevel.id == window)
            .map(|toplevel| &toplevel.handle)
    }

    fn flush(&self) {
        if let Err(error) = self.client.connection.flush() {
            eprintln!("lushell: could not send a window request: {error}");
        }
    }

    pub fn activate(&self, window: u32) {
        if let (Some(handle), Some(seat)) = (self.handle(window), self.client.state.seat.as_ref()) {
            handle.activate(seat);
            self.flush();
        }
    }

    pub fn minimize(&self, window: u32) {
        if let Some(handle) = self.handle(window) {
            handle.set_minimized();
            self.flush();
        }
    }

    pub fn restore(&self, window: u32) {
        if let Some(handle) = self.handle(window) {
            handle.unset_minimized();
            self.flush();
        }
    }

    pub fn maximize(&self, window: u32, maximized: bool) {
        if let Some(handle) = self.handle(window) {
            if maximized {
                handle.set_maximized();
            } else {
                handle.unset_maximized();
            }
            self.flush();
        }
    }

    pub fn close(&self, window: u32) {
        if let Some(handle) = self.handle(window) {
            handle.close();
            self.flush();
        }
    }

    pub fn track_button(&mut self, window: u32, widget: &gtk4::Widget) {
        self.buttons.retain(|button| {
            button.window != window && button.widget.upgrade().is_some()
        });
        self.buttons.push(Button { window, widget: widget.downgrade(), sent: None });
        widget.queue_draw();
    }

    fn send_rectangles(&mut self, window: &gtk4::Window, surface: &gdk::Surface) {
        let Some(wl_surface) = wayland::gtk_surface(&self.client.connection, surface) else {
            return;
        };
        let known: Vec<u32> = self.client.state.toplevels.iter().map(|toplevel| toplevel.id).collect();
        self.buttons.retain(|button| button.widget.upgrade().is_some() && known.contains(&button.window));
        let mut sent_any = false;
        for index in 0..self.buttons.len() {
            let Some(widget) = self.buttons[index].widget.upgrade() else {
                continue;
            };
            if widget.root().and_downcast::<gtk4::Window>().as_ref() != Some(window) {
                continue;
            }
            let bounds = widget.compute_bounds(window).map(|bounds| {
                (
                    bounds.x().round() as i32,
                    bounds.y().round() as i32,
                    bounds.width().round() as i32,
                    bounds.height().round() as i32,
                )
            });
            let window_id = self.buttons[index].window;
            let Some(rectangle) = rectangle_to_send(bounds, self.buttons[index].sent) else {
                continue;
            };
            if let Some(handle) = self.handle(window_id) {
                let (x, y, width, height) = rectangle;
                handle.set_rectangle(&wl_surface, x, y, width, height);
                sent_any = true;
            }
            self.buttons[index].sent = Some(rectangle);
        }
        if sent_any {
            self.flush();
        }
    }
}

pub fn watch_window(windows: &SharedWindows, window: &gtk4::Window) {
    let windows = Rc::downgrade(windows);
    window.connect_realize(move |window| {
        let Some(surface) = window.surface() else {
            return;
        };
        let windows = windows.clone();
        let window = window.downgrade();
        let painted = surface.clone();
        surface.frame_clock().connect_after_paint(move |_| {
            if let (Some(windows), Some(window)) = (windows.upgrade(), window.upgrade()) {
                windows.borrow_mut().send_rectangles(&window, &painted);
            }
        });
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
        if let wl_registry::Event::Global { name, interface, version } = event {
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
                    state.seat = Some(registry.bind::<WlSeat, _, _>(name, version.min(9), queue_handle, ()));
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
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            state.next_id += 1;
            state.toplevels.push(Toplevel {
                id: state.next_id,
                handle: toplevel,
                title: String::new(),
                app_id: String::new(),
                minimized: false,
                maximized: false,
                activated: false,
                ready: false,
            });
        }
    }

    wayland_client::event_created_child!(ProtocolState, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ())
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
        let Some(index) = state.toplevels.iter().position(|toplevel| toplevel.handle == *handle) else {
            return;
        };
        match event {
            zwlr_foreign_toplevel_handle_v1::Event::Title { title } => state.toplevels[index].title = title,
            zwlr_foreign_toplevel_handle_v1::Event::AppId { app_id } => state.toplevels[index].app_id = app_id,
            zwlr_foreign_toplevel_handle_v1::Event::State { state: flags } => {
                let toplevel = &mut state.toplevels[index];
                toplevel.minimized = has_state(&flags, State::Minimized);
                toplevel.maximized = has_state(&flags, State::Maximized);
                toplevel.activated = has_state(&flags, State::Activated);
            }
            zwlr_foreign_toplevel_handle_v1::Event::Done => state.toplevels[index].ready = true,
            zwlr_foreign_toplevel_handle_v1::Event::Closed => state.toplevels.remove(index).handle.destroy(),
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

#[cfg(test)]
#[path = "../tests/unit/windows.rs"]
mod tests;
