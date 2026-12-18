use std::{cell::Cell, rc::Rc};

use gtk::{gdk, gio, glib, prelude::*};
use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    Minimize,
    Maximize,
    Restore,
    Move,
    Resize,
    AlwaysOnTop,
    Close,
}

impl MenuItem {
    pub fn action(self) -> &'static str {
        match self {
            MenuItem::Minimize => "minimize",
            MenuItem::Maximize | MenuItem::Restore => "toggle-maximize",
            MenuItem::Move => "move",
            MenuItem::Resize => "resize",
            MenuItem::AlwaysOnTop => "toggle-above",
            MenuItem::Close => "close",
        }
    }

    pub fn gtk_label(self) -> &'static str {
        match self {
            MenuItem::Minimize => "Mi_nimize",
            MenuItem::Maximize => "Ma_ximize",
            MenuItem::Restore => "_Restore",
            MenuItem::Move => "_Move",
            MenuItem::Resize => "_Resize",
            MenuItem::AlwaysOnTop => "Always on _Top",
            MenuItem::Close => "_Close",
        }
    }
}

pub fn menu_items(maximized: bool) -> Vec<Option<MenuItem>> {
    let mut items = Vec::new();
    if maximized {
        items.push(Some(MenuItem::Restore));
    }
    items.push(Some(MenuItem::Minimize));
    if !maximized {
        items.push(Some(MenuItem::Maximize));
        items.push(Some(MenuItem::Move));
        items.push(Some(MenuItem::Resize));
    }
    items.push(None);
    items.push(Some(MenuItem::AlwaysOnTop));
    items.push(None);
    items.push(Some(MenuItem::Close));
    items
}

fn monitor_for(display: &gdk::Display, model: &str) -> Option<gdk::Monitor> {
    (0..display.n_monitors())
        .filter_map(|index| display.monitor(index))
        .find(|monitor| monitor.model().is_some_and(|name| name == model))
        .or_else(|| display.primary_monitor())
        .or_else(|| display.monitor(0))
}

pub fn show_window_menu(model: &str, x: i32, y: i32, maximized: bool, above: bool, done: impl Fn(&str) + 'static) {
    let anchor = gtk::Window::new(gtk::WindowType::Toplevel);
    anchor.init_layer_shell();
    anchor.set_layer(Layer::Overlay);
    anchor.set_namespace("lunox-window-menu");
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        anchor.set_anchor(edge, true);
    }
    anchor.set_exclusive_zone(-1);
    anchor.set_keyboard_mode(KeyboardMode::Exclusive);
    if let Some(monitor) = gdk::Display::default().and_then(|display| monitor_for(&display, model)) {
        anchor.set_monitor(&monitor);
    }
    if let Some(visual) = WidgetExt::screen(&anchor).and_then(|screen| screen.rgba_visual()) {
        anchor.set_visual(Some(&visual));
    }
    anchor.set_app_paintable(true);
    anchor.connect_draw(|_, context| {
        context.set_operator(gtk::cairo::Operator::Clear);
        let _ = context.paint();
        glib::Propagation::Proceed
    });
    let area = gtk::DrawingArea::new();
    anchor.add(&area);

    let finished = Rc::new(Cell::new(false));
    let done = Rc::new(done);
    let actions = gio::SimpleActionGroup::new();
    let menu = gio::Menu::new();
    let mut section = gio::Menu::new();
    for item in menu_items(maximized) {
        let Some(item) = item else {
            menu.append_section(None, &section);
            section = gio::Menu::new();
            continue;
        };
        let name = item.action();
        if actions.lookup_action(name).is_none() {
            let action = if item == MenuItem::AlwaysOnTop {
                gio::SimpleAction::new_stateful(name, None, &above.to_variant())
            } else {
                gio::SimpleAction::new(name, None)
            };
            let finished = finished.clone();
            let done = done.clone();
            action.connect_activate(move |_, _| {
                if !finished.replace(true) {
                    done(name);
                }
            });
            actions.add_action(&action);
        }
        let label = if item == MenuItem::AlwaysOnTop {
            item.gtk_label().to_string()
        } else {
            glib::dgettext(Some("gtk30"), item.gtk_label()).to_string()
        };
        section.append(Some(label.as_str()), Some(format!("menu.{name}").as_str()));
    }
    menu.append_section(None, &section);
    anchor.insert_action_group("menu", Some(&actions));

    let popover = gtk::Popover::new(Some(&area));
    popover.bind_model(Some(&menu), None);
    popover.set_pointing_to(&gdk::Rectangle::new(x.max(0), y.max(0), 1, 1));
    popover.set_position(gtk::PositionType::Bottom);
    {
        let anchor = anchor.clone();
        popover.connect_closed(move |_| {
            let finished = finished.clone();
            let done = done.clone();
            let anchor = anchor.clone();
            glib::idle_add_local_once(move || {
                if !finished.replace(true) {
                    done("none");
                }
                anchor.close();
            });
        });
    }
    anchor.show_all();
    glib::timeout_add_local_once(std::time::Duration::from_millis(30), move || popover.popup());
}

#[cfg(test)]
#[path = "../tests/menu.rs"]
mod tests;
