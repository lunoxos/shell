use std::{cell::Cell, rc::Rc};

use gtk::{gdk, glib, prelude::*};
use gtk_layer_shell::{Edge, Layer, LayerShell};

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
    anchor.set_anchor(Edge::Left, true);
    anchor.set_anchor(Edge::Top, true);
    anchor.set_layer_shell_margin(Edge::Left, x.max(0));
    anchor.set_layer_shell_margin(Edge::Top, y.max(0));
    if let Some(monitor) = gdk::Display::default().and_then(|display| monitor_for(&display, model)) {
        anchor.set_monitor(&monitor);
    }
    if let Some(visual) = WidgetExt::screen(&anchor).and_then(|screen| screen.rgba_visual()) {
        anchor.set_visual(Some(&visual));
    }
    anchor.set_app_paintable(true);
    anchor.set_default_size(1, 1);
    anchor.connect_draw(|_, context| {
        context.set_operator(gtk::cairo::Operator::Clear);
        let _ = context.paint();
        glib::Propagation::Stop
    });
    anchor.show_all();

    let finished = Rc::new(Cell::new(false));
    let done = Rc::new(done);
    let menu = gtk::Menu::new();
    for item in menu_items(maximized) {
        let Some(item) = item else {
            menu.append(&gtk::SeparatorMenuItem::new());
            continue;
        };
        let entry = if item == MenuItem::AlwaysOnTop {
            let check = gtk::CheckMenuItem::with_mnemonic(item.gtk_label());
            check.set_active(above);
            check.upcast::<gtk::MenuItem>()
        } else {
            gtk::MenuItem::with_mnemonic(&glib::dgettext(Some("gtk30"), item.gtk_label()))
        };
        let finished = finished.clone();
        let done = done.clone();
        entry.connect_activate(move |_| {
            if !finished.replace(true) {
                done(item.action());
            }
        });
        menu.append(&entry);
    }
    menu.show_all();
    {
        let finished = finished.clone();
        let done = done.clone();
        let anchor = anchor.clone();
        menu.connect_deactivate(move |_| {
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
    let anchor_widget = anchor.clone().upcast::<gtk::Widget>();
    glib::timeout_add_local_once(std::time::Duration::from_millis(30), move || {
        menu.popup_at_widget(&anchor_widget, gdk::Gravity::NorthWest, gdk::Gravity::NorthWest, None);
    });
}

#[cfg(test)]
#[path = "../tests/menu.rs"]
mod tests;
