pub mod catalog;
pub mod contexts;
pub mod approval;
pub mod bus_proxy;
pub mod journal;
pub mod sandbox;
pub mod tiled;
pub mod widgets;

use crate::{
    isolator::{Ending, Isolated},
    notifications::{self, SharedNotifications},
    tray::{self, SharedTray},
    plugin_protocol::{Command, Event, Target, copy_name, scoped},
    windows::{self, SharedWindows},
};
use catalog::{Descriptor, Edge, ExclusiveZone, Keyboard, Layer, WindowSpec, children_of};
use gtk4::{Application, Box as GtkBox, CssProvider, Widget, Window, gdk, gio, glib, prelude::*};
use gtk4_layer_shell::LayerShell;
use journal::Journal;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashSet, VecDeque},
    io::{Read, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    process::{ChildStdin, ChildStdout},
    rc::{Rc, Weak},
    time::{Duration, SystemTime},
};

const MAX_LINE: usize = 1 << 20;
const QUIET_BEFORE_RELOAD: Duration = Duration::from_secs(1);
const WINDOWS_SERVICE: &str = "windows";
const APPS_SERVICE: &str = "apps";
const SESSION_SERVICE: &str = "session";
const NOTIFICATIONS_SERVICE: &str = "notifications";
const TRAY_SERVICE: &str = "tray";
const SLOTS_KEY: &str = "slots";
const MAX_COPIES: usize = 2000;

struct Instance {
    scope: String,
    monitor: Option<gdk::Monitor>,
    objects: widgets::Objects,
    copies: BTreeMap<String, Vec<String>>,
    windows: Vec<Window>,
    root: Option<Widget>,
}

#[derive(Clone, PartialEq, Eq)]
struct Listener {
    target: Target,
    signal: String,
    property: Option<String>,
}

struct Plugin {
    descriptor: Descriptor,
    xml: String,
    fingerprint: Vec<Option<SystemTime>>,
    css: Option<CssProvider>,
    retired: bool,
    instances: Vec<Instance>,
    listeners: Vec<Listener>,
    journal: Journal,
    process: Option<Rc<Isolated>>,
    stdin: Option<ChildStdin>,
    generation: u64,
    needs_rebuild: bool,
    gone: bool,
    wayland: Option<contexts::Socket>,
    buses: Vec<bus_proxy::BusProxy>,
    settings: Option<(gio::Settings, Vec<String>)>,
}

enum Delivery {
    Plugin(usize),
    Watchers(&'static str),
}

#[derive(Default)]
struct Outbox {
    queue: RefCell<VecDeque<(Delivery, Event)>>,
    scheduled: Cell<bool>,
    host: RefCell<Weak<RefCell<Host>>>,
}

impl Outbox {
    fn push(self: &Rc<Self>, delivery: Delivery, event: Event) {
        self.queue.borrow_mut().push_back((delivery, event));
        if !self.scheduled.replace(true) {
            let outbox = self.clone();
            glib::idle_add_local_once(move || outbox.flush());
        }
    }

    fn flush(&self) {
        self.scheduled.set(false);
        let Some(host) = self.host.borrow().upgrade() else {
            return;
        };
        let items: Vec<_> = self.queue.borrow_mut().drain(..).collect();
        let mut host = host.borrow_mut();
        for (delivery, event) in items {
            match delivery {
                Delivery::Plugin(index) => host.deliver(index, &event),
                Delivery::Watchers(service) => {
                    for index in 0..host.plugins.len() {
                        if host.plugins[index].descriptor.wants(service) {
                            host.deliver(index, &event);
                        }
                    }
                }
            }
        }
    }
}

pub struct Host {
    app: Application,
    plugins: Vec<Plugin>,
    windows: Option<SharedWindows>,
    notifications: Option<SharedNotifications>,
    tray: Option<SharedTray>,
    outbox: Rc<Outbox>,
    monitors: Vec<(String, gdk::Monitor)>,
    watches: BTreeMap<PathBuf, gio::FileMonitor>,
    changes: Rc<Cell<u64>>,
    contexts: Option<contexts::Contexts>,
    asking: HashSet<String>,
}

pub fn start(app: &Application) {
    if !gtk4_layer_shell::is_supported() {
        eprintln!("lushell: the compositor has no layer-shell support, so no plugin can be shown");
        return;
    }
    let outbox = Rc::new(Outbox::default());
    let host = Rc::new(RefCell::new(Host {
        app: app.clone(),
        plugins: Vec::new(),
        windows: None,
        notifications: None,
        tray: None,
        outbox: outbox.clone(),
        monitors: Vec::new(),
        watches: BTreeMap::new(),
        changes: Rc::default(),
        contexts: None,
        asking: HashSet::new(),
    }));
    *outbox.host.borrow_mut() = Rc::downgrade(&host);

    if let Some(display) = gdk::Display::default() {
        let monitors = display.monitors();
        host.borrow_mut().sync_monitors(&monitors);
        let weak = Rc::downgrade(&host);
        monitors.connect_items_changed(move |model, _, _, _| {
            let weak = weak.clone();
            let model = model.clone();
            glib::idle_add_local_once(move || {
                if let Some(host) = weak.upgrade() {
                    host.borrow_mut().sync_monitors(&model);
                }
            });
        });
    }
    Host::reload(&host);
    watch_plugin_dirs(&host);
    std::mem::forget(host);
}

pub fn fingerprint(descriptor: &Descriptor) -> Vec<Option<SystemTime>> {
    let desktop = descriptor.dir.join(format!("{}.desktop", descriptor.id));
    let program = descriptor.exec.as_ref().and_then(|argv| argv.first()).map(PathBuf::from);
    [Some(desktop), descriptor.ui.clone(), descriptor.css.clone(), program]
        .into_iter()
        .map(|path| path.and_then(|path| std::fs::metadata(path).and_then(|meta| meta.modified()).ok()))
        .collect()
}

pub fn reload_set(
    loaded: &[(String, Option<String>, bool)],
    wanted: &[String],
) -> HashSet<String> {
    let mut reload: HashSet<String> = loaded
        .iter()
        .filter(|(id, _, same)| !same || !wanted.contains(id))
        .map(|(id, _, _)| id.clone())
        .collect();
    loop {
        let before = reload.len();
        for (id, parent, _) in loaded {
            if parent.as_ref().is_some_and(|parent| reload.contains(parent)) {
                reload.insert(id.clone());
            }
        }
        if reload.len() == before {
            return reload;
        }
    }
}

fn watch_plugin_dirs(host: &Rc<RefCell<Host>>) {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for dir in catalog::search_dirs() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            dirs.extend(entries.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()));
        }
        dirs.push(dir);
    }
    {
        let this = host.borrow();
        for plugin in this.plugins.iter().filter(|plugin| !plugin.retired) {
            if let Some(program) = plugin.descriptor.exec.as_ref().and_then(|argv| argv.first())
                && let Some(parent) = Path::new(program).parent()
            {
                dirs.push(parent.to_path_buf());
            }
        }
    }
    let changes = host.borrow().changes.clone();
    for dir in dirs {
        if host.borrow().watches.contains_key(&dir) {
            continue;
        }
        let monitor = match gio::File::for_path(&dir).monitor_directory(gio::FileMonitorFlags::NONE, None::<&gio::Cancellable>) {
            Ok(monitor) => monitor,
            Err(error) => {
                eprintln!("lushell: cannot watch {} for plugin changes: {error}", dir.display());
                continue;
            }
        };
        let weak = Rc::downgrade(host);
        let changes = changes.clone();
        monitor.connect_changed(move |_, _, _, _| {
            let change = changes.get() + 1;
            changes.set(change);
            let weak = weak.clone();
            let changes = changes.clone();
            glib::timeout_add_local_once(QUIET_BEFORE_RELOAD, move || {
                if changes.get() != change {
                    return;
                }
                if let Some(host) = weak.upgrade() {
                    Host::reload(&host);
                    watch_plugin_dirs(&host);
                }
            });
        });
        host.borrow_mut().watches.insert(dir, monitor);
    }
}

