use lunox_plugin::{Event, Shell, Target, copy_name, glib};
use std::{cell::RefCell, collections::BTreeSet, rc::Rc, time::Duration};

const WINDOW: &str = "popups";
const TEMPLATE: &str = "popup";
const FADE: Duration = Duration::from_millis(250);

pub fn anchor(position: &str) -> &'static str {
    match position {
        "top-left" => "top;left",
        "bottom-left" => "bottom;left",
        "bottom-right" => "bottom;right",
        _ => "top;right",
    }
}

pub fn icon_property(icon: &str) -> &'static str {
    if icon.starts_with('/') { "file" } else { "icon-name" }
}

fn show(shell: Shell, id: u32, icon: &str, summary: &str, body: &str, new: bool) {
    let popup = copy_name(TEMPLATE, id);
    if new {
        shell.copy(TEMPLATE, id);
        shell.set(&popup, "visible", true);
    }
    let image = copy_name("icon", id);
    shell.set(&image, icon_property(icon), icon);
    shell.set(&image, "visible", !icon.is_empty());
    shell.set(&copy_name("summary", id), "label", summary);
    let text = copy_name("body", id);
    shell.set(&text, "label", body);
    shell.set(&text, "visible", !body.is_empty());
    if new {
        shell.set(WINDOW, "visible", true);
        shell.set(&popup, "reveal-child", true);
    }
}

fn fade_out(shell: Shell, id: u32, shown: Rc<RefCell<BTreeSet<u32>>>) {
    let popup = copy_name(TEMPLATE, id);
    shell.set(&popup, "reveal-child", false);
    glib::timeout_add_local_once(FADE, move || {
        shell.remove(&popup);
        if shown.borrow().is_empty() {
            shell.set(WINDOW, "visible", false);
        }
    });
}

fn main() {
    let shell = Shell;
    let shown: Rc<RefCell<BTreeSet<u32>>> = Rc::default();
    shell.listen("close", "clicked");

    lunox_plugin::run(move |event| match event {
        Event::Notification { id, expired: true, .. } => {
            if shown.borrow_mut().remove(&id) {
                fade_out(shell, id, shown.clone());
            }
        }
        Event::Notification { id, icon, summary, body, .. } => {
            let new = shown.borrow_mut().insert(id);
            show(shell, id, &icon, &summary, &body, new);
        }
        Event::NotificationClosed { id } | Event::NotificationExpired { id } => {
            if shown.borrow_mut().remove(&id) {
                fade_out(shell, id, shown.clone());
            }
        }
        Event::Signal { target, signal, .. } if signal == "clicked" => {
            if let Some(id) = Target::parse(&target).copy_number() {
                shell.notification_close(id);
            }
        }
        Event::Setting { key, value } if key == "position" => {
            let position = lunox_plugin::variant(&value).and_then(|value| value.get::<String>()).unwrap_or_default();
            shell.set(WINDOW, "layer-anchor", anchor(&position));
        }
        _ => {}
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
