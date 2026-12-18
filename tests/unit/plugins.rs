use super::{Listener, journal::Journal, logind_call, matches_listener, reload_set, take_lines};
use crate::plugin_protocol::Target;

fn listener(target: &str) -> Listener {
    Listener { target: Target::parse(target), signal: "clicked".into(), property: None }
}

#[test]
fn listening_to_a_template_also_hears_its_copies_but_not_lookalike_names() {
    let workspace = listener("workspace");
    assert!(matches_listener(&workspace, "", "workspace"));
    assert!(matches_listener(&workspace, "", "workspace#3"));
    assert!(!matches_listener(&workspace, "", "workspaces"));
    assert!(!matches_listener(&workspace, "", "work"));
}

#[test]
fn listening_on_one_monitor_ignores_the_others() {
    let picture = listener("picture@DP-1");
    assert!(matches_listener(&picture, "DP-1", "picture"));
    assert!(!matches_listener(&picture, "HDMI-A-1", "picture"));
    assert!(matches_listener(&listener("picture"), "HDMI-A-1", "picture"));
}

#[test]
fn the_journal_keeps_only_the_latest_value_of_each_property() {
    let mut journal = Journal::default();
    journal.set("clock", "label", "12:00");
    journal.set("clock", "label", "12:01");
    journal.set("clock", "tooltip-text", "Monday");
    journal.class("workspace#1", "active", true);
    journal.class("workspace#1", "active", false);
    assert_eq!(
        journal.sets,
        [
            ("clock".to_string(), "label".to_string(), "12:01".to_string()),
            ("clock".to_string(), "tooltip-text".to_string(), "Monday".to_string()),
        ]
    );
    assert_eq!(journal.classes, [("workspace#1".to_string(), "active".to_string(), false)]);
}

#[test]
fn removing_a_copy_forgets_everything_said_about_it() {
    let mut journal = Journal::default();
    journal.copy("window", 4);
    journal.copy("window", 4);
    journal.copy("window", 5);
    journal.set("window#4", "tooltip-text", "Active");
    journal.set("title#4", "label", "Files");
    journal.set("title#5", "label", "Terminal");
    journal.class("window#4", "active", true);
    journal.remove("window#4", &["window#4".to_string(), "title#4".to_string()]);
    assert_eq!(journal.copies, [("window".to_string(), 5)]);
    assert_eq!(journal.sets, [("title#5".to_string(), "label".to_string(), "Terminal".to_string())]);
    assert!(journal.classes.is_empty());
}

#[test]
fn a_plugin_line_is_handled_only_once_it_is_complete() {
    let mut buffer = b"set\tclock\tlabel\t12:00\nset\tclo".to_vec();
    assert_eq!(take_lines(&mut buffer), ["set\tclock\tlabel\t12:00\n"]);
    assert_eq!(buffer, b"set\tclo");
}

#[test]
fn a_changed_or_removed_plugin_is_reloaded_with_everything_in_its_slots() {
    let loaded = |id: &str, parent: Option<&str>, same: bool| (id.to_string(), parent.map(str::to_string), same);
    let plugins = [
        loaded("panel", None, false),
        loaded("taskbar", Some("panel"), true),
        loaded("badge", Some("taskbar"), true),
        loaded("wallpaper", None, true),
        loaded("clock", Some("panel"), true),
        loaded("old", None, true),
    ];
    let wanted: Vec<String> = ["panel", "taskbar", "badge", "wallpaper", "clock"].map(String::from).to_vec();
    let mut reload: Vec<String> = reload_set(&plugins, &wanted).into_iter().collect();
    reload.sort();
    assert_eq!(reload, ["badge", "clock", "old", "panel", "taskbar"]);
}

#[test]
fn nothing_is_reloaded_when_nothing_changed() {
    let plugins = [("clock".to_string(), Some("panel".to_string()), true), ("panel".to_string(), None, true)];
    let wanted = ["clock".to_string(), "panel".to_string()];
    assert!(reload_set(&plugins, &wanted).is_empty());
}

#[test]
fn session_actions_map_to_logind_methods() {
    let method = |action: &str| logind_call(action).map(|(method, arguments)| (method, arguments.to_string()));
    assert_eq!(method("lock"), Ok(("LockSession", "('auto',)".to_string())));
    assert_eq!(method("logout"), Ok(("TerminateSession", "('auto',)".to_string())));
    assert_eq!(method("suspend"), Ok(("Suspend", "(true,)".to_string())));
    assert_eq!(method("restart"), Ok(("Reboot", "(true,)".to_string())));
    assert_eq!(method("shutdown"), Ok(("PowerOff", "(true,)".to_string())));
    assert!(method("hibernate").is_err());
}