fn make_process(host: &Rc<RefCell<Host>>, index: usize, descriptor: &Descriptor, argv: Vec<std::ffi::OsString>) -> Rc<Isolated> {
    let on_start = Rc::downgrade(host);
    let on_exit = Rc::downgrade(host);
    let env = vec![
        ("LUNOX_PLUGIN_ID".to_string(), descriptor.id.clone().into()),
        ("LUNOX_PLUGIN_DIR".to_string(), descriptor.dir.clone().into_os_string()),
    ];
    Isolated::new(
        descriptor.id.clone(),
        argv,
        env,
        move |stdin, stdout| {
            if let Some(host) = on_start.upgrade() {
                Host::started(&host, index, stdin, stdout);
            }
        },
        move |ending| {
            if let Some(host) = on_exit.upgrade() {
                host.borrow_mut().ended(index, ending);
            }
        },
    )
}

fn plugin_settings(descriptor: &Descriptor) -> Option<(gio::Settings, Vec<String>)> {
    let system = gio::SettingsSchemaSource::default();
    let own = gio::SettingsSchemaSource::from_directory(&descriptor.dir, system.as_ref(), false).ok();
    let schema = own.as_ref().or(system.as_ref())?.lookup(&descriptor.settings, true)?;
    let keys = schema.list_keys().iter().map(|key| key.to_string()).collect();
    let path = schema.path().is_none().then(|| descriptor.settings_path());
    Some((gio::Settings::new_full(&schema, None::<&gio::SettingsBackend>, path.as_deref()), keys))
}

fn slot_layout(descriptor: &Descriptor) -> Option<catalog::Layout> {
    let (settings, keys) = plugin_settings(descriptor)?;
    if !keys.iter().any(|key| key == SLOTS_KEY) {
        return None;
    }
    let mut layout: catalog::Layout = settings
        .value(SLOTS_KEY)
        .get::<std::collections::HashMap<String, Vec<String>>>()?
        .into_iter()
        .collect();
    layout.sort();
    Some(layout)
}

fn bus_proxies(descriptor: &Descriptor) -> Vec<bus_proxy::BusProxy> {
    let mut proxies = Vec::new();
    for system in [false, true] {
        let names: Vec<String> = descriptor
            .permissions
            .iter()
            .filter_map(|permission| match permission {
                catalog::Permission::Bus { system: wanted, name } if *wanted == system => Some(name.clone()),
                _ => None,
            })
            .collect();
        if names.is_empty() {
            continue;
        }
        let bus = if system { "system" } else { "session" };
        if !sandbox::found("xdg-dbus-proxy") {
            eprintln!("lushell: xdg-dbus-proxy is not installed, so the {} plugin gets no {bus} bus", descriptor.id);
            continue;
        }
        let path = glib::user_runtime_dir().join("lunox-plugins").join(format!("{}.{bus}-bus", descriptor.id));
        match bus_proxy::start(system, &path, &names) {
            Ok(proxy) => proxies.push(proxy),
            Err(error) => eprintln!("lushell: no {bus} bus for the {} plugin: {error}", descriptor.id),
        }
    }
    proxies
}

fn bus_socket(buses: &[bus_proxy::BusProxy], system: bool) -> Option<PathBuf> {
    buses.iter().find(|proxy| proxy.system == system).map(|proxy| proxy.path.clone())
}

fn sandboxed_argv(
    descriptor: &Descriptor,
    wayland_socket: Option<PathBuf>,
    buses: &[bus_proxy::BusProxy],
) -> Option<Vec<std::ffi::OsString>> {
    let argv = descriptor.exec.clone()?;
    if !sandbox::enabled() {
        eprintln!("lushell: LUNOX_PLUGIN_SANDBOX=0, so the {} plugin runs without a sandbox", descriptor.id);
        return Some(argv);
    }
    if !sandbox::found("bwrap") {
        if approval::installed_by_system(&descriptor.dir) {
            eprintln!("lushell: bwrap is not installed, so the {} plugin runs without a sandbox", descriptor.id);
            return Some(argv);
        }
        eprintln!("lushell: not starting the {} plugin: bwrap is not installed to sandbox it", descriptor.id);
        return None;
    }
    let data_dir = glib::user_data_dir().join("lunox").join("plugin-data").join(&descriptor.id);
    if let Err(error) = std::fs::create_dir_all(&data_dir) {
        eprintln!("lushell: not starting the {} plugin: {}: {error}", descriptor.id, data_dir.display());
        return None;
    }
    let runtime_dir = glib::user_runtime_dir();
    let switcher_socket = std::env::var_os("WAYLAND_DISPLAY")
        .filter(|display| !display.is_empty())
        .map(|display| runtime_dir.join(format!("{}.switcher.sock", display.to_string_lossy())));
    let paths = sandbox::Paths {
        home: glib::home_dir(),
        runtime_dir,
        data_dir,
        wayland_socket,
        switcher_socket,
        session_bus: bus_socket(buses, false),
        system_bus: bus_socket(buses, true),
    };
    let wrapped = sandbox::bwrap(descriptor, &argv, &paths);
    Some(if sandbox::found("systemd-run") { sandbox::with_limits(wrapped) } else { wrapped })
}

pub fn logind_call(action: &str) -> Result<(&'static str, glib::Variant), String> {
    Ok(match action {
        "lock" => ("LockSession", ("auto",).to_variant()),
        "logout" => ("TerminateSession", ("auto",).to_variant()),
        "suspend" => ("Suspend", (true,).to_variant()),
        "restart" => ("Reboot", (true,).to_variant()),
        "shutdown" => ("PowerOff", (true,).to_variant()),
        other => return Err(format!("{other} is not lock, logout, suspend, restart or shutdown")),
    })
}

