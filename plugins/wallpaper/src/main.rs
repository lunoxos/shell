mod settings;

use lunox_plugin::{Event, Shell, scoped};
use settings::{Settings, WallpaperMode};

pub fn content_fit(mode: WallpaperMode) -> &'static str {
    match mode {
        WallpaperMode::Center => "scale-down",
        WallpaperMode::Fill => "cover",
        WallpaperMode::Fit => "contain",
        WallpaperMode::Stretch => "fill",
    }
}

fn apply(settings: &Settings, scope: &str) {
    let (file, mode) = settings.for_monitor(scope);
    let picture = scoped("picture", scope);
    Shell.set(&picture, "paintable", file);
    Shell.set(&picture, "content-fit", content_fit(mode));
}

fn main() {
    let mut settings = Settings::default();
    let mut scopes: Vec<String> = Vec::new();
    lunox_plugin::run(move |event| match event {
        Event::ScopeAdded { scope } => {
            apply(&settings, &scope);
            scopes.push(scope);
        }
        Event::ScopeRemoved { scope } => scopes.retain(|known| *known != scope),
        Event::Setting { key, value } => {
            if let Some(value) = lunox_plugin::variant(&value)
                && settings.apply(&key, &value)
            {
                for scope in &scopes {
                    apply(&settings, scope);
                }
            }
        }
        _ => {}
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
