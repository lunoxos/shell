#[cfg(feature = "dbus")]
pub mod dbus;
pub mod protocol;

pub use glib;
pub use protocol::{Command, Event, Target, WindowInfo, copy_name, scoped};

use glib::{ControlFlow, IOCondition};
use std::{
    fs::File,
    io::{self, Read, Write},
    mem::ManuallyDrop,
    os::fd::{AsRawFd, FromRawFd},
};

const STDIN: i32 = 0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Shell;

impl Shell {
    pub fn send(&self, command: Command) {
        let mut stdout = io::stdout().lock();
        let sent = stdout
            .write_all(command.encode().as_bytes())
            .and_then(|()| stdout.flush());
        if sent.is_err() {
            std::process::exit(0);
        }
    }

    pub fn set(&self, target: &str, property: &str, value: impl ToString) {
        self.send(Command::Set {
            target: target.to_string(),
            property: property.to_string(),
            value: value.to_string(),
        });
    }

    pub fn add_class(&self, target: &str, class: &str) {
        self.send(Command::AddClass { target: target.to_string(), class: class.to_string() });
    }

    pub fn remove_class(&self, target: &str, class: &str) {
        self.send(Command::RemoveClass { target: target.to_string(), class: class.to_string() });
    }

    pub fn toggle_class(&self, target: &str, class: &str, on: bool) {
        if on {
            self.add_class(target, class);
        } else {
            self.remove_class(target, class);
        }
    }

    pub fn copy(&self, template: &str, number: u32) {
        self.send(Command::Copy { template: template.to_string(), number });
    }

    pub fn remove(&self, target: &str) {
        self.send(Command::Remove { target: target.to_string() });
    }

    pub fn listen(&self, target: &str, signal: &str) {
        self.send(Command::Listen { target: target.to_string(), signal: signal.to_string(), property: None });
    }

    pub fn listen_with(&self, target: &str, signal: &str, property: &str) {
        self.send(Command::Listen {
            target: target.to_string(),
            signal: signal.to_string(),
            property: Some(property.to_string()),
        });
    }

    pub fn focus(&self, target: &str) {
        self.send(Command::Focus { target: target.to_string() });
    }

    pub fn window_activate(&self, window: u32) {
        self.send(Command::WindowActivate { window });
    }

    pub fn window_minimize(&self, window: u32) {
        self.send(Command::WindowMinimize { window });
    }

    pub fn window_restore(&self, window: u32) {
        self.send(Command::WindowRestore { window });
    }

    pub fn window_button(&self, window: u32, target: &str) {
        self.send(Command::WindowButton { window, target: target.to_string() });
    }

    pub fn window_maximize(&self, window: u32) {
        self.send(Command::WindowMaximize { window });
    }

    pub fn window_unmaximize(&self, window: u32) {
        self.send(Command::WindowUnmaximize { window });
    }

    pub fn window_close(&self, window: u32) {
        self.send(Command::WindowClose { window });
    }

    pub fn launch(&self, app: &str) {
        self.send(Command::Launch { app: app.to_string() });
    }

    pub fn open_settings(&self, module: &str) {
        if settings_page_exists(module) {
            self.send(Command::OpenSettings { module: module.to_string() });
        }
    }

    pub fn launch_action(&self, app: &str, action: &str) {
        self.send(Command::LaunchAction { app: app.to_string(), action: action.to_string() });
    }

    pub fn session(&self, action: &str) {
        self.send(Command::Session { action: action.to_string() });
    }

    pub fn set_setting(&self, key: &str, value: &glib::Variant) {
        self.send(Command::SetSetting { key: key.to_string(), value: value.print(false).to_string() });
    }

    pub fn notification_close(&self, id: u32) {
        self.send(Command::NotificationClose { id });
    }

    pub fn notification_clear(&self) {
        self.send(Command::NotificationClear);
    }

    pub fn tray_activate(&self, id: u32, target: &str) {
        self.send(Command::TrayActivate { id, target: target.to_string() });
    }

    pub fn tray_menu(&self, id: u32, target: &str) {
        self.send(Command::TrayMenu { id, target: target.to_string() });
    }
}

pub fn settings_page_exists(module: &str) -> bool {
    std::iter::once(glib::user_data_dir())
        .chain(glib::system_data_dirs())
        .any(|dir| dir.join("lunox").join("conf").join(module).join(format!("{module}.ui")).is_file())
}

pub fn variant(value: &str) -> Option<glib::Variant> {
    glib::Variant::parse(None, value).ok()
}

pub fn window_title(title: &str, app_id: &str) -> String {
    [title, app_id, "Unnamed application"]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or_default()
        .to_string()
}

pub fn take_lines(buffer: &mut Vec<u8>) -> Vec<String> {
    let mut lines = Vec::new();
    while let Some(newline) = buffer.iter().position(|byte| *byte == b'\n') {
        let bytes: Vec<u8> = buffer.drain(..=newline).collect();
        lines.push(String::from_utf8_lossy(&bytes).into_owned());
    }
    lines
}

pub fn run(mut handler: impl FnMut(Event) + 'static) -> ! {
    let main_loop = glib::MainLoop::new(None, false);
    let stdin = ManuallyDrop::new(unsafe { File::from_raw_fd(STDIN) });
    let mut buffer = Vec::new();
    let quit = main_loop.clone();
    glib::source::unix_fd_add_local(
        stdin.as_raw_fd(),
        IOCondition::IN | IOCondition::HUP | IOCondition::ERR,
        move |_, _| {
            let mut chunk = [0_u8; 8192];
            let read = match (&*stdin).read(&mut chunk) {
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => return ControlFlow::Continue,
                Err(_) => 0,
            };
            if read == 0 {
                quit.quit();
                return ControlFlow::Break;
            }
            buffer.extend_from_slice(&chunk[..read]);
            for line in take_lines(&mut buffer) {
                if let Some(event) = Event::parse(&line) {
                    handler(event);
                }
            }
            ControlFlow::Continue
        },
    );
    main_loop.run();
    std::process::exit(0)
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