fn session_action(action: &str) -> Result<(), String> {
    let (method, arguments) = logind_call(action)?;
    gio::bus_get(gio::BusType::System, None::<&gio::Cancellable>, move |connection| {
        let connection = match connection {
            Ok(connection) => connection,
            Err(error) => {
                eprintln!("lushell: no system bus for {method}: {error}");
                return;
            }
        };
        connection.call(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            method,
            Some(&arguments),
            None,
            gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION,
            -1,
            None::<&gio::Cancellable>,
            move |result| {
                if let Err(error) = result {
                    eprintln!("lushell: logind refused {method}: {error}");
                }
            },
        );
    });
    Ok(())
}

fn layer_shell_edge(edge: Edge) -> gtk4_layer_shell::Edge {
    match edge {
        Edge::Top => gtk4_layer_shell::Edge::Top,
        Edge::Bottom => gtk4_layer_shell::Edge::Bottom,
        Edge::Left => gtk4_layer_shell::Edge::Left,
        Edge::Right => gtk4_layer_shell::Edge::Right,
    }
}

fn configure_window(window: &Window, spec: &WindowSpec, monitor: Option<&gdk::Monitor>) {
    window.init_layer_shell();
    window.set_layer(match spec.layer {
        Layer::Background => gtk4_layer_shell::Layer::Background,
        Layer::Bottom => gtk4_layer_shell::Layer::Bottom,
        Layer::Top => gtk4_layer_shell::Layer::Top,
        Layer::Overlay => gtk4_layer_shell::Layer::Overlay,
    });
    window.set_namespace(Some(&spec.namespace));
    window.set_keyboard_mode(match spec.keyboard {
        Keyboard::None => gtk4_layer_shell::KeyboardMode::None,
        Keyboard::OnDemand => gtk4_layer_shell::KeyboardMode::OnDemand,
        Keyboard::Exclusive => gtk4_layer_shell::KeyboardMode::Exclusive,
    });
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(layer_shell_edge(edge), spec.anchors.contains(&edge));
    }
    for (edge, margin) in &spec.margins {
        window.set_margin(layer_shell_edge(*edge), *margin);
    }
    match spec.exclusive_zone {
        ExclusiveZone::Auto => window.auto_exclusive_zone_enable(),
        ExclusiveZone::Fixed(zone) => window.set_exclusive_zone(zone),
    }
    if let Some(monitor) = monitor {
        window.set_monitor(Some(monitor));
    }
}

fn widget(object: &glib::Object) -> Option<Widget> {
    object.downcast_ref::<Widget>().cloned()
}

fn slot_box(instance: &Instance, name: &str) -> Option<GtkBox> {
    instance.objects.get(name).and_then(|object| object.downcast_ref::<GtkBox>().cloned())
}

fn matches_listener(listener: &Listener, scope: &str, key: &str) -> bool {
    let name = &listener.target.name;
    let scope_matches = listener.target.scope.as_deref().is_none_or(|wanted| wanted == scope);
    scope_matches && (key == name || key.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('#')))
}

fn last_of_family(parent: &GtkBox, objects: &widgets::Objects, template: &str) -> Option<Widget> {
    let family: Vec<&glib::Object> = objects
        .iter()
        .filter(|(key, _)| {
            key.as_str() == template || key.strip_prefix(template).is_some_and(|rest| rest.starts_with('#'))
        })
        .map(|(_, object)| object)
        .collect();
    let mut last = None;
    let mut child = parent.first_child();
    while let Some(current) = child {
        if family.iter().any(|object| *object == current.upcast_ref::<glib::Object>()) {
            last = Some(current.clone());
        }
        child = current.next_sibling();
    }
    last
}

fn destroy_instance(instance: Instance) {
    if let Some(root) = &instance.root
        && let Some(parent) = root.parent().and_downcast::<GtkBox>()
    {
        parent.remove(root);
    }
    for window in instance.windows {
        window.destroy();
    }
}

impl Host {
    fn label(&self, index: usize) -> &str {
        &self.plugins[index].descriptor.id
    }

    fn sync_monitors(&mut self, model: &gio::ListModel) {
        let current: Vec<(String, gdk::Monitor)> = (0..model.n_items())
            .filter_map(|position| model.item(position).and_downcast::<gdk::Monitor>())
            .enumerate()
            .map(|(position, monitor)| {
                let scope = monitor
                    .connector()
                    .map(|connector| connector.to_string())
                    .unwrap_or_else(|| format!("monitor-{position}"));
                (scope, monitor)
            })
            .collect();
        let gone: Vec<String> = self
            .monitors
            .iter()
            .filter(|(_, old)| !current.iter().any(|(_, new)| new == old))
            .map(|(scope, _)| scope.clone())
            .collect();
        let added: Vec<(String, gdk::Monitor)> = current
            .iter()
            .filter(|(_, new)| !self.monitors.iter().any(|(_, old)| old == new))
            .cloned()
            .collect();
        self.monitors = current;

        let per_monitor: Vec<usize> = (0..self.plugins.len())
            .filter(|index| self.plugins[*index].descriptor.per_monitor())
            .collect();
        for scope in &gone {
            for index in &per_monitor {
                self.remove_scope(*index, scope);
            }
        }
        for (scope, monitor) in added {
            for index in &per_monitor {
                self.add_instance(*index, scope.clone(), Some(monitor.clone()), None);
            }
        }
    }

