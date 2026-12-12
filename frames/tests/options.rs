use super::{Button, Command, Frame, parse};
use std::path::PathBuf;

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

#[test]
fn running_without_arguments_prints_help_instead_of_failing() {
    assert_eq!(parse(args(&[])), Ok(Command::Help));
    assert_eq!(parse(args(&["--help"])), Ok(Command::Help));
}

#[test]
fn a_preview_defaults_to_a_focused_800_pixel_titlebar() {
    assert_eq!(
        parse(args(&["--preview", "out.png"])),
        Ok(Command::Preview {
            frame: Frame::default(),
            output: PathBuf::from("out.png"),
            shadow: false,
        })
    );
}

#[test]
fn every_window_state_can_be_previewed() {
    let Ok(Command::Preview { frame, .. }) = parse(args(&[
        "--preview", "out.png", "--title", "Files — Home", "--width", "640", "--scale", "2",
        "--backdrop", "--maximized", "--tiled", "--hover", "close", "--pressed", "maximize",
    ])) else {
        panic!("expected a preview");
    };
    assert_eq!(frame.title, "Files — Home");
    assert_eq!(frame.width, 640);
    assert_eq!(frame.scale, 2);
    assert!(!frame.active);
    assert!(frame.maximized);
    assert!(frame.tiled);
    assert_eq!(frame.hovered, Some(Button::Close));
    assert_eq!(frame.pressed, Some(Button::Maximize));
}

#[test]
fn nonsense_arguments_are_reported_instead_of_ignored() {
    assert!(parse(args(&["--preview", "a.png", "--width", "0"])).is_err());
    assert!(parse(args(&["--preview", "a.png", "--scale", "9"])).is_err());
    assert!(parse(args(&["--preview", "a.png", "--hover", "help"])).is_err());
    assert!(parse(args(&["--preview"])).is_err());
    assert!(parse(args(&["--title", "no output"])).is_err());
    assert!(parse(args(&["--frobnicate"])).is_err());
}

#[test]
fn buttons_use_the_same_style_classes_gtk3_gives_its_titlebar_buttons() {
    assert_eq!(Button::Close.style_class(), "close");
    assert_eq!(Button::Maximize.style_class(), "maximize");
    assert_eq!(Button::Minimize.style_class(), "minimize");
}

#[test]
fn lunox_starts_the_painter_with_the_socket_to_connect_to() {
    assert_eq!(
        parse(args(&["--serve", "/run/user/1000/wayland-1.frames.sock"])),
        Ok(Command::Serve { socket: PathBuf::from("/run/user/1000/wayland-1.frames.sock") })
    );
    assert!(parse(args(&["--serve"])).is_err());
}

#[test]
fn the_window_shadow_can_be_previewed_on_its_own() {
    let Ok(Command::Preview { frame, shadow, .. }) = parse(args(&["--preview", "s.png", "--shadow", "--backdrop", "--scale", "2"])) else {
        panic!("expected a preview");
    };
    assert!(shadow);
    assert!(!frame.active);
    assert_eq!(frame.scale, 2);
}
