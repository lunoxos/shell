use super::{MenuItem, menu_items};

#[test]
fn the_window_menu_has_gtks_own_entries_and_offers_restore_when_maximized() {
    assert_eq!(
        menu_items(false),
        vec![
            Some(MenuItem::Minimize),
            Some(MenuItem::Maximize),
            Some(MenuItem::Move),
            Some(MenuItem::Resize),
            None,
            Some(MenuItem::AlwaysOnTop),
            None,
            Some(MenuItem::Close),
        ]
    );
    assert_eq!(
        menu_items(true),
        vec![
            Some(MenuItem::Restore),
            Some(MenuItem::Minimize),
            None,
            Some(MenuItem::AlwaysOnTop),
            None,
            Some(MenuItem::Close),
        ]
    );
}

#[test]
fn menu_labels_are_gtks_translated_strings_and_actions_are_lunoxs_names() {
    assert_eq!(MenuItem::Minimize.gtk_label(), "Mi_nimize");
    assert_eq!(MenuItem::Restore.gtk_label(), "_Restore");
    assert_eq!(MenuItem::Restore.action(), "toggle-maximize");
    assert_eq!(MenuItem::Close.action(), "close");
    assert_eq!(MenuItem::AlwaysOnTop.action(), "toggle-above");
}
