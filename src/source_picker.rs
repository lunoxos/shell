use std::{
    cell::RefCell,
    error::Error,
    io::{self, BufRead},
    rc::Rc,
};

use gtk4::{
    Align, Application, Box as GtkBox, Button, Label, Orientation, PolicyType, ScrolledWindow, Window, gio,
    pango::EllipsizeMode, prelude::*,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Screen,
    Window,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub kind: SourceKind,
    pub name: String,
    pub line: String,
}

pub fn parse_source(line: &str) -> Option<Source> {
    if let Some(rest) = line.strip_prefix("Monitor: ") {
        let (connector, description) = rest.split_once(' ').unwrap_or((rest, ""));
        let description = description.trim();
        let name = if description.is_empty() {
            connector.to_string()
        } else {
            format!("{description} ({connector})")
        };
        return Some(Source {
            kind: SourceKind::Screen,
            name,
            line: line.to_string(),
        });
    }
    let rest = line.strip_prefix("Window: ")?;
    let title = rest
        .rfind(" (")
        .filter(|_| rest.ends_with(')'))
        .map_or(rest, |cut| &rest[..cut])
        .trim();
    Some(Source {
        kind: SourceKind::Window,
        name: if title.is_empty() { "Untitled window".to_string() } else { title.to_string() },
        line: line.to_string(),
    })
}

fn section(title: &str, sources: &[Source], kind: SourceKind, window: &Window, chosen: &Rc<RefCell<Option<String>>>) -> Option<GtkBox> {
    let matching: Vec<&Source> = sources.iter().filter(|source| source.kind == kind).collect();
    if matching.is_empty() {
        return None;
    }
    let column = GtkBox::new(Orientation::Vertical, 6);
    let heading = Label::new(Some(title));
    heading.add_css_class("heading");
    heading.set_halign(Align::Start);
    column.append(&heading);
    for source in matching {
        let label = Label::new(Some(&source.name));
        label.set_ellipsize(EllipsizeMode::End);
        label.set_max_width_chars(48);
        label.set_halign(Align::Start);
        let button = Button::new();
        button.set_child(Some(&label));
        let line = source.line.clone();
        let window = window.clone();
        let chosen = chosen.clone();
        button.connect_clicked(move |_| {
            *chosen.borrow_mut() = Some(line.clone());
            window.close();
        });
        column.append(&button);
    }
    Some(column)
}

fn build(app: &Application, sources: &[Source], chosen: &Rc<RefCell<Option<String>>>) {
    let window = Window::builder()
        .application(app)
        .title("Share Your Screen")
        .default_width(420)
        .modal(true)
        .build();
    let content = GtkBox::new(Orientation::Vertical, 12);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    let intro = Label::new(Some("An app wants to record your screen. Choose what it may see."));
    intro.set_wrap(true);
    intro.set_halign(Align::Start);
    content.append(&intro);
    let lists = GtkBox::new(Orientation::Vertical, 18);
    for (title, kind) in [("Screens", SourceKind::Screen), ("Windows", SourceKind::Window)] {
        if let Some(column) = section(title, sources, kind, &window, chosen) {
            lists.append(&column);
        }
    }
    let scroller = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(480)
        .child(&lists)
        .build();
    content.append(&scroller);
    let cancel = Button::with_mnemonic("_Cancel");
    cancel.set_halign(Align::End);
    let closing = window.clone();
    cancel.connect_clicked(move |_| closing.close());
    content.append(&cancel);
    window.set_child(Some(&content));
    window.present();
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let sources: Vec<Source> = io::stdin()
        .lock()
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| parse_source(&line))
        .collect();
    if sources.is_empty() {
        return Ok(());
    }
    let chosen = Rc::new(RefCell::new(None));
    let app = Application::builder()
        .application_id("org.lunox.Lushell.SourcePicker")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let for_activate = chosen.clone();
    app.connect_activate(move |app| build(app, &sources, &for_activate));
    app.run_with_args(&[] as &[&str]);
    if let Some(line) = chosen.borrow().as_ref() {
        println!("{line}");
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/source_picker.rs"]
mod tests;
