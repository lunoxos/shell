use lunox_plugin::{Event, Shell};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    pub line: bool,
    pub padding: i32,
    pub position: String,
    pub vertical: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self { line: true, padding: 8, position: "center".to_string(), vertical: false }
    }
}

pub fn alignment(position: &str) -> &'static str {
    match position {
        "left" => "start",
        "right" => "end",
        _ => "center",
    }
}

fn apply(shell: Shell, look: &Look) {
    let (across, along) = if look.vertical { ("height-request", "width-request") } else { ("width-request", "height-request") };
    shell.set("root", "orientation", if look.vertical { "vertical" } else { "horizontal" });
    shell.set("root", "hexpand", false);
    shell.set("root", "vexpand", false);
    shell.set("root", across, look.padding);
    shell.set("root", along, -1);
    shell.set("line", "visible", look.line);
    shell.set("line", "orientation", if look.vertical { "horizontal" } else { "vertical" });
    shell.set("line", "hexpand", !look.vertical);
    shell.set("line", "vexpand", look.vertical);
    shell.set("line", if look.vertical { "valign" } else { "halign" }, alignment(&look.position));
    shell.set("line", if look.vertical { "halign" } else { "valign" }, "fill");
}

fn main() {
    let shell = Shell;
    let mut look = Look::default();
    apply(shell, &look);
    lunox_plugin::run(move |event| {
        let Event::Setting { key, value } = event else {
            return;
        };
        let Some(value) = lunox_plugin::variant(&value) else {
            return;
        };
        match key.as_str() {
            "style" => look.line = value.str() != Some("padding"),
            "padding" => look.padding = value.get::<i32>().unwrap_or(8).clamp(0, 64),
            "line-position" => look.position = value.str().unwrap_or("center").to_string(),
            "vertical" => look.vertical = value.get::<bool>().unwrap_or(false),
            _ => return,
        }
        apply(shell, &look);
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
