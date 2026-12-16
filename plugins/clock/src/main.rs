use lunox_plugin::{Shell, gio::prelude::*, glib};
use std::cell::RefCell;

const DEFAULT_FORMAT: &str = "%a %d %b  %H:%M";

fn now(format: &str) -> Option<String> {
    let now = glib::DateTime::now_local().ok()?;
    now.format(format).ok().map(|text| text.to_string())
}

fn main() {
    let settings = lunox_plugin::settings()
        .inspect_err(|error| eprintln!("lunox-clock: {error}; using the default format"))
        .ok();
    let shown = RefCell::new(String::new());
    let tick = move || {
        let format = settings
            .as_ref()
            .map_or_else(|| DEFAULT_FORMAT.to_string(), |settings| settings.string("format").to_string());
        if let Some(text) = now(&format)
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
