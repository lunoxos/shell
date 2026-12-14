use super::{runs_in_app_scope, scope_name};

#[test]
fn an_app_from_the_menu_gets_a_scope_named_after_its_desktop_file() {
    assert_eq!(
        scope_name("org.gnome.TextEditor.desktop", 4242),
        "app-lunox-org.gnome.TextEditor-4242.scope"
    );
    assert_eq!(
        scope_name("gnome-system-monitor.desktop", 7),
        "app-lunox-gnome\\x2dsystem\\x2dmonitor-7.scope"
    );
}

#[test]
fn apps_get_their_own_scope_only_when_the_shell_itself_runs_in_one() {
    assert!(runs_in_app_scope(
        "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-lunox-lushell-18f0c73d149a4c44.scope\n"
    ));
    assert!(!runs_in_app_scope(
        "0::/user.slice/user-1000.slice/user@1000.service/session.slice/lunox-compositor.service\n"
    ));
    assert!(!runs_in_app_scope("0::/user.slice/user-1000.slice/session-3.scope\n"));
}
