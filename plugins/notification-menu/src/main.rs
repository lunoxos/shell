use lunox_plugin::{Event, Shell, copy_name};
use std::collections::BTreeSet;

const TEMPLATE: &str = "item";

pub fn icon_property(icon: &str) -> &'static str {
    if icon.starts_with('/') { "file" } else { "icon-name" }
}

fn show(shell: Shell, id: u32, icon: &str, summary: &str, body: &str) {
    let image = copy_name("item-icon", id);
    shell.set(&image, icon_property(icon), icon);
    shell.set(&image, "visible", !icon.is_empty());
    shell.set(&copy_name("item-summary", id), "label", summary);
    let text = copy_name("item-body", id);
    shell.set(&text, "label", body);
    shell.set(&text, "visible", !body.is_empty());
}

fn main() {
    let shell = Shell;
    let mut listed: BTreeSet<u32> = BTreeSet::new();
    shell.listen("clear", "clicked");
    shell.listen("settings", "clicked");

    lunox_plugin::run(move |event| match event {
        Event::Notification { id, icon, summary, body, .. } => {
            if listed.insert(id) {
                shell.copy(TEMPLATE, id);
                shell.set(&copy_name(TEMPLATE, id), "visible", true);
            }
            show(shell, id, &icon, &summary, &body);
        }
        Event::NotificationClosed { id } => {
            if listed.remove(&id) {
                shell.remove(&copy_name(TEMPLATE, id));
            }
        }
        Event::Signal { target, signal, .. } if signal == "clicked" => {
            shell.set("popover", "visible", false);
            match target.as_str() {
                "clear" => shell.notification_clear(),
                "settings" => shell.open_settings("notifications"),
                _ => {}
            }
        }
        _ => {}
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
