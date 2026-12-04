use gio::{prelude::SettingsExt, Settings, SettingsSchemaSource};
use std::{error::Error, io};

const SCHEMA_ID: &str = "org.lunox.lushell";

#[derive(Clone, Copy)]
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

pub struct ShellSettings {
    settings: Settings,
}

impl ShellSettings {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let parent = SettingsSchemaSource::default();
        let source = SettingsSchemaSource::from_directory(
            env!("LUSHELL_SCHEMA_DIR"),
            parent.as_ref(),
            false,
        )?;
        let schema = source.lookup(SCHEMA_ID, true).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("GSettings schema {SCHEMA_ID} was not compiled"),
            )
        })?;

        Ok(Self {
            settings: Settings::new_full(&schema, None::<&gio::SettingsBackend>, None),
        })
    }

    pub fn wallpaper_file(&self) -> String {
        self.settings.string("wallpaper-file").to_string()
    }

    pub fn wallpaper_mode(&self) -> Result<WallpaperMode, io::Error> {
        WallpaperMode::parse(self.settings.string("wallpaper-mode").as_str())
    }

    pub fn connect_changed<F>(&self, key: &str, callback: F)
    where
        F: Fn(&Settings) + 'static,
    {
        self.settings
            .connect_changed(Some(key), move |settings, _| callback(settings));
    }
}
