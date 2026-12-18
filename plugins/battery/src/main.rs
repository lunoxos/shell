use lunox_plugin::{
    Event, Shell, copy_name,
    dbus::{self, gio},
    glib::{self, prelude::*},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const UPOWER_DEVICE: &str = "org.freedesktop.UPower.Device";
const DISPLAY_DEVICE: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const PROFILE_SERVICES: [(&str, &str); 2] = [
    ("org.freedesktop.UPower.PowerProfiles", "/org/freedesktop/UPower/PowerProfiles"),
    ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles"),
];
const PROFILES: [&str; 3] = ["power-saver", "balanced", "performance"];
const TEMPLATE: &str = "battery";
const LINE_POWER: u32 = 1;

pub fn is_battery(kind: u32, present: bool) -> bool {
    present && kind != 0 && kind != LINE_POWER
}

pub fn battery_name(model: &str, vendor: &str, native_path: &str) -> String {
    [model, vendor, native_path].into_iter().find(|name| !name.is_empty()).unwrap_or_default().to_string()
}

pub fn level(percentage: f64) -> String {
    format!("{}%", percentage.round() as i64)
}

pub fn panel_icon(display_present: bool, display_icon: &str, profile: &str) -> String {
    if display_present && !display_icon.is_empty() {
        return display_icon.to_string();
    }
    let profile = if PROFILES.contains(&profile) { profile } else { "balanced" };
    format!("power-profile-{profile}-symbolic")
}

struct Battery {
    path: String,
    number: u32,
}

struct Power {
    shell: Shell,
    system: Option<gio::DBusConnection>,
    batteries: Vec<Battery>,
    next: u32,
    profile: String,
    service: Option<(&'static str, &'static str)>,
}

impl Power {
    fn refresh_profiles(&mut self, system: &gio::DBusConnection) {
        let shell = self.shell;
        let found = PROFILE_SERVICES
            .into_iter()
            .find_map(|(name, path)| dbus::properties(system, name, path, name).map(|properties| ((name, path), properties)));
        shell.set("profiles", "visible", found.is_some());
        let Some((service, properties)) = found else {
            self.service = None;
            return;
        };
        self.service = Some(service);
        let available: Vec<String> = properties
            .lookup_value("Profiles", None)
            .map(|profiles| {
                profiles
                    .iter()
                    .filter_map(|profile| dbus::value::<String>(&glib::VariantDict::new(Some(&profile)), "Profile"))
                    .collect()
            })
            .unwrap_or_default();
        for profile in PROFILES {
            shell.set(profile, "visible", available.iter().any(|known| known == profile));
        }
        let active: String = dbus::value(&properties, "ActiveProfile").unwrap_or_default();
        for profile in PROFILES {
            shell.set(&format!("{profile}-check"), "visible", profile == active);
        }
        self.profile = active;
    }

    fn refresh(&mut self) {
        let shell = self.shell;
        let Some(system) = self.system.clone() else {
            return;
        };
        self.refresh_profiles(&system);

        let display = dbus::properties(&system, UPOWER, DISPLAY_DEVICE, UPOWER_DEVICE);
        let present = display.as_ref().and_then(|display| dbus::value::<bool>(display, "IsPresent")).unwrap_or(false);
        let icon: String = display.as_ref().and_then(|display| dbus::value(display, "IconName")).unwrap_or_default();
        shell.set("root", "icon-name", panel_icon(present, &icon, &self.profile));

        let paths: Vec<String> = dbus::call(&system, UPOWER, UPOWER_PATH, UPOWER, "EnumerateDevices", None)
            .ok()
            .and_then(|reply| reply.child_value(0).get::<Vec<glib::variant::ObjectPath>>())
            .map(|paths| paths.iter().map(|path| path.as_str().to_string()).collect())
            .unwrap_or_default();
        let mut seen = Vec::new();
        for path in paths {
            let Some(properties) = dbus::properties(&system, UPOWER, &path, UPOWER_DEVICE) else {
                continue;
            };
            let kind: u32 = dbus::value(&properties, "Type").unwrap_or(0);
            let present: bool = dbus::value(&properties, "IsPresent").unwrap_or(false);
            if !is_battery(kind, present) {
                continue;
            }
            let text = |key: &str| dbus::value::<String>(&properties, key).unwrap_or_default();
            let number = match self.batteries.iter().find(|battery| battery.path == path) {
                Some(battery) => battery.number,
                None => {
                    self.next += 1;
                    shell.copy(TEMPLATE, self.next);
                    shell.set(&copy_name(TEMPLATE, self.next), "visible", true);
                    self.batteries.push(Battery { path: path.clone(), number: self.next });
                    self.next
                }
            };
            shell.set(&copy_name("battery-icon", number), "icon-name", text("IconName"));
            shell.set(&copy_name("battery-name", number), "label", battery_name(&text("Model"), &text("Vendor"), &text("NativePath")));
            shell.set(&copy_name("battery-level", number), "label", level(dbus::value(&properties, "Percentage").unwrap_or(0.0)));
            seen.push(path);
        }
        self.batteries.retain(|battery| {
            let keep = seen.contains(&battery.path);
            if !keep {
                shell.remove(&copy_name(TEMPLATE, battery.number));
            }
            keep
        });
        shell.set("batteries-separator", "visible", !self.batteries.is_empty());
    }

    fn choose(&mut self, profile: &str) {
        if profile == self.profile {
            return;
        }
        let (Some(system), Some((name, path))) = (self.system.clone(), self.service) else {
            return;
        };
        match dbus::set_property(&system, name, path, name, "ActiveProfile", profile.to_variant()) {
            Ok(()) => self.profile = profile.to_string(),
            Err(error) => eprintln!("lunox-battery: {error}"),
        }
        self.refresh();
    }
}

fn main() {
    let shell = Shell;
    let power = Rc::new(RefCell::new(Power {
        shell,
        system: dbus::bus(true),
        batteries: Vec::new(),
        next: 0,
        profile: String::new(),
        service: None,
    }));
    for profile in PROFILES {
        shell.listen(profile, "clicked");
    }
    shell.listen("settings", "clicked");
    power.borrow_mut().refresh();
    {
        let power = power.clone();
        glib::timeout_add_local(Duration::from_secs(2), move || {
            power.borrow_mut().refresh();
            glib::ControlFlow::Continue
        });
    }

    lunox_plugin::run(move |event| {
        let Event::Signal { target, signal, .. } = event else {
            return;
        };
        match signal.as_str() {
            "clicked" if PROFILES.contains(&target.as_str()) => power.borrow_mut().choose(&target),
            "clicked" if target == "settings" => {
                shell.set("popover", "visible", false);
                shell.open_settings("power");
            }
            _ => {}
        }
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
