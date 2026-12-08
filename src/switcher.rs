use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Label, Orientation,
    gdk::Display, pango::EllipsizeMode, prelude::*,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::{
    cell::RefCell,
    env,
    error::Error,
    io::{self, Read, Write},
    os::{
        fd::{AsFd, AsRawFd},
        unix::net::UnixStream,
    },
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

const SWITCHER_CSS: &str = "
window.switcher-window {
    background: transparent;
}
.switcher-panel {
    background: rgba(28, 30, 36, 0.94);
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: 12px;
    padding: 12px;
}
.switcher-item {
    padding: 8px 12px;
    border-radius: 8px;
}
.switcher-item.selected {
    background: rgba(53, 132, 228, 0.4);
    box-shadow: inset 0 0 0 1px rgb(53, 132, 228);
}
.switcher-item.minimized {
    opacity: 0.7;
}
";

#[derive(Clone)]
struct SwitcherItem {
    minimized: bool,
    app_id: String,
    title: String,
}

#[derive(Default)]
struct SwitcherState {
    stream: Option<UnixStream>,
    read_buffer: Vec<u8>,
    pending_selected: usize,
    pending_items: Vec<SwitcherItem>,
}

struct SwitcherUi {
    window: ApplicationWindow,
    list_box: GtkBox,
}

pub fn start(app: &Application) -> Result<(), Box<dyn Error>> {
    if !gtk4_layer_shell::is_supported() {
        return Err(io::Error::other(
            "window switcher requires a Wayland compositor with layer-shell support",
        )
        .into());
    }

    install_css();

    let list_box = GtkBox::new(Orientation::Vertical, 4);
    list_box.set_size_request(340, -1);

    let container = GtkBox::new(Orientation::Vertical, 6);
    container.add_css_class("switcher-panel");
    container.append(&list_box);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Lushell Window Switcher")
        .decorated(false)
        .resizable(false)
        .child(&container)
        .build();
    window.add_css_class("switcher-window");
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some("lushell-switcher"));
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_anchor(Edge::Top, false);
    window.set_anchor(Edge::Bottom, false);
    window.set_anchor(Edge::Left, false);
    window.set_anchor(Edge::Right, false);

    let state = Rc::new(RefCell::new(SwitcherState::default()));
    let ui = Rc::new(SwitcherUi { window, list_box });

    connect_or_retry(state, ui, 0);
    Ok(())
}

fn connect_or_retry(state: Rc<RefCell<SwitcherState>>, ui: Rc<SwitcherUi>, attempt: u32) {
    if try_connect(&state, &ui) {
        return;
    }
    if attempt >= 20 {
        eprintln!("failed to connect to Lushell window switcher socket");
        return;
    }
    gtk4::glib::timeout_add_local_once(Duration::from_millis(250), move || {
        connect_or_retry(state, ui, attempt + 1);
    });
}

fn try_connect(state: &Rc<RefCell<SwitcherState>>, ui: &Rc<SwitcherUi>) -> bool {
    let Some(path) = switcher_socket_path() else {
        return false;
    };
    let Ok(stream) = UnixStream::connect(path) else {
        return false;
    };
    if let Err(error) = stream.set_nonblocking(true) {
        eprintln!("failed to configure switcher socket: {error}");
        return false;
    }

    let fd = stream.as_fd().as_raw_fd();
    state.borrow_mut().stream = Some(stream);

    let state_for_events = state.clone();
    let ui_for_events = ui.clone();
    gtk4::glib::source::unix_fd_add_local(
        fd,
        gtk4::glib::IOCondition::IN,
        move |_, condition| {
            if condition.intersects(gtk4::glib::IOCondition::ERR | gtk4::glib::IOCondition::HUP) {
                state_for_events.borrow_mut().stream = None;
                ui_for_events.window.set_visible(false);
                return gtk4::glib::ControlFlow::Break;
            }
            if !condition.contains(gtk4::glib::IOCondition::IN) {
                return gtk4::glib::ControlFlow::Continue;
            }

            let mut disconnected = false;
            let mut buffer = [0_u8; 1024];
            {
                let mut client = state_for_events.borrow_mut();
                let SwitcherState {
                    stream,
                    read_buffer,
                    ..
                } = &mut *client;
                if let Some(stream) = stream.as_mut() {
                    loop {
                        match stream.read(&mut buffer) {
                            Ok(0) => {
                                disconnected = true;
                                break;
                            }
                            Ok(bytes_read) => {
                                read_buffer.extend_from_slice(&buffer[..bytes_read]);
                            }
                            Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                            Err(error) => {
                                eprintln!("Lushell switcher read failed: {error}");
                                disconnected = true;
                                break;
                            }
                        }
                    }
                }
            }

            if disconnected {
                state_for_events.borrow_mut().stream = None;
                ui_for_events.window.set_visible(false);
                return gtk4::glib::ControlFlow::Break;
            }

            process_lines(&state_for_events, &ui_for_events);
            gtk4::glib::ControlFlow::Continue
        },
    );

    true
}

