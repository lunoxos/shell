use gtk4::{Application, ApplicationWindow, Label, prelude::*};

fn main() {
    let app = Application::builder()
        .application_id("org.lunox.Lushell")
        .build();

    app.connect_activate(|app| {
        let window = ApplicationWindow::builder()
            .application(app)
            .title("Lushell")
            .default_width(800)
            .default_height(600)
            .child(&Label::new(Some("Lushell is running")))
            .build();

        window.present();
    });

    app.run();
}
