#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Set { target: String, property: String, value: String },
    AddClass { target: String, class: String },
    RemoveClass { target: String, class: String },
    Copy { template: String, number: u32 },
    Remove { target: String },
    Listen { target: String, signal: String, property: Option<String> },
    Focus { target: String },
    WindowActivate { window: u32 },
    WindowMinimize { window: u32 },
    WindowRestore { window: u32 },
    WindowMaximize { window: u32 },
    WindowUnmaximize { window: u32 },
    WindowClose { window: u32 },
    WindowButton { window: u32, target: String },
    Launch { app: String },
    LaunchAction { app: String, action: String },
    OpenSettings { module: String },
    Session { action: String },
    SetSetting { key: String, value: String },
    NotificationClose { id: u32 },
    NotificationClear,
    TrayActivate { id: u32, target: String },
    TrayMenu { id: u32, target: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: u32,
    pub app_id: String,
    pub title: String,
    pub minimized: bool,
    pub maximized: bool,
    pub activated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    ScopeAdded { scope: String },
    ScopeRemoved { scope: String },
    Signal { target: String, signal: String, value: Option<String> },
    Window(WindowInfo),
    WindowClosed { window: u32 },
    Setting { key: String, value: String },
    Notification { id: u32, icon: String, summary: String, body: String, expired: bool },
    NotificationExpired { id: u32 },
    NotificationClosed { id: u32 },
    TrayItem { id: u32, icon: String, title: String },
    TrayItemRemoved { id: u32 },
}

pub fn escape(field: &str) -> String {
    let mut escaped = String::with_capacity(field.len());
    for character in field.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            other => escaped.push(other),
        }
    }
    escaped
}

pub fn unescape(field: &str) -> String {
    let mut unescaped = String::with_capacity(field.len());
    let mut characters = field.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            unescaped.push(character);
            continue;
        }
        match characters.next() {
            Some('t') => unescaped.push('\t'),
            Some('n') => unescaped.push('\n'),
            Some('r') => unescaped.push('\r'),
            Some(other) => unescaped.push(other),
            None => unescaped.push('\\'),
        }
    }
    unescaped
}

pub fn encode_line(fields: &[&str]) -> String {
    let mut line = fields.iter().map(|field| escape(field)).collect::<Vec<_>>().join("\t");
    line.push('\n');
    line
}

pub fn decode_line(line: &str) -> Vec<String> {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    line.split('\t').map(unescape).collect()
}

