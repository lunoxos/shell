use super::{Click, Layout, MenuItems, click, layout, matches_app, menu_items};
use lunox_plugin::WindowInfo;

fn window(id: u32, minimized: bool, maximized: bool, activated: bool) -> WindowInfo {
    WindowInfo { id, app_id: "app".into(), title: String::new(), minimized, maximized, activated }
}

#[test]
fn clicking_one_window_toggles_like_the_mint_window_list() {
    assert_eq!(click(&[], None), Click::Launch);
    assert_eq!(click(&[&window(1, true, false, false)], None), Click::Restore(1));
    assert_eq!(click(&[&window(1, false, false, true)], None), Click::Minimize(1));
    assert_eq!(click(&[&window(1, false, false, false)], None), Click::Activate(1));
}

#[test]
fn clicking_an_app_with_several_windows_cycles_from_the_active_one() {
    let first = window(1, false, false, true);
    let second = window(2, true, false, false);
    let third = window(3, false, false, false);
    assert_eq!(click(&[&first, &second, &third], None), Click::Restore(2));
    let first = window(1, false, false, false);
    let third = window(3, false, false, true);
    assert_eq!(click(&[&first, &second, &third], None), Click::Activate(1));
}

#[test]
fn without_an_active_window_the_last_active_one_comes_back() {
    let first = window(1, false, false, false);
    let second = window(2, true, false, false);
    assert_eq!(click(&[&first, &second], Some(2)), Click::Restore(2));
    assert_eq!(click(&[&first, &second], Some(9)), Click::Activate(1));
}

#[test]
fn the_menu_offers_only_what_applies() {
    assert_eq!(
        menu_items(&[], false, true),
        MenuItems { pin: true, ..MenuItems::default() }
    );
    assert_eq!(menu_items(&[], true, true), MenuItems { unpin: true, ..MenuItems::default() });
    assert_eq!(menu_items(&[], false, false), MenuItems::default());
    let normal = window(1, false, false, false);
    assert_eq!(
        menu_items(&[&normal], false, true),
        MenuItems { pin: true, minimize: true, maximize: true, close: true, ..MenuItems::default() }
    );
    let maximized = window(2, false, true, false);
    let minimized = window(3, true, false, false);
    assert_eq!(
        menu_items(&[&maximized, &minimized], true, true),
        MenuItems { unpin: true, minimize: true, restore: true, close: true, ..MenuItems::default() }
    );
}

#[test]
fn the_label_goes_on_the_named_side_and_the_icon_never_disappears_alone() {
    assert_eq!(layout(true, "right"), Layout { before: false, after: true, icon: true, vertical: false });
    assert_eq!(layout(true, "left"), Layout { before: true, after: false, icon: true, vertical: false });
    assert_eq!(layout(false, "top"), Layout { before: true, after: false, icon: false, vertical: true });
    assert_eq!(layout(true, "bottom"), Layout { before: false, after: true, icon: true, vertical: true });
    assert_eq!(layout(false, "none"), Layout { before: false, after: false, icon: true, vertical: false });
}

#[test]
fn a_window_finds_its_desktop_file_by_class_or_id() {
    assert!(matches_app("Firefox", Some("firefox"), None));
    assert!(matches_app("nautilus", None, Some("org.gnome.Nautilus.desktop")));
    assert!(matches_app("org.gnome.Nautilus", None, Some("org.gnome.Nautilus.desktop")));
    assert!(!matches_app("files", Some("nemo"), Some("nemo.desktop")));
}
