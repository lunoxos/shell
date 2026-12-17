use lunox_plugin::{Event, Shell};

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

fn place(index: usize, edge: Option<&str>) {
    let suffix = suffix(index);
    let window = format!("panel{suffix}");
    let Some(edge) = edge else {
        Shell.set(&window, "visible", false);
        return;
    };
    let vertical = matches!(edge, "left" | "right");
    let orientation = if vertical { "vertical" } else { "horizontal" };
    Shell.set(&window, "layer-anchor", anchor(edge));
    Shell.set(&window, "default-width", if vertical { 48 } else { -1 });
    Shell.set(&window, "default-height", if vertical { -1 } else { 48 });
    let bar = format!("bar{suffix}");
    Shell.set(&bar, "orientation", orientation);
    for (side, start) in [("top", !vertical), ("bottom", !vertical), ("start", vertical), ("end", vertical)] {
        Shell.set(&bar, &format!("margin-{side}"), if start { 4 } else { 0 });
    }
    for part in ["left", "middle", "right"] {
        Shell.set(&format!("{part}{suffix}"), "orientation", orientation);
    }
    let middle = format!("middle{suffix}");
    Shell.set(&middle, "hexpand", !vertical);
    Shell.set(&middle, "vexpand", vertical);
    Shell.set(&window, "visible", true);
}

fn main() {
    lunox_plugin::run(|event| {
        if let Event::Setting { key, value } = event
            && key == "panels"
        {
            let wanted: Vec<String> = lunox_plugin::variant(&value).and_then(|value| value.get()).unwrap_or_default();
            let chosen = edges(&wanted);
            for index in 0..MAX_PANELS {
                place(index, chosen.get(index).copied());
            }
        }
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
