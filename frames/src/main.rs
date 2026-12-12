mod hang;
mod menu;
mod options;
mod protocol;
mod render;
mod serve;
mod shadow;

use std::{fs::File, process::ExitCode};

use gtk::prelude::*;
use options::{Command, USAGE};

fn main() -> ExitCode {
    let command = match options::parse(std::env::args().skip(1)) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("lunox-frames: {error}");
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match command {
        Command::Help => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Command::Serve { socket } => {
            if !render::init_gtk() {
                eprintln!("lunox-frames: GTK needs a display (WAYLAND_DISPLAY or DISPLAY)");
                return ExitCode::FAILURE;
            }
            match serve::serve(&socket) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("lunox-frames: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        Command::Preview { frame, output, shadow } => {
            if !render::init_gtk() {
                eprintln!("lunox-frames: GTK needs a display (WAYLAND_DISPLAY or DISPLAY)");
                return ExitCode::FAILURE;
            }
            render::settle(render::STARTUP_SETTLE);
            let rendered = if shadow {
                render::render_shadow(frame.scale, frame.active, frame.tiled).and_then(|cropped| {
                    println!("shadow reaches left {} top {} right {} bottom {}", cropped.insets[0], cropped.insets[1], cropped.insets[2], cropped.insets[3]);
                    let stride = cropped.width_px * 4;
                    gtk::cairo::ImageSurface::create_for_data(
                        cropped.pixels,
                        gtk::cairo::Format::ARgb32,
                        cropped.width_px,
                        cropped.height_px,
                        stride,
                    )
                    .map_err(|error| error.to_string())
                })
            } else {
                render::render_titlebar(&frame, render::STARTUP_SETTLE).map(|rendered| rendered.surface)
            };
            let surface = match rendered {
                Ok(surface) => surface,
                Err(error) => {
                    eprintln!("lunox-frames: {error}");
                    return ExitCode::FAILURE;
                }
            };
            let written = File::create(&output)
                .map_err(|error| error.to_string())
                .and_then(|mut file| surface.write_to_png(&mut file).map_err(|error| error.to_string()));
            match written {
                Ok(()) => {
                    let settings = gtk::Settings::default();
                    let theme = settings
                        .as_ref()
                        .and_then(|settings| settings.gtk_theme_name())
                        .map(|name| name.to_string())
                        .unwrap_or_else(|| "unknown".into());
                    let prefer_dark = settings
                        .as_ref()
                        .is_some_and(|settings| settings.is_gtk_application_prefer_dark_theme());
                    println!(
                        "wrote {} ({}x{} pixels, scale {}, GTK theme {theme}, prefer dark {prefer_dark})",
                        output.display(),
                        surface.width(),
                        surface.height(),
                        frame.scale
                    );
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("lunox-frames: could not write {}: {error}", output.display());
                    ExitCode::FAILURE
                }
            }
        }
    }
}
