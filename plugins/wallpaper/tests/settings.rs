use super::{Settings, WallpaperMode, resolve_wallpaper_for_monitor};
use lunox_plugin::glib::Variant;
use std::collections::HashMap;

#[test]
fn resolves_per_monitor_wallpapers_with_global_fallback() {
    let mut files = HashMap::new();
    files.insert("DP-1".to_string(), "/tmp/dp1.png".to_string());
    files.insert("HDMI-A-1".to_string(), "".to_string());

    let mut modes = HashMap::new();
    modes.insert("DP-1".to_string(), "scaled".to_string());
    modes.insert("HDMI-A-1".to_string(), "bogus".to_string());

    assert_eq!(
        resolve_wallpaper_for_monitor(
            "/tmp/default.png",
            WallpaperMode::Zoom,
            &files,
            &modes,
            Some("DP-1"),
        ),
        ("/tmp/dp1.png".to_string(), WallpaperMode::Scaled)
    );
    assert_eq!(
        resolve_wallpaper_for_monitor(
            "/tmp/default.png",
            WallpaperMode::Zoom,
            &files,
            &modes,
            Some("HDMI-A-1"),
        ),
        ("/tmp/default.png".to_string(), WallpaperMode::Zoom)
    );
    assert_eq!(
        resolve_wallpaper_for_monitor(
            "/tmp/default.png",
            WallpaperMode::Stretched,
            &files,
            &modes,
            None,
        ),
        ("/tmp/default.png".to_string(), WallpaperMode::Stretched)
    );
}

#[test]
fn every_wallpaper_mode_parses_and_unknown_modes_are_errors() {
    for (text, mode) in [
        ("zoom", WallpaperMode::Zoom),
        ("spanned", WallpaperMode::Spanned),
        ("stretched", WallpaperMode::Stretched),
        ("scaled", WallpaperMode::Scaled),
        ("centered", WallpaperMode::Centered),
        ("mosaic", WallpaperMode::Mosaic),
        ("none", WallpaperMode::None),
    ] {
        assert_eq!(WallpaperMode::parse(text).unwrap(), mode);
    }

    for invalid in ["", "Zoom", "zoom ", "center", "fill", "fit", "stretch", "tile", "bogus"] {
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
    assert!(settings.apply("wallpaper-mode", &parse("'centered'")));
    assert!(settings.apply("monitor-wallpapers", &parse("{'DP-2': '/tmp/external.png'}")));
    assert!(settings.apply("monitor-wallpaper-modes", &parse("{'DP-2': 'stretched'}")));
    assert!(!settings.apply("scroll-fade", &parse("true")));
    assert_eq!(settings.for_monitor("DP-2", None), ("/tmp/external.png".to_string(), WallpaperMode::Stretched));
    assert_eq!(settings.for_monitor("eDP-1", None), ("/tmp/global.jpg".to_string(), WallpaperMode::Centered));
    assert_eq!(settings.for_monitor("eDP-1", Some("/tmp/slide.png")).0, "/tmp/slide.png");
    assert_eq!(settings.for_monitor("DP-2", Some("/tmp/slide.png")).0, "/tmp/external.png");
    assert!(settings.apply("wallpaper-mode", &parse("'tile'")));
    assert_eq!(settings.mode, WallpaperMode::Centered);
}

#[test]
fn slideshow_settings_are_read_and_the_delay_is_at_least_a_minute() {
    let mut settings = Settings::default();
    let parse = |text: &str| Variant::parse(None, text).unwrap();
    assert_eq!(settings.delay, 15);
    assert!(settings.apply("slideshow", &parse("true")));
    assert!(settings.apply("slideshow-folder", &parse("'/usr/share/backgrounds/f41'")));
    assert!(settings.apply("slideshow-delay", &parse("30")));
    assert!(settings.apply("slideshow-random", &parse("true")));
    assert!(settings.slideshow && settings.random);
    assert_eq!(settings.folder, "/usr/share/backgrounds/f41");
    assert_eq!(settings.delay, 30);
    assert!(settings.apply("slideshow-delay", &parse("0")));
    assert_eq!(settings.delay, 1);
}
