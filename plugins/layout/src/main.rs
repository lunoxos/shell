use lunox_plugin::{Event, Shell, Target, copy_name, glib::prelude::*};
use std::cell::RefCell;

const TEMPLATE: &str = "layout";
const RULES: &str = "/usr/share/X11/xkb/rules/evdev.xml";
const CHARACTER_TABLES: [&str; 2] = ["org.gnome.Characters.desktop", "gucharmap.desktop"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant {
    pub name: String,
    pub short: Option<String>,
    pub description: String,
    pub country: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XkbLayout {
    pub name: String,
    pub short: Option<String>,
    pub description: String,
    pub country: Option<String>,
    pub variants: Vec<Variant>,
}

fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let start = text.find(&open)? + open.len();
    let end = start + text[start..].find(&format!("</{name}>"))?;
    Some(text[start..end].trim())
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

pub fn parse_rules(xml: &str) -> Vec<XkbLayout> {
    xml.split("<layout>")
        .skip(1)
        .filter_map(|block| {
            let (head, variants) = block.split_once("<variantList>").unwrap_or((block, ""));
            Some(XkbLayout {
                name: tag(head, "name")?.to_string(),
                short: tag(head, "shortDescription").map(unescape),
                description: unescape(tag(head, "description")?),
                country: tag(head, "iso3166Id").map(str::to_string),
                variants: variants
                    .split("<variant>")
                    .skip(1)
                    .filter_map(|variant| {
                        Some(Variant {
                            name: tag(variant, "name")?.to_string(),
                            short: tag(variant, "shortDescription").map(unescape),
                            description: unescape(tag(variant, "description")?),
                            country: tag(variant, "iso3166Id").map(str::to_string),
                        })
                    })
                    .collect(),
            })
        })
        .collect()
}

pub fn flag(country: &str) -> Option<String> {
    let letters: Vec<char> = country.chars().collect();
    if letters.len() != 2 || !letters.iter().all(char::is_ascii_alphabetic) {
        return None;
    }
    letters
        .iter()
        .map(|letter| char::from_u32(0x1F1E6 + (letter.to_ascii_uppercase() as u32 - 'A' as u32)))
        .collect()
}

pub fn enabled(layouts: &str, variants: &str) -> Vec<(String, String)> {
    let layouts: Vec<&str> = layouts.split(',').map(str::trim).collect();
    let variants: Vec<&str> = variants.split(',').map(str::trim).collect();
    let mut enabled: Vec<(String, String)> = layouts
        .iter()
        .enumerate()
        .filter(|(_, layout)| !layout.is_empty())
        .map(|(index, layout)| (layout.to_string(), variants.get(index).copied().unwrap_or_default().to_string()))
        .collect();
    if enabled.is_empty() {
        enabled.push(("us".to_string(), String::new()));
    }
    enabled
}

pub fn describe(rules: &[XkbLayout], layout: &str, variant: &str) -> (String, Option<String>) {
    let Some(known) = rules.iter().find(|known| known.name == layout) else {
        return (layout.to_string(), None);
    };
    match known.variants.iter().find(|known| known.name == variant) {
        Some(known_variant) => (
            known_variant.description.clone(),
            known_variant.country.clone().or_else(|| known.country.clone()),
        ),
        None => (known.description.clone(), known.country.clone()),
    }
}

pub fn short_name(rules: &[XkbLayout], layout: &str, variant: &str) -> String {
    let known = rules.iter().find(|known| known.name == layout);
    known
        .and_then(|known| known.variants.iter().find(|known| known.name == variant))
        .and_then(|variant| variant.short.clone())
        .or_else(|| known.and_then(|known| known.short.clone()))
        .unwrap_or_else(|| layout.to_string())
}

#[derive(Default)]
struct Layouts {
    layout: String,
    variant: String,
    current: u32,
    made: u32,
}

fn render(shell: Shell, rules: &[XkbLayout], layouts: &mut Layouts) {
    let shown = enabled(&layouts.layout, &layouts.variant);
    for (index, (layout, variant)) in shown.iter().enumerate() {
        let number = index as u32 + 1;
        if number > layouts.made {
            shell.copy(TEMPLATE, number);
            layouts.made = number;
        }
        let (name, country) = describe(rules, layout, variant);
        let flag = country.as_deref().and_then(flag);
        shell.set(&copy_name(TEMPLATE, number), "visible", true);
        shell.set(&copy_name("name", number), "label", name);
        shell.set(&copy_name("flag", number), "label", flag.clone().unwrap_or_default());
        shell.set(&copy_name("flag", number), "visible", flag.is_some());
        shell.set(&copy_name("check", number), "visible", index as u32 == layouts.current);
    }
    let active = shown.get(layouts.current as usize).or(shown.first());
    if let Some((layout, variant)) = active {
        shell.set("current", "label", short_name(rules, layout, variant));
    }
    for number in shown.len() as u32 + 1..=layouts.made {
        shell.set(&copy_name(TEMPLATE, number), "visible", false);
    }
}

fn main() {
    let shell = Shell;
    let rules = std::fs::read_to_string(RULES).map(|xml| parse_rules(&xml)).unwrap_or_else(|error| {
        eprintln!("lunox-layout: {RULES}: {error}");
        Vec::new()
    });
    let layouts = RefCell::new(Layouts::default());
    shell.listen(TEMPLATE, "clicked");
    shell.listen("show-layout", "clicked");
    shell.listen("characters", "clicked");

    lunox_plugin::run(move |event| match event {
        Event::Setting { key, value } if key == "xkb-layout" || key == "xkb-variant" || key == "xkb-current-layout" => {
            let value = lunox_plugin::variant(&value);
            let text = value.as_ref().and_then(|value| value.str().map(str::to_string)).unwrap_or_default();
            let mut layouts = layouts.borrow_mut();
            match key.as_str() {
                "xkb-layout" => layouts.layout = text,
                "xkb-variant" => layouts.variant = text,
                _ => layouts.current = value.and_then(|value| value.get::<u32>()).unwrap_or(0),
            }
            render(shell, &rules, &mut layouts);
        }
        Event::Signal { target, signal, .. } if signal == "clicked" && Target::parse(&target).template() == TEMPLATE => {
            shell.set("popover", "visible", false);
            if let Some(index) = Target::parse(&target).copy_number().and_then(|number| number.checked_sub(1)) {
                shell.set_setting("xkb-current-layout", &index.to_variant());
            }
        }
        Event::Signal { target, signal, .. } if signal == "clicked" => {
            shell.set("popover", "visible", false);
            if target == "characters"
                && let Some(app) = CHARACTER_TABLES.into_iter().find(|app| gio::DesktopAppInfo::new(app).is_some())
            {
                shell.launch(app);
            }
        }
        _ => {}
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
