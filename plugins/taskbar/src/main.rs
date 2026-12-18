use gio::{glib, prelude::*};
use lunox_plugin::{Event, Shell, Target, WindowInfo, copy_name, window_title};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    rc::Rc,
};

const TEMPLATE: &str = "app";
const FALLBACK_ICON: &str = "application-x-executable";
const ACTION_SLOTS: usize = 6;
const MENU_ITEMS: [&str; 6] = ["pin", "unpin", "minimize", "maximize", "restore", "close"];

#[derive(Debug, PartialEq, Eq)]
pub enum Click {
    Launch,
    Activate(u32),
    Minimize(u32),
    Restore(u32),
}

pub fn click(windows: &[&WindowInfo], last_active: Option<u32>) -> Click {
    let open = |window: &WindowInfo| if window.minimized { Click::Restore(window.id) } else { Click::Activate(window.id) };
    if windows.is_empty() {
        return Click::Launch;
    }
    if let Some(active) = windows.iter().position(|window| window.activated) {
        if windows.len() == 1 {
            return Click::Minimize(windows[active].id);
        }
        return open(windows[(active + 1) % windows.len()]);
    }
    let target = windows.iter().find(|window| Some(window.id) == last_active).unwrap_or(&windows[0]);
    open(*target)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct MenuItems {
    pub pin: bool,
    pub unpin: bool,
    pub minimize: bool,
    pub maximize: bool,
    pub restore: bool,
    pub close: bool,
}

pub fn menu_items(windows: &[&WindowInfo], pinned: bool, launchable: bool) -> MenuItems {
    MenuItems {
        pin: launchable && !pinned,
        unpin: pinned,
        minimize: windows.iter().any(|window| !window.minimized),
        maximize: windows.iter().any(|window| !window.minimized && !window.maximized),
        restore: windows.iter().any(|window| window.minimized || window.maximized),
        close: !windows.is_empty(),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Layout {
    pub before: bool,
    pub after: bool,
    pub icon: bool,
    pub vertical: bool,
}

pub fn layout(show_icons: bool, position: &str) -> Layout {
    let (before, after, vertical) = match position {
        "left" => (true, false, false),
        "right" => (false, true, false),
        "top" => (true, false, true),
        "bottom" => (false, true, true),
        _ => (false, false, false),
    };
    Layout { before, after, icon: show_icons || !(before || after), vertical }
}

pub fn matches_app(app_id: &str, wm_class: Option<&str>, desktop_id: Option<&str>) -> bool {
    let named = |name: &str| name.eq_ignore_ascii_case(app_id);
    wm_class.is_some_and(named)
        || desktop_id
            .and_then(|id| id.strip_suffix(".desktop"))
            .is_some_and(|id| named(id) || id.rsplit('.').next().is_some_and(named))
}

fn gtk_settings() -> PathBuf {
    glib::user_config_dir().join("gtk-3.0").join("settings.ini")
}

fn menu_icons() -> bool {
    let keys = glib::KeyFile::new();
    keys.load_from_file(gtk_settings(), glib::KeyFileFlags::NONE).is_ok()
        && keys.boolean("Settings", "gtk-menu-images").unwrap_or(false)
}

fn icon_text(icon: Option<gio::Icon>) -> String {
    icon.and_then(|icon| IconExt::to_string(&icon)).map(|icon| icon.to_string()).unwrap_or_default()
}

fn action_icon(desktop: &gio::DesktopAppInfo, action: &str) -> Option<String> {
    let keys = glib::KeyFile::new();
    keys.load_from_file(desktop.filename()?, glib::KeyFileFlags::NONE).ok()?;
    keys.string(&format!("Desktop Action {action}"), "Icon").ok().map(|icon| icon.to_string()).filter(|icon| !icon.is_empty())
}

fn find_desktop(app_id: &str) -> Option<gio::DesktopAppInfo> {
    if app_id.is_empty() {
        return None;
    }
    gio::DesktopAppInfo::new(&format!("{app_id}.desktop"))
        .or_else(|| gio::DesktopAppInfo::new(&format!("{}.desktop", app_id.to_lowercase())))
        .or_else(|| {
            gio::AppInfo::all()
                .into_iter()
                .filter_map(|info| info.downcast::<gio::DesktopAppInfo>().ok())
                .find(|info| matches_app(app_id, info.startup_wm_class().as_deref(), info.id().as_deref()))
        })
}

struct App {
    number: u32,
    key: String,
    desktop: Option<gio::DesktopAppInfo>,
    windows: Vec<u32>,
    last_active: Option<u32>,
}

struct Taskbar {
    shell: Shell,
    apps: Vec<App>,
    windows: BTreeMap<u32, WindowInfo>,
    pinned: Vec<String>,
    next: u32,
    show_icons: bool,
    position: String,
    menu_icons: bool,
    found: HashMap<String, Option<gio::DesktopAppInfo>>,
}

impl Taskbar {
    fn add_app(&mut self, key: String, desktop: Option<gio::DesktopAppInfo>) -> usize {
        self.next += 1;
        let number = self.next;
        self.shell.copy(TEMPLATE, number);
        self.shell.set(&copy_name(TEMPLATE, number), "visible", true);
        self.apps.push(App { number, key, desktop, windows: Vec::new(), last_active: None });
        self.apps.len() - 1
    }

    fn remove_app(&mut self, index: usize) {
        let app = self.apps.remove(index);
        self.shell.remove(&copy_name(TEMPLATE, app.number));
    }

    fn app_for_window(&mut self, window: &WindowInfo) -> usize {
        let desktop = self
            .found
            .entry(window.app_id.clone())
            .or_insert_with(|| find_desktop(&window.app_id))
            .clone();
        let key = match (&desktop, window.app_id.is_empty()) {
            (Some(desktop), _) => desktop.id().map(|id| id.to_string()).unwrap_or_else(|| window.app_id.clone()),
            (None, false) => window.app_id.clone(),
            (None, true) => format!("window-{}", window.id),
        };
        match self.apps.iter().position(|app| app.key == key) {
            Some(index) => index,
            None => self.add_app(key, desktop),
        }
    }

    fn windows_of(&self, app: &App) -> Vec<&WindowInfo> {
        app.windows.iter().filter_map(|id| self.windows.get(id)).collect()
    }

    fn render(&self, index: usize) {
        let shell = self.shell;
        let app = &self.apps[index];
        let number = app.number;
        let windows = self.windows_of(app);
        let name = |id: &str| copy_name(id, number);

        let icon = icon_text(app.desktop.as_ref().and_then(|desktop| desktop.icon()));
        if icon.is_empty() {
            shell.set(&name("icon"), "icon-name", FALLBACK_ICON);
        } else {
            shell.set(&name("icon"), "gicon", &icon);
        }

        let shown = windows
            .iter()
            .find(|window| window.activated)
            .or_else(|| windows.iter().find(|window| Some(window.id) == app.last_active))
            .or(windows.first());
        let label = match shown {
            Some(window) => window_title(&window.title, &window.app_id),
            None => app.desktop.as_ref().map(|desktop| desktop.name().to_string()).unwrap_or_else(|| app.key.clone()),
        };
        let layout = layout(self.show_icons, &self.position);
        shell.set(&name("content"), "orientation", if layout.vertical { "vertical" } else { "horizontal" });
        shell.set(&name("icon"), "visible", layout.icon);
        shell.set(&name("label-before"), "visible", layout.before);
        shell.set(&name("label-after"), "visible", layout.after);
        shell.set(&name("label-before"), "label", &label);
        shell.set(&name("label-after"), "label", &label);

        shell.set(&name("button"), "has-frame", !windows.is_empty());
        shell.set(&name("button"), "active", windows.iter().any(|window| window.activated));

        let actions: Vec<(String, String)> = app
            .desktop
            .as_ref()
            .map(|desktop| {
                desktop
                    .list_actions()
                    .iter()
                    .map(|action| {
                        let icon = action_icon(desktop, action).unwrap_or_else(|| icon.clone());
                        (desktop.action_name(action).to_string(), icon)
                    })
                    .collect()
            })
            .unwrap_or_default();
        for slot in 1..=ACTION_SLOTS {
            let action = actions.get(slot - 1);
            shell.set(&name(&format!("action-{slot}")), "visible", action.is_some());
            if let Some((label, picture)) = action {
                shell.set(&name(&format!("action-{slot}-label")), "label", label);
                let image = name(&format!("action-{slot}-icon"));
                if picture.is_empty() {
                    shell.set(&image, "icon-name", FALLBACK_ICON);
                } else {
                    shell.set(&image, "gicon", picture);
                }
                shell.set(&image, "visible", self.menu_icons);
            }
        }
        for id in MENU_ITEMS {
            shell.set(&name(&format!("{id}-icon")), "visible", self.menu_icons);
        }
        let pinned = self.pinned.contains(&app.key);
        let items = menu_items(&windows, pinned, app.desktop.is_some());
        for (id, visible) in MENU_ITEMS.iter().zip([items.pin, items.unpin, items.minimize, items.maximize, items.restore, items.close]) {
            shell.set(&name(id), "visible", visible);
        }
        shell.set(&name("actions-separator"), "visible", !actions.is_empty());
        shell.set(&name("windows-separator"), "visible", !windows.is_empty() && (items.pin || items.unpin));
    }

    fn render_all(&self) {
        for index in 0..self.apps.len() {
            self.render(index);
        }
    }

    fn window_changed(&mut self, window: WindowInfo) {
        let new = !self.windows.contains_key(&window.id);
        let index = match self.apps.iter().position(|app| app.windows.contains(&window.id)) {
            Some(index) => index,
            None => self.app_for_window(&window),
        };
        if new {
            self.apps[index].windows.push(window.id);
            self.shell.window_button(window.id, &copy_name("button", self.apps[index].number));
        }
        if window.activated {
            self.apps[index].last_active = Some(window.id);
        }
        self.windows.insert(window.id, window);
        self.render(index);
    }

    fn window_closed(&mut self, window: u32) {
        self.windows.remove(&window);
        let Some(index) = self.apps.iter().position(|app| app.windows.contains(&window)) else {
            return;
        };
        self.apps[index].windows.retain(|id| *id != window);
        if self.apps[index].windows.is_empty() && !self.pinned.contains(&self.apps[index].key) {
            self.remove_app(index);
        } else {
            self.render(index);
        }
    }

    fn set_pinned(&mut self, pinned: Vec<String>) {
        self.pinned = pinned;
        for key in self.pinned.clone() {
            if !self.apps.iter().any(|app| app.key == key) {
                self.add_app(key.clone(), gio::DesktopAppInfo::new(&key));
            }
        }
        let mut index = 0;
        while index < self.apps.len() {
            if self.apps[index].windows.is_empty() && !self.pinned.contains(&self.apps[index].key) {
                self.remove_app(index);
            } else {
                index += 1;
            }
        }
        self.render_all();
    }

    fn save_pinned(&self, pinned: Vec<String>) {
        self.shell.set_setting("pinned", &pinned.to_variant());
    }

    fn clicked(&self, item: &str, number: u32) {
        let Some(index) = self.apps.iter().position(|app| app.number == number) else {
            return;
        };
        let shell = self.shell;
        let app = &self.apps[index];
        let windows = self.windows_of(app);
        if item != "button" {
            shell.set(&copy_name("menu", number), "visible", false);
        }
        match item {
            "button" => match click(&windows, app.last_active) {
                Click::Launch => {
                    if app.desktop.is_some() {
                        shell.launch(&app.key);
                    }
                }
                Click::Activate(window) => shell.window_activate(window),
                Click::Minimize(window) => shell.window_minimize(window),
                Click::Restore(window) => shell.window_restore(window),
            },
            "pin" => {
                let mut pinned = self.pinned.clone();
                pinned.push(app.key.clone());
                self.save_pinned(pinned);
            }
            "unpin" => {
                let pinned = self.pinned.iter().filter(|key| **key != app.key).cloned().collect();
                self.save_pinned(pinned);
            }
            "minimize" => windows.iter().filter(|window| !window.minimized).for_each(|window| shell.window_minimize(window.id)),
            "maximize" => windows
                .iter()
                .filter(|window| !window.minimized && !window.maximized)
                .for_each(|window| shell.window_maximize(window.id)),
            "restore" => {
                for window in &windows {
                    if window.minimized {
                        shell.window_restore(window.id);
                    } else if window.maximized {
                        shell.window_unmaximize(window.id);
                    }
                }
            }
            "close" => windows.iter().for_each(|window| shell.window_close(window.id)),
            action => {
                let slot = action.strip_prefix("action-").and_then(|slot| slot.parse::<usize>().ok());
                if let (Some(slot), Some(desktop)) = (slot, &app.desktop)
                    && let Some(action) = desktop.list_actions().get(slot.wrapping_sub(1))
                {
                    shell.launch_action(&app.key, action);
                }
            }
        }
        if item == "button" {
            self.render(index);
        }
    }
}

fn setting<T: gio::glib::variant::FromVariant>(value: &str) -> Option<T> {
    lunox_plugin::variant(value).and_then(|value| value.get::<T>())
}

fn main() {
    let shell = Shell;
    let taskbar = Rc::new(RefCell::new(Taskbar {
        shell,
        apps: Vec::new(),
        windows: BTreeMap::new(),
        pinned: Vec::new(),
        next: 0,
        show_icons: true,
        position: "none".to_string(),
        menu_icons: menu_icons(),
        found: HashMap::new(),
    }));
    let monitor = gio::File::for_path(gtk_settings()).monitor_file(gio::FileMonitorFlags::NONE, None::<&gio::Cancellable>);
    match &monitor {
        Ok(monitor) => {
            let taskbar = taskbar.clone();
            monitor.connect_changed(move |_, _, _, _| {
                let wanted = menu_icons();
                let mut taskbar = taskbar.borrow_mut();
                if taskbar.menu_icons != wanted {
                    taskbar.menu_icons = wanted;
                    taskbar.render_all();
                }
            });
        }
        Err(error) => eprintln!("lunox-taskbar: cannot watch {}: {error}", gtk_settings().display()),
    }
    shell.listen("button", "clicked");
    shell.listen("secondary", "pressed");
    for item in MENU_ITEMS {
        shell.listen(item, "clicked");
    }
    for slot in 1..=ACTION_SLOTS {
        shell.listen(&format!("action-{slot}"), "clicked");
    }

    lunox_plugin::run(move |event| {
        let _watching = &monitor;
        let mut taskbar = taskbar.borrow_mut();
        match event {
            Event::Window(window) => taskbar.window_changed(window),
            Event::WindowClosed { window } => taskbar.window_closed(window),
            Event::Signal { target, signal, .. } => {
                let target = Target::parse(&target);
                let Some(number) = target.copy_number() else {
                    return;
                };
                match (target.template(), signal.as_str()) {
                    ("secondary", "pressed") => shell.set(&copy_name("menu", number), "visible", true),
                    (item, "clicked") => taskbar.clicked(item, number),
                    _ => {}
                }
            }
            Event::Setting { key, value } => match key.as_str() {
                "pinned" => taskbar.set_pinned(setting::<Vec<String>>(&value).unwrap_or_default()),
                "show-icons" => {
                    taskbar.show_icons = setting::<bool>(&value).unwrap_or(true);
                    taskbar.render_all();
                }
                "label-position" => {
                    taskbar.position = setting::<String>(&value).unwrap_or_default();
                    taskbar.render_all();
                }
                "vertical" => {
                    let vertical = setting::<bool>(&value).unwrap_or(false);
                    shell.set("root", "orientation", if vertical { "vertical" } else { "horizontal" });
                    shell.set("root", "hexpand", !vertical);
                    shell.set("root", "vexpand", vertical);
                }
                _ => {}
            },
            _ => {}
        }
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
