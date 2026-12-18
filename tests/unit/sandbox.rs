use super::{Paths, bwrap, with_limits};
use crate::plugins::catalog::{Parsed, parse};
use std::{ffi::OsString, path::Path};

fn descriptor(permissions: &str) -> super::Descriptor {
    let text = format!(
        "[Desktop Entry]\nX-Lunox-Plugin=true\nExec=/usr/libexec/lunox/plugins/lunox-weather --now\nX-Lunox-Permissions={permissions}\n"
    );
    match parse("weather", Path::new("/home/test/.local/share/lunox/plugins/weather"), &text).unwrap() {
        Parsed::Plugin(descriptor) => descriptor,
        Parsed::Hidden => unreachable!(),
    }
}

fn paths() -> Paths {
    Paths {
        home: "/home/test".into(),
        runtime_dir: "/run/user/1000".into(),
        data_dir: "/home/test/.local/share/lunox/plugin-data/weather".into(),
        wayland_socket: Some("/run/user/1000/lunox-plugins/weather.wayland".into()),
        switcher_socket: Some("/run/user/1000/wayland-1.switcher.sock".into()),
        session_bus: None,
        system_bus: None,
    }
}

fn joined(args: &[OsString]) -> String {
    args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_plugin_without_permissions_sees_no_home_no_network_and_no_compositor() {
    let descriptor = descriptor("");
    let argv = descriptor.exec.clone().unwrap();
    let command = joined(&bwrap(&descriptor, &argv, &paths()));
    assert!(command.starts_with("bwrap --unshare-all --die-with-parent"));
    assert!(!command.contains("--share-net"));
    assert!(command.contains("--tmpfs /home/test"));
    assert!(command.contains("--tmpfs /run/user/1000"));
    assert!(command.contains("--bind /home/test/.local/share/lunox/plugin-data/weather /home/test/.local/share/lunox/plugin-data/weather"));
    assert!(!command.contains("weather.wayland"));
    assert!(!command.contains("switcher.sock"));
    assert!(command.contains("--unsetenv DBUS_SESSION_BUS_ADDRESS"));
    assert!(command.ends_with("-- /usr/libexec/lunox/plugins/lunox-weather --now"));
}

#[test]
fn each_permission_opens_only_its_own_door() {
    let descriptor = descriptor("network;wayland:workspaces;switcher;read:~/Pictures;");
    let argv = descriptor.exec.clone().unwrap();
    let command = joined(&bwrap(&descriptor, &argv, &paths()));
    assert!(command.contains("--share-net"));
    assert!(command.contains("--bind /run/user/1000/lunox-plugins/weather.wayland /run/user/1000/lunox-plugins/weather.wayland"));
    assert!(command.contains("--setenv WAYLAND_DISPLAY /run/user/1000/lunox-plugins/weather.wayland"));
    assert!(command.contains("--bind /run/user/1000/wayland-1.switcher.sock"));
    let pictures_dir = gtk4::glib::home_dir().join("Pictures").display().to_string();
    let pictures_bind = format!("--ro-bind-try {pictures_dir} {pictures_dir}");
    assert!(command.contains(&pictures_bind));
    let home = command.find("--tmpfs /home/test").unwrap();
    let pictures = command.find(&pictures_bind).unwrap();
    assert!(home < pictures, "the empty home must be mounted before the folders opened inside it");
}

#[test]
fn resource_limits_wrap_the_whole_sandbox() {
    let command = joined(&with_limits(vec!["bwrap".into(), "--".into(), "plugin".into()]));
    assert_eq!(command, "systemd-run --user --scope --quiet --collect -p MemoryMax=512M -p CPUQuota=100% -- bwrap -- plugin");
}

#[test]
fn a_bus_permission_shows_only_the_filtered_proxy_socket() {
    let descriptor = descriptor("dbus-system:org.freedesktop.NetworkManager;pipewire;");
    let argv = descriptor.exec.clone().unwrap();
    let mut paths = paths();
    paths.system_bus = Some("/run/user/1000/lunox-plugins/weather.system-bus".into());
    let command = joined(&bwrap(&descriptor, &argv, &paths));
    assert!(command.contains("--bind /run/user/1000/lunox-plugins/weather.system-bus /run/user/1000/lunox-plugins/weather.system-bus"));
    assert!(command.contains("--setenv DBUS_SYSTEM_BUS_ADDRESS unix:path=/run/user/1000/lunox-plugins/weather.system-bus"));
    assert!(!command.contains("--setenv DBUS_SESSION_BUS_ADDRESS"));
    assert!(command.contains("--bind-try /run/user/1000/pipewire-0 /run/user/1000/pipewire-0"));
    let unset = command.find("--unsetenv DBUS_SYSTEM_BUS_ADDRESS").unwrap();
    let set = command.find("--setenv DBUS_SYSTEM_BUS_ADDRESS").unwrap();
    assert!(unset < set);
}
