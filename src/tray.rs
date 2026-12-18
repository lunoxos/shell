use crate::plugin_protocol::Event;
use gtk4::{gdk, gio, glib, prelude::*};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const ERROR_FAILED: &str = "org.freedesktop.DBus.Error.Failed";
const MISSING_ICON: &str = "image-missing";
const ICON_SEARCH_DEPTH: usize = 5;
const INTERFACE_XML: &str = r#"<node>
  <interface name="org.kde.StatusNotifierWatcher">
    <method name="RegisterStatusNotifierItem">
      <arg type="s" name="service" direction="in"/>
    </method>
    <method name="RegisterStatusNotifierHost">
      <arg type="s" name="service" direction="in"/>
    </method>
    <property name="RegisteredStatusNotifierItems" type="as" access="read"/>
    <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
    <property name="ProtocolVersion" type="i" access="read"/>
    <signal name="StatusNotifierItemRegistered">
      <arg type="s" name="service"/>
    </signal>
    <signal name="StatusNotifierItemUnregistered">
      <arg type="s" name="service"/>
    </signal>
    <signal name="StatusNotifierHostRegistered"/>
    <signal name="StatusNotifierHostUnregistered"/>
  </interface>
</node>"#;

struct Item {
    id: u32,
    bus: String,
    path: String,
    icon: String,
    title: String,
    menu: Option<String>,
    item_is_menu: bool,
    passive: bool,
    reported: bool,
    pixmaps: u32,
    subscription: Option<gio::SignalSubscriptionId>,
    unwatch: Option<Box<dyn FnOnce()>>,
}

impl Item {
    fn key(&self) -> String {
        format!("{}{}", self.bus, self.path)
    }
}

pub struct Tray {
    connection: Option<gio::DBusConnection>,
    items: Vec<Item>,
    next: u32,
    report: Box<dyn Fn(Event)>,
}

pub type SharedTray = Rc<RefCell<Tray>>;

pub fn item_address(service: &str, sender: &str) -> (String, String) {
    if service.starts_with('/') {
        (sender.to_string(), service.to_string())
    } else {
        (service.to_string(), ITEM_PATH.to_string())
    }
}

pub fn find_icon(theme_path: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    let entries = std::fs::read_dir(theme_path).ok()?;
    let mut folders = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            folders.push(path);
        } else if path.file_stem().is_some_and(|stem| stem == name)
            && path.extension().is_some_and(|extension| extension == "png" || extension == "svg")
        {
            return Some(path);
        }
    }
    if depth == 0 {
        return None;
    }
    folders.sort();
    folders.into_iter().rev().find_map(|folder| find_icon(&folder, name, depth - 1))
}

pub fn largest_pixmap(pixmaps: &[(i32, i32, Vec<u8>)]) -> Option<&(i32, i32, Vec<u8>)> {
    pixmaps
        .iter()
        .filter(|(width, height, bytes)| *width > 0 && *height > 0 && bytes.len() == (*width as usize) * (*height as usize) * 4)
        .max_by_key(|(width, height, _)| width * height)
}

impl Tray {
    pub fn snapshot(&self) -> Vec<Event> {
        self.items
            .iter()
            .filter(|item| item.reported)
            .map(|item| Event::TrayItem { id: item.id, icon: item.icon.clone(), title: item.title.clone() })
            .collect()
    }
}

pub fn start(report: impl Fn(Event) + 'static) -> SharedTray {
    let shared = Rc::new(RefCell::new(Tray { connection: None, items: Vec::new(), next: 0, report: Box::new(report) }));
    let weak = Rc::downgrade(&shared);
    gio::bus_own_name(
        gio::BusType::Session,
        WATCHER,
        gio::BusNameOwnerFlags::REPLACE,
        move |connection, _| {
            if let Some(shared) = weak.upgrade() {
                publish(&shared, connection);
            }
        },
        |_, _| eprintln!("lushell: showing the system tray"),
        |_, _| eprintln!("lushell: another program owns {WATCHER}, so the tray stays empty"),
    );
    shared
}

