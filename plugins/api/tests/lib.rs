use super::{take_lines, window_title};

#[test]
fn only_whole_lines_are_taken_and_the_rest_waits_for_more_bytes() {
    let mut buffer = b"scope-added\tDP-1\nsignal\tclo".to_vec();
    assert_eq!(take_lines(&mut buffer), ["scope-added\tDP-1\n"]);
    assert_eq!(buffer, b"signal\tclo");
    buffer.extend_from_slice(b"ck\tclicked\n");
    assert_eq!(take_lines(&mut buffer), ["signal\tclock\tclicked\n"]);
    assert!(buffer.is_empty());
}

#[test]
fn titles_fall_back_to_app_id_then_a_placeholder() {
    assert_eq!(window_title("Files", "nautilus"), "Files");
    assert_eq!(window_title("", "nautilus"), "nautilus");
    assert_eq!(window_title("", ""), "Unnamed application");
}
