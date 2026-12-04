use crate::settings::{ShellSettings, WallpaperMode};
use gtk4::{
    Application, ApplicationWindow, ContentFit, CssProvider, Picture, STYLE_PROVIDER_PRIORITY_APPLICATION,
    gdk, prelude::*,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::{error::Error, io};

pub fn start(
    app: &Application,
    settings: &ShellSettings,
) -> Result<(), Box<dyn Error>> {
    if !gtk4_layer_shell::is_supported() {
        return Err(io::Error::other(
            "wallpaper requires a Wayland compositor with layer-shell support",
        )
        .into());
    }

    let picture = Picture::new();
    picture.set_can_shrink(true);
    picture.set_hexpand(true);
    picture.set_vexpand(true);
    apply_wallpaper(&picture, settings)?;

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Lushell Wallpaper")
        .decorated(false)
        .child(&picture)
        .build();

    let style = CssProvider::new();
    style.load_from_data(
        "window.lushell-wallpaper, window.lushell-wallpaper picture { background-color: transparent; }",
    );
    gtk4::style_context_add_provider_for_display(
        &gtk4::prelude::WidgetExt::display(&window),
        &style,
        STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    window.add_css_class("lushell-wallpaper");

    window.init_layer_shell();
    window.set_layer(Layer::Background);
    window.set_exclusive_zone(-1);
    window.set_namespace(Some("lushell-wallpaper"));
    window.set_keyboard_mode(KeyboardMode::None);
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        window.set_anchor(edge, true);
    }
    window.present();

    for key in ["wallpaper-file", "wallpaper-mode"] {
        let picture = picture.clone();
        settings.connect_changed(key, move |settings| {
            if let Err(error) = apply_wallpaper_settings(&picture, settings) {
                eprintln!("failed to apply wallpaper settings: {error}");
            }
        });
    }

    Ok(())
}

fn apply_wallpaper(
    picture: &Picture,
    settings: &ShellSettings,
) -> Result<(), Box<dyn Error>> {
    apply_wallpaper_values(
        picture,
        &settings.wallpaper_file(),
        settings.wallpaper_mode()?,
    )
}

fn apply_wallpaper_settings(
    picture: &Picture,
    settings: &gio::Settings,
) -> Result<(), Box<dyn Error>> {
    let file = settings.string("wallpaper-file").to_string();
    let mode = WallpaperMode::parse(settings.string("wallpaper-mode").as_str())?;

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
