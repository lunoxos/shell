use super::{ClickAction, click_action, has_state};
use crate::ui::window_title;
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::State;

fn encode(states: &[State]) -> Vec<u8> {
    states.iter().flat_map(|s| (*s as u32).to_ne_bytes()).collect()
}

#[test]
fn clicking_toggles_like_the_mint_window_list() {
    assert_eq!(click_action(true, false), ClickAction::Restore);
    assert_eq!(click_action(false, true), ClickAction::Minimize);
    assert_eq!(click_action(false, false), ClickAction::Activate);
}

#[test]
fn reads_state_flags_from_the_protocol_array() {
    let states = encode(&[State::Maximized, State::Activated]);
    assert!(has_state(&states, State::Activated));
    assert!(!has_state(&states, State::Minimized));
    assert!(!has_state(&[], State::Activated));
}

#[test]
fn titles_fall_back_to_app_id_then_a_placeholder() {
    assert_eq!(window_title("Files", "nautilus"), "Files");
    assert_eq!(window_title("", "nautilus"), "nautilus");
    assert_eq!(window_title("", ""), "Unnamed application");
}

#[test]
fn a_button_rectangle_is_sent_once_and_again_only_when_it_moves() {
    use super::rectangle_to_send;
    assert_eq!(rectangle_to_send(Some((10, 0, 120, 48)), None), Some((10, 0, 120, 48)));
    assert_eq!(rectangle_to_send(Some((10, 0, 120, 48)), Some((10, 0, 120, 48))), None);
    assert_eq!(rectangle_to_send(Some((140, 0, 120, 48)), Some((10, 0, 120, 48))), Some((140, 0, 120, 48)));
    assert_eq!(rectangle_to_send(Some((0, 0, 0, 48)), None), None);
    assert_eq!(rectangle_to_send(None, None), None);
}
