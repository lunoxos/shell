use gtk4::{
    Application, Box as GtkBox, ContentFit, Label, Orientation, Window, gio, prelude::*,
};
use lushell::{
    app_menu, clock,
    settings::WallpaperMode,
    switcher::{self, SwitcherItem},
    taskbar::{self, WindowView},
    wallpaper,
};
use std::{
    process::ExitCode,
    thread,
    time::{Duration, Instant},
};

const SETTLE_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_HOLD: Duration = Duration::from_secs(5);

fn pump() {
    let context = gtk4::glib::MainContext::default();
    let _ = context.iteration(false);
}

fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + SETTLE_TIMEOUT;
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "ui_probe: timed out after {}s waiting for {what}",
            SETTLE_TIMEOUT.as_secs()
        );
        pump();
        thread::sleep(Duration::from_millis(16));
    }
}

fn wait_visible(window: &impl gtk4::prelude::IsA<gtk4::Widget>) {
    wait_until("the window to be mapped", || window.is_visible());
}

fn hold(name: &str) {
    let duration = std::env::var("UI_PROBE_HOLD_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or(DEFAULT_HOLD);
    if duration.is_zero() {
        return;
    }

    println!("ui_probe: showing {name} for {} ms", duration.as_millis());
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        pump();
        thread::sleep(Duration::from_millis(16));
    }
}

fn main() -> ExitCode {
    let has_display = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("DISPLAY").is_some();
    if !has_display {
        eprintln!("ui_probe: no graphical display available; UI probes were skipped");
        return ExitCode::SUCCESS;
    }

    const PROBES: [&str; 6] = ["taskbar", "switcher", "wallpaper", "menu", "clock", "ssd"];

    let selected: Vec<String> = std::env::args().skip(1).collect();
    for name in &selected {
        assert!(
            PROBES.contains(&name.as_str()),
            "ui_probe: unknown probe {name:?}; choose from {PROBES:?}"
        );
    }
    let requested = |name: &str| selected.is_empty() || selected.iter().any(|value| value == name);

    gtk4::init().expect("ui_probe: GTK failed to initialise");

    let app = Application::builder()
        .application_id("org.lunox.Lushell.UiProbe")
        .build();
    app.register(None::<&gio::Cancellable>)
        .expect("ui_probe: failed to register the GTK application");

    if requested("taskbar") {
        probe_taskbar();
    }
    if requested("switcher") {
        probe_switcher();
    }
    if requested("wallpaper") {
        probe_wallpaper(&app);
    }
    if requested("menu") {
        probe_menu();
    }
    if requested("clock") {
        probe_clock();
    }
    if requested("ssd") {
        probe_ssd();
    }

    println!("ui_probe: all interface probes passed");
    ExitCode::SUCCESS
}

fn probe_taskbar() {
    let window = Window::new();
    let row = GtkBox::new(Orientation::Horizontal, 8);
    let empty = Label::new(Some("No open windows"));
    window.set_child(Some(&row));
    window.set_default_size(640, 48);
    window.present();

    assert!(taskbar::render_views(&row, &empty, &[]).is_empty());
    let placeholder = row.first_child().and_downcast::<Label>().unwrap();
    assert_eq!(placeholder.text().as_str(), "No open windows");

    let views: Vec<WindowView> = (0..5)
        .map(|index| WindowView {
            title: format!("Window {index}"),
            minimized: index % 3 == 1,
            activated: index % 3 == 2,
        })
        .collect();
    let buttons = taskbar::render_views(&row, &empty, &views);

    assert_eq!(buttons.len(), views.len());
    assert_eq!(row.observe_children().n_items(), views.len() as u32);
    for (index, button) in buttons.iter().enumerate() {
        assert_eq!(button.tooltip_text().as_deref(), Some(views[index].status()));
        let label = button.child().and_downcast::<Label>().unwrap();
        assert_eq!(label.text().as_str(), format!("Window {index}").as_str());
    }

    wait_visible(&window);
    hold("taskbar");
    window.close();
}

fn probe_switcher() {
    let window = Window::new();
    let list = GtkBox::new(Orientation::Vertical, 4);
    window.set_child(Some(&list));
    window.present();

    for count in 0..6 {
        let items: Vec<SwitcherItem> = (0..count)
            .map(|index| SwitcherItem {
                minimized: index % 2 == 0,
                app_id: format!("app{index}"),
                title: if index == 0 {
                    String::new()
                } else {
                    format!("Title {index}")
                },
            })
            .collect();

        for selected in [0, count / 2, count] {
            let buttons = switcher::render_items(&list, &items, selected);
            assert_eq!(buttons.len(), items.len());
            if items.is_empty() {
                assert!(buttons.is_empty());
                continue;
            }
            assert_eq!(list.observe_children().n_items(), items.len() as u32);
            for (index, button) in buttons.iter().enumerate() {
                assert_eq!(button.tooltip_text().is_some(), index == selected);
            }
        }
    }

    wait_visible(&window);
    hold("switcher");
    window.close();
}

fn probe_wallpaper(app: &Application) {
    let (window, picture) = wallpaper::build_window(app);
    window.set_default_size(1920, 1080);
    window.present();

    for (mode, expected) in [
        (WallpaperMode::Center, ContentFit::ScaleDown),
        (WallpaperMode::Fill, ContentFit::Cover),
        (WallpaperMode::Fit, ContentFit::Contain),
        (WallpaperMode::Stretch, ContentFit::Fill),
    ] {
        picture.set_content_fit(wallpaper::content_fit(mode));
        assert_eq!(picture.content_fit(), expected);
    }

    for (width, height) in [(3840, 2160), (1280, 1024), (800, 600)] {
        window.set_default_size(width, height);
        wait_visible(&window);
        hold(&format!("wallpaper at {width}x{height}"));
    }

    window.close();
}

fn probe_menu() {
    let menu = app_menu::build_parts();
    let window = Window::new();
    window.set_child(Some(&menu.button));
    window.set_default_size(420, 520);
    window.present();
    wait_visible(&window);

    for query in ["", "a", "terminal", "zzzz-not-an-app"] {
        menu.search.set_text(query);
        assert_eq!(menu.search.text().as_str(), query);
        menu.popover.popup();
        wait_until("the menu popover to open", || menu.popover.is_visible());
        hold("the app menu popover");
        menu.popover.popdown();
    }

    window.close();
}

fn probe_clock() {
    let label = Label::new(None);
    clock::update(&label);

    let text = label.text();
    assert!(!text.is_empty());
    assert!(
        text.chars().any(|character| character.is_ascii_digit()),
        "clock text {text:?} contains no time digits"
    );
}

fn probe_ssd() {
    let window = Window::builder()
        .title("SSD probe")
        .decorated(false)
        .default_width(800)
        .default_height(600)
        .build();

    for (title, width, height) in [
        ("Small", 640, 480),
        (
            "A deliberately long window title that must not force a header bar",
            1280,
            720,
        ),
        ("", 320, 240),
    ] {
        window.set_title(Some(title));
        window.set_default_size(width, height);
        window.present();
        wait_visible(&window);

        assert!(
            !window.is_decorated(),
            "window must request server-side decorations"
        );
        assert!(
            window.titlebar().is_none(),
            "window must not install a client-side header bar"
        );
        hold(&format!("the SSD window {title:?} at {width}x{height}"));
    }

    window.close();
}
