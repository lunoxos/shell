mod app_scope;

use gio::prelude::*;
use lunox_plugin::{Event, Shell, Target, copy_name};
use std::cell::RefCell;

const TEMPLATE: &str = "app";
const FALLBACK_ICON: &str = "application-x-executable";

struct Entry {
    app: gio::AppInfo,
    lowercase_name: String,
}

#[derive(Default)]
struct Menu {
    entries: Vec<Entry>,
    visible: Vec<bool>,
    made: u32,
    query: String,
}

pub fn matches_query(lowercase_name: &str, lowercase_query: &str) -> bool {
    lowercase_name.contains(lowercase_query.trim())
}

fn load(menu: &mut Menu, shell: Shell) {
    let mut apps: Vec<gio::AppInfo> = gio::AppInfo::all().into_iter().filter(|app| app.should_show()).collect();
    apps.sort_by_cached_key(|app| app.name().to_lowercase());
    let unchanged = menu.entries.iter().map(|entry| entry.app.id()).eq(apps.iter().map(|app| app.id()));
    if unchanged {
        return;
    }
    for (position, app) in apps.iter().enumerate() {
        let number = position as u32 + 1;
        if number > menu.made {
            shell.copy(TEMPLATE, number);
            menu.made = number;
        }
        shell.set(&copy_name("name", number), "label", app.name());
        let icon = app
            .icon()
            .and_then(|icon| IconExt::to_string(&icon))
            .map(|icon| icon.to_string())
            .unwrap_or_default();
        if icon.is_empty() {
            shell.set(&copy_name("icon", number), "icon-name", FALLBACK_ICON);
        } else {
            shell.set(&copy_name("icon", number), "gicon", icon);
        }
    }
    for number in apps.len() as u32 + 1..=menu.made {
        shell.set(&copy_name(TEMPLATE, number), "visible", false);
    }
    menu.visible = vec![false; apps.len()];
    menu.entries = apps
        .into_iter()
        .map(|app| Entry { lowercase_name: app.name().to_lowercase(), app })
        .collect();
    filter(menu, shell);
}

fn filter(menu: &mut Menu, shell: Shell) {
    for (index, entry) in menu.entries.iter().enumerate() {
        let wanted = matches_query(&entry.lowercase_name, &menu.query);
        if menu.visible[index] != wanted {
            shell.set(&copy_name(TEMPLATE, index as u32 + 1), "visible", wanted);
            menu.visible[index] = wanted;
        }
    }
}

fn launch(app: &gio::AppInfo, shell: Shell) {
    if let Err(error) = app.launch(&[], Some(&app_scope::launch_context())) {
        eprintln!("lunox-app-menu: failed to launch {}: {error}", app.name());
    }
    shell.set("popover", "visible", false);
}

fn main() {
    let shell = Shell;
    let menu = RefCell::new(Menu::default());
    shell.listen("popover", "show");
    shell.listen_with("search", "search-changed", "text");
    shell.listen("search", "activate");
    shell.listen("search", "stop-search");
    shell.listen(TEMPLATE, "clicked");
    load(&mut menu.borrow_mut(), shell);

    lunox_plugin::run(move |event| {
        let Event::Signal { target, signal, value } = event else {
            return;
        };
        let mut menu = menu.borrow_mut();
        match (target.as_str(), signal.as_str()) {
            ("popover", "show") => {
                menu.query.clear();
                shell.set("search", "text", "");
                load(&mut menu, shell);
                filter(&mut menu, shell);
                shell.focus("search");
            }
            ("search", "search-changed") => {
                menu.query = value.unwrap_or_default().to_lowercase();
                filter(&mut menu, shell);
            }
            ("search", "activate") => {
                let first = menu
                    .entries
                    .iter()
                    .find(|entry| matches_query(&entry.lowercase_name, &menu.query))
                    .map(|entry| entry.app.clone());
                if let Some(app) = first {
                    launch(&app, shell);
                }
            }
            ("search", "stop-search") => shell.set("popover", "visible", false),
            (_, "clicked") => {
                let app = Target::parse(&target)
                    .copy_number()
                    .and_then(|number| menu.entries.get(number.checked_sub(1)? as usize))
                    .map(|entry| entry.app.clone());
                if let Some(app) = app {
                    launch(&app, shell);
                }
            }
            _ => {}
        }
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
