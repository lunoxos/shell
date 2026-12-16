pub mod protocol;

pub use gio;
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
}

pub fn schema_id(plugin: &str) -> String {
    format!("org.lunox.plugins.{plugin}")
}

pub fn settings() -> Result<gio::Settings, String> {
    let plugin = std::env::var("LUNOX_PLUGIN_ID").map_err(|_| "LUNOX_PLUGIN_ID is not set".to_string())?;
    let id = schema_id(&plugin);
    let system = gio::SettingsSchemaSource::default();
    let own = std::env::var_os("LUNOX_PLUGIN_DIR")
        .and_then(|dir| gio::SettingsSchemaSource::from_directory(dir, system.as_ref(), false).ok());
    let schema = own
        .as_ref()
        .or(system.as_ref())
        .and_then(|source| source.lookup(&id, true))
        .ok_or_else(|| format!("the GSettings schema {id} is not installed"))?;
    Ok(gio::Settings::new_full(&schema, None::<&gio::SettingsBackend>, None))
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
