use super::proxy_argv;
use std::path::Path;

#[test]
fn the_proxy_lets_the_plugin_talk_only_to_the_names_it_declared() {
    let argv = proxy_argv(
        "unix:path=/run/dbus/system_bus_socket",
        Path::new("/run/user/1000/lunox-plugins/network.system-bus"),
        &["org.freedesktop.NetworkManager".to_string()],
    );
    assert_eq!(
        argv,
        [
            "xdg-dbus-proxy",
            "unix:path=/run/dbus/system_bus_socket",
            "/run/user/1000/lunox-plugins/network.system-bus",
            "--filter",
            "--talk=org.freedesktop.NetworkManager",
        ]
    );
}
