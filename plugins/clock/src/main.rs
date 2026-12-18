use lunox_plugin::{Event, Shell, glib};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Format {
    pub custom: String,
    pub use_24h: bool,
    pub show_date: bool,
    pub show_seconds: bool,
    pub vertical: bool,
}

impl Default for Format {
    fn default() -> Self {
        Self { custom: String::new(), use_24h: true, show_date: true, show_seconds: false, vertical: false }
    }
}

impl Format {
    pub fn apply(&mut self, key: &str, value: &glib::Variant) -> bool {
        match key {
            "format" => self.custom = value.str().unwrap_or_default().to_string(),
            "use-24h" => self.use_24h = value.get().unwrap_or(true),
            "show-date" => self.show_date = value.get().unwrap_or(true),
            "show-seconds" => self.show_seconds = value.get().unwrap_or(false),
            "vertical" => self.vertical = value.get().unwrap_or(false),
            _ => return false,
        }
        true
    }

    pub fn pattern(&self) -> String {
        if !self.custom.is_empty() {
            return self.custom.clone();
        }
        let seconds = if self.show_seconds { ":%S" } else { "" };
        let time = if self.use_24h { format!("%H:%M{seconds}") } else { format!("%I:%M{seconds} %p") };
        let separator = if self.vertical { "\n" } else { "  " };
        if self.show_date { format!("%a %d %b{separator}{time}") } else { time }
    }
}

fn now(format: &str) -> Option<String> {
    let now = glib::DateTime::now_local().ok()?;
    now.format(format).ok().map(|text| text.to_string())
}

fn main() {
    let format = Rc::new(RefCell::new(Format::default()));
    let shown = Rc::new(RefCell::new(String::new()));
    let tick = {
        let format = format.clone();
        move || {
            if let Some(text) = now(&format.borrow().pattern())
                && *shown.borrow() != text
            {
                Shell.set("time", "label", &text);
                *shown.borrow_mut() = text;
            }
        }
    };
    let tick = Rc::new(tick);
    Shell.listen("settings", "clicked");
    tick();
    let ticking = tick.clone();
    glib::timeout_add_seconds_local(1, move || {
        ticking();
        glib::ControlFlow::Continue
    });
    lunox_plugin::run(move |event| match event {
        Event::Setting { key, value } => {
            if let Some(value) = lunox_plugin::variant(&value)
                && format.borrow_mut().apply(&key, &value)
            {
                tick();
            }
        }
        Event::Signal { target, signal, .. } if target == "settings" && signal == "clicked" => {
            Shell.set("popover", "visible", false);
            Shell.open_settings("date-time");
        }
        _ => {}
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
