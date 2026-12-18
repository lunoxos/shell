use gtk4::gio;
use std::{
    ffi::{OsString, c_int},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const READY_TIMEOUT: Duration = Duration::from_secs(2);

pub struct BusProxy {
    pub system: bool,
    pub path: PathBuf,
    child: Child,
}

impl Drop for BusProxy {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.path);
    }
}

pub fn proxy_argv(address: &str, path: &Path, names: &[String]) -> Vec<OsString> {
    let mut argv: Vec<OsString> = vec!["xdg-dbus-proxy".into(), address.into(), path.into(), "--filter".into()];
    argv.extend(names.iter().map(|name| OsString::from(format!("--talk={name}"))));
    argv
}

pub fn start(system: bool, path: &Path, names: &[String]) -> Result<BusProxy, String> {
    let bus = if system { gio::BusType::System } else { gio::BusType::Session };
    let address = gio::dbus_address_get_for_bus_sync(bus, None::<&gio::Cancellable>).map_err(|error| error.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    let _ = std::fs::remove_file(path);
    let argv = proxy_argv(&address, path, names);
    let parent = std::process::id() as c_int;
    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..]).stdin(Stdio::null());
    unsafe {
        command.pre_exec(move || crate::isolator::die_with_parent(parent));
    }
    let child = command.spawn().map_err(|error| format!("xdg-dbus-proxy: {error}"))?;
    let proxy = BusProxy { system, path: path.to_path_buf(), child };
    let started = Instant::now();
    while !path.exists() {
        if started.elapsed() > READY_TIMEOUT {
            return Err("xdg-dbus-proxy did not open its socket".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(proxy)
}

#[cfg(test)]
#[path = "../../tests/unit/bus_proxy.rs"]
mod tests;
