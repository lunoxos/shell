use super::{Command, Event, Target, WindowInfo, decode_line, encode_line};

#[test]
fn tabs_newlines_and_backslashes_in_values_survive_the_trip() {
    let value = "a\tb\nc\\d\re";
    let line = encode_line(&["set", "label", "label", value]);
    assert_eq!(line.matches('\n').count(), 1);
    assert_eq!(decode_line(&line), ["set", "label", "label", value]);
}

#[test]
fn every_command_reads_back_as_itself() {
    let commands = [
        Command::Set { target: "clock".into(), property: "label".into(), value: "Mon 12:00".into() },
        Command::AddClass { target: "workspace#2".into(), class: "active".into() },
        Command::RemoveClass { target: "workspace#2".into(), class: "active".into() },
        Command::Copy { template: "workspace".into(), number: 3 },
        Command::Remove { target: "workspace#3".into() },
        Command::Listen { target: "search".into(), signal: "search-changed".into(), property: Some("text".into()) },
        Command::Listen { target: "workspace".into(), signal: "clicked".into(), property: None },
        Command::Focus { target: "search".into() },
        Command::WindowActivate { window: 7 },
        Command::WindowMinimize { window: 7 },
        Command::WindowRestore { window: 7 },
        Command::WindowMaximize { window: 7 },
        Command::WindowUnmaximize { window: 7 },
        Command::WindowClose { window: 7 },
        Command::WindowButton { window: 7, target: "window#7".into() },
        Command::Launch { app: "org.gnome.Nautilus.desktop".into() },
        Command::LaunchAction { app: "firefox.desktop".into(), action: "new-private-window".into() },
        Command::OpenSettings { module: "date-time".into() },
        Command::Session { action: "suspend".into() },
        Command::SetSetting { key: "pinned".into(), value: "['firefox.desktop']".into() },
        Command::NotificationClose { id: 5 },
        Command::NotificationClear,
        Command::TrayActivate { id: 2, target: "item#2".into() },
        Command::TrayMenu { id: 2, target: "item#2".into() },
    ];
    for command in commands {
        assert_eq!(Command::parse(&command.encode()), Some(command));
    }
}

#[test]
fn every_event_reads_back_as_itself() {
    let events = [
        Event::ScopeAdded { scope: "HDMI-A-1".into() },
        Event::ScopeRemoved { scope: "HDMI-A-1".into() },
        Event::Signal { target: "workspace#2@DP-1".into(), signal: "clicked".into(), value: None },
        Event::Signal { target: "search".into(), signal: "search-changed".into(), value: Some("fire\tfox".into()) },
        Event::Window(WindowInfo {
            id: 4,
            app_id: "org.gnome.TextEditor".into(),
            title: "notes.txt".into(),
            minimized: true,
            maximized: true,
            activated: false,
        }),
        Event::WindowClosed { window: 4 },
        Event::Setting { key: "monitor-wallpapers".into(), value: "{'DP-1': '/a b.png'}".into() },
        Event::Notification {
            id: 5,
            icon: "/tmp/a b.png".into(),
            summary: "Download finished".into(),
            body: "file.iso\nsaved".into(),
            expired: true,
        },
        Event::NotificationExpired { id: 5 },
        Event::NotificationClosed { id: 5 },
        Event::TrayItem { id: 2, icon: "steam_tray_mono".into(), title: "Steam".into() },
        Event::TrayItemRemoved { id: 2 },
    ];
    for event in events {
        assert_eq!(Event::parse(&event.encode()), Some(event));
    }
}

#[test]
fn a_line_with_an_unknown_name_or_the_wrong_field_count_is_ignored() {
    assert_eq!(Command::parse("explode\tpanel\n"), None);
    assert_eq!(Command::parse("set\tclock\tlabel\n"), None);
    assert_eq!(Command::parse("copy\tworkspace\ttwo\n"), None);
    assert_eq!(Event::parse("window\t1\tapp\n"), None);
}

#[test]
fn a_target_names_a_widget_its_copy_and_its_monitor() {
    let target = Target::parse("workspace#2@HDMI-A-1");
    assert_eq!(target.name, "workspace#2");
    assert_eq!(target.scope.as_deref(), Some("HDMI-A-1"));
    assert_eq!(target.template(), "workspace");
    assert_eq!(target.copy_number(), Some(2));

    let plain = Target::parse("clock");
    assert_eq!(plain.template(), "clock");
    assert_eq!(plain.scope, None);
    assert_eq!(plain.copy_number(), None);
}
