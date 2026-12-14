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

    #[cfg(test)]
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

const COMPILED_SCHEMAS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gschemas.compiled"));

fn schema_dir_from(compiled: &'static [u8], name: &str) -> Result<std::path::PathBuf, String> {
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .ok_or("XDG_RUNTIME_DIR is not set")?;
    let hash = compiled
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
    let dir = std::path::Path::new(&runtime_dir).join(format!("{name}-schemas-{hash:016x}"));
    let file = dir.join("gschemas.compiled");
    if std::fs::read(&file).ok().as_deref() == Some(compiled) {
        return Ok(dir);
    }
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let partial = dir.join(format!("gschemas.compiled.{}", std::process::id()));
    std::fs::write(&partial, compiled).map_err(|error| error.to_string())?;
    std::fs::rename(&partial, &file).map_err(|error| error.to_string())?;
    Ok(dir)
}

fn load_schema(
    parent: Option<&SettingsSchemaSource>,
) -> Result<gio::SettingsSchema, Box<dyn Error>> {
    let compiled = schema_dir_from(COMPILED_SCHEMAS, "lushell")
        .ok()
        .and_then(|dir| SettingsSchemaSource::from_directory(&dir, parent, false).ok());
    let schema = compiled
        .and_then(|source| source.lookup(SCHEMA_ID, true))
        .or_else(|| parent.and_then(|source| source.lookup(SCHEMA_ID, true)))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("GSettings schema {SCHEMA_ID} was not compiled"),
            )
        })?;
    Ok(schema)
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