    fn reload(host: &Rc<RefCell<Host>>) {
        let (descriptors, errors) = catalog::discover(&catalog::search_dirs());
        for error in errors {
            eprintln!("lushell: skipping plugin {error}");
        }
        let mut wanted = Vec::new();
        let mut asks = Vec::new();
        for descriptor in descriptors {
            if !approval::installed_by_system(&descriptor.dir) {
                let hash = approval::hash(&descriptor);
                match approval::decision(&descriptor.id, &hash) {
                    Some(true) => {}
                    Some(false) => continue,
                    None => {
                        asks.push((descriptor, hash));
                        continue;
                    }
                }
            }
            let xml = match &descriptor.ui {
                Some(path) => match std::fs::read_to_string(path) {
                    Ok(xml) => xml,
                    Err(error) => {
                        eprintln!("lushell: skipping the {} plugin: {}: {error}", descriptor.id, path.display());
                        continue;
                    }
                },
                None => String::new(),
            };
            let fingerprint = fingerprint(&descriptor);
            wanted.push((descriptor, xml, fingerprint));
        }
        let layouts: BTreeMap<String, catalog::Layout> = wanted
            .iter()
            .filter_map(|(descriptor, _, _)| slot_layout(descriptor).map(|layout| (descriptor.id.clone(), layout)))
            .collect();
        let sources: Vec<(String, String, Vec<Option<SystemTime>>)> =
            wanted.iter().map(|(descriptor, xml, fingerprint)| (descriptor.id.clone(), xml.clone(), fingerprint.clone())).collect();
        let wanted: Vec<(Descriptor, String, Vec<Option<SystemTime>>)> =
            catalog::place(wanted.into_iter().map(|(descriptor, _, _)| descriptor).collect(), &layouts)
                .into_iter()
                .filter_map(|descriptor| {
                    let (_, xml, fingerprint) = sources.iter().find(|(id, _, _)| id == descriptor.base_id())?;
                    Some((descriptor, xml.clone(), fingerprint.clone()))
                })
                .collect();

        let mut this = host.borrow_mut();
        for (descriptor, hash) in asks {
            if !this.asking.insert(descriptor.id.clone()) {
                continue;
            }
            eprintln!("lushell: asking whether to allow the {} plugin from {}", descriptor.id, descriptor.dir.display());
            let weak = Rc::downgrade(host);
            let id = descriptor.id.clone();
            approval::ask(&this.app, &descriptor, move |allowed| {
                approval::remember(&id, &hash, allowed);
                if let Some(host) = weak.upgrade() {
                    host.borrow_mut().asking.remove(&id);
                    Host::reload(&host);
                    watch_plugin_dirs(&host);
                }
            });
        }
        let loaded: Vec<(String, Option<String>, bool)> = this
            .plugins
            .iter()
            .filter(|plugin| !plugin.retired)
            .map(|plugin| {
                let same = wanted.iter().any(|(descriptor, xml, fingerprint)| {
                    *descriptor == plugin.descriptor && *xml == plugin.xml && *fingerprint == plugin.fingerprint
                });
                (
                    plugin.descriptor.id.clone(),
                    plugin.descriptor.slot.as_ref().map(|slot| slot.plugin.clone()),
                    same,
                )
            })
            .collect();
        let wanted_ids: Vec<String> = wanted.iter().map(|(descriptor, _, _)| descriptor.id.clone()).collect();
        let reload = reload_set(&loaded, &wanted_ids);
        let fresh_ids: Vec<String> = wanted_ids
            .iter()
            .filter(|id| reload.contains(*id) || !loaded.iter().any(|(known, _, _)| known == *id))
            .cloned()
            .collect();
        if reload.is_empty() && fresh_ids.is_empty() {
            return;
        }

        for index in 0..this.plugins.len() {
            if !this.plugins[index].retired && reload.contains(&this.plugins[index].descriptor.id) {
                eprintln!("lushell: unloading the {} plugin", this.label(index));
                this.retire(index);
            }
        }

        let display = gdk::Display::default();
        let mut fresh = Vec::new();
        for (descriptor, xml, fingerprint) in wanted {
            if !fresh_ids.contains(&descriptor.id) {
                continue;
            }
            let css = match (&descriptor.css, &display) {
                (Some(path), Some(display)) => {
                    let provider = CssProvider::new();
                    provider.load_from_path(path);
                    gtk4::style_context_add_provider_for_display(
                        display,
                        &provider,
                        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
                    );
                    Some(provider)
                }
                _ => None,
            };
            eprintln!("lushell: loading the {} plugin", descriptor.id);
            let index = this.plugins.len();
            let grants: Vec<String> = descriptor
                .permissions
                .iter()
                .filter_map(|permission| match permission {
                    catalog::Permission::Wayland(grant) => Some(grant.clone()),
                    _ => None,
                })
                .collect();
            let wayland = if grants.is_empty() || !sandbox::enabled() {
                None
            } else {
                if this.contexts.is_none() {
                    match contexts::Contexts::connect() {
                        Ok(contexts) => this.contexts = Some(contexts),
                        Err(error) => eprintln!("lushell: plugins cannot get their own Wayland connection: {error}"),
                    }
                }
                let path = glib::user_runtime_dir().join("lunox-plugins").join(format!("{}.wayland", descriptor.id));
                let app_id = format!("lunox.plugin.{}", descriptor.id);
                this.contexts.as_mut().and_then(|contexts| {
                    contexts
                        .socket(&path, &app_id, &grants)
                        .inspect_err(|error| eprintln!("lushell: no Wayland connection for the {} plugin: {error}", descriptor.id))
                        .ok()
                })
            };
            let buses = if sandbox::enabled() { bus_proxies(&descriptor) } else { Vec::new() };
            let settings = plugin_settings(&descriptor);
            if let Some((settings, _)) = &settings {
                let outbox = this.outbox.clone();
                let weak = Rc::downgrade(host);
                settings.connect_changed(None, move |settings, key| {
                    if key == SLOTS_KEY {
                        let weak = weak.clone();
                        glib::idle_add_local_once(move || {
                            if let Some(host) = weak.upgrade() {
                                Host::reload(&host);
                                watch_plugin_dirs(&host);
                            }
                        });
                    }
                    let value = settings.value(key).print(false).to_string();
                    outbox.push(Delivery::Plugin(index), Event::Setting { key: key.to_string(), value });
                });
            }
            this.plugins.push(Plugin {
                descriptor,
                xml,
                fingerprint,
                css,
                retired: false,
                instances: Vec::new(),
                listeners: Vec::new(),
                journal: Journal::default(),
                process: None,
                stdin: None,
                generation: 0,
                needs_rebuild: false,
                gone: false,
                wayland,
                buses,
                settings,
            });
            fresh.push(index);
        }

        if this.windows.is_none() && fresh.iter().any(|index| this.plugins[*index].descriptor.wants(WINDOWS_SERVICE)) {
            let outbox = this.outbox.clone();
            match windows::start(move |events| {
                for event in events {
                    outbox.push(Delivery::Watchers(WINDOWS_SERVICE), event);
                }
            }) {
                Ok(windows) => this.windows = Some(windows),
                Err(error) => eprintln!("lushell: the window list is not available: {error}"),
            }
        }

        if this.notifications.is_none() && fresh.iter().any(|index| this.plugins[*index].descriptor.wants(NOTIFICATIONS_SERVICE)) {
            let outbox = this.outbox.clone();
            this.notifications = Some(notifications::start(move |event| {
                outbox.push(Delivery::Watchers(NOTIFICATIONS_SERVICE), event);
            }));
        }

        if this.tray.is_none() && fresh.iter().any(|index| this.plugins[*index].descriptor.wants(TRAY_SERVICE)) {
            let outbox = this.outbox.clone();
            this.tray = Some(tray::start(move |event| {
                outbox.push(Delivery::Watchers(TRAY_SERVICE), event);
            }));
        }

        for index in &fresh {
            this.show_plugin(*index);
        }

        for index in fresh {
            let plugin = &this.plugins[index];
            if plugin.descriptor.exec.is_none() {
                continue;
            }
            if plugin.descriptor.slot.is_some() && plugin.instances.is_empty() {
                eprintln!(
                    "lushell: not starting the {} plugin: its slot {:?} does not exist",
                    plugin.descriptor.id, plugin.descriptor.slot
                );
                continue;
            }
            let Some(argv) =
                sandboxed_argv(&plugin.descriptor, plugin.wayland.as_ref().map(|socket| socket.path.clone()), &plugin.buses)
            else {
                continue;
            };
            let process = make_process(host, index, &plugin.descriptor, argv);
            this.plugins[index].process = Some(process.clone());
            glib::idle_add_local_once(move || process.start());
        }
    }

