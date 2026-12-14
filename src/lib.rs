pub mod isolator;
#[path = "../plugins/api/src/protocol.rs"]
pub mod plugin_protocol;
pub mod plugins;
pub mod polkit;
pub mod source_picker;
pub mod wayland;
pub mod windows;

use gtk4::{Application, prelude::*};
use std::error::Error;

pub fn run() -> Result<(), Box<dyn Error>> {
    let app = Application::builder()
        .application_id("org.lunox.Lushell")
        .build();

    app.connect_activate(|app| {
        std::mem::forget(app.hold());
        if let Err(error) = polkit::start(app) {
            eprintln!("failed to start the Lushell password dialog: {error}");
        }
        plugins::start(app);
    });

    app.run();
    Ok(())
}
