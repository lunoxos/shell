use lunox_plugin::{Event, Shell, glib};
use std::{cell::RefCell, rc::Rc};

const DEFAULT_FORMAT: &str = "%a %d %b  %H:%M";

fn now(format: &str) -> Option<String> {
    let now = glib::DateTime::now_local().ok()?;
    now.format(format).ok().map(|text| text.to_string())
}

fn main() {
    let format = Rc::new(RefCell::new(DEFAULT_FORMAT.to_string()));
    let shown = Rc::new(RefCell::new(String::new()));
    let tick = {
        let format = format.clone();
        move || {
            if let Some(text) = now(&format.borrow())
                && *shown.borrow() != text
            {
                Shell.set("root", "label", &text);
                *shown.borrow_mut() = text;
            }
        }
    };
    let tick = Rc::new(tick);
    tick();
    let ticking = tick.clone();
    glib::timeout_add_seconds_local(1, move || {
        ticking();
        glib::ControlFlow::Continue
    });
    lunox_plugin::run(move |event| {
        if let Event::Setting { key, value } = event
            && key == "format"
            && let Some(text) = lunox_plugin::variant(&value).and_then(|value| value.str().map(str::to_string))
        {
            *format.borrow_mut() = text;
            tick();
        }
    });
}
