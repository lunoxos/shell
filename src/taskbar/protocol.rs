use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{wl_callback, wl_registry::{self, WlRegistry}, wl_seat::WlSeat},
};
use super::has_state;
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{
        self, ZwlrForeignToplevelHandleV1,
    },
    zwlr_foreign_toplevel_manager_v1::{
        self, ZwlrForeignToplevelManagerV1,
    },
};

pub(crate) struct Toplevel {
    pub(crate) handle: ZwlrForeignToplevelHandleV1,
    pub(crate) title: String,
    pub(crate) app_id: String,
    pub(crate) minimized: bool,
    pub(crate) activated: bool,
    pub(crate) ready: bool,
}

#[derive(Default)]
pub(crate) struct ProtocolState {
    pub(crate) _registry: Option<WlRegistry>,
    pub(crate) manager: Option<ZwlrForeignToplevelManagerV1>,
    pub(crate) seat: Option<WlSeat>,
    pub(crate) toplevels: Vec<Toplevel>,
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
