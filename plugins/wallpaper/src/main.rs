mod settings;

use lunox_plugin::{Event, Shell, scoped};
use settings::{ShellSettings, WallpaperMode};
use std::{cell::RefCell, rc::Rc};

const KEYS: [&str; 4] = [
    "wallpaper-file",
    "wallpaper-mode",
    "monitor-wallpapers",
    "monitor-wallpaper-modes",
];

pub fn content_fit(mode: WallpaperMode) -> &'static str {
    match mode {
        WallpaperMode::Center => "scale-down",
        WallpaperMode::Fill => "cover",
        WallpaperMode::Fit => "contain",
        WallpaperMode::Stretch => "fill",
    }
}

fn apply(settings: &ShellSettings, scope: &str) {
    let (file, mode) = settings.wallpaper_for_monitor(Some(scope)).unwrap_or_else(|error| {
        eprintln!("lunox-wallpaper: {error}; using fill for {scope}");
        (settings.wallpaper_file(), WallpaperMode::Fill)
    });
    let picture = scoped("picture", scope);
    Shell.set(&picture, "paintable", file);
    Shell.set(&picture, "content-fit", content_fit(mode));
}

fn main() {
    let settings = match ShellSettings::new() {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("lunox-wallpaper: {error}");
            std::process::exit(1);
        }
    };
    let scopes: Rc<RefCell<Vec<String>>> = Rc::default();
    for key in KEYS {
        let settings_for_change = settings.clone();
        let scopes = scopes.clone();
        settings.connect_changed(key, move |_| {
            for scope in scopes.borrow().iter() {
                apply(&settings_for_change, scope);
            }
        });
    }

    lunox_plugin::run(move |event| match event {
        Event::ScopeAdded { scope } => {
            apply(&settings, &scope);
            scopes.borrow_mut().push(scope);
        }
        Event::ScopeRemoved { scope } => scopes.borrow_mut().retain(|known| *known != scope),
        _ => {}
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
