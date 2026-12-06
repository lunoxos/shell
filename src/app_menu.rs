use gtk4::{
    ArrowType, Box as GtkBox, Image, Label, ListBox, MenuButton, Orientation, Popover, PolicyType,
    ScrolledWindow, SearchEntry,
    gio::{self, AppInfo},
    prelude::*,
};
use std::{cell::RefCell, rc::Rc};

const MENU_WIDTH: i32 = 340;
const MENU_HEIGHT: i32 = 420;

struct Entry {
    app: AppInfo,
    lowercase_name: String,
}

/// The "Menu" button: a popover listing the installed applications, with search.
pub fn build() -> MenuButton {
    let entries: Rc<RefCell<Vec<Entry>>> = Rc::default();
    let query: Rc<RefCell<String>> = Rc::default();

    let search = SearchEntry::new();
    search.set_placeholder_text(Some("Search applications"));
    let list = ListBox::new();
    let scroller = ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(PolicyType::Never)
        .min_content_width(MENU_WIDTH)
        .min_content_height(MENU_HEIGHT)
        .build();
    let content = GtkBox::new(Orientation::Vertical, 6);
    content.set_margin_top(6);
    content.set_margin_bottom(6);
    content.set_margin_start(6);
    content.set_margin_end(6);
    content.append(&search);
    content.append(&scroller);

    let popover = Popover::new();
    popover.set_child(Some(&content));
    popover.set_has_arrow(false);

    // Rows are in the same order as `entries`, so a row's index finds its application.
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
    // Enter launches the first match.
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
    // The search entry consumes Escape, so close the menu from its own signal.
    search.connect_stop_search({
        let popover = popover.clone();
        move |_| popover.popdown()
    });
    // Re-read the installed applications every time the menu opens, so it is never stale.
    popover.connect_show({
        let search = search.clone();
        move |_| {
            search.set_text("");
            fill(&list, &entries);
            search.grab_focus();
        }
    });

    MenuButton::builder()
        .label("Menu")
        .popover(&popover)
        .direction(ArrowType::Up)
        .build()
}

fn fill(list: &ListBox, entries: &Rc<RefCell<Vec<Entry>>>) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    let mut apps: Vec<AppInfo> = AppInfo::all()
        .into_iter()
        .filter(|app| app.should_show())
        .collect();
    apps.sort_by_cached_key(|app| app.name().to_lowercase());

    // Store the entries first: the list's filter looks them up as each row is added.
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
    if let Err(error) = app.launch(&[], None::<&gio::AppLaunchContext>) {
        eprintln!("failed to launch {}: {error}", app.name());
    }
    popover.popdown();
}

fn matches_query(lowercase_name: &str, lowercase_query: &str) -> bool {
    lowercase_name.contains(lowercase_query.trim())
}

#[cfg(test)]
mod tests {
    use super::matches_query;

    #[test]
    fn empty_query_matches_everything() {
        assert!(matches_query("files", ""));
        assert!(matches_query("files", "  "));
    }

    #[test]
    fn query_matches_anywhere_in_the_name() {
        assert!(matches_query("text editor", "edit"));
        assert!(!matches_query("text editor", "term"));
    }
}
