use gtk4::{
    Label,
    glib::{self, ControlFlow, DateTime},
    prelude::*,
};

// shortcut: fixed 24-hour format; follow the user's clock settings later.
const CLOCK_FORMAT: &str = "%a %d %b  %H:%M";

pub fn build() -> Label {
    let label = Label::new(None);
    label.add_css_class("clock");
    update(&label);
    glib::timeout_add_seconds_local(1, {
        let label = label.clone();
        move || {
            update(&label);
            ControlFlow::Continue
        }
    });
    label
}

fn update(label: &Label) {
    let Ok(now) = DateTime::now_local() else {
        return;
    };
    let Ok(text) = now.format(CLOCK_FORMAT) else {
        return;
    };
    // Only touch the label when the text changes, so the panel is not relaid out every second.
    if label.text() != text {
        label.set_text(&text);
    }
}
