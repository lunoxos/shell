use gtk4::{
    Label,
    glib::{self, ControlFlow, DateTime},
};

const CLOCK_FORMAT: &str = "%a %d %b  %H:%M";

pub fn start(label: &Label) {
    update(label);
    let label = label.clone();
    glib::timeout_add_seconds_local(1, move || {
        update(&label);
        ControlFlow::Continue
    });
}

pub fn update(label: &Label) {
    let Ok(now) = DateTime::now_local() else {
        return;
    };
    let Ok(text) = now.format(CLOCK_FORMAT) else {
        return;
    };
    if label.text() != text {
        label.set_text(&text);
    }
}
