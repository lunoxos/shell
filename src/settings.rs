use gio::{Settings, SettingsSchemaSource, prelude::SettingsExt};
use std::{collections::HashMap, error::Error, io};

const SCHEMA_ID: &str = "org.lunox.lushell";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallpaperMode {
    Center,
    Fill,
    Fit,
    Stretch,
}

impl WallpaperMode {
    pub fn parse(value: &str) -> Result<Self, io::Error> {
        match value {
            "center" => Ok(Self::Center),
            "fill" => Ok(Self::Fill),
            "fit" => Ok(Self::Fit),
            "stretch" => Ok(Self::Stretch),
            mode => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unsupported wallpaper mode: {mode}"),
            )),
        }
    }
}

#[derive(Clone)]
pub struct ShellSettings {
    settings: Settings,
}

impl ShellSettings {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let schema = load_schema(SettingsSchemaSource::default().as_ref())?;

        Ok(Self {
            settings: Settings::new_full(&schema, None::<&gio::SettingsBackend>, None),
        })
    }

    pub fn from_gio(settings: Settings) -> Self {
        Self { settings }
    }

    pub fn wallpaper_file(&self) -> String {
        self.settings.string("wallpaper-file").to_string()
    }

    pub fn wallpaper_mode(&self) -> Result<WallpaperMode, io::Error> {
        WallpaperMode::parse(self.settings.string("wallpaper-mode").as_str())
    }

    pub fn monitor_wallpapers(&self) -> HashMap<String, String> {
        self.settings
            .value("monitor-wallpapers")
            .get::<HashMap<String, String>>()
            .unwrap_or_default()
    }

    pub fn monitor_wallpaper_modes(&self) -> HashMap<String, String> {
        self.settings
            .value("monitor-wallpaper-modes")
            .get::<HashMap<String, String>>()
            .unwrap_or_default()
    }

    pub fn wallpaper_for_monitor(
        &self,
        connector: Option<&str>,
    ) -> Result<(String, WallpaperMode), io::Error> {
        let default_file = self.wallpaper_file();
        let default_mode = self.wallpaper_mode()?;
        let per_monitor_files = self.monitor_wallpapers();
        let per_monitor_modes = self.monitor_wallpaper_modes();
        Ok(resolve_wallpaper_for_monitor(
            &default_file,
            default_mode,
            &per_monitor_files,
            &per_monitor_modes,
            connector,
        ))
    }

    pub fn connect_changed<F>(&self, key: &str, callback: F)
    where
        F: Fn(&Settings) + 'static,
    {
        self.settings
            .connect_changed(Some(key), move |settings, _| callback(settings));
    }
}

fn load_schema(
    parent: Option<&SettingsSchemaSource>,
) -> Result<gio::SettingsSchema, Box<dyn Error>> {
    let source =
        SettingsSchemaSource::from_directory(env!("LUSHELL_SCHEMA_DIR"), parent, false)?;
    Ok(source.lookup(SCHEMA_ID, true).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("GSettings schema {SCHEMA_ID} was not compiled"),
        )
    })?)
}

/// Resolve the wallpaper file and fit mode for `connector`, falling back to global defaults.
pub fn resolve_wallpaper_for_monitor(
    default_file: &str,
    default_mode: WallpaperMode,
    per_monitor_files: &HashMap<String, String>,
    per_monitor_modes: &HashMap<String, String>,
    connector: Option<&str>,
) -> (String, WallpaperMode) {
    let Some(name) = connector.filter(|name| !name.is_empty()) else {
        return (default_file.to_string(), default_mode);
    };

    let file = per_monitor_files
        .get(name)
        .filter(|path| !path.is_empty())
        .cloned()
        .unwrap_or_else(|| default_file.to_string());
    let mode = per_monitor_modes
        .get(name)
        .and_then(|value| WallpaperMode::parse(value).ok())
        .unwrap_or(default_mode);
    (file, mode)
}

#[cfg(test)]
mod tests {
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
}
