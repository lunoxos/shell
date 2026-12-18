mod menu_tree;

use gio::prelude::*;
use lunox_plugin::{Event, Shell, Target, copy_name};
use std::cell::RefCell;

const TEMPLATE: &str = "app";
const CATEGORY: &str = "category";
const FALLBACK_ICON: &str = "application-x-executable";
const CATEGORY_ICON: &str = "applications-other";
const MENU_EDITORS: [&str; 2] = ["menulibre.desktop", "alacarte.desktop"];
const SESSION_ACTIONS: [&str; 5] = ["lock", "logout", "suspend", "restart", "shutdown"];

struct Entry {
    app: gio::AppInfo,
    lowercase_name: String,
}

struct Group {
    name: String,
    icon: String,
    apps: Vec<String>,
}

#[derive(Default)]
struct Menu {
    entries: Vec<Entry>,
    visible: Vec<bool>,
    made: u32,
    query: String,
    groups: Vec<Group>,
    made_groups: u32,
    selected: Option<usize>,
}

pub fn shown(name_matches: bool, query: &str, in_selected: Option<bool>) -> bool {
    name_matches && (!query.trim().is_empty() || in_selected.unwrap_or(true))
}

fn installed_apps() -> (Vec<Group>, Vec<gio::AppInfo>) {
    let Some((categories, loose)) = menu_tree::load() else {
        return (Vec::new(), gio::AppInfo::all().into_iter().filter(|app| app.should_show()).collect());
    };
    let mut apps: Vec<gio::AppInfo> = Vec::new();
    let mut add = |app: &gio::DesktopAppInfo| {
        if !apps.iter().any(|known| known.id() == app.id()) {
            apps.push(app.clone().upcast());
        }
    };
    loose.iter().for_each(&mut add);
    let groups = categories
        .into_iter()
        .map(|category| {
            category.apps.iter().for_each(&mut add);
            Group {
                name: category.name,
                icon: category.icon,
                apps: category.apps.iter().filter_map(|app| app.id().map(|id| id.to_string())).collect(),
            }
        })
        .collect();
    (groups, apps)
}

fn show_groups(menu: &mut Menu, shell: Shell, groups: Vec<Group>) {
    for (index, group) in groups.iter().enumerate() {
        let number = index as u32 + 1;
        if number > menu.made_groups {
            shell.copy(CATEGORY, number);
            menu.made_groups = number;
        }
        shell.set(&copy_name(CATEGORY, number), "visible", true);
        shell.set(&copy_name("category-name", number), "label", &group.name);
        if group.icon.is_empty() {
            shell.set(&copy_name("category-icon", number), "icon-name", CATEGORY_ICON);
        } else {
            shell.set(&copy_name("category-icon", number), "gicon", &group.icon);
        }
    }
    for number in groups.len() as u32 + 1..=menu.made_groups {
        shell.set(&copy_name(CATEGORY, number), "visible", false);
    }
    shell.set("categories-pane", "visible", !groups.is_empty());
    shell.set("categories-separator", "visible", !groups.is_empty());
    menu.groups = groups;
    if menu.selected.is_some_and(|selected| selected >= menu.groups.len()) {
        menu.selected = None;
    }
}

fn select(menu: &mut Menu, shell: Shell, selected: Option<usize>) {
    menu.selected = selected;
    shell.set("all", "active", selected.is_none());
    for index in 0..menu.groups.len() {
        shell.set(&copy_name(CATEGORY, index as u32 + 1), "active", selected == Some(index));
    }
    filter(menu, shell);
}

pub fn matches_query(lowercase_name: &str, lowercase_query: &str) -> bool {
    lowercase_name.contains(lowercase_query.trim())
}

fn load(menu: &mut Menu, shell: Shell) {
    let (groups, mut apps) = installed_apps();
    show_groups(menu, shell, groups);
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
    let group = menu.selected.and_then(|selected| menu.groups.get(selected));
    for (index, entry) in menu.entries.iter().enumerate() {
        let in_selected = group.map(|group| entry.app.id().is_some_and(|id| group.apps.iter().any(|known| *known == id.as_str())));
        let wanted = shown(matches_query(&entry.lowercase_name, &menu.query), &menu.query, in_selected);
        if menu.visible[index] != wanted {
            shell.set(&copy_name(TEMPLATE, index as u32 + 1), "visible", wanted);
            menu.visible[index] = wanted;
        }
    }
}

fn launch(app: &gio::AppInfo, shell: Shell) {
    match app.id() {
        Some(id) => shell.launch(&id),
        None => eprintln!("lunox-app-menu: {} has no desktop file id to start it by", app.name()),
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
    shell.listen("all", "clicked");
    shell.listen("all-hover", "enter");
    shell.listen(CATEGORY, "clicked");
    shell.listen("category-hover", "enter");
    shell.listen("secondary", "pressed");
    shell.listen("edit", "clicked");
    for action in SESSION_ACTIONS {
        shell.listen(action, "clicked");
    }
    load(&mut menu.borrow_mut(), shell);

    lunox_plugin::run(move |event| {
        if let Event::Setting { key, value } = &event
            && key == "show-label"
        {
            let shown = lunox_plugin::variant(value).and_then(|value| value.get::<bool>()).unwrap_or(false);
            shell.set("menu-label", "visible", shown);
            return;
        }
        let Event::Signal { target, signal, value } = event else {
            return;
        };
        let mut menu = menu.borrow_mut();
        match (target.as_str(), signal.as_str()) {
            ("popover", "show") => {
                menu.query.clear();
                shell.set("search", "text", "");
                load(&mut menu, shell);
                select(&mut menu, shell, None);
                shell.focus("search");
            }
            ("all", "clicked") | ("all-hover", "enter") => select(&mut menu, shell, None),
            ("secondary", "pressed") => shell.set("edit-popover", "visible", true),
            ("edit", "clicked") => {
                shell.set("edit-popover", "visible", false);
                if let Some(editor) = MENU_EDITORS.into_iter().find(|editor| gio::DesktopAppInfo::new(editor).is_some()) {
                    shell.launch(editor);
                }
            }
            (name, "clicked" | "enter") if matches!(Target::parse(name).template(), CATEGORY | "category-hover") => {
                let index = Target::parse(name).copy_number().and_then(|number| number.checked_sub(1)).map(|index| index as usize);
                if index.is_some_and(|index| index < menu.groups.len()) {
                    select(&mut menu, shell, index);
                }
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
            (action, "clicked") if SESSION_ACTIONS.contains(&action) => {
                shell.set("popover", "visible", false);
                shell.session(action);
            }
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
