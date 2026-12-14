use super::{ClickAction, click_action, status};
use lunox_plugin::WindowInfo;

#[test]
fn clicking_toggles_like_the_mint_window_list() {
    assert_eq!(click_action(true, false), ClickAction::Restore);
    assert_eq!(click_action(false, true), ClickAction::Minimize);
    assert_eq!(click_action(false, false), ClickAction::Activate);
}

#[test]
fn the_tooltip_says_whether_a_window_is_minimized_active_or_behind() {
    let window = |minimized, activated| WindowInfo {
        id: 1,
        app_id: String::new(),
        title: String::new(),
        minimized,
        activated,
    };
    assert_eq!(status(&window(true, true)), "Minimized");
    assert_eq!(status(&window(false, true)), "Active");
    assert_eq!(status(&window(false, false)), "Background");
}
