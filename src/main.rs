mod app_menu;
mod clock;
mod settings;
mod switcher;
mod taskbar;
mod wallpaper;
mod workspaces;

use gtk4::{Application, prelude::*};
use settings::ShellSettings;
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let settings = ShellSettings::new()?;
    let app = Application::builder()
        .application_id("org.lunox.Lushell")
        .build();

    app.connect_activate(move |app| {
        if let Err(error) = wallpaper::start(app, &settings) {
            eprintln!("failed to start Lushell: {error}");
            app.quit();
            return;
        }
        if let Err(error) = taskbar::start(app) {
            eprintln!("failed to start Lushell taskbar: {error}");
        }
        if let Err(error) = switcher::start(app) {
            eprintln!("failed to start Lushell window switcher: {error}");
        }
    });

    app.run();
    Ok(())
}
