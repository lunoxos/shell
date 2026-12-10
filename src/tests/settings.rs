use super::{ShellSettings, WallpaperMode, load_schema, resolve_wallpaper_for_monitor};
use gio::{Settings, glib::prelude::ToVariant, prelude::SettingsExt};
use std::collections::HashMap;

fn memory_shell_settings() -> ShellSettings {
    let backend = gio::functions::memory_settings_backend_new();
    let schema = load_schema(None).unwrap();
    ShellSettings::from_gio(Settings::new_full(&schema, Some(&backend), None))
}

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
fn reads_and_updates_per_monitor_gsettings_maps() {
    let settings = memory_shell_settings();
    settings
        .settings
        .set_string("wallpaper-file", "/tmp/global.jpg")
        .unwrap();
    settings
        .settings
        .set_string("wallpaper-mode", "center")
        .unwrap();

    let mut files = HashMap::new();
    files.insert("eDP-1".to_string(), "/tmp/laptop.jpg".to_string());
    files.insert("DP-2".to_string(), "/tmp/external.png".to_string());
    settings
        .settings
        .set_value("monitor-wallpapers", &files.to_variant())
        .unwrap();

    let mut modes = HashMap::new();
    modes.insert("DP-2".to_string(), "stretch".to_string());
    settings
        .settings
        .set_value("monitor-wallpaper-modes", &modes.to_variant())
        .unwrap();

    assert_eq!(
        settings.wallpaper_for_monitor(Some("eDP-1")).unwrap(),
        ("/tmp/laptop.jpg".to_string(), WallpaperMode::Center)
    );
    assert_eq!(
        settings.wallpaper_for_monitor(Some("DP-2")).unwrap(),
        ("/tmp/external.png".to_string(), WallpaperMode::Stretch)
    );
    assert_eq!(
        settings.wallpaper_for_monitor(Some("DP-3")).unwrap(),
        ("/tmp/global.jpg".to_string(), WallpaperMode::Center)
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
fn gsettings_wallpaper_values_round_trip_and_report_unknown_modes() {
    let settings = memory_shell_settings();

    for mode in ["center", "fill", "fit", "stretch"] {
        settings
            .settings
            .set_string("wallpaper-mode", mode)
            .unwrap();
        assert_eq!(
            settings.wallpaper_mode().unwrap(),
            WallpaperMode::parse(mode).unwrap()
        );
    }

    settings
        .settings
        .set_string("wallpaper-mode", "center")
        .unwrap();

    for file in ["", "/tmp/wallpaper.png", "/nonexistent/wallpaper.jpg"] {
        settings.settings.set_string("wallpaper-file", file).unwrap();
        assert_eq!(settings.wallpaper_file(), file);
        assert_eq!(
            settings.wallpaper_for_monitor(Some("DP-9")).unwrap(),
            (file.to_string(), WallpaperMode::Center)
        );
    }
}