fn flag(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

impl Command {
    pub fn encode(&self) -> String {
        match self {
            Command::Set { target, property, value } => encode_line(&["set", target, property, value]),
            Command::AddClass { target, class } => encode_line(&["add-class", target, class]),
            Command::RemoveClass { target, class } => encode_line(&["remove-class", target, class]),
            Command::Copy { template, number } => encode_line(&["copy", template, &number.to_string()]),
            Command::Remove { target } => encode_line(&["remove", target]),
            Command::Listen { target, signal, property: Some(property) } => {
                encode_line(&["listen", target, signal, property])
            }
            Command::Listen { target, signal, property: None } => encode_line(&["listen", target, signal]),
            Command::Focus { target } => encode_line(&["focus", target]),
            Command::WindowActivate { window } => encode_line(&["window-activate", &window.to_string()]),
            Command::WindowMinimize { window } => encode_line(&["window-minimize", &window.to_string()]),
            Command::WindowRestore { window } => encode_line(&["window-restore", &window.to_string()]),
            Command::WindowMaximize { window } => encode_line(&["window-maximize", &window.to_string()]),
            Command::WindowUnmaximize { window } => encode_line(&["window-unmaximize", &window.to_string()]),
            Command::WindowClose { window } => encode_line(&["window-close", &window.to_string()]),
            Command::WindowButton { window, target } => {
                encode_line(&["window-button", &window.to_string(), target])
            }
            Command::Launch { app } => encode_line(&["launch", app]),
            Command::LaunchAction { app, action } => encode_line(&["launch-action", app, action]),
            Command::OpenSettings { module } => encode_line(&["open-settings", module]),
            Command::Session { action } => encode_line(&["session", action]),
            Command::SetSetting { key, value } => encode_line(&["set-setting", key, value]),
            Command::NotificationClose { id } => encode_line(&["notification-close", &id.to_string()]),
            Command::NotificationClear => encode_line(&["notification-clear"]),
            Command::TrayActivate { id, target } => encode_line(&["tray-activate", &id.to_string(), target]),
            Command::TrayMenu { id, target } => encode_line(&["tray-menu", &id.to_string(), target]),
        }
    }

    pub fn parse(line: &str) -> Option<Command> {
        let fields = decode_line(line);
        let field = |index: usize| fields.get(index).cloned();
        let number = |index: usize| fields.get(index)?.parse::<u32>().ok();
        let command = match (fields.first()?.as_str(), fields.len()) {
            ("set", 4) => Command::Set { target: field(1)?, property: field(2)?, value: field(3)? },
            ("add-class", 3) => Command::AddClass { target: field(1)?, class: field(2)? },
            ("remove-class", 3) => Command::RemoveClass { target: field(1)?, class: field(2)? },
            ("copy", 3) => Command::Copy { template: field(1)?, number: number(2)? },
            ("remove", 2) => Command::Remove { target: field(1)? },
            ("listen", 3) => Command::Listen { target: field(1)?, signal: field(2)?, property: None },
            ("listen", 4) => Command::Listen { target: field(1)?, signal: field(2)?, property: field(3) },
            ("focus", 2) => Command::Focus { target: field(1)? },
            ("window-activate", 2) => Command::WindowActivate { window: number(1)? },
            ("window-minimize", 2) => Command::WindowMinimize { window: number(1)? },
            ("window-restore", 2) => Command::WindowRestore { window: number(1)? },
            ("window-maximize", 2) => Command::WindowMaximize { window: number(1)? },
            ("window-unmaximize", 2) => Command::WindowUnmaximize { window: number(1)? },
            ("window-close", 2) => Command::WindowClose { window: number(1)? },
            ("window-button", 3) => Command::WindowButton { window: number(1)?, target: field(2)? },
            ("launch", 2) => Command::Launch { app: field(1)? },
            ("launch-action", 3) => Command::LaunchAction { app: field(1)?, action: field(2)? },
            ("open-settings", 2) => Command::OpenSettings { module: field(1)? },
            ("session", 2) => Command::Session { action: field(1)? },
            ("set-setting", 3) => Command::SetSetting { key: field(1)?, value: field(2)? },
            ("notification-close", 2) => Command::NotificationClose { id: number(1)? },
            ("notification-clear", 1) => Command::NotificationClear,
            ("tray-activate", 3) => Command::TrayActivate { id: number(1)?, target: field(2)? },
            ("tray-menu", 3) => Command::TrayMenu { id: number(1)?, target: field(2)? },
            _ => return None,
        };
        Some(command)
    }
}

impl Event {
    pub fn encode(&self) -> String {
        match self {
            Event::ScopeAdded { scope } => encode_line(&["scope-added", scope]),
            Event::ScopeRemoved { scope } => encode_line(&["scope-removed", scope]),
            Event::Signal { target, signal, value: Some(value) } => encode_line(&["signal", target, signal, value]),
            Event::Signal { target, signal, value: None } => encode_line(&["signal", target, signal]),
            Event::Window(window) => encode_line(&[
                "window",
                &window.id.to_string(),
                &window.app_id,
                &window.title,
                flag(window.minimized),
                flag(window.maximized),
                flag(window.activated),
            ]),
            Event::WindowClosed { window } => encode_line(&["window-closed", &window.to_string()]),
            Event::Setting { key, value } => encode_line(&["setting", key, value]),
            Event::Notification { id, icon, summary, body, expired } => {
                encode_line(&["notification", &id.to_string(), icon, summary, body, flag(*expired)])
            }
            Event::NotificationExpired { id } => encode_line(&["notification-expired", &id.to_string()]),
            Event::NotificationClosed { id } => encode_line(&["notification-closed", &id.to_string()]),
            Event::TrayItem { id, icon, title } => encode_line(&["tray-item", &id.to_string(), icon, title]),
            Event::TrayItemRemoved { id } => encode_line(&["tray-item-removed", &id.to_string()]),
        }
    }

    pub fn parse(line: &str) -> Option<Event> {
        let fields = decode_line(line);
        let field = |index: usize| fields.get(index).cloned();
        let number = |index: usize| fields.get(index)?.parse::<u32>().ok();
        let event = match (fields.first()?.as_str(), fields.len()) {
            ("scope-added", 2) => Event::ScopeAdded { scope: field(1)? },
            ("scope-removed", 2) => Event::ScopeRemoved { scope: field(1)? },
            ("signal", 3) => Event::Signal { target: field(1)?, signal: field(2)?, value: None },
            ("signal", 4) => Event::Signal { target: field(1)?, signal: field(2)?, value: field(3) },
            ("window", 7) => Event::Window(WindowInfo {
                id: number(1)?,
                app_id: field(2)?,
                title: field(3)?,
                minimized: fields[4] == "1",
                maximized: fields[5] == "1",
                activated: fields[6] == "1",
            }),
            ("window-closed", 2) => Event::WindowClosed { window: number(1)? },
            ("setting", 3) => Event::Setting { key: field(1)?, value: field(2)? },
            ("notification", 6) => Event::Notification {
                id: number(1)?,
                icon: field(2)?,
                summary: field(3)?,
                body: field(4)?,
                expired: fields[5] == "1",
            },
            ("notification-expired", 2) => Event::NotificationExpired { id: number(1)? },
            ("notification-closed", 2) => Event::NotificationClosed { id: number(1)? },
            ("tray-item", 4) => Event::TrayItem { id: number(1)?, icon: field(2)?, title: field(3)? },
            ("tray-item-removed", 2) => Event::TrayItemRemoved { id: number(1)? },
            _ => return None,
        };
        Some(event)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub name: String,
    pub scope: Option<String>,
}

impl Target {
    pub fn parse(target: &str) -> Target {
        match target.split_once('@') {
            Some((name, scope)) => Target { name: name.to_string(), scope: Some(scope.to_string()) },
            None => Target { name: target.to_string(), scope: None },
        }
    }

    pub fn template(&self) -> &str {
        self.name.split_once('#').map_or(&self.name, |(template, _)| template)
    }

    pub fn copy_number(&self) -> Option<u32> {
        self.name.split_once('#')?.1.parse().ok()
    }
}

pub fn copy_name(template: &str, number: u32) -> String {
    format!("{template}#{number}")
}

pub fn scoped(name: &str, scope: &str) -> String {
    if scope.is_empty() { name.to_string() } else { format!("{name}@{scope}") }
}

#[cfg(test)]
#[path = "../tests/protocol.rs"]
mod tests;
