use super::{Settings, WallpaperMode, resolve_wallpaper_for_monitor};
use lunox_plugin::glib::Variant;
use std::collections::HashMap;

#[test]
fn resolves_per_monitor_wallpapers_with_global_fallback() {
    let mut files = HashMap::new();
    files.insert("DP-1".to_string(), "/tmp/dp1.png".to_string());
    files.insert("HDMI-A-1".to_string(), "".to_string());

    let mut modes = HashMap::new();
    modes.insert("DP-1".to_string(), "fit".to_string());
    modes.insert("HDMI-A-1".to_string(), "bogus".to_string());

    assert_eq!(
        resolve_wallpaper_for_monitor(
            "/tmp/default.png",
            WallpaperMode::Fill,
            &files,
            &modes,
            Some("DP-1"),
        ),
        ("/tmp/dp1.png".to_string(), WallpaperMode::Fit)
    );
    assert_eq!(
        resolve_wallpaper_for_monitor(
            "/tmp/default.png",
            WallpaperMode::Fill,
            &files,
            &modes,
            Some("HDMI-A-1"),
        ),
        ("/tmp/default.png".to_string(), WallpaperMode::Fill)
    );
    assert_eq!(
        resolve_wallpaper_for_monitor(
            "/tmp/default.png",
            WallpaperMode::Stretch,
            &files,
            &modes,
            None,
        ),
        ("/tmp/default.png".to_string(), WallpaperMode::Stretch)
    );
}

#[test]
fn every_wallpaper_mode_parses_and_unknown_modes_are_errors() {
    for (text, mode) in [
        ("center", WallpaperMode::Center),
        ("fill", WallpaperMode::Fill),
        ("fit", WallpaperMode::Fit),
        ("stretch", WallpaperMode::Stretch),
    ] {
        assert_eq!(WallpaperMode::parse(text).unwrap(), mode);
    }

    for invalid in ["", "Centre", "fill ", "tile", "bogus"] {
        assert!(
            WallpaperMode::parse(invalid).is_err(),
            "{invalid:?} should not parse as a wallpaper mode"
        );
    }
}

#[test]
fn settings_sent_by_the_shell_pick_the_image_for_each_monitor() {
    let mut settings = Settings::default();
    let parse = |text: &str| Variant::parse(None, text).unwrap();
    assert!(settings.apply("wallpaper-file", &parse("'/tmp/global.jpg'")));
    assert!(settings.apply("wallpaper-mode", &parse("'center'")));
    assert!(settings.apply("monitor-wallpapers", &parse("{'DP-2': '/tmp/external.png'}")));
    assert!(settings.apply("monitor-wallpaper-modes", &parse("{'DP-2': 'stretch'}")));
    assert!(!settings.apply("scroll-fade", &parse("true")));
    assert_eq!(settings.for_monitor("DP-2"), ("/tmp/external.png".to_string(), WallpaperMode::Stretch));
    assert_eq!(settings.for_monitor("eDP-1"), ("/tmp/global.jpg".to_string(), WallpaperMode::Center));
    assert!(settings.apply("wallpaper-mode", &parse("'tile'")));
    assert_eq!(settings.mode, WallpaperMode::Center);
}
