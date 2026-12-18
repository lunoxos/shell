use super::catalog::Descriptor;
use gtk4::{
    Application, Box as GtkBox, Button, Label, Orientation, Window,
    glib::{self, KeyFile, KeyFileFlags},
    prelude::*,
};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};
use std::{
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    rc::Rc,
};

pub fn installed_by_system(dir: &Path) -> bool {
    glib::system_data_dirs().iter().any(|data| dir.starts_with(data))
        && std::fs::metadata(dir).is_ok_and(|meta| meta.uid() == 0 && meta.mode() & 0o022 == 0)
}

pub fn hash(descriptor: &Descriptor) -> String {
    let mut checksum = glib::Checksum::new(glib::ChecksumType::Sha256).expect("GLib computes SHA-256");
    let desktop = descriptor.dir.join(format!("{}.desktop", descriptor.id));
    let program = descriptor.exec.as_ref().and_then(|argv| argv.first()).map(PathBuf::from);
    for path in std::iter::once(desktop).chain(program) {
        checksum.update(path.as_os_str().as_encoded_bytes());
        checksum.update(&std::fs::read(&path).unwrap_or_default());
    }
    checksum.string().unwrap_or_default()
}

fn state_file() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| glib::home_dir().join(".local").join("state"))
        .join("lunox")
        .join("plugin-approvals")
}

pub fn decision_in(file: &Path, id: &str, hash: &str) -> Option<bool> {
    let keys = KeyFile::new();
    keys.load_from_file(file, KeyFileFlags::NONE).ok()?;
    if keys.string(id, "hash").ok()?.as_str() != hash {
        return None;
    }
    keys.boolean(id, "allowed").ok()
}

pub fn remember_in(file: &Path, id: &str, hash: &str, allowed: bool) -> Result<(), String> {
    let keys = KeyFile::new();
    let _ = keys.load_from_file(file, KeyFileFlags::KEEP_COMMENTS);
    keys.set_string(id, "hash", hash);
    keys.set_boolean(id, "allowed", allowed);
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    keys.save_to_file(file).map_err(|error| error.to_string())
}

pub fn decision(id: &str, hash: &str) -> Option<bool> {
    decision_in(&state_file(), id, hash)
}

pub fn remember(id: &str, hash: &str, allowed: bool) {
    if let Err(error) = remember_in(&state_file(), id, hash, allowed) {
        eprintln!("lushell: could not save the decision about the {id} plugin: {error}");
    }
}

pub fn describe_service(service: &str) -> String {
    match service {
        "windows" => "see, switch and minimize your open windows".to_string(),
        "apps" => "start apps".to_string(),
        "session" => "lock the screen, log out, suspend, restart or shut down".to_string(),
        "notifications" => "show and close the notifications apps send".to_string(),
        "tray" => "show the icons and menus apps put in the system tray".to_string(),
        other => format!("use the shell's {other} service"),
    }
}

pub fn requests(descriptor: &Descriptor) -> Vec<String> {
    descriptor
        .permissions
        .iter()
        .map(|permission| permission.describe())
        .chain(descriptor.services.iter().map(|service| describe_service(service)))
        .collect()
}

pub fn ask(app: &Application, descriptor: &Descriptor, answer: impl Fn(bool) + 'static) {
    let window = Window::new();
    window.set_application(Some(app));
    window.set_decorated(false);
    window.set_resizable(false);
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some("lushell-plugin-approval"));
    window.set_keyboard_mode(KeyboardMode::OnDemand);

    let content = GtkBox::new(Orientation::Vertical, 12);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);

    let title = Label::new(Some(&format!("Allow the “{}” plugin?", descriptor.name)));
    title.add_css_class("title-2");
    content.append(&title);

    let mut lines = vec!["It was added to your home folder, not installed by the system.".to_string()];
    if let Some(program) = descriptor.exec.as_ref().and_then(|argv| argv.first()) {
        lines.push(format!("It runs {}.", Path::new(program).display()));
    }
    let requests = requests(descriptor);
    if requests.is_empty() {
        lines.push("It asks for nothing beyond showing its own widgets.".to_string());
    } else {
        lines.push("It asks to:".to_string());
        lines.extend(requests.iter().map(|request| format!("• {request}")));
    }
    let body = Label::new(Some(&lines.join("\n")));
    body.set_wrap(true);
    body.set_max_width_chars(52);
    body.set_xalign(0.0);
    content.append(&body);

    let buttons = GtkBox::new(Orientation::Horizontal, 12);
    buttons.set_homogeneous(true);
    let deny = Button::with_label("Don’t Allow");
    let allow = Button::with_label("Allow");
    allow.add_css_class("suggested-action");
    buttons.append(&deny);
    buttons.append(&allow);
    content.append(&buttons);
    window.set_child(Some(&content));

    let answer = Rc::new(answer);
    for (button, allowed) in [(deny, false), (allow, true)] {
        let window = window.clone();
        let answer = answer.clone();
        button.connect_clicked(move |_| {
            window.destroy();
            answer(allowed);
        });
    }
    window.present();
}

#[cfg(test)]
#[path = "../../tests/unit/approval.rs"]
mod tests;
