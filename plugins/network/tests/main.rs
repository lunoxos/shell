use super::{device_on, panel_icon, physical};

#[test]
fn only_real_hardware_is_listed() {
    assert!(physical(1));
    assert!(physical(2));
    assert!(physical(8));
    assert!(!physical(13));
    assert!(!physical(14));
    assert!(!physical(29));
}

#[test]
fn wifi_follows_the_radio_and_other_devices_their_connection() {
    assert!(device_on(2, 30, true));
    assert!(!device_on(2, 100, false));
    assert!(device_on(1, 100, false));
    assert!(device_on(1, 40, false));
    assert!(!device_on(1, 30, true));
    assert!(!device_on(1, 20, true));
}

#[test]
fn the_panel_icon_shows_how_the_computer_is_online() {
    assert_eq!(panel_icon(20, ""), "network-offline-symbolic");
    assert_eq!(panel_icon(70, "802-3-ethernet"), "network-wired-symbolic");
    assert_eq!(panel_icon(70, "802-11-wireless"), "network-wireless-signal-excellent-symbolic");
    assert_eq!(panel_icon(60, "gsm"), "network-cellular-signal-excellent-symbolic");
}