    fn find(&self, id: &str) -> Option<usize> {
        self.plugins.iter().position(|plugin| !plugin.retired && plugin.descriptor.id == id)
    }

    fn show_plugin(&mut self, index: usize) {
        let descriptor = self.plugins[index].descriptor.clone();
        if !descriptor.windows.is_empty() {
            let scopes: Vec<(String, Option<gdk::Monitor>)> = if descriptor.per_monitor() {
                self.monitors.iter().map(|(scope, monitor)| (scope.clone(), Some(monitor.clone()))).collect()
            } else {
                vec![(String::new(), None)]
            };
            for (scope, monitor) in scopes {
                self.add_instance(index, scope, monitor, None);
            }
            return;
        }
        let Some(slot) = &descriptor.slot else {
            return;
        };
        let Some(parent) = self.find(&slot.plugin) else {
            return;
        };
        let parents: Vec<(String, Option<gdk::Monitor>, Option<GtkBox>)> = self.plugins[parent]
            .instances
            .iter()
            .map(|instance| (instance.scope.clone(), instance.monitor.clone(), slot_box(instance, &slot.widget)))
            .collect();
        for (scope, monitor, slot_box) in parents {
            if let Some(slot_box) = slot_box {
                self.add_instance(index, scope, monitor, Some(slot_box));
            }
        }
    }

    fn retire(&mut self, index: usize) {
        if let Some(process) = &self.plugins[index].process {
            process.stop();
        }
        self.plugins[index].stdin = None;
        self.plugins[index].retired = true;
        self.plugins[index].wayland = None;
        self.plugins[index].buses.clear();
        self.plugins[index].settings = None;
        self.take_down(index);
        if let (Some(provider), Some(display)) = (self.plugins[index].css.take(), gdk::Display::default()) {
            gtk4::style_context_remove_provider_for_display(&display, &provider);
        }
    }

    fn insert_root(&self, slot: &GtkBox, root: &Widget, index: usize) {
        let key = |plugin: usize| (self.plugins[plugin].descriptor.order, self.plugins[plugin].descriptor.id.clone());
        let mine = key(index);
        let mut child = slot.first_child();
        while let Some(current) = child {
            let owner = self.plugins.iter().position(|plugin| {
                !plugin.retired && plugin.instances.iter().any(|instance| instance.root.as_ref() == Some(&current))
            });
            if owner.is_some_and(|owner| key(owner) > mine) {
                slot.insert_child_after(root, current.prev_sibling().as_ref());
                return;
            }
            child = current.next_sibling();
        }
        slot.append(root);
    }

    fn build_instance(&self, index: usize, scope: &str, monitor: Option<&gdk::Monitor>) -> Result<Instance, String> {
        let plugin = &self.plugins[index];
        let objects = widgets::build(&plugin.xml)?;
        let mut windows = Vec::new();
        for spec in &plugin.descriptor.windows {
            let window = objects
                .get(&spec.id)
                .and_then(|object| object.downcast_ref::<Window>().cloned())
                .ok_or_else(|| format!("the .ui file has no window with id {}", spec.id))?;
            window.set_application(Some(&self.app));
            configure_window(&window, spec, monitor);
            if let Some(service) = &self.windows {
                windows::watch_window(service, &window);
            }
            windows.push(window);
        }
        let root = match plugin.descriptor.slot {
            Some(_) => Some(
                objects
                    .get("root")
                    .and_then(widget)
                    .ok_or("the .ui file has no widget with id root")?,
            ),
            None => None,
        };
        Ok(Instance {
            scope: scope.to_string(),
            monitor: monitor.cloned(),
            objects,
            copies: BTreeMap::new(),
            windows,
            root,
        })
    }

    fn present(&self, index: usize, position: usize) {
        let plugin = &self.plugins[index];
        let instance = &plugin.instances[position];
        for (window, spec) in instance.windows.iter().zip(&plugin.descriptor.windows) {
            if spec.show {
                window.present();
            }
        }
    }

    fn add_instance(&mut self, index: usize, scope: String, monitor: Option<gdk::Monitor>, slot: Option<GtkBox>) {
        let plugin = &self.plugins[index];
        if plugin.gone || plugin.needs_rebuild || plugin.instances.iter().any(|instance| instance.scope == scope) {
            return;
        }
        let instance = match self.build_instance(index, &scope, monitor.as_ref()) {
            Ok(instance) => instance,
            Err(error) => {
                eprintln!("lushell: the {} plugin cannot be shown: {error}", self.label(index));
                return;
            }
        };
        if let (Some(slot), Some(root)) = (&slot, &instance.root) {
            self.insert_root(slot, root, index);
        }
        self.plugins[index].instances.push(instance);
        let position = self.plugins[index].instances.len() - 1;
        self.connect_listeners(index, position, None);
        self.replay(index, position);

        for child in self.children(index) {
            let Some(slot_name) = self.plugins[child].descriptor.slot.as_ref().map(|slot| slot.widget.clone()) else {
                continue;
            };
            match slot_box(&self.plugins[index].instances[position], &slot_name) {
                Some(slot) => self.add_instance(child, scope.clone(), monitor.clone(), Some(slot)),
                None => eprintln!(
                    "lushell: the {} plugin has no GtkBox {slot_name} for the {} plugin",
                    self.label(index),
                    self.label(child)
                ),
            }
        }

        self.present(index, position);
        if self.plugins[index].stdin.is_some() && !scope.is_empty() {
            self.deliver(index, &Event::ScopeAdded { scope });
        }
    }

    fn descriptors(&self) -> Vec<Descriptor> {
        self.plugins.iter().map(|plugin| plugin.descriptor.clone()).collect()
    }

    fn children(&self, index: usize) -> Vec<usize> {
        children_of(&self.descriptors(), &self.plugins[index].descriptor.id)
            .into_iter()
            .filter(|child| !self.plugins[*child].retired)
            .collect()
    }

