mod settings;
mod wallpaper;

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
        }
    });

    app.run();
    Ok(())
}
