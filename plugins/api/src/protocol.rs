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
    WindowButton { window: u32, target: String },
    Launch { app: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: u32,
    pub app_id: String,
    pub title: String,
    pub minimized: bool,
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
            Command::WindowButton { window, target } => {
                encode_line(&["window-button", &window.to_string(), target])
            }
            Command::Launch { app } => encode_line(&["launch", app]),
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
            ("window-button", 3) => Command::WindowButton { window: number(1)?, target: field(2)? },
            ("launch", 2) => Command::Launch { app: field(1)? },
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
                flag(window.activated),
            ]),
            Event::WindowClosed { window } => encode_line(&["window-closed", &window.to_string()]),
            Event::Setting { key, value } => encode_line(&["setting", key, value]),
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
            ("window", 6) => Event::Window(WindowInfo {
                id: number(1)?,
                app_id: field(2)?,
                title: field(3)?,
                minimized: fields[4] == "1",
                activated: fields[5] == "1",
            }),
            ("window-closed", 2) => Event::WindowClosed { window: number(1)? },
            ("setting", 3) => Event::Setting { key: field(1)?, value: field(2)? },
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
