use lunox_plugin::{Event, Shell, Target, copy_name};
use std::collections::BTreeSet;

const TEMPLATE: &str = "item";

pub fn icon_property(icon: &str) -> &'static str {
    if icon.starts_with('/') { "file" } else { "icon-name" }
}

fn main() {
    let shell = Shell;
    let mut shown: BTreeSet<u32> = BTreeSet::new();
    shell.listen(TEMPLATE, "clicked");
    shell.listen("item-secondary", "pressed");

    lunox_plugin::run(move |event| match event {
        Event::TrayItem { id, icon, title } => {
            if shown.insert(id) {
                shell.copy(TEMPLATE, id);
                shell.set(&copy_name(TEMPLATE, id), "visible", true);
            }
            shell.set(&copy_name("item-icon", id), icon_property(&icon), &icon);
            shell.set(&copy_name(TEMPLATE, id), "tooltip-text", &title);
        }
        Event::TrayItemRemoved { id } => {
            if shown.remove(&id) {
                shell.remove(&copy_name(TEMPLATE, id));
            }
        }
        Event::Signal { target, signal, .. } => {
            let target = Target::parse(&target);
            let Some(id) = target.copy_number() else {
                return;
            };
            let button = copy_name(TEMPLATE, id);
            match (target.template(), signal.as_str()) {
                (TEMPLATE, "clicked") => shell.tray_activate(id, &button),
                ("item-secondary", "pressed") => shell.tray_menu(id, &button),
                _ => {}
            }
        }
        _ => {}
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