fn process_lines(state: &Rc<RefCell<SwitcherState>>, ui: &Rc<SwitcherUi>) {
    loop {
        let line = {
            let mut client = state.borrow_mut();
            let Some(newline) = client.read_buffer.iter().position(|byte| *byte == b'\n') else {
                break;
            };
            let bytes: Vec<u8> = client.read_buffer.drain(..=newline).collect();
            String::from_utf8_lossy(&bytes[..bytes.len() - 1]).to_string()
        };

        let trimmed = line.trim_end_matches('\r');
        if let Some(selected_str) = trimmed.strip_prefix("SHOW ") {
            let mut client = state.borrow_mut();
            client.pending_selected = selected_str.trim().parse().unwrap_or(0);
            client.pending_items.clear();
        } else if let Some(rest) = trimmed.strip_prefix("ITEM ") {
            let mut parts = rest.splitn(3, '\t');
            let minimized = parts.next() == Some("1");
            let app_id = parts.next().unwrap_or_default().to_string();
            let title = parts.next().unwrap_or_default().to_string();
            state.borrow_mut().pending_items.push(SwitcherItem {
                minimized,
                app_id,
                title,
            });
        } else if trimmed == "END" {
            let (selected, items) = {
                let mut client = state.borrow_mut();
                let selected = client.pending_selected;
                let items = std::mem::take(&mut client.pending_items);
                (selected, items)
            };
            render_switcher(state, ui, &items, selected);
        } else if trimmed == "HIDE" {
            let mut client = state.borrow_mut();
            client.pending_items.clear();
            drop(client);
            ui.window.set_visible(false);
        }
    }
}

fn render_switcher(
    state: &Rc<RefCell<SwitcherState>>,
    ui: &Rc<SwitcherUi>,
    items: &[SwitcherItem],
    selected: usize,
) {
    while let Some(child) = ui.list_box.first_child() {
        ui.list_box.remove(&child);
    }

    if items.is_empty() {
        ui.window.set_visible(false);
        return;
    }

    for (index, item) in items.iter().enumerate() {
        let row = GtkBox::new(Orientation::Horizontal, 12);
        let title_text = display_title(&item.title, &item.app_id);
        let title_label = Label::new(Some(&title_text));
        title_label.set_halign(gtk4::Align::Start);
        title_label.set_hexpand(true);
        title_label.set_ellipsize(EllipsizeMode::End);
        title_label.set_max_width_chars(36);
        row.append(&title_label);

        let badge = if item.minimized {
            Some("Minimized")
        } else if !item.app_id.is_empty() && item.app_id != title_text {
            Some(item.app_id.as_str())
        } else {
            None
        };
        if let Some(badge_text) = badge {
            let badge_label = Label::new(Some(badge_text));
            badge_label.add_css_class("dim-label");
            badge_label.set_ellipsize(EllipsizeMode::End);
            badge_label.set_max_width_chars(18);
            row.append(&badge_label);
        }

        let button = Button::new();
        button.set_has_frame(false);
        button.set_child(Some(&row));
        button.add_css_class("switcher-item");
        if item.minimized {
            button.add_css_class("minimized");
        }
        if index == selected {
            button.add_css_class("selected");
        }

        let state_for_click = state.clone();
        button.connect_clicked(move |_| {
            let mut client = state_for_click.borrow_mut();
            if let Some(stream) = client.stream.as_mut() {
                let _ = stream.write_all(format!("SELECT {index}\n").as_bytes());
            }
        });

        ui.list_box.append(&button);
    }

    ui.window.present();
}

fn display_title(title: &str, app_id: &str) -> String {
    [title, app_id, "Unnamed application"]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or_default()
        .to_string()
}

fn switcher_socket_path() -> Option<PathBuf> {
    let wayland_display = env::var_os("WAYLAND_DISPLAY").filter(|value| !value.is_empty())?;
    let dir = env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    Some(dir.join(format!("{}.switcher.sock", wayland_display.to_string_lossy())))
}

fn install_css() {
    let Some(display) = Display::default() else {
        return;
    };
    let provider = CssProvider::new();
    provider.load_from_data(SWITCHER_CSS);
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}
