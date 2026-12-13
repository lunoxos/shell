use gtk4::{
    Box as GtkBox, Builder, Image, Label, ListBox, MenuButton, Orientation, Popover, SearchEntry,
    gio::AppInfo,
    prelude::*,
};
use std::{cell::RefCell, rc::Rc};

struct Entry {
    app: AppInfo,
    lowercase_name: String,
}

pub struct AppMenu {
    pub button: MenuButton,
    pub popover: Popover,
    pub search: SearchEntry,
    pub list: ListBox,
}

pub fn build() -> MenuButton {
    build_parts().button
}

pub fn build_parts() -> AppMenu {
    let builder = Builder::from_string(include_str!("../data/app_menu.ui"));
    let button: MenuButton = builder
        .object("app_menu_button")
        .expect("app_menu.ui is missing app_menu_button");
    let popover: Popover = builder
        .object("app_menu_popover")
        .expect("app_menu.ui is missing app_menu_popover");
    let search: SearchEntry = builder
        .object("app_menu_search")
        .expect("app_menu.ui is missing app_menu_search");
    let list: ListBox = builder
        .object("app_menu_list")
        .expect("app_menu.ui is missing app_menu_list");
    let entries: Rc<RefCell<Vec<Entry>>> = Rc::default();
    let query: Rc<RefCell<String>> = Rc::default();

    list.set_filter_func({
        let entries = entries.clone();
        let query = query.clone();
        move |row| {
            let entries = entries.borrow();
            usize::try_from(row.index())
                .ok()
                .and_then(|index| entries.get(index))
                .is_some_and(|entry| matches_query(&entry.lowercase_name, &query.borrow()))
        }
    });
    list.connect_row_activated({
        let entries = entries.clone();
        let popover = popover.clone();
        move |_, row| {
            if let Some(entry) = usize::try_from(row.index())
                .ok()
                .and_then(|index| entries.borrow().get(index).map(|entry| entry.app.clone()))
            {
                launch(&entry, &popover);
            }
        }
    });
    search.connect_search_changed({
        let query = query.clone();
        let list = list.clone();
        move |search| {
            *query.borrow_mut() = search.text().to_lowercase();
            list.invalidate_filter();
        }
    });
    search.connect_activate({
        let entries = entries.clone();
        let query = query.clone();
        let popover = popover.clone();
        move |_| {
            let first = entries
                .borrow()
                .iter()
                .find(|entry| matches_query(&entry.lowercase_name, &query.borrow()))
                .map(|entry| entry.app.clone());
            if let Some(app) = first {
                launch(&app, &popover);
            }
        }
    });
    search.connect_stop_search({
        let popover = popover.clone();
        move |_| popover.popdown()
    });
    popover.connect_show({
        let search = search.clone();
        let list = list.clone();
        move |_| {
            search.set_text("");
            fill(&list, &entries);
            search.grab_focus();
        }
    });

    AppMenu {
        button,
        popover,
        search,
        list,
    }
}

fn fill(list: &ListBox, entries: &Rc<RefCell<Vec<Entry>>>) {
    let mut apps: Vec<AppInfo> = AppInfo::all()
        .into_iter()
        .filter(|app| app.should_show())
        .collect();
    apps.sort_by_cached_key(|app| app.name().to_lowercase());
    let unchanged = entries.borrow().iter().map(|entry| entry.app.id()).eq(apps.iter().map(|app| app.id()));
    if unchanged {
        return;
    }

    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    *entries.borrow_mut() = apps
        .iter()
        .map(|app| Entry {
            app: app.clone(),
            lowercase_name: app.name().to_lowercase(),
        })
        .collect();

    for app in &apps {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let icon = match app.icon() {
            Some(icon) => Image::from_gicon(&icon),
            None => Image::from_icon_name("application-x-executable"),
        };
        icon.set_pixel_size(24);
        row.append(&icon);
        row.append(&Label::new(Some(&app.name())));
        list.append(&row);
    }
}

fn launch(app: &AppInfo, popover: &Popover) {
    if let Err(error) = app.launch(&[], Some(&crate::app_scope::launch_context())) {
        eprintln!("failed to launch {}: {error}", app.name());
    }
    popover.popdown();
}

fn matches_query(lowercase_name: &str, lowercase_query: &str) -> bool {
    lowercase_name.contains(lowercase_query.trim())
}

#[cfg(test)]
#[path = "../tests/unit/app_menu.rs"]
mod tests;
