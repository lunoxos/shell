pub mod app_menu;
pub mod app_scope;
pub mod clock;
pub mod osd;
pub mod polkit;
pub mod settings;
pub mod source_picker;
pub mod switcher;
pub mod taskbar;
pub mod ui;
pub mod wallpaper;
pub mod wayland;
pub mod workspaces;

use gtk4::{Application, prelude::*};
use settings::ShellSettings;
use std::error::Error;

pub fn run() -> Result<(), Box<dyn Error>> {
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
        if let Err(error) = polkit::start(app) {
            eprintln!("failed to start the Lushell password dialog: {error}");
        }
    });

    app.run();
    Ok(())
}
