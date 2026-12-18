use super::{find_icon, item_address, largest_pixmap};

#[test]
fn an_item_registers_by_bus_name_or_by_object_path() {
    assert_eq!(
        item_address("org.kde.StatusNotifierItem-1201-1", ":1.40"),
        ("org.kde.StatusNotifierItem-1201-1".to_string(), "/StatusNotifierItem".to_string())
    );
    assert_eq!(
        item_address("/org/ayatana/NotificationItem/steam", ":1.52"),
        (":1.52".to_string(), "/org/ayatana/NotificationItem/steam".to_string())
    );
}

#[test]
fn the_biggest_well_formed_pixmap_is_used() {
    let pixmaps = vec![(16, 16, vec![0; 16 * 16 * 4]), (32, 32, vec![0; 32 * 32 * 4]), (64, 64, vec![0; 12])];
    assert_eq!(largest_pixmap(&pixmaps).map(|pixmap| pixmap.0), Some(32));
    assert_eq!(largest_pixmap(&[]), None);
}

#[test]
fn an_icon_name_is_found_inside_the_items_own_theme_folder() {
    let root = std::env::temp_dir().join(format!("lunox-tray-test-{}", std::process::id()));
    let folder = root.join("hicolor").join("48x48").join("apps");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("steam_tray_mono.png"), b"").unwrap();
    assert_eq!(find_icon(&root, "steam_tray_mono", 5), Some(folder.join("steam_tray_mono.png")));
    assert_eq!(find_icon(&root, "missing", 5), None);
    std::fs::remove_dir_all(root).unwrap();
}
