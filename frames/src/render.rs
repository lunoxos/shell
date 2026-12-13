use std::time::{Duration, Instant};

use gtk::{cairo, prelude::*};

use crate::options::{Button, Frame};

pub const STARTUP_SETTLE: Duration = Duration::from_millis(50);
pub const RENDER_SETTLE: Duration = Duration::from_millis(20);

pub struct Rendered {
    pub surface: cairo::ImageSurface,
    pub logical_height: i32,
    pub buttons: Vec<(Button, [i32; 4])>,
}

pub fn settle(duration: Duration) {
    let deadline = Instant::now() + duration;
    loop {
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn lay_out(window: &gtk::OffscreenWindow, header: &gtk::HeaderBar, fallback: Duration) {
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }
    window.check_resize();
    if header.allocated_width() <= 1 || header.allocated_height() <= 1 {
        settle(fallback);
    }
}

pub fn init_gtk() -> bool {
    if gtk::init().is_err() {
        return false;
    }
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }
    true
}

fn children_of(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut children = Vec::new();
    if let Some(container) = widget.downcast_ref::<gtk::Container>() {
        container.forall(|child| children.push(child.clone()));
    }
    children
}

fn titlebutton_kind(widget: &gtk::Widget) -> Option<Button> {
    let style = widget.style_context();
    if !style.has_class("titlebutton") {
        return None;
    }
    [Button::Close, Button::Maximize, Button::Minimize]
        .into_iter()
        .find(|button| style.has_class(button.style_class()))
}

fn titlebuttons(widget: &gtk::Widget, found: &mut Vec<(Button, gtk::Widget)>) {
    if let Some(kind) = titlebutton_kind(widget) {
        found.push((kind, widget.clone()));
        return;
    }
    for child in children_of(widget) {
        titlebuttons(&child, found);
    }
}

pub fn render_titlebar(frame: &Frame, settle_time: Duration) -> Result<Rendered, String> {
    let window = gtk::OffscreenWindow::new();
    let header = gtk::HeaderBar::new();
    header.set_spacing(0);
    header.set_has_subtitle(false);
    header.set_title(Some(&frame.title));
    header.set_show_close_button(true);
    let header_style = header.style_context();
    header_style.add_class("titlebar");
    header_style.add_class("default-decoration");
    header.set_size_request(frame.width, -1);
    if frame.maximized {
        window.style_context().add_class("maximized");
    }
    if frame.tiled {
        window.style_context().add_class("tiled");
    }
    window.add(&header);
    window.show_all();
    lay_out(&window, &header, settle_time);

    if frame.active {
        window.unset_state_flags(gtk::StateFlags::BACKDROP);
    } else {
        window.set_state_flags(gtk::StateFlags::BACKDROP, false);
    }
    let header_widget = header.clone().upcast::<gtk::Widget>();
    let mut buttons = Vec::new();
    titlebuttons(&header_widget, &mut buttons);
    if frame.maximized {
        for (_, button) in buttons.iter().filter(|(kind, _)| *kind == Button::Maximize) {
            for child in children_of(button) {
                if let Some(image) = child.downcast_ref::<gtk::Image>() {
                    image.set_from_icon_name(Some("window-restore-symbolic"), gtk::IconSize::Menu);
                }
            }
        }
    }
    for (requested, flags) in [
        (frame.hovered, gtk::StateFlags::PRELIGHT),
        (frame.pressed, gtk::StateFlags::PRELIGHT | gtk::StateFlags::ACTIVE),
    ] {
        let Some(requested) = requested else {
            continue;
        };
        match buttons.iter().find(|(kind, _)| *kind == requested) {
            Some((_, button)) => button.set_state_flags(flags, false),
            None => eprintln!(
                "lunox-frames: the titlebar has no {} button in the current button layout",
                requested.style_class()
            ),
        }
    }
    window.reset_style();
    lay_out(&window, &header, settle_time);

    let width = header.allocated_width();
    let height = header.allocated_height();
    if width <= 0 || height <= 0 {
        window.close();
        return Err(format!("GTK gave the titlebar no size ({width}x{height})"));
    }
    let button_rects = buttons
        .iter()
        .filter_map(|(kind, button)| {
            let (x, y) = button.translate_coordinates(&header, 0, 0)?;
            Some((*kind, [x, y, button.allocated_width(), button.allocated_height()]))
        })
        .collect();
    let scale = frame.scale.max(1);
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width * scale, height * scale)
        .map_err(|error| format!("could not create the titlebar image: {error}"))?;
    surface.set_device_scale(f64::from(scale), f64::from(scale));
    {
        let context = cairo::Context::new(&surface)
            .map_err(|error| format!("could not draw the titlebar: {error}"))?;
        header.draw(&context);
    }
    surface.flush();
    window.close();
    Ok(Rendered {
        surface,
        logical_height: height,
        buttons: button_rects,
    })
}

pub fn tight_pixels(surface: cairo::ImageSurface) -> Result<(i32, i32, Vec<u8>), String> {
    let width = surface.width();
    let height = surface.height();
    let stride = usize::try_from(surface.stride()).map_err(|_| "negative image stride")?;
    let row = usize::try_from(width).map_err(|_| "negative image width")? * 4;
    let rows = usize::try_from(height).map_err(|_| "negative image height")?;
    let data = surface
        .take_data()
        .map_err(|error| format!("could not read the titlebar pixels: {error}"))?;
    let data: &[u8] = data.as_ref();
    let mut pixels = Vec::with_capacity(row * rows);
    for y in 0..rows {
        let start = y * stride;
        pixels.extend_from_slice(data.get(start..start + row).ok_or("titlebar image is truncated")?);
    }
    Ok((width, height, pixels))
}

pub fn render_shadow(scale: i32, active: bool, tiled: bool) -> Result<crate::shadow::CroppedShadow, String> {
    use crate::shadow::{BOX, MARGIN, crop};
    let screen = gtk::gdk::Screen::default().ok_or("GTK has no screen")?;
    let path = gtk::WidgetPath::new();
    let window = path.append_type(gtk::Window::static_type());
    path.iter_set_object_name(window, Some("window"));
    path.iter_add_class(window, "background");
    path.iter_add_class(window, "csd");
    if tiled {
        path.iter_add_class(window, "tiled");
    }
    let decoration = path.append_type(gtk::Widget::static_type());
    path.iter_set_object_name(decoration, Some("decoration"));
    let context = gtk::StyleContext::new();
    context.set_screen(&screen);
    context.set_path(&path);
    if !active {
        context.set_state(gtk::StateFlags::BACKDROP);
    }

    let scale = scale.max(1);
    let full = (BOX + MARGIN * 2) * scale;
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, full, full)
        .map_err(|error| format!("could not create the shadow image: {error}"))?;
    surface.set_device_scale(f64::from(scale), f64::from(scale));
    {
        let cr = cairo::Context::new(&surface).map_err(|error| format!("could not draw the shadow: {error}"))?;
        gtk::render_background(
            &context,
            &cr,
            f64::from(MARGIN),
            f64::from(MARGIN),
            f64::from(BOX),
            f64::from(BOX),
        );
    }
    surface.flush();
    let stride = usize::try_from(surface.stride()).map_err(|_| "negative image stride")?;
    let data = surface
        .data()
        .map_err(|error| format!("could not read the shadow pixels: {error}"))?;
    Ok(crop(&data, stride, scale))
}
