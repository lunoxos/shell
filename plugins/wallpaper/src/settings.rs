use lunox_plugin::glib::Variant;
use std::{collections::HashMap, io};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallpaperMode {
    Zoom,
    Spanned,
    Stretched,
    Scaled,
    Centered,
    Mosaic,
    None,
}

impl WallpaperMode {
    pub fn parse(value: &str) -> Result<Self, io::Error> {
        match value {
            "zoom" => Ok(Self::Zoom),
            "spanned" => Ok(Self::Spanned),
            "stretched" => Ok(Self::Stretched),
            "scaled" => Ok(Self::Scaled),
            "centered" => Ok(Self::Centered),
            "mosaic" => Ok(Self::Mosaic),
            "none" => Ok(Self::None),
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
    pub slideshow: bool,
    pub folder: String,
    pub delay: u32,
    pub random: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            file: String::new(),
            mode: WallpaperMode::Zoom,
            files: HashMap::new(),
            modes: HashMap::new(),
            slideshow: false,
            folder: String::new(),
            delay: 15,
            random: false,
        }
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
            "slideshow" => self.slideshow = value.get().unwrap_or_default(),
            "slideshow-folder" => self.folder = value.str().unwrap_or_default().to_string(),
            "slideshow-delay" => self.delay = value.get::<i32>().map_or(15, |minutes| minutes.max(1) as u32),
            "slideshow-random" => self.random = value.get().unwrap_or_default(),
            _ => return false,
        }
        true
    }

    pub fn for_monitor(&self, scope: &str, slide: Option<&str>) -> (String, WallpaperMode) {
        resolve_wallpaper_for_monitor(slide.unwrap_or(&self.file), self.mode, &self.files, &self.modes, Some(scope))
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