    fn remove_scope(&mut self, index: usize, scope: &str) {
        for child in self.children(index) {
            self.remove_scope(child, scope);
        }
        let plugin = &mut self.plugins[index];
        let Some(position) = plugin.instances.iter().position(|instance| instance.scope == scope) else {
            return;
        };
        destroy_instance(plugin.instances.remove(position));
        if plugin.stdin.is_some() && !scope.is_empty() {
            self.deliver(index, &Event::ScopeRemoved { scope: scope.to_string() });
        }
    }

    fn take_down(&mut self, index: usize) {
        for child in self.children(index) {
            if let Some(process) = &self.plugins[child].process {
                process.stop();
            }
            self.plugins[child].stdin = None;
            self.take_down(child);
        }
        let plugin = &mut self.plugins[index];
        plugin.gone = true;
        for instance in std::mem::take(&mut plugin.instances) {
            destroy_instance(instance);
        }
    }

    fn rebuild(&mut self, index: usize) {
        let old_instances = std::mem::take(&mut self.plugins[index].instances);
        self.plugins[index].listeners.clear();
        self.plugins[index].journal = Journal::default();
        self.plugins[index].needs_rebuild = false;
        let children = self.children(index);
        for old in old_instances {
            let new = match self.build_instance(index, &old.scope, old.monitor.as_ref()) {
                Ok(new) => new,
                Err(error) => {
                    eprintln!("lushell: the {} plugin cannot be shown again: {error}", self.label(index));
                    for child in &children {
                        self.remove_scope(*child, &old.scope);
                    }
                    destroy_instance(old);
                    continue;
                }
            };
            if let (Some(old_root), Some(new_root)) = (&old.root, &new.root)
                && let Some(parent) = old_root.parent().and_downcast::<GtkBox>()
            {
                parent.insert_child_after(new_root, Some(old_root));
                parent.remove(old_root);
            }
            for child in &children {
                let child_plugin = &self.plugins[*child];
                let Some(slot) = &child_plugin.descriptor.slot else {
                    continue;
                };
                let Some(root) = child_plugin
                    .instances
                    .iter()
                    .find(|instance| instance.scope == old.scope)
                    .and_then(|instance| instance.root.clone())
                else {
                    continue;
                };
                if let Some(parent) = root.parent().and_downcast::<GtkBox>() {
                    parent.remove(&root);
                }
                match slot_box(&new, &slot.widget) {
                    Some(new_slot) => new_slot.append(&root),
                    None => self.plugins[*child].instances.retain(|instance| instance.scope != old.scope),
                }
            }
            destroy_instance(old);
            self.plugins[index].instances.push(new);
            let position = self.plugins[index].instances.len() - 1;
            self.present(index, position);
        }
    }

    fn started(host: &Rc<RefCell<Host>>, index: usize, stdin: ChildStdin, stdout: ChildStdout) {
        let mut this = host.borrow_mut();
        if this.plugins[index].gone {
            if let Some(process) = &this.plugins[index].process {
                process.stop();
            }
            return;
        }
        if this.plugins[index].needs_rebuild {
            this.rebuild(index);
        }
        let plugin = &mut this.plugins[index];
        plugin.generation += 1;
        plugin.stdin = Some(stdin);
        let generation = plugin.generation;
        let scopes: Vec<String> = plugin
            .instances
            .iter()
            .map(|instance| instance.scope.clone())
            .filter(|scope| !scope.is_empty())
            .collect();
        for scope in scopes {
            this.deliver(index, &Event::ScopeAdded { scope });
        }
        let settings: Vec<Event> = this.plugins[index]
            .settings
            .as_ref()
            .map(|(settings, keys)| {
                keys.iter()
                    .map(|key| Event::Setting { key: key.clone(), value: settings.value(key).print(false).to_string() })
                    .collect()
            })
            .unwrap_or_default();
        for event in settings {
            this.deliver(index, &event);
        }
        if this.plugins[index].descriptor.wants(WINDOWS_SERVICE)
            && let Some(windows) = this.windows.clone()
        {
            for event in windows.borrow().snapshot() {
                this.deliver(index, &event);
            }
        }
        if this.plugins[index].descriptor.wants(NOTIFICATIONS_SERVICE)
            && let Some(notifications) = this.notifications.clone()
        {
            for event in notifications.borrow().snapshot() {
                this.deliver(index, &event);
            }
        }
        if this.plugins[index].descriptor.wants(TRAY_SERVICE)
            && let Some(tray) = this.tray.clone()
        {
            for event in tray.borrow().snapshot() {
                this.deliver(index, &event);
            }
        }
        drop(this);

        let weak = Rc::downgrade(host);
        let mut buffer = Vec::new();
        let mut stdout = stdout;
        glib::source::unix_fd_add_local(
            stdout.as_raw_fd(),
            glib::IOCondition::IN | glib::IOCondition::HUP | glib::IOCondition::ERR,
            move |_, _| {
                let Some(host) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                let mut chunk = [0_u8; 8192];
                let read = match stdout.read(&mut chunk) {
                    Ok(read) => read,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                        return glib::ControlFlow::Continue;
                    }
                    Err(_) => 0,
                };
                if read == 0 {
                    return glib::ControlFlow::Break;
                }
                buffer.extend_from_slice(&chunk[..read]);
                let lines = take_lines(&mut buffer);
                let mut host = host.borrow_mut();
                if host.plugins[index].generation != generation {
                    return glib::ControlFlow::Break;
                }
                for line in lines {
                    host.handle_line(index, &line);
                }
                if buffer.len() > MAX_LINE {
                    eprintln!("lushell: the {} plugin sent a line that is too long; restarting it", host.label(index));
                    host.restart(index);
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            },
        );
    }

    fn ended(&mut self, index: usize, ending: Ending) {
        let plugin = &mut self.plugins[index];
        plugin.stdin = None;
        plugin.generation += 1;
        match ending {
            Ending::Crashed => {
                plugin.needs_rebuild = true;
                for instance in &plugin.instances {
                    for window in &instance.windows {
                        window.set_sensitive(false);
                    }
                    if let Some(root) = &instance.root {
                        root.set_sensitive(false);
                    }
                }
            }
            Ending::Quit => self.take_down(index),
        }
    }

    fn restart(&mut self, index: usize) {
        self.plugins[index].stdin = None;
        if let Some(process) = &self.plugins[index].process {
            process.kill();
        }
    }

    fn deliver(&mut self, index: usize, event: &Event) {
        let Some(stdin) = self.plugins[index].stdin.as_mut() else {
            return;
        };
        if let Err(error) = stdin.write_all(event.encode().as_bytes()) {
            eprintln!("lushell: the {} plugin is not reading what the shell sends ({error}); restarting it", self.label(index));
            self.restart(index);
        }
    }

    fn handle_line(&mut self, index: usize, line: &str) {
        let Some(command) = Command::parse(line) else {
            eprintln!("lushell: the {} plugin sent an unknown line: {:?}", self.label(index), line.trim_end());
            return;
        };
        if let Err(error) = self.apply(index, command) {
            eprintln!("lushell: the {} plugin: {error}", self.label(index));
        }
    }

