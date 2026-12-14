mod osd;

use lunox_plugin::{Event, Shell, Target, copy_name, glib, window_title};
use osd::{OsdLevel, osd_fill, osd_icon, parse_osd};
use std::{
    cell::RefCell,
    env,
    io::{self, Read, Write},
    os::{
        fd::{AsFd, AsRawFd},
        unix::net::UnixStream,
    },
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

const TEMPLATE: &str = "item";
const SHOW_OSD_FOR: Duration = Duration::from_millis(2000);
const RETRY_EVERY: Duration = Duration::from_millis(250);
const RETRIES: u32 = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitcherItem {
    pub minimized: bool,
    pub app_id: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Show(usize),
    Item(SwitcherItem),
    End,
    Hide,
    Osd(OsdLevel),
}

pub fn parse_line(line: &str) -> Option<Line> {
    let line = line.trim_end_matches(['\n', '\r']);
    if let Some(selected) = line.strip_prefix("SHOW ") {
        return Some(Line::Show(selected.trim().parse().unwrap_or(0)));
    }
    if let Some(rest) = line.strip_prefix("ITEM ") {
        let mut parts = rest.splitn(3, '\t');
        let minimized = parts.next() == Some("1");
        let app_id = parts.next().unwrap_or_default().to_string();
        let title = parts.next().unwrap_or_default().to_string();
        return Some(Line::Item(SwitcherItem { minimized, app_id, title }));
    }
    if let Some(rest) = line.strip_prefix("OSD ") {
        return parse_osd(rest).map(Line::Osd);
    }
    match line {
        "END" => Some(Line::End),
        "HIDE" => Some(Line::Hide),
        _ => None,
    }
}

pub fn badge(item: &SwitcherItem) -> Option<String> {
    let title = window_title(&item.title, &item.app_id);
    if item.minimized {
        Some("Minimized".to_string())
    } else if !item.app_id.is_empty() && item.app_id != title {
        Some(item.app_id.clone())
    } else {
        None
    }
}

#[derive(Default)]
struct Switcher {
    stream: Option<UnixStream>,
    buffer: Vec<u8>,
    selected: usize,
    pending: Vec<SwitcherItem>,
    made: u32,
    shown: u32,
    osd_generation: u64,
}

type Shared = Rc<RefCell<Switcher>>;

fn render(switcher: &mut Switcher, items: &[SwitcherItem], selected: usize) {
    let shell = Shell;
    if items.is_empty() {
        shell.set("switcher", "visible", false);
        return;
    }
    for (index, item) in items.iter().enumerate() {
        let number = index as u32 + 1;
        if number > switcher.made {
            shell.copy(TEMPLATE, number);
            switcher.made = number;
        }
        let button = copy_name(TEMPLATE, number);
        let badge_label = copy_name("badge", number);
        shell.set(&copy_name("title", number), "label", window_title(&item.title, &item.app_id));
        match badge(item) {
            Some(text) => {
                shell.set(&badge_label, "label", text);
                shell.set(&badge_label, "visible", true);
            }
            None => shell.set(&badge_label, "visible", false),
        }
        shell.set(&button, "tooltip-text", if index == selected { "Selected" } else { "" });
        shell.toggle_class(&button, "selected", index == selected);
        shell.set(&button, "visible", true);
    }
    for number in items.len() as u32 + 1..=switcher.shown {
        shell.set(&copy_name(TEMPLATE, number), "visible", false);
    }
    switcher.shown = items.len() as u32;
    shell.set("switcher", "visible", true);
}

fn show_osd(shared: &Shared, level: OsdLevel) {
    let shell = Shell;
    shell.set("icon", "icon-name", osd_icon(level));
    shell.set("level", "value", osd_fill(level));
    shell.set("osd", "visible", true);
    let generation = {
        let mut switcher = shared.borrow_mut();
        switcher.osd_generation += 1;
        switcher.osd_generation
    };
    let shared = shared.clone();
    glib::timeout_add_local_once(SHOW_OSD_FOR, move || {
        if shared.borrow().osd_generation == generation {
            Shell.set("osd", "visible", false);
        }
    });
}

fn handle(shared: &Shared, line: Line) {
    match line {
        Line::Show(selected) => {
            let mut switcher = shared.borrow_mut();
            switcher.selected = selected;
            switcher.pending.clear();
        }
        Line::Item(item) => shared.borrow_mut().pending.push(item),
        Line::End => {
            let mut switcher = shared.borrow_mut();
            let items = std::mem::take(&mut switcher.pending);
            let selected = switcher.selected;
            render(&mut switcher, &items, selected);
        }
        Line::Hide => {
            shared.borrow_mut().pending.clear();
            Shell.set("switcher", "visible", false);
        }
        Line::Osd(level) => show_osd(shared, level),
    }
}

fn socket_path() -> Option<PathBuf> {
    let wayland_display = env::var_os("WAYLAND_DISPLAY").filter(|value| !value.is_empty())?;
    let dir = env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    Some(dir.join(format!("{}.switcher.sock", wayland_display.to_string_lossy())))
}

fn disconnected(shared: &Shared) -> glib::ControlFlow {
    shared.borrow_mut().stream = None;
    Shell.set("switcher", "visible", false);
    glib::ControlFlow::Break
}

fn read_socket(shared: &Shared) -> glib::ControlFlow {
    let mut chunk = [0_u8; 1024];
    loop {
        let read = {
            let mut switcher = shared.borrow_mut();
            let Some(stream) = switcher.stream.as_mut() else {
                return glib::ControlFlow::Break;
            };
            stream.read(&mut chunk)
        };
        match read {
            Ok(0) => return disconnected(shared),
            Ok(read) => shared.borrow_mut().buffer.extend_from_slice(&chunk[..read]),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                eprintln!("lunox-switcher: reading the switcher socket failed: {error}");
                return disconnected(shared);
            }
        }
    }
    let lines = lunox_plugin::take_lines(&mut shared.borrow_mut().buffer);
    for line in lines {
        if let Some(line) = parse_line(&line) {
            handle(shared, line);
        }
    }
    glib::ControlFlow::Continue
}

