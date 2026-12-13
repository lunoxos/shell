use std::{cell::Cell, rc::Rc, time::Duration};

use gtk4::{Application, ApplicationWindow, Box as GtkBox, Image, LevelBar, Orientation, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

const SHOW_FOR: Duration = Duration::from_millis(2000);
const BOTTOM_MARGIN: i32 = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OsdKind {
    Volume,
    Microphone,
    Brightness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OsdLevel {
    pub kind: OsdKind,
    pub percent: u32,
    pub muted: bool,
}

pub fn parse_osd(rest: &str) -> Option<OsdLevel> {
    let mut parts = rest.split_whitespace();
    let kind = match parts.next()? {
        "volume" => OsdKind::Volume,
        "microphone" => OsdKind::Microphone,
        "brightness" => OsdKind::Brightness,
        _ => return None,
    };
    let percent = parts.next()?.parse().ok()?;
    let muted = parts.next()? == "1";
    Some(OsdLevel { kind, percent, muted })
}

pub fn osd_icon(level: OsdLevel) -> &'static str {
    match level.kind {
        OsdKind::Brightness => "display-brightness-symbolic",
        OsdKind::Microphone if level.muted => "microphone-sensitivity-muted-symbolic",
        OsdKind::Microphone => "microphone-sensitivity-high-symbolic",
        OsdKind::Volume if level.muted || level.percent == 0 => "audio-volume-muted-symbolic",
        OsdKind::Volume if level.percent < 34 => "audio-volume-low-symbolic",
        OsdKind::Volume if level.percent < 67 => "audio-volume-medium-symbolic",
        OsdKind::Volume => "audio-volume-high-symbolic",
    }
}

pub fn osd_fill(level: OsdLevel) -> f64 {
    if level.muted {
        return 0.0;
    }
    (level.percent as f64 / 100.0).clamp(0.0, 1.0)
}

pub struct Osd {
    window: ApplicationWindow,
    icon: Image,
    bar: LevelBar,
    generation: Rc<Cell<u64>>,
}

impl Osd {
    pub fn new(app: &Application) -> Self {
        let window = ApplicationWindow::new(app);
        window.set_decorated(false);
        window.set_resizable(false);
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("lushell-osd"));
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_anchor(Edge::Bottom, true);
        window.set_margin(Edge::Bottom, BOTTOM_MARGIN);

        let icon = Image::new();
        icon.set_pixel_size(24);
        let bar = LevelBar::for_interval(0.0, 1.0);
        bar.set_width_request(200);
        bar.set_valign(gtk4::Align::Center);
        let row = GtkBox::new(Orientation::Horizontal, 12);
        row.add_css_class("osd");
        row.set_margin_top(12);
        row.set_margin_bottom(12);
        row.set_margin_start(16);
        row.set_margin_end(16);
        row.append(&icon);
        row.append(&bar);
        window.set_child(Some(&row));

        Self {
            window,
            icon,
            bar,
            generation: Rc::new(Cell::new(0)),
        }
    }

    pub fn show(&self, level: OsdLevel) {
        self.icon.set_icon_name(Some(osd_icon(level)));
        self.bar.set_value(osd_fill(level));
        self.window.present();
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        let current = self.generation.clone();
        let window = self.window.clone();
        glib::timeout_add_local_once(SHOW_FOR, move || {
            if current.get() == generation {
                window.set_visible(false);
            }
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/osd.rs"]
mod tests;