fn publish(shared: &SharedTray, connection: gio::DBusConnection) {
    let Some(interface) = gio::DBusNodeInfo::for_xml(INTERFACE_XML)
        .ok()
        .and_then(|node| node.lookup_interface(WATCHER))
    else {
        eprintln!("lushell: the tray interface does not parse");
        return;
    };
    let calls = Rc::downgrade(shared);
    let properties = Rc::downgrade(shared);
    let registered = connection
        .register_object(WATCHER_PATH, &interface)
        .method_call(move |_, sender, _, _, method, parameters, invocation| {
            let Some(shared) = calls.upgrade() else {
                invocation.return_dbus_error(ERROR_FAILED, "The shell is stopping");
                return;
            };
            match method {
                "RegisterStatusNotifierItem" => {
                    let service = parameters.get::<(String,)>().map(|(service,)| service).unwrap_or_default();
                    register(&shared, &service, sender.unwrap_or_default());
                    invocation.return_value(None);
                }
                "RegisterStatusNotifierHost" => invocation.return_value(None),
                _ => invocation.return_dbus_error(ERROR_FAILED, "Unknown method"),
            }
        })
        .property(move |_, _, _, _, property| match property {
            "RegisteredStatusNotifierItems" => {
                let items: Vec<String> = properties
                    .upgrade()
                    .map(|shared| shared.borrow().items.iter().map(Item::key).collect())
                    .unwrap_or_default();
                items.to_variant()
            }
            "IsStatusNotifierHostRegistered" => true.to_variant(),
            _ => 0_i32.to_variant(),
        })
        .build();
    match registered {
        Ok(_) => shared.borrow_mut().connection = Some(connection),
        Err(error) => eprintln!("lushell: cannot publish the tray: {error}"),
    }
}

fn register(shared: &SharedTray, service: &str, sender: &str) {
    let (bus, path) = item_address(service, sender);
    let Some(connection) = shared.borrow().connection.clone() else {
        return;
    };
    if bus.is_empty() || shared.borrow().items.iter().any(|item| item.bus == bus && item.path == path) {
        return;
    }
    let id = {
        let mut this = shared.borrow_mut();
        this.next += 1;
        this.next
    };
    let changed = Rc::downgrade(shared);
    let subscription = connection.signal_subscribe(
        Some(&bus),
        Some(ITEM),
        None,
        Some(&path),
        None,
        gio::DBusSignalFlags::NONE,
        move |_, _, _, _, _, _| {
            if let Some(shared) = changed.upgrade() {
                refresh(&shared, id);
            }
        },
    );
    let gone = Rc::downgrade(shared);
    let watch = gio::bus_watch_name_on_connection(
        &connection,
        &bus,
        gio::BusNameWatcherFlags::NONE,
        |_, _, _| {},
        move |_, _| {
            if let Some(shared) = gone.upgrade() {
                remove(&shared, id);
            }
        },
    );
    let key = format!("{bus}{path}");
    shared.borrow_mut().items.push(Item {
        id,
        bus,
        path,
        icon: String::new(),
        title: String::new(),
        menu: None,
        item_is_menu: false,
        passive: false,
        reported: false,
        pixmaps: 0,
        subscription: Some(subscription),
        unwatch: Some(Box::new(move || gio::bus_unwatch_name(watch))),
    });
    if let Err(error) =
        connection.emit_signal(None, WATCHER_PATH, WATCHER, "StatusNotifierItemRegistered", Some(&(key,).to_variant()))
    {
        eprintln!("lushell: cannot announce a tray item: {error}");
    }
    refresh(shared, id);
}

fn remove(shared: &SharedTray, id: u32) {
    let mut this = shared.borrow_mut();
    let Some(position) = this.items.iter().position(|item| item.id == id) else {
        return;
    };
    let mut item = this.items.remove(position);
    if let (Some(connection), Some(subscription)) = (&this.connection, item.subscription.take()) {
        connection.signal_unsubscribe(subscription);
    }
    if let Some(unwatch) = item.unwatch.take() {
        unwatch();
    }
    if item.reported {
        (this.report)(Event::TrayItemRemoved { id });
    }
    if let Some(connection) = &this.connection {
        let _ = connection.emit_signal(
            None,
            WATCHER_PATH,
            WATCHER,
            "StatusNotifierItemUnregistered",
            Some(&(item.key(),).to_variant()),
        );
    }
}

fn pixmap_file(id: u32, serial: u32, pixmap: &(i32, i32, Vec<u8>)) -> Option<PathBuf> {
    let (width, height, bytes) = pixmap;
    let folder = glib::user_runtime_dir().join("lunox-tray");
    std::fs::create_dir_all(&folder).ok()?;
    let texture = gdk::MemoryTexture::new(
        *width,
        *height,
        gdk::MemoryFormat::A8r8g8b8,
        &glib::Bytes::from(bytes.as_slice()),
        *width as usize * 4,
    );
    let path = folder.join(format!("{id}-{serial}.png"));
    texture.save_to_png(&path).ok()?;
    Some(path)
}