fn try_connect(shared: &Shared) -> bool {
    let Some(path) = socket_path() else {
        return false;
    };
    let Ok(stream) = UnixStream::connect(path) else {
        return false;
    };
    if let Err(error) = stream.set_nonblocking(true) {
        eprintln!("lunox-switcher: could not configure the switcher socket: {error}");
        return false;
    }
    let fd = stream.as_fd().as_raw_fd();
    shared.borrow_mut().stream = Some(stream);
    let watched = shared.clone();
    glib::source::unix_fd_add_local(fd, glib::IOCondition::IN, move |_, condition| {
        if condition.intersects(glib::IOCondition::ERR | glib::IOCondition::HUP) {
            return disconnected(&watched);
        }
        read_socket(&watched)
    });
    true
}

fn connect_or_retry(shared: Shared, attempt: u32) {
    if try_connect(&shared) {
        return;
    }
    if attempt >= RETRIES {
        eprintln!("lunox-switcher: could not connect to the window switcher socket");
        return;
    }
    glib::timeout_add_local_once(RETRY_EVERY, move || connect_or_retry(shared, attempt + 1));
}

fn select(shared: &Shared, index: u32) {
    let mut switcher = shared.borrow_mut();
    if let Some(stream) = switcher.stream.as_mut()
        && let Err(error) = stream.write_all(format!("SELECT {index}\n").as_bytes())
    {
        eprintln!("lunox-switcher: could not choose a window: {error}");
    }
}

fn main() {
    let shared: Shared = Rc::default();
    Shell.listen(TEMPLATE, "clicked");
    connect_or_retry(shared.clone(), 0);
    lunox_plugin::run(move |event| {
        if let Event::Signal { target, signal, .. } = event
            && signal == "clicked"
            && let Some(number) = Target::parse(&target).copy_number()
            && let Some(index) = number.checked_sub(1)
        {
            select(&shared, index);
        }
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
