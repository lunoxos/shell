use gtk4::glib::{self, KeyFile, KeyFileFlags};
use std::{
    collections::HashSet,
    ffi::OsString,
    path::{Path, PathBuf},
};

const ENTRY: &str = "Desktop Entry";
const WINDOW_GROUP: &str = "X-Lunox Window ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Background,
    Bottom,
    Top,
    Overlay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyboard {
    None,
    OnDemand,
    Exclusive,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExclusiveZone {
    Auto,
    Fixed(i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowSpec {
    pub id: String,
    pub layer: Layer,
    pub anchors: Vec<Edge>,
    pub margins: Vec<(Edge, i32)>,
    pub exclusive_zone: ExclusiveZone,
    pub keyboard: Keyboard,
    pub per_monitor: bool,
    pub namespace: String,
    pub show: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Permission {
    Wayland(String),
    Network,
    Switcher,
    Read(PathBuf),
    Bus { system: bool, name: String },
    PipeWire,
}

impl Permission {
    pub fn describe(&self) -> String {
        match self {
            Permission::Wayland(grant) => format!("talk to the compositor ({grant})"),
            Permission::Network => "use the network".to_string(),
            Permission::Switcher => "drive the Alt+Tab window switcher".to_string(),
            Permission::Read(path) => format!("read {}", path.display()),
            Permission::Bus { system: false, name } => format!("talk to {name} on the session bus"),
            Permission::Bus { system: true, name } => format!("talk to {name} on the system bus"),
            Permission::PipeWire => "control sound through PipeWire".to_string(),
        }
    }
}

pub fn parse_permission(text: &str, home: &Path) -> Result<Permission, String> {
    let permission = match text.split_once(':') {
        None if text == "network" => Permission::Network,
        None if text == "switcher" => Permission::Switcher,
        None if text == "pipewire" => Permission::PipeWire,
        Some((bus @ ("dbus-session" | "dbus-system"), name)) if bus_name(name) => {
            Permission::Bus { system: bus == "dbus-system", name: name.to_string() }
        }
        Some(("wayland", grant)) if !grant.is_empty() && grant.chars().all(|c| c.is_ascii_lowercase() || c == '-') => {
            Permission::Wayland(grant.to_string())
        }
        Some(("read", path)) => {
            let path = match path.strip_prefix("~/") {
                Some(rest) => home.join(rest),
                None => PathBuf::from(path),
            };
            if !path.is_absolute() || path.components().any(|part| part == std::path::Component::ParentDir) {
                return Err(format!("read:{} is not an absolute path", path.display()));
            }
            Permission::Read(path)
        }
        _ => return Err(format!("unknown permission {text}")),
    };
    Ok(permission)
}

pub fn bus_name(name: &str) -> bool {
    let name = name.strip_suffix(".*").unwrap_or(name);
    name.contains('.')
        && name.split('.').all(|part| {
            !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub plugin: String,
    pub widget: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Descriptor {
    pub id: String,
    pub dir: PathBuf,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub exec: Option<Vec<OsString>>,
    pub ui: Option<PathBuf>,
    pub css: Option<PathBuf>,
    pub slot: Option<Slot>,
    pub order: i32,
    pub services: Vec<String>,
    pub permissions: Vec<Permission>,
    pub settings: String,
    pub instance: Option<String>,
    pub windows: Vec<WindowSpec>,
}

pub type Layout = Vec<(String, Vec<String>)>;

pub fn split_entry(entry: &str) -> Option<(&str, Option<&str>)> {
    let (id, instance) = match entry.split_once(':') {
        Some((id, instance)) => (id, Some(instance)),
        None => (entry, None),
    };
    let valid = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    (valid(id) && instance.is_none_or(valid)).then_some((id, instance))
}

pub fn place(descriptors: Vec<Descriptor>, layouts: &std::collections::BTreeMap<String, Layout>) -> Vec<Descriptor> {
    let mut placed: Vec<Descriptor> = Vec::new();
    for descriptor in descriptors {
        let Some((parent, layout)) = descriptor
            .slot
            .as_ref()
            .and_then(|slot| layouts.get(&slot.plugin).map(|layout| (slot.plugin.clone(), layout)))
        else {
            placed.push(descriptor);
            continue;
        };
        for (widget, entries) in layout {
            for (position, entry) in entries.iter().enumerate() {
                let Some((id, instance)) = split_entry(entry) else {
                    continue;
                };
                if id != descriptor.id || placed.iter().any(|known| known.id == *entry) {
                    continue;
                }
                let mut copy = descriptor.clone();
                copy.id = entry.clone();
                copy.instance = instance.map(str::to_string);
                copy.slot = Some(Slot { plugin: parent.clone(), widget: widget.clone() });
                copy.order = position as i32;
                placed.push(copy);
            }
        }
    }
    placed
}

impl Descriptor {
    pub fn base_id(&self) -> &str {
        self.id.split_once(':').map_or(self.id.as_str(), |(id, _)| id)
    }

    pub fn settings_path(&self) -> String {
        match &self.instance {
            Some(instance) => format!("/org/lunox/plugins/{}/{instance}/", self.base_id()),
            None => format!("/org/lunox/plugins/{}/", self.base_id()),
        }
    }

    pub fn per_monitor(&self) -> bool {
        self.windows.iter().any(|window| window.per_monitor)
    }

    pub fn wants(&self, service: &str) -> bool {
        self.services.iter().any(|wanted| wanted == service)
    }
}

#[derive(Debug)]
pub enum Parsed {
    Plugin(Descriptor),
    Hidden,
}

pub fn search_dirs() -> Vec<PathBuf> {
    std::iter::once(glib::user_data_dir())
        .chain(glib::system_data_dirs())
        .map(|dir| dir.join("lunox").join("plugins"))
        .collect()
}

pub fn discover(dirs: &[PathBuf]) -> (Vec<Descriptor>, Vec<String>) {
    let mut seen = HashSet::new();
    let mut plugins = Vec::new();
    let mut errors = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut ids: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        ids.sort();
        for id in ids {
            if seen.contains(&id) {
                continue;
            }
            let plugin_dir = dir.join(&id);
            let file = plugin_dir.join(format!("{id}.desktop"));
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            seen.insert(id.clone());
            match parse(&id, &plugin_dir, &text) {
                Ok(Parsed::Plugin(descriptor)) => plugins.push(descriptor),
                Ok(Parsed::Hidden) => {}
                Err(error) => errors.push(format!("{}: {error}", file.display())),
            }
        }
    }
    (plugins, errors)
}

pub fn parse(id: &str, dir: &Path, text: &str) -> Result<Parsed, String> {
    let file = KeyFile::new();
    file.load_from_data(text, KeyFileFlags::NONE).map_err(|error| error.to_string())?;
    if !file.has_group(ENTRY) {
        return Err(format!("no [{ENTRY}] group"));
    }
    if id.starts_with('.') || !id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
        return Err(format!("{id:?} is not a valid plugin id"));
    }
    if file.boolean(ENTRY, "Hidden").unwrap_or(false) {
        return Ok(Parsed::Hidden);
    }
    if !file.boolean(ENTRY, "X-Lunox-Plugin").unwrap_or(false) {
        return Err("X-Lunox-Plugin=true is missing".into());
    }
    let string = |key: &str| file.string(ENTRY, key).ok().map(|value| value.to_string());
    let localized = |key: &str| file.locale_string(ENTRY, key, None).ok().map(|value| value.to_string());

    let exec = match string("Exec") {
        Some(line) => {
            let mut argv = glib::shell_parse_argv(&line).map_err(|error| format!("Exec: {error}"))?;
            if argv.is_empty() {
                return Err("Exec is empty".into());
            }
            let program = Path::new(&argv[0]);
            if program.is_relative() {
                argv[0] = dir.join(program).into_os_string();
            }
            Some(argv)
        }
        None => None,
    };

    let slot = match string("X-Lunox-Slot") {
        Some(value) => {
            let (plugin, widget) = value
                .split_once(':')
                .filter(|(plugin, widget)| !plugin.is_empty() && !widget.is_empty())
                .ok_or_else(|| format!("X-Lunox-Slot={value} is not <plugin>:<widget>"))?;
            if plugin == id {
                return Err("a plugin cannot go into its own slot".into());
            }
            Some(Slot { plugin: plugin.to_string(), widget: widget.to_string() })
        }
        None => None,
    };

    let mut windows = Vec::new();
    for group in file.groups().iter() {
        if let Some(window) = group.strip_prefix(WINDOW_GROUP) {
            windows.push(parse_window(&file, group, window, id)?);
        }
    }

    if slot.is_some() && !windows.is_empty() {
        return Err("a plugin goes into a slot or has its own windows, not both".into());
    }
    let home = glib::home_dir();
    let permissions = file
        .string_list(ENTRY, "X-Lunox-Permissions")
        .map(|list| list.iter().map(|text| parse_permission(text.as_str(), &home)).collect::<Result<Vec<_>, _>>())
        .unwrap_or_else(|_| Ok(Vec::new()))?;
    let ui = string("X-Lunox-Ui").map(|path| dir.join(path));
    if ui.is_none() && (slot.is_some() || !windows.is_empty()) {
        return Err("X-Lunox-Ui is missing".into());
    }
    if ui.is_none() && exec.is_none() {
        return Err("a plugin needs X-Lunox-Ui, Exec or both".into());
    }

    Ok(Parsed::Plugin(Descriptor {
        id: id.to_string(),
        dir: dir.to_path_buf(),
        name: localized("Name").unwrap_or_else(|| id.to_string()),
        description: localized("Comment").unwrap_or_default(),
        icon: string("Icon").unwrap_or_default(),
        exec,
        ui,
        css: string("X-Lunox-Css").map(|path| dir.join(path)),
        slot,
        order: file.integer(ENTRY, "X-Lunox-Order").unwrap_or(0),
        services: file
            .string_list(ENTRY, "X-Lunox-Services")
            .map(|list| list.iter().map(|service| service.to_string()).collect())
            .unwrap_or_default(),
        permissions,
        settings: string("X-Lunox-Settings").unwrap_or_else(|| format!("org.lunox.plugins.{id}")),
        instance: None,
        windows,
    }))
}

fn parse_window(file: &KeyFile, group: &str, id: &str, plugin: &str) -> Result<WindowSpec, String> {
    if id.is_empty() {
        return Err(format!("[{group}] names no window"));
    }
    let string = |key: &str| file.string(group, key).ok().map(|value| value.to_string());
    let edge = |name: &str| match name {
        "top" => Ok(Edge::Top),
        "bottom" => Ok(Edge::Bottom),
        "left" => Ok(Edge::Left),
        "right" => Ok(Edge::Right),
        other => Err(format!("[{group}] unknown edge {other}")),
    };

    let layer = match string("Layer").as_deref() {
        None | Some("top") => Layer::Top,
        Some("background") => Layer::Background,
        Some("bottom") => Layer::Bottom,
        Some("overlay") => Layer::Overlay,
        Some(other) => return Err(format!("[{group}] unknown Layer={other}")),
    };
    let anchors = file
        .string_list(group, "Anchor")
        .map(|list| list.iter().map(|name| edge(name.as_str())).collect::<Result<Vec<_>, _>>())
        .unwrap_or_else(|_| Ok(Vec::new()))?;
    let mut margins = Vec::new();
    for (key, side) in [
        ("MarginTop", Edge::Top),
        ("MarginBottom", Edge::Bottom),
        ("MarginLeft", Edge::Left),
        ("MarginRight", Edge::Right),
    ] {
        if let Ok(margin) = file.integer(group, key) {
            margins.push((side, margin));
        }
    }
    let exclusive_zone = match string("ExclusiveZone").as_deref() {
        None => ExclusiveZone::Fixed(0),
        Some("auto") => ExclusiveZone::Auto,
        Some(value) => ExclusiveZone::Fixed(
            value.parse().map_err(|_| format!("[{group}] ExclusiveZone={value} is not a number or auto"))?,
        ),
    };
    let keyboard = match string("Keyboard").as_deref() {
        None | Some("none") => Keyboard::None,
        Some("on-demand") => Keyboard::OnDemand,
        Some("exclusive") => Keyboard::Exclusive,
        Some(other) => return Err(format!("[{group}] unknown Keyboard={other}")),
    };
    let per_monitor = match string("Monitors").as_deref() {
        None | Some("one") => false,
        Some("all") => true,
        Some(other) => return Err(format!("[{group}] unknown Monitors={other}")),
    };

    Ok(WindowSpec {
        id: id.to_string(),
        layer,
        anchors,
        margins,
        exclusive_zone,
        keyboard,
        per_monitor,
        namespace: string("Namespace").unwrap_or_else(|| format!("lunox-{plugin}-{id}")),
        show: file.boolean(group, "Show").unwrap_or(true),
    })
}

pub fn children_of(plugins: &[Descriptor], parent: &str) -> Vec<usize> {
    let mut children: Vec<usize> = plugins
        .iter()
        .enumerate()
        .filter(|(_, plugin)| plugin.slot.as_ref().is_some_and(|slot| slot.plugin == parent))
        .map(|(index, _)| index)
        .collect();
    children.sort_by(|a, b| (plugins[*a].order, &plugins[*a].id).cmp(&(plugins[*b].order, &plugins[*b].id)));
    children
}

#[cfg(test)]
#[path = "../../tests/unit/catalog.rs"]
mod tests;