    fn resolve(&self, index: usize, target: &Target) -> Result<Vec<glib::Object>, String> {
        let objects: Vec<glib::Object> = self.plugins[index]
            .instances
            .iter()
            .filter(|instance| target.scope.as_deref().is_none_or(|scope| scope == instance.scope))
            .filter_map(|instance| instance.objects.get(&target.name).cloned())
            .collect();
        if objects.is_empty() {
            return Err(format!("there is no widget named {}", scoped(&target.name, target.scope.as_deref().unwrap_or(""))));
        }
        Ok(objects)
    }

    fn resolve_widgets(&self, index: usize, target: &Target) -> Result<Vec<Widget>, String> {
        self.resolve(index, target)?
            .iter()
            .map(|object| widget(object).ok_or_else(|| format!("{} is not a widget", target.name)))
            .collect()
    }

    fn apply(&mut self, index: usize, command: Command) -> Result<(), String> {
        match command {
            Command::Set { target, property, value } => {
                let target = Target::parse(&target);
                for object in self.resolve(index, &target)? {
                    widgets::set_property(&object, &property, &value)?;
                }
                if target.scope.is_none() {
                    self.plugins[index].journal.set(&target.name, &property, &value);
                }
            }
            Command::AddClass { target, class } => self.class(index, &target, &class, true)?,
            Command::RemoveClass { target, class } => self.class(index, &target, &class, false)?,
            Command::Copy { template, number } => {
                let target = Target::parse(&template);
                if target.copy_number().is_some() {
                    return Err(format!("{template} is a copy; copy the template instead"));
                }
                let positions = self.positions(index, &target);
                if positions.is_empty() {
                    return Err(format!("there is no widget named {template}"));
                }
                for position in positions {
                    self.copy_in(index, position, &target.name, number)?;
                }
                if target.scope.is_none() {
                    self.plugins[index].journal.copy(&target.name, number);
                }
            }
            Command::Remove { target } => {
                let target = Target::parse(&target);
                let positions = self.positions(index, &target);
                let mut keys = Vec::new();
                for position in positions {
                    keys = self.remove_in(index, position, &target.name)?;
                }
                if target.scope.is_none() {
                    self.plugins[index].journal.remove(&target.name, &keys);
                }
            }
            Command::Listen { target, signal, property } => {
                let listener = Listener { target: Target::parse(&target), signal, property };
                if self.plugins[index].listeners.contains(&listener) {
                    return Ok(());
                }
                self.plugins[index].listeners.push(listener.clone());
                for position in 0..self.plugins[index].instances.len() {
                    self.connect(index, position, &listener, None)?;
                }
            }
            Command::Focus { target } => {
                for widget in self.resolve_widgets(index, &Target::parse(&target))? {
                    widget.grab_focus();
                }
            }
            Command::WindowActivate { window } => {
                let service = self.window_service(index)?;
                service.borrow().activate(window);
            }
            Command::WindowMinimize { window } => {
                let service = self.window_service(index)?;
                service.borrow().minimize(window);
            }
            Command::WindowRestore { window } => {
                let service = self.window_service(index)?;
                service.borrow().restore(window);
            }
            Command::WindowMaximize { window } => {
                let service = self.window_service(index)?;
                service.borrow().maximize(window, true);
            }
            Command::WindowUnmaximize { window } => {
                let service = self.window_service(index)?;
                service.borrow().maximize(window, false);
            }
            Command::WindowClose { window } => {
                let service = self.window_service(index)?;
                service.borrow().close(window);
            }
            Command::Launch { app } => {
                if !self.plugins[index].descriptor.wants(APPS_SERVICE) {
                    return Err("X-Lunox-Services=apps is needed to start apps".into());
                }
                let info = gio::AppInfo::all()
                    .into_iter()
                    .find(|info| info.id().as_deref() == Some(app.as_str()))
                    .ok_or_else(|| format!("there is no app {app}"))?;
                info.launch(&[], Some(&crate::app_scope::launch_context()))
                    .map_err(|error| format!("could not start {app}: {error}"))?;
            }
            Command::OpenSettings { module } => {
                if !self.plugins[index].descriptor.wants(APPS_SERVICE) {
                    return Err("X-Lunox-Services=apps is needed to open System Settings".into());
                }
                if module.is_empty() || !module.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
                    return Err(format!("{module:?} is not a System Settings page"));
                }
                let info = gio::AppInfo::create_from_commandline(
                    format!("luconf {module}"),
                    Some("luconf"),
                    gio::AppInfoCreateFlags::NONE,
                )
                .map_err(|error| format!("cannot open System Settings: {error}"))?;
                info.launch(&[], Some(&crate::app_scope::launch_context()))
                    .map_err(|error| format!("cannot open System Settings: {error}"))?;
            }
            Command::LaunchAction { app, action } => {
                if !self.plugins[index].descriptor.wants(APPS_SERVICE) {
                    return Err("X-Lunox-Services=apps is needed to start apps".into());
                }
                let info = gio::DesktopAppInfo::new(&app).ok_or_else(|| format!("there is no app {app}"))?;
                if !info.list_actions().iter().any(|known| known.as_str() == action) {
                    return Err(format!("{app} has no action {action}"));
                }
                info.launch_action(&action, Some(&crate::app_scope::launch_context()));
            }
            Command::Session { action } => {
                if !self.plugins[index].descriptor.wants(SESSION_SERVICE) {
                    return Err("X-Lunox-Services=session is needed for power and session actions".into());
                }
                session_action(&action)?;
            }
            Command::SetSetting { key, value } => {
                let (settings, keys) = self.plugins[index]
                    .settings
                    .as_ref()
                    .ok_or("the plugin has no settings schema")?;
                if !keys.contains(&key) {
                    return Err(format!("its settings have no key {key}"));
                }
                let schema = settings.settings_schema().ok_or("its settings schema is gone")?;
                let value_type = schema.key(&key).value_type();
                let variant = glib::Variant::parse(Some(&*value_type), &value)
                    .map_err(|error| format!("{value:?} is not a value for {key}: {error}"))?;
                settings.set_value(&key, &variant).map_err(|error| format!("cannot change {key}: {error}"))?;
            }
            Command::NotificationClear => {
                if !self.plugins[index].descriptor.wants(NOTIFICATIONS_SERVICE) {
                    return Err("X-Lunox-Services=notifications is needed to clear notifications".into());
                }
                if let Some(shared) = &self.notifications {
                    notifications::clear(shared);
                }
            }
            Command::TrayActivate { id, target } => {
                let (shared, widget) = self.tray_target(index, &target)?;
                tray::activate(&shared, id, &widget);
            }
            Command::TrayMenu { id, target } => {
                let (shared, widget) = self.tray_target(index, &target)?;
                tray::open_menu(&shared, id, &widget);
            }
            Command::NotificationClose { id } => {
                if !self.plugins[index].descriptor.wants(NOTIFICATIONS_SERVICE) {
                    return Err("X-Lunox-Services=notifications is needed to close notifications".into());
                }
                if let Some(shared) = &self.notifications {
                    notifications::close(shared, id, notifications::DISMISSED);
                }
            }
            Command::WindowButton { window, target } => {
                let service = self.window_service(index)?;
                for widget in self.resolve_widgets(index, &Target::parse(&target))? {
                    service.borrow_mut().track_button(window, &widget);
                }
            }
        }
        Ok(())
    }

    fn tray_target(&self, index: usize, target: &str) -> Result<(SharedTray, Widget), String> {
        if !self.plugins[index].descriptor.wants(TRAY_SERVICE) {
            return Err("X-Lunox-Services=tray is needed for the system tray".into());
        }
        let shared = self.tray.clone().ok_or("the tray is not running")?;
        let widget = self
            .resolve_widgets(index, &Target::parse(target))?
            .into_iter()
            .next()
            .ok_or_else(|| format!("there is no widget named {target}"))?;
        Ok((shared, widget))
    }

    fn window_service(&self, index: usize) -> Result<SharedWindows, String> {
        if !self.plugins[index].descriptor.wants(WINDOWS_SERVICE) {
            return Err("X-Lunox-Services=windows is needed to manage windows".into());
        }
        self.windows.clone().ok_or_else(|| "the window list is not available".into())
    }

    fn class(&mut self, index: usize, target: &str, class: &str, on: bool) -> Result<(), String> {
        let target = Target::parse(target);
        for widget in self.resolve_widgets(index, &target)? {
            if on {
                widget.add_css_class(class);
            } else {
                widget.remove_css_class(class);
            }
        }
        if target.scope.is_none() {
            self.plugins[index].journal.class(&target.name, class, on);
        }
        Ok(())
    }

    fn positions(&self, index: usize, target: &Target) -> Vec<usize> {
        self.plugins[index]
            .instances
            .iter()
            .enumerate()
            .filter(|(_, instance)| target.scope.as_deref().is_none_or(|scope| scope == instance.scope))
            .map(|(position, _)| position)
            .collect()
    }

    fn copy_in(&mut self, index: usize, position: usize, template: &str, number: u32) -> Result<(), String> {
        let key = copy_name(template, number);
        let plugin = &mut self.plugins[index];
        let instance = &mut plugin.instances[position];
        if instance.objects.contains_key(&key) {
            return Ok(());
        }
        if instance.copies.len() >= MAX_COPIES {
            return Err(format!("{key} would be more than {MAX_COPIES} copies"));
        }
        let original = instance
            .objects
            .get(template)
            .and_then(widget)
            .ok_or_else(|| format!("{template} is not a widget"))?;
        let parent = original
            .parent()
            .and_downcast::<GtkBox>()
            .ok_or_else(|| format!("{template} is not inside a GtkBox, so it cannot be copied"))?;
        let (copy, objects) = widgets::build_copy(&plugin.xml, template, number)?;
        let after = last_of_family(&parent, &instance.objects, template);
        parent.insert_child_after(&copy, after.as_ref());
        let keys: Vec<String> = objects.keys().cloned().collect();
        instance.copies.insert(key, keys.clone());
        instance.objects.extend(objects);
        self.connect_listeners(index, position, Some(&keys));
        Ok(())
    }

    fn remove_in(&mut self, index: usize, position: usize, key: &str) -> Result<Vec<String>, String> {
        let instance = &mut self.plugins[index].instances[position];
        let keys = instance
            .copies
            .remove(key)
            .ok_or_else(|| format!("{key} is not a copy, so it cannot be removed"))?;
        if let Some(copy) = instance.objects.get(key).and_then(widget)
            && let Some(parent) = copy.parent().and_downcast::<GtkBox>()
        {
            parent.remove(&copy);
        }
        for key in &keys {
            instance.objects.remove(key);
        }
        Ok(keys)
    }

    fn connect_listeners(&mut self, index: usize, position: usize, only: Option<&[String]>) {
        let listeners = self.plugins[index].listeners.clone();
        for listener in &listeners {
            if let Err(error) = self.connect(index, position, listener, only) {
                eprintln!("lushell: the {} plugin: {error}", self.label(index));
            }
        }
    }

    fn connect(&self, index: usize, position: usize, listener: &Listener, only: Option<&[String]>) -> Result<(), String> {
        let instance = &self.plugins[index].instances[position];
        for (key, object) in &instance.objects {
            if !matches_listener(listener, &instance.scope, key) {
                continue;
            }
            if only.is_some_and(|only| !only.contains(key)) {
                continue;
            }
            if let Some(property) = &listener.property {
                widgets::readable_property(object, property)?;
            }
            let outbox = self.outbox.clone();
            let target = scoped(key, &instance.scope);
            let signal = listener.signal.clone();
            let property = listener.property.clone();
            let weak = object.downgrade();
            widgets::connect_signal(object, &listener.signal, move || {
                let value = property.as_ref().and_then(|property| {
                    weak.upgrade().map(|object| widgets::value_to_text(&object.property_value(property)))
                });
                outbox.push(
                    Delivery::Plugin(index),
                    Event::Signal { target: target.clone(), signal: signal.clone(), value },
                );
            })?;
        }
        Ok(())
    }

    fn replay(&mut self, index: usize, position: usize) {
        let journal = self.plugins[index].journal.clone();
        for (template, number) in &journal.copies {
            if let Err(error) = self.copy_in(index, position, template, *number) {
                eprintln!("lushell: the {} plugin: {error}", self.label(index));
            }
        }
        let instance = &self.plugins[index].instances[position];
        for (name, property, value) in &journal.sets {
            if let Some(object) = instance.objects.get(name)
                && let Err(error) = widgets::set_property(object, property, value)
            {
                eprintln!("lushell: the {} plugin: {error}", self.label(index));
            }
        }
        for (name, class, on) in &journal.classes {
            if let Some(widget) = instance.objects.get(name).and_then(widget) {
                if *on {
                    widget.add_css_class(class);
                } else {
                    widget.remove_css_class(class);
                }
            }
        }
    }
}

fn take_lines(buffer: &mut Vec<u8>) -> Vec<String> {
    let mut lines = Vec::new();
    while let Some(newline) = buffer.iter().position(|byte| *byte == b'\n') {
        let bytes: Vec<u8> = buffer.drain(..=newline).collect();
        lines.push(String::from_utf8_lossy(&bytes).into_owned());
    }
    lines
}

#[cfg(test)]
#[path = "../../tests/unit/plugins.rs"]
mod tests;