fn refresh(shared: &SharedTray, id: u32) {
    let (connection, bus, path) = {
        let this = shared.borrow();
        let Some(item) = this.items.iter().find(|item| item.id == id) else {
            return;
        };
        let Some(connection) = this.connection.clone() else {
            return;
        };
        (connection, item.bus.clone(), item.path.clone())
    };
    let weak = Rc::downgrade(shared);
    connection.call(
        Some(&bus),
        &path,
        PROPERTIES,
        "GetAll",
        Some(&(ITEM,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        None::<&gio::Cancellable>,
        move |result| {
            let (Some(shared), Ok(reply)) = (weak.upgrade(), result) else {
                return;
            };
            let properties = glib::VariantDict::new(Some(&reply.child_value(0)));
            let text = |key: &str| properties.lookup_value(key, None).and_then(|value| value.str().map(str::to_string)).unwrap_or_default();
            let icon_name = text("IconName");
            let theme_path = text("IconThemePath");
            let pixmaps: Vec<(i32, i32, Vec<u8>)> = properties
                .lookup_value("IconPixmap", None)
                .and_then(|value| value.get())
                .unwrap_or_default();
            let menu = properties
                .lookup_value("Menu", None)
                .and_then(|value| value.get::<glib::variant::ObjectPath>())
                .map(|path| path.as_str().to_string())
                .filter(|path| path != "/");
            let item_is_menu = properties.lookup_value("ItemIsMenu", None).and_then(|value| value.get::<bool>()).unwrap_or(false);
            let title = text("Title");
            let passive = text("Status") == "Passive";

            let mut this = shared.borrow_mut();
            let Some(item) = this.items.iter_mut().find(|item| item.id == id) else {
                return;
            };
            let icon = if !icon_name.is_empty() {
                (!theme_path.is_empty())
                    .then(|| find_icon(Path::new(&theme_path), &icon_name, ICON_SEARCH_DEPTH))
                    .flatten()
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or(icon_name)
            } else if let Some(pixmap) = largest_pixmap(&pixmaps) {
                item.pixmaps += 1;
                let old = glib::user_runtime_dir().join("lunox-tray").join(format!("{id}-{}.png", item.pixmaps - 1));
                let _ = std::fs::remove_file(old);
                pixmap_file(id, item.pixmaps, pixmap).map(|path| path.to_string_lossy().into_owned()).unwrap_or_default()
            } else {
                String::new()
            };
            item.icon = if icon.is_empty() { MISSING_ICON.to_string() } else { icon };
            item.title = title;
            item.menu = menu;
            item.item_is_menu = item_is_menu;
            item.passive = passive;
            let event = if passive {
                item.reported.then_some(Event::TrayItemRemoved { id })
            } else {
                Some(Event::TrayItem { id, icon: item.icon.clone(), title: item.title.clone() })
            };
            item.reported = !passive;
            if let Some(event) = event {
                (this.report)(event);
            }
        },
    );
}

pub fn activate(shared: &SharedTray, id: u32, widget: &gtk4::Widget) {
    let (connection, bus, path, item_is_menu) = {
        let this = shared.borrow();
        let Some(item) = this.items.iter().find(|item| item.id == id) else {
            return;
        };
        let Some(connection) = this.connection.clone() else {
            return;
        };
        (connection, item.bus.clone(), item.path.clone(), item.item_is_menu)
    };
    if item_is_menu {
        open_menu(shared, id, widget);
        return;
    }
    let weak = Rc::downgrade(shared);
    let widget = widget.downgrade();
    connection.call(
        Some(&bus),
        &path,
        ITEM,
        "Activate",
        Some(&(0_i32, 0_i32).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        None::<&gio::Cancellable>,
        move |result| {
            if result.is_err()
                && let (Some(shared), Some(widget)) = (weak.upgrade(), widget.upgrade())
            {
                open_menu(&shared, id, &widget);
            }
        },
    );
}

struct Entry {
    id: i32,
    label: String,
    separator: bool,
    enabled: bool,
    toggle: Option<bool>,
    children: Vec<Entry>,
}

fn entry(layout: &glib::Variant) -> Option<Entry> {
    let id = layout.try_child_value(0)?.get::<i32>()?;
    let properties = glib::VariantDict::new(Some(&layout.try_child_value(1)?));
    let text = |key: &str| properties.lookup_value(key, None).and_then(|value| value.str().map(str::to_string));
    let visible = properties.lookup_value("visible", None).and_then(|value| value.get::<bool>()).unwrap_or(true);
    if !visible {
        return None;
    }
    let children = layout.try_child_value(2)?;
    let toggle = text("toggle-type")
        .filter(|kind| kind == "checkmark" || kind == "radio")
        .map(|_| properties.lookup_value("toggle-state", None).and_then(|value| value.get::<i32>()).unwrap_or(0) == 1);
    Some(Entry {
        id,
        label: text("label").unwrap_or_default(),
        separator: text("type").as_deref() == Some("separator"),
        enabled: properties.lookup_value("enabled", None).and_then(|value| value.get::<bool>()).unwrap_or(true),
        toggle,
        children: children.iter().filter_map(|child| child.as_variant()).filter_map(|child| entry(&child)).collect(),
    })
}

fn menu_model(
    entries: &[Entry],
    actions: &gio::SimpleActionGroup,
    clicked: &Rc<dyn Fn(i32)>,
) -> gio::Menu {
    let menu = gio::Menu::new();
    let mut section = gio::Menu::new();
    for entry in entries {
        if entry.separator {
            if section.n_items() > 0 {
                menu.append_section(None, &section);
                section = gio::Menu::new();
            }
            continue;
        }
        if !entry.children.is_empty() {
            section.append_submenu(Some(entry.label.as_str()), &menu_model(&entry.children, actions, clicked));
            continue;
        }
        let name = format!("item-{}", entry.id.unsigned_abs());
        let action = match entry.toggle {
            Some(state) => gio::SimpleAction::new_stateful(&name, None, &state.to_variant()),
            None => gio::SimpleAction::new(&name, None),
        };
        action.set_enabled(entry.enabled);
        let clicked = clicked.clone();
        let id = entry.id;
        action.connect_activate(move |_, _| clicked(id));
        actions.add_action(&action);
        section.append(Some(entry.label.as_str()), Some(format!("tray.{name}").as_str()));
    }
    if section.n_items() > 0 {
        menu.append_section(None, &section);
    }
    menu
}

pub fn open_menu(shared: &SharedTray, id: u32, widget: &gtk4::Widget) {
    let (connection, bus, menu_path) = {
        let this = shared.borrow();
        let Some(item) = this.items.iter().find(|item| item.id == id) else {
            return;
        };
        let (Some(connection), Some(menu)) = (this.connection.clone(), item.menu.clone()) else {
            return;
        };
        (connection, item.bus.clone(), menu)
    };
    connection.call(
        Some(&bus),
        &menu_path,
        MENU,
        "AboutToShow",
        Some(&(0_i32,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        1000,
        None::<&gio::Cancellable>,
        |_| {},
    );
    let widget = widget.downgrade();
    let reply_connection = connection.clone();
    let (event_bus, event_path) = (bus.clone(), menu_path.clone());
    connection.call(
        Some(&bus),
        &menu_path,
        MENU,
        "GetLayout",
        Some(&(0_i32, -1_i32, Vec::<String>::new()).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        None::<&gio::Cancellable>,
        move |result| {
            let (Ok(reply), Some(widget)) = (result, widget.upgrade()) else {
                return;
            };
            let Some(root) = reply.try_child_value(1).and_then(|layout| entry(&layout)) else {
                return;
            };
            let actions = gio::SimpleActionGroup::new();
            let clicked: Rc<dyn Fn(i32)> = Rc::new(move |item| {
                let arguments = (item, "clicked", 0_i32.to_variant(), 0_u32).to_variant();
                reply_connection.call(
                    Some(&event_bus),
                    &event_path,
                    MENU,
                    "Event",
                    Some(&arguments),
                    None,
                    gio::DBusCallFlags::NONE,
                    5000,
                    None::<&gio::Cancellable>,
                    |_| {},
                );
            });
            let model = menu_model(&root.children, &actions, &clicked);
            let popover = gtk4::PopoverMenu::from_model(Some(&model));
            popover.insert_action_group("tray", Some(&actions));
            popover.set_parent(&widget);
            popover.connect_closed(|popover| {
                let popover = popover.clone();
                glib::idle_add_local_once(move || popover.unparent());
            });
            popover.popup();
        },
    );
}

#[cfg(test)]
#[path = "../tests/unit/tray.rs"]
mod tests;
