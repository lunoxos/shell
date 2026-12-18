pub mod app_scope;
pub mod isolator;
pub mod notifications;
#[path = "../plugins/api/src/protocol.rs"]
pub mod plugin_protocol;
pub mod plugins;
pub mod polkit;
pub mod tray;
pub mod source_picker;
pub mod wayland;
pub mod windows;

use gtk4::{Application, gio::ApplicationFlags, glib, prelude::*};
use std::error::Error;

fn start_polkit_process() {
    let argv = match std::env::current_exe() {
        Ok(program) => vec![program.into_os_string(), "--polkit".into()],
        Err(error) => {
            eprintln!("lushell: cannot find its own program to start the password dialog: {error}");
            return;
        }
    };
    let process = isolator::Isolated::new("polkit", argv, Vec::new(), |_, _| {}, |_| {});
    let started = process.clone();
    glib::idle_add_local_once(move || started.start());
    std::mem::forget(process);
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let app = Application::builder()
        .application_id("org.lunox.Lushell")
        .build();

    app.connect_activate(|app| {
        std::mem::forget(app.hold());
        start_polkit_process();
        plugins::start(app);
    });

    app.run();
    Ok(())
}

pub fn run_polkit() -> Result<(), Box<dyn Error>> {
    let app = Application::builder()
        .application_id("org.lunox.Lushell.Polkit")
        .flags(ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(|app| {
        std::mem::forget(app.hold());
        if let Err(error) = polkit::start(app) {
            eprintln!("failed to start the Lushell password dialog: {error}");
            app.quit();
        }
    });

    app.run_with_args(&[] as &[&str]);
    Ok(())
}
