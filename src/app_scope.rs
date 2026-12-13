use gtk4::{
    gio,
    glib,
    prelude::*,
};

const NAME_LIMIT: usize = 200;

pub fn scope_name(app_id: &str, pid: i32) -> String {
    let app_id = app_id.strip_suffix(".desktop").unwrap_or(app_id);
    let mut escaped = String::new();
    for byte in app_id.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b':') {
            escaped.push(char::from(byte));
        } else {
            escaped.push_str(&format!("\\x{byte:02x}"));
        }
    }
    escaped.truncate(NAME_LIMIT);
    format!("app-lunox-{escaped}-{pid}.scope")
}

pub fn runs_in_app_scope(cgroup: &str) -> bool {
    cgroup.lines().any(|line| {
        line.rsplit('/')
            .next()
            .is_some_and(|unit| unit.starts_with("app-lunox-") && unit.ends_with(".scope"))
    })
}

pub fn launch_context() -> gio::AppLaunchContext {
    let context = gio::AppLaunchContext::new();
    let cgroup = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    if runs_in_app_scope(&cgroup) {
        context.connect_launched(|_, app, platform_data| {
            let pid = glib::VariantDict::new(Some(platform_data))
                .lookup::<i32>("pid")
                .ok()
                .flatten()
                .filter(|pid| *pid > 0);
            if let Some(pid) = pid {
                let app_id = app.id().map(String::from).unwrap_or_else(|| app.name().to_string());
                move_into_scope(&app_id, pid);
            }
        });
    }
    context
}

fn move_into_scope(app_id: &str, pid: i32) {
    let name = scope_name(app_id, pid);
    let connection = match gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) {
        Ok(connection) => connection,
        Err(error) => {
            eprintln!("lushell: no session bus, {name} stays in the shell's scope: {error}");
            return;
        }
    };
    let properties = vec![
        ("PIDs".to_string(), vec![pid as u32].to_variant()),
        ("Slice".to_string(), "app.slice".to_variant()),
        ("CollectMode".to_string(), "inactive-or-failed".to_variant()),
    ];
    let auxiliary: Vec<(String, Vec<(String, glib::Variant)>)> = Vec::new();
    let parameters = (name.clone(), "fail".to_string(), properties, auxiliary).to_variant();
    connection.call(
        Some("org.freedesktop.systemd1"),
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
        "StartTransientUnit",
        Some(&parameters),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        None::<&gio::Cancellable>,
        move |result| {
            if let Err(error) = result {
                eprintln!("lushell: could not move an app into {name}: {error}");
            }
        },
    );
}

#[cfg(test)]
#[path = "../tests/unit/app_scope.rs"]
mod tests;
