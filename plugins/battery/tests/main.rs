use super::{battery_name, is_battery, level, panel_icon};

#[test]
fn line_power_and_unknown_devices_are_not_batteries() {
    assert!(is_battery(2, true));
    assert!(is_battery(5, true));
    assert!(!is_battery(2, false));
    assert!(!is_battery(1, true));
    assert!(!is_battery(0, true));
}

#[test]
fn a_battery_is_named_by_model_then_vendor_then_kernel_name() {
    assert_eq!(battery_name("5B10W13930", "SMP", "BAT0"), "5B10W13930");
    assert_eq!(battery_name("", "Logitech", "hidpp_battery_0"), "Logitech");
    assert_eq!(battery_name("", "", "BAT1"), "BAT1");
}

#[test]
fn the_level_is_a_whole_percentage() {
    assert_eq!(level(57.4), "57%");
    assert_eq!(level(99.6), "100%");
}

#[test]
fn without_a_battery_the_panel_shows_the_power_profile() {
    assert_eq!(panel_icon(true, "battery-good-symbolic", "balanced"), "battery-good-symbolic");
    assert_eq!(panel_icon(false, "", "performance"), "power-profile-performance-symbolic");
    assert_eq!(panel_icon(false, "", ""), "power-profile-balanced-symbolic");
}
