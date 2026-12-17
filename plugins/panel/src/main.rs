use lunox_plugin::{Event, Shell};

pub const DEFAULT_SIZE: i32 = 40;

pub const MAX_PANELS: usize = 4;
pub const EDGES: [&str; 4] = ["top", "bottom", "left", "right"];

pub fn edges(wanted: &[String]) -> Vec<&'static str> {
    let mut chosen: Vec<&'static str> = Vec::new();
    for edge in wanted {
        if let Some(known) = EDGES.iter().find(|known| **known == edge.as_str())
            && !chosen.contains(known)
        {
            chosen.push(known);
        }
    }
    if chosen.is_empty() {
        chosen.push("bottom");
    }
    chosen.truncate(MAX_PANELS);
    chosen
}

pub fn anchor(edge: &str) -> String {
    match edge {
        "top" | "bottom" => format!("{edge};left;right"),
        _ => format!("{edge};top;bottom"),
    }
}

fn suffix(index: usize) -> String {
    if index == 0 { String::new() } else { format!("-{}", index + 1) }
}

fn place(index: usize, edge: Option<&str>, size: i32) {
    let suffix = suffix(index);
    let window = format!("panel{suffix}");
    let Some(edge) = edge else {
        Shell.set(&window, "visible", false);
        return;
    };
    let vertical = matches!(edge, "left" | "right");
    let orientation = if vertical { "vertical" } else { "horizontal" };
    Shell.set(&window, "layer-anchor", anchor(edge));
    Shell.set(&window, "default-width", if vertical { size } else { -1 });
    Shell.set(&window, "default-height", if vertical { -1 } else { size });
    let bar = format!("bar{suffix}");
    Shell.set(&bar, "orientation", orientation);
    Shell.set(&bar, if vertical { "width-request" } else { "height-request" }, size);
    Shell.set(&bar, if vertical { "height-request" } else { "width-request" }, -1);
    for part in ["left", "middle", "right"] {
        Shell.set(&format!("{part}{suffix}"), "orientation", orientation);
    }
    let middle = format!("middle{suffix}");
    Shell.set(&middle, "hexpand", !vertical);
    Shell.set(&middle, "vexpand", vertical);
    Shell.set(&window, "visible", true);
}

fn main() {
    let mut wanted: Vec<String> = Vec::new();
    let mut size = DEFAULT_SIZE;
    lunox_plugin::run(move |event| {
        let Event::Setting { key, value } = event else {
            return;
        };
        let Some(value) = lunox_plugin::variant(&value) else {
            return;
        };
        match key.as_str() {
            "panels" => wanted = value.get().unwrap_or_default(),
            "size" => size = value.get::<i32>().unwrap_or(DEFAULT_SIZE).clamp(16, 128),
            _ => return,
        }
        let chosen = edges(&wanted);
        for index in 0..MAX_PANELS {
            place(index, chosen.get(index).copied(), size);
        }
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
