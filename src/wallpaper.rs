use crate::settings::{ShellSettings, WallpaperMode};
use gtk4::{
    Application, ApplicationWindow, ContentFit, CssProvider, Picture,
    STYLE_PROVIDER_PRIORITY_APPLICATION, gdk, gio, prelude::*,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::{cell::RefCell, error::Error, io, rc::Rc};

struct MonitorWallpaper {
    monitor: gdk::Monitor,
    window: ApplicationWindow,
    picture: Picture,
}

pub fn start(app: &Application, settings: &ShellSettings) -> Result<(), Box<dyn Error>> {
    if !gtk4_layer_shell::is_supported() {
        return Err(io::Error::other(
            "wallpaper requires a Wayland compositor with layer-shell support",
        )
        .into());
    }

    let Some(display) = gdk::Display::default() else {
        return Err(io::Error::other("wallpaper requires a default GDK display").into());
    };

    install_css(&display);

    let monitors = display.monitors();
    let active: Rc<RefCell<Vec<MonitorWallpaper>>> = Rc::new(RefCell::new(Vec::new()));
    sync_monitors(app, &monitors, &active, settings);

    let app_for_monitors = app.clone();
    let active_for_monitors = active.clone();
    let settings_for_monitors = settings.clone();
    monitors.connect_items_changed(move |model, _, _, _| {
        sync_monitors(
            &app_for_monitors,
            model,
            &active_for_monitors,
            &settings_for_monitors,
        );
    });

    for key in [
        "wallpaper-file",
        "wallpaper-mode",
        "monitor-wallpapers",
        "monitor-wallpaper-modes",
    ] {
        let active_for_settings = active.clone();
        settings.connect_changed(key, move |gio_settings| {
            let shell_settings = ShellSettings::from_gio(gio_settings.clone());
            for entry in active_for_settings.borrow().iter() {
                let connector = entry.monitor.connector();
                if let Err(error) =
                    apply_wallpaper_for_monitor(&entry.picture, &shell_settings, connector.as_deref())
                {
                    eprintln!(
                        "failed to apply wallpaper settings for {:?}: {error}",
                        connector
                    );
                }
            }
        });
    }

    Ok(())
}

fn install_css(display: &gdk::Display) {
    let style = CssProvider::new();
    style.load_from_data(
        "window.lushell-wallpaper, window.lushell-wallpaper picture { background-color: transparent; }",
    );
    gtk4::style_context_add_provider_for_display(
        display,
        &style,
        STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

fn sync_monitors(
    app: &Application,
    model: &gio::ListModel,
    active: &Rc<RefCell<Vec<MonitorWallpaper>>>,
    settings: &ShellSettings,
) {
    let mut current_monitors = Vec::new();
    for idx in 0..model.n_items() {
        if let Some(monitor) = model.item(idx).and_downcast::<gdk::Monitor>() {
            current_monitors.push(monitor);
        }
    }

    let mut entries = active.borrow_mut();
    entries.retain(|entry| {
        let still_present = current_monitors.iter().any(|m| m == &entry.monitor);
        if !still_present {
            entry.window.close();
        }
        still_present
    });

    for monitor in current_monitors {
        if entries.iter().any(|entry| entry.monitor == monitor) {
            continue;
        }
        match create_monitor_wallpaper(app, &monitor, settings) {
            Ok(entry) => entries.push(entry),
            Err(error) => eprintln!(
                "failed to create wallpaper window for {:?}: {error}",
                monitor.connector()
            ),
        }
    }
}

fn create_monitor_wallpaper(
    app: &Application,
    monitor: &gdk::Monitor,
    settings: &ShellSettings,
) -> Result<MonitorWallpaper, Box<dyn Error>> {
    let picture = Picture::new();
    picture.set_can_shrink(true);
    picture.set_hexpand(true);
    picture.set_vexpand(true);
    let connector = monitor.connector();
    apply_wallpaper_for_monitor(&picture, settings, connector.as_deref())?;

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Lushell Wallpaper")
        .decorated(false)
        .child(&picture)
        .build();
    window.add_css_class("lushell-wallpaper");

    window.init_layer_shell();
    window.set_monitor(Some(monitor));
    window.set_layer(Layer::Background);
    window.set_exclusive_zone(-1);
    window.set_namespace(Some("lushell-wallpaper"));
    window.set_keyboard_mode(KeyboardMode::None);
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        window.set_anchor(edge, true);
    }
    window.present();

    let picture_for_notify = picture.clone();
    let settings_for_notify = settings.clone();
    monitor.connect_connector_notify(move |monitor| {
        let connector = monitor.connector();
        if let Err(error) = apply_wallpaper_for_monitor(
            &picture_for_notify,
            &settings_for_notify,
            connector.as_deref(),
        ) {
            eprintln!(
                "failed to update wallpaper after connector change {:?}: {error}",
                connector
            );
        }
    });

    Ok(MonitorWallpaper {
        monitor: monitor.clone(),
        window,
        picture,
    })
}

fn apply_wallpaper_for_monitor(
    picture: &Picture,
    settings: &ShellSettings,
    connector: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    let (file, mode) = settings.wallpaper_for_monitor(connector)?;
    apply_wallpaper_values(picture, &file, mode)
}

fn apply_wallpaper_values(
    picture: &Picture,
    file: &str,
    mode: WallpaperMode,
) -> Result<(), Box<dyn Error>> {
    if file.is_empty() {
        picture.set_paintable(None::<&gdk::Texture>);
    } else {
        let texture = gdk::Texture::from_filename(file)?;
        picture.set_paintable(Some(&texture));
    }
    picture.set_content_fit(content_fit(mode));

    Ok(())
}

fn content_fit(mode: WallpaperMode) -> ContentFit {
    match mode {
        WallpaperMode::Center => ContentFit::ScaleDown,
        WallpaperMode::Fill => ContentFit::Cover,
        WallpaperMode::Fit => ContentFit::Contain,
        WallpaperMode::Stretch => ContentFit::Fill,
    }
}
