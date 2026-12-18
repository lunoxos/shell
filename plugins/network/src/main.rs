use lunox_plugin::{
    Event, Shell, Target, copy_name,
    dbus::{self, gio},
    glib::{self, prelude::*},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const TEMPLATE: &str = "device";
const WIFI: u32 = 2;
const CONNECTIONS_EDITOR: &str = "nm-connection-editor.desktop";

pub fn physical(device_type: u32) -> bool {
    matches!(device_type, 1 | 2 | 5 | 8)
}

pub fn device_on(device_type: u32, state: u32, wireless_enabled: bool) -> bool {
    if device_type == WIFI { wireless_enabled } else { (40..=100).contains(&state) }
}

pub fn panel_icon(state: u32, primary_type: &str) -> &'static str {
    if state < 50 {
        return "network-offline-symbolic";
    }
    match primary_type {
        "802-11-wireless" => "network-wireless-signal-excellent-symbolic",
        "gsm" | "cdma" => "network-cellular-signal-excellent-symbolic",
        _ => "network-wired-symbolic",
    }
}

struct Device {
    path: String,
    number: u32,
    kind: u32,
    on: bool,
}

struct Network {
    shell: Shell,
    system: Option<gio::DBusConnection>,
    devices: Vec<Device>,
    next: u32,
}

impl Network {
    fn refresh(&mut self) {
        let shell = self.shell;
        let Some(system) = self.system.clone() else {
            return;
        };
        let Some(manager) = dbus::properties(&system, NM, NM_PATH, NM) else {
            return;
        };
        let state: u32 = dbus::value(&manager, "State").unwrap_or(0);
        let primary: String = dbus::value(&manager, "PrimaryConnectionType").unwrap_or_default();
        let wireless: bool = dbus::value(&manager, "WirelessEnabled").unwrap_or(false);
        shell.set("root", "icon-name", panel_icon(state, &primary));

        let paths: Vec<String> = dbus::call(&system, NM, NM_PATH, NM, "GetDevices", None)
            .ok()
            .and_then(|reply| reply.child_value(0).get::<Vec<glib::variant::ObjectPath>>())
            .map(|paths| paths.iter().map(|path| path.as_str().to_string()).collect())
            .unwrap_or_default();
        let mut seen = Vec::new();
        for path in paths {
            let Some(properties) = dbus::properties(&system, NM, &path, DEVICE) else {
                continue;
            };
            let kind: u32 = dbus::value(&properties, "DeviceType").unwrap_or(0);
            if !physical(kind) {
                continue;
            }
            let interface: String = dbus::value(&properties, "Interface").unwrap_or_default();
            let device_state: u32 = dbus::value(&properties, "State").unwrap_or(0);
            let on = device_on(kind, device_state, wireless);
            let index = match self.devices.iter().position(|device| device.path == path) {
                Some(index) => index,
                None => {
                    self.next += 1;
                    shell.copy(TEMPLATE, self.next);
                    shell.set(&copy_name(TEMPLATE, self.next), "visible", true);
                    self.devices.push(Device { path: path.clone(), number: self.next, kind, on });
                    self.devices.len() - 1
                }
            };
            let device = &mut self.devices[index];
            device.kind = kind;
            device.on = on;
            shell.set(&copy_name("name", device.number), "label", &interface);
            shell.set(&copy_name("enabled", device.number), "active", on);
            shell.set(&copy_name(TEMPLATE, device.number), "sensitive", kind == WIFI || device_state >= 30);
            seen.push(path);
        }
        self.devices.retain(|device| {
            let keep = seen.contains(&device.path);
            if !keep {
                shell.remove(&copy_name(TEMPLATE, device.number));
            }
            keep
        });
    }

    fn toggled(&mut self, number: u32, wanted: bool) {
        let Some(system) = self.system.clone() else {
            return;
        };
        let Some(device) = self.devices.iter_mut().find(|device| device.number == number) else {
            return;
        };
        if device.on == wanted {
            return;
        }
        device.on = wanted;
        let result = if device.kind == WIFI {
            dbus::set_property(&system, NM, NM_PATH, NM, "WirelessEnabled", wanted.to_variant())
        } else if wanted {
            let arguments = glib::VariantTy::new("(ooo)")
                .ok()
                .and_then(|kind| glib::Variant::parse(Some(kind), &format!("('/', '{}', '/')", device.path)).ok());
            dbus::call(&system, NM, NM_PATH, NM, "ActivateConnection", arguments.as_ref()).map(|_| ())
        } else {
            dbus::call(&system, NM, &device.path, DEVICE, "Disconnect", None).map(|_| ())
        };
        if let Err(error) = result {
            eprintln!("lunox-network: {error}");
        }
        self.refresh();
    }
}

fn main() {
    let shell = Shell;
    let network = Rc::new(RefCell::new(Network { shell, system: dbus::bus(true), devices: Vec::new(), next: 0 }));
    shell.listen_with("enabled", "notify::active", "active");
    shell.listen(TEMPLATE, "clicked");
    shell.listen("settings", "clicked");
    shell.listen("connections", "clicked");
    network.borrow_mut().refresh();
    {
        let network = network.clone();
        glib::timeout_add_local(Duration::from_secs(2), move || {
            network.borrow_mut().refresh();
            glib::ControlFlow::Continue
        });
    }

    lunox_plugin::run(move |event| {
        let Event::Signal { target, signal, value } = event else {
            return;
        };
        let target = Target::parse(&target);
        match (target.template(), signal.as_str()) {
            ("enabled", "notify::active") => {
                if let Some(number) = target.copy_number() {
                    network.borrow_mut().toggled(number, value.as_deref() == Some("true"));
                }
            }
            (TEMPLATE, "clicked") => {
                if let Some(number) = target.copy_number() {
                    let mut network = network.borrow_mut();
                    let on = network.devices.iter().find(|device| device.number == number).map(|device| device.on);
                    if let Some(on) = on {
                        network.toggled(number, !on);
                    }
                }
            }
            ("settings", "clicked") => {
                shell.set("popover", "visible", false);
                shell.open_settings("network");
            }
            ("connections", "clicked") => {
                shell.set("popover", "visible", false);
                if gio::DesktopAppInfo::new(CONNECTIONS_EDITOR).is_some() {
                    shell.launch(CONNECTIONS_EDITOR);
                }
            }
            _ => {}
        }
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
