use super::catalog::{Descriptor, Permission};
use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

pub const MEMORY_MAX: &str = "MemoryMax=512M";
pub const CPU_QUOTA: &str = "CPUQuota=100%";

pub struct Paths {
    pub home: PathBuf,
    pub runtime_dir: PathBuf,
    pub data_dir: PathBuf,
    pub wayland_socket: Option<PathBuf>,
    pub switcher_socket: Option<PathBuf>,
    pub session_bus: Option<PathBuf>,
    pub system_bus: Option<PathBuf>,
}

pub fn enabled() -> bool {
    std::env::var_os("LUNOX_PLUGIN_SANDBOX").is_none_or(|value| value != "0")
}

pub fn found(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

fn arg(args: &mut Vec<OsString>, parts: &[&OsStr]) {
    args.extend(parts.iter().map(|part| part.to_os_string()));
}

pub fn bwrap(descriptor: &Descriptor, argv: &[OsString], paths: &Paths) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["bwrap".into(), "--unshare-all".into()];
    if descriptor.permissions.contains(&Permission::Network) {
        args.push("--share-net".into());
    }
    for flag in ["--die-with-parent", "--new-session"] {
        args.push(flag.into());
    }
    arg(&mut args, &["--ro-bind".as_ref(), "/usr".as_ref(), "/usr".as_ref()]);
    for (link, target) in [("/lib", "usr/lib"), ("/lib64", "usr/lib64"), ("/bin", "usr/bin"), ("/sbin", "usr/sbin")] {
        arg(&mut args, &["--symlink".as_ref(), target.as_ref(), link.as_ref()]);
    }
    arg(&mut args, &["--ro-bind".as_ref(), "/etc".as_ref(), "/etc".as_ref()]);
    arg(&mut args, &["--proc".as_ref(), "/proc".as_ref()]);
    arg(&mut args, &["--dev".as_ref(), "/dev".as_ref()]);
    arg(&mut args, &["--tmpfs".as_ref(), "/tmp".as_ref()]);
    arg(&mut args, &["--tmpfs".as_ref(), paths.runtime_dir.as_os_str()]);
    arg(&mut args, &["--tmpfs".as_ref(), paths.home.as_os_str()]);
    arg(&mut args, &["--ro-bind".as_ref(), descriptor.dir.as_os_str(), descriptor.dir.as_os_str()]);
    if let Some(program) = argv.first().map(Path::new)
        && let Some(parent) = program.parent()
        && !parent.starts_with("/usr")
        && !parent.starts_with(&descriptor.dir)
    {
        arg(&mut args, &["--ro-bind".as_ref(), program.as_os_str(), program.as_os_str()]);
    }
    arg(&mut args, &["--bind".as_ref(), paths.data_dir.as_os_str(), paths.data_dir.as_os_str()]);
    for permission in &descriptor.permissions {
        match permission {
            Permission::Read(path) => arg(&mut args, &["--ro-bind-try".as_ref(), path.as_os_str(), path.as_os_str()]),
            Permission::Wayland(_) => {
                if let Some(socket) = &paths.wayland_socket {
                    arg(&mut args, &["--bind".as_ref(), socket.as_os_str(), socket.as_os_str()]);
                    arg(&mut args, &["--setenv".as_ref(), "WAYLAND_DISPLAY".as_ref(), socket.as_os_str()]);
                }
            }
            Permission::Switcher => {
                if let Some(socket) = &paths.switcher_socket {
                    arg(&mut args, &["--bind".as_ref(), socket.as_os_str(), socket.as_os_str()]);
                }
            }
            Permission::Network => arg(
                &mut args,
                &["--ro-bind-try".as_ref(), "/run/systemd/resolve".as_ref(), "/run/systemd/resolve".as_ref()],
            ),
            Permission::PipeWire => {
                let socket = paths.runtime_dir.join("pipewire-0");
                arg(&mut args, &["--bind-try".as_ref(), socket.as_os_str(), socket.as_os_str()]);
            }
            Permission::Bus { .. } => {}
        }
    }
    for variable in ["WAYLAND_SOCKET", "DBUS_SESSION_BUS_ADDRESS", "DBUS_SYSTEM_BUS_ADDRESS", "DISPLAY", "XAUTHORITY", "SSH_AUTH_SOCK"] {
        arg(&mut args, &["--unsetenv".as_ref(), variable.as_ref()]);
    }
    for (socket, variable) in [(&paths.session_bus, "DBUS_SESSION_BUS_ADDRESS"), (&paths.system_bus, "DBUS_SYSTEM_BUS_ADDRESS")] {
        if let Some(socket) = socket {
            let address = OsString::from(format!("unix:path={}", socket.display()));
            arg(&mut args, &["--bind".as_ref(), socket.as_os_str(), socket.as_os_str()]);
            arg(&mut args, &["--setenv".as_ref(), variable.as_ref(), address.as_os_str()]);
        }
    }
    arg(&mut args, &["--setenv".as_ref(), "HOME".as_ref(), paths.home.as_os_str()]);
    arg(&mut args, &["--chdir".as_ref(), descriptor.dir.as_os_str()]);
    args.push("--".into());
    args.extend(argv.iter().cloned());
    args
}

pub fn with_limits(argv: Vec<OsString>) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["systemd-run", "--user", "--scope", "--quiet", "--collect", "-p", MEMORY_MAX, "-p", CPU_QUOTA, "--"]
        .into_iter()
        .map(OsString::from)
        .collect();
    args.extend(argv);
    args
}

#[cfg(test)]
#[path = "../../tests/unit/sandbox.rs"]
mod tests;
