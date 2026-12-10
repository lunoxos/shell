mod protocol;

use crate::{app_menu, clock, ui, wayland, workspaces};
use protocol::ProtocolState;

type WaylandClient = wayland::Client<ProtocolState>;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Builder, Button, Label, pango::EllipsizeMode,
    prelude::*,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::{
    cell::RefCell,
    error::Error,
    io,
    os::fd::{AsFd, AsRawFd},
    rc::Rc,
};
use wayland_client::Connection;
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::State;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowView {
    pub title: String,
    pub minimized: bool,
    pub activated: bool,
}

impl WindowView {
    pub fn status(&self) -> &'static str {
        if self.minimized {
            "Minimized"
        } else if self.activated {
            "Active"
        } else {
            "Background"
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ClickAction {
    Minimize,
    Restore,
    Activate,
}

fn click_action(minimized: bool, activated: bool) -> ClickAction {
    if minimized {
        ClickAction::Restore
    } else if activated {
        ClickAction::Minimize
    } else {
        ClickAction::Activate
    }
}

fn has_state(states: &[u8], wanted: State) -> bool {
    states
        .chunks_exact(4)
        .any(|bytes| u32::from_ne_bytes(bytes.try_into().unwrap()) == wanted as u32)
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

    let client = Rc::new(RefCell::new(wayland::Client {
        connection,
        queue,
        state: protocol_state,
    }));

    let builder = Builder::from_string(include_str!("../../data/taskbar.ui"));
    let window: ApplicationWindow = builder
        .object("taskbar_window")
        .expect("taskbar.ui is missing taskbar_window");
    let left: GtkBox = builder
        .object("taskbar_left")
        .expect("taskbar.ui is missing taskbar_left");
    let row: GtkBox = builder
        .object("taskbar_windows")
        .expect("taskbar.ui is missing taskbar_windows");
    let clock_label: Label = builder
        .object("taskbar_clock")
        .expect("taskbar.ui is missing taskbar_clock");
    window.set_application(Some(app));

    left.append(&app_menu::build());
    left.append(&workspaces::build());
    clock::start(&clock_label);

    let empty_label = Label::new(Some("No open windows"));
    row.append(&empty_label);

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
                wayland::dispatch(queue, state)
            };

            if let Err(error) = result {
                eprintln!("Lushell Wayland dispatch failed: {error}");
                return gtk4::glib::ControlFlow::Break;
            }
            refresh_buttons(&row_for_events, &empty_for_events, &client_for_events);
            if let Err(error) = client_for_events.borrow().connection.flush() {
                eprintln!("Lushell Wayland flush failed: {error}");
            }
            gtk4::glib::ControlFlow::Continue
        }
    );

    Ok(())
}

pub fn render_views(row: &GtkBox, empty_label: &Label, views: &[WindowView]) -> Vec<Button> {
    while let Some(child) = row.first_child() {
        row.remove(&child);
    }

    if views.is_empty() {
        row.append(empty_label);
        return Vec::new();
    }

    views
        .iter()
        .map(|view| {
            let label = Label::new(Some(&view.title));
            label.set_ellipsize(EllipsizeMode::End);
            label.set_max_width_chars(24);
            let button = Button::new();
            button.set_child(Some(&label));
            button.set_tooltip_text(Some(view.status()));
            row.append(&button);
            button
        })
        .collect()
}

fn refresh_buttons(row: &GtkBox, empty_label: &Label, client: &Rc<RefCell<WaylandClient>>) {
    let client_state = client.borrow();
    let Some(seat) = client_state.state.seat.clone() else {
        while let Some(child) = row.first_child() {
            row.remove(&child);
        }
        row.append(empty_label);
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
                WindowView {
                    title: ui::window_title(&toplevel.title, &toplevel.app_id),
                    minimized: toplevel.minimized,
                    activated: toplevel.activated,
                },
            )
        })
        .collect();
    drop(client_state);

    let views: Vec<_> = windows.iter().map(|(_, view)| view.clone()).collect();
    let buttons = render_views(row, empty_label, &views);

    for (button, (handle, view)) in buttons.into_iter().zip(windows) {
        let action = click_action(view.minimized, view.activated);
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
    }
}

#[cfg(test)]
#[path = "../../tests/unit/taskbar.rs"]
mod tests;
