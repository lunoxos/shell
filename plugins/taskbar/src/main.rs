use lunox_plugin::{Event, Shell, Target, WindowInfo, copy_name, window_title};
use std::{cell::RefCell, collections::BTreeMap};

const TEMPLATE: &str = "window";

#[derive(Debug, PartialEq, Eq)]
pub enum ClickAction {
    Minimize,
    Restore,
    Activate,
}

pub fn click_action(minimized: bool, activated: bool) -> ClickAction {
    if minimized {
        ClickAction::Restore
    } else if activated {
        ClickAction::Minimize
    } else {
        ClickAction::Activate
    }
}

pub fn status(window: &WindowInfo) -> &'static str {
    if window.minimized {
        "Minimized"
    } else if window.activated {
        "Active"
    } else {
        "Background"
    }
}

fn show(shell: Shell, window: &WindowInfo, new: bool) {
    let button = copy_name(TEMPLATE, window.id);
    if new {
        shell.copy(TEMPLATE, window.id);
        shell.set(&button, "visible", true);
        shell.window_button(window.id, &button);
    }
    shell.set(&copy_name("title", window.id), "label", window_title(&window.title, &window.app_id));
    shell.set(&button, "tooltip-text", status(window));
}

fn main() {
    let shell = Shell;
    let windows: RefCell<BTreeMap<u32, WindowInfo>> = RefCell::default();
    shell.listen(TEMPLATE, "clicked");

    lunox_plugin::run(move |event| {
        let mut windows = windows.borrow_mut();
        match event {
            Event::Window(window) => {
                let new = !windows.contains_key(&window.id);
                show(shell, &window, new);
                windows.insert(window.id, window);
            }
            Event::WindowClosed { window } => {
                if windows.remove(&window).is_some() {
                    shell.remove(&copy_name(TEMPLATE, window));
                }
            }
            Event::Signal { target, signal, .. } if signal == "clicked" => {
                let Some(window) = Target::parse(&target).copy_number().and_then(|id| windows.get(&id)) else {
                    return;
                };
                match click_action(window.minimized, window.activated) {
                    ClickAction::Minimize => shell.window_minimize(window.id),
                    ClickAction::Restore => shell.window_restore(window.id),
                    ClickAction::Activate => shell.window_activate(window.id),
                }
                return;
            }
            Event::Setting { key, value } if key == "vertical" => {
                let vertical = lunox_plugin::variant(&value).and_then(|value| value.get::<bool>()).unwrap_or(false);
                shell.set("root", "orientation", if vertical { "vertical" } else { "horizontal" });
                shell.set("root", "hexpand", !vertical);
                shell.set("root", "vexpand", vertical);
                return;
            }
            _ => return,
        }
        shell.set("empty", "visible", windows.is_empty());
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
