use super::{RESPONSE_FORCE_QUIT, RESPONSE_WAIT, response_action, texts};

#[test]
fn the_dialog_names_the_app_like_gnome_does() {
    let (title, body) = texts("Files");
    assert!(title.contains("Files"));
    assert!(!title.contains("%s"));
    assert!(!body.is_empty());
}

#[test]
fn closing_the_dialog_any_other_way_means_wait() {
    assert_eq!(response_action(RESPONSE_FORCE_QUIT), "force-quit");
    assert_eq!(response_action(RESPONSE_WAIT), "wait");
    assert_eq!(response_action(-4), "wait");
}
