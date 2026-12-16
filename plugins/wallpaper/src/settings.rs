use lunox_plugin::glib::Variant;
use std::{collections::HashMap, io};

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub file: String,
    pub mode: WallpaperMode,
    pub files: HashMap<String, String>,
    pub modes: HashMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { file: String::new(), mode: WallpaperMode::Fill, files: HashMap::new(), modes: HashMap::new() }
    }
}

impl Settings {
    pub fn apply(&mut self, key: &str, value: &Variant) -> bool {
        match key {
            "wallpaper-file" => self.file = value.str().unwrap_or_default().to_string(),
            "wallpaper-mode" => match value.str().map(WallpaperMode::parse) {
                Some(Ok(mode)) => self.mode = mode,
                _ => eprintln!("lunox-wallpaper: unsupported wallpaper mode {value}; keeping {:?}", self.mode),
            },
            "monitor-wallpapers" => self.files = value.get().unwrap_or_default(),
            "monitor-wallpaper-modes" => self.modes = value.get().unwrap_or_default(),
            _ => return false,
        }
        true
    }

    pub fn for_monitor(&self, scope: &str) -> (String, WallpaperMode) {
        resolve_wallpaper_for_monitor(&self.file, self.mode, &self.files, &self.modes, Some(scope))
    }
}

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
#[path = "../tests/settings.rs"]
mod tests;
