use super::{icon, timeout_ms};

#[test]
fn the_timeout_follows_the_spec_and_critical_ones_stay() {
    assert_eq!(timeout_ms(-1, 1), Some(5000));
    assert_eq!(timeout_ms(-1, 2), None);
    assert_eq!(timeout_ms(0, 0), None);
    assert_eq!(timeout_ms(1200, 2), Some(1200));
}

#[test]
fn the_image_path_hint_wins_and_file_uris_become_paths() {
    assert_eq!(icon("firefox", None), "firefox");
    assert_eq!(icon("firefox", Some("")), "firefox");
    assert_eq!(icon("firefox", Some("/tmp/a.png")), "/tmp/a.png");
    assert_eq!(icon("file:///tmp/a%20b.png", None), "/tmp/a b.png");
    assert_eq!(icon("", None), "");
}
