use lunox_plugin::{Shell, glib};
use std::cell::RefCell;

const CLOCK_FORMAT: &str = "%a %d %b  %H:%M";

fn now() -> Option<String> {
    let now = glib::DateTime::now_local().ok()?;
    now.format(CLOCK_FORMAT).ok().map(|text| text.to_string())
}

fn main() {
    let shown = RefCell::new(String::new());
    let tick = move || {
        if let Some(text) = now()
            && *shown.borrow() != text
        {
            Shell.set("root", "label", &text);
            *shown.borrow_mut() = text;
        }
    };
    tick();
    glib::timeout_add_seconds_local(1, move || {
        tick();
        glib::ControlFlow::Continue
    });
    lunox_plugin::run(|_| {});
}
