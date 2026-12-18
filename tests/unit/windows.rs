use super::{has_state, rectangle_to_send, window_changes};
use crate::plugin_protocol::{Event, WindowInfo};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::State;

fn encode(states: &[State]) -> Vec<u8> {
    states.iter().flat_map(|state| (*state as u32).to_ne_bytes()).collect()
}

fn window(id: u32, title: &str, minimized: bool) -> WindowInfo {
    WindowInfo { id, app_id: "app".into(), title: title.into(), minimized, maximized: false, activated: false }
}

#[test]
fn reads_state_flags_from_the_protocol_array() {
    let states = encode(&[State::Maximized, State::Activated]);
    assert!(has_state(&states, State::Activated));
    assert!(!has_state(&states, State::Minimized));
    assert!(!has_state(&[], State::Activated));
}

#[test]
fn a_button_rectangle_is_sent_once_and_again_only_when_it_moves() {
    assert_eq!(rectangle_to_send(Some((10, 0, 120, 48)), None), Some((10, 0, 120, 48)));
    assert_eq!(rectangle_to_send(Some((10, 0, 120, 48)), Some((10, 0, 120, 48))), None);
    assert_eq!(rectangle_to_send(Some((140, 0, 120, 48)), Some((10, 0, 120, 48))), Some((140, 0, 120, 48)));
    assert_eq!(rectangle_to_send(Some((0, 0, 0, 48)), None), None);
    assert_eq!(rectangle_to_send(None, None), None);
}

#[test]
fn plugins_hear_only_about_windows_that_opened_changed_or_closed() {
    let before = [window(1, "Files", false), window(2, "Terminal", false)];
    let after = [window(2, "Terminal", true), window(3, "Editor", false)];
    assert_eq!(
        window_changes(&before, &after),
        [
            Event::WindowClosed { window: 1 },
            Event::Window(window(2, "Terminal", true)),
            Event::Window(window(3, "Editor", false)),
        ]
    );
    assert!(window_changes(&after, &after).is_empty());
}
