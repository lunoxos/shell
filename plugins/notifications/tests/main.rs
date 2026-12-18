use super::{anchor, icon_property};

#[test]
fn each_corner_anchors_two_edges_and_unknown_falls_back_to_top_right() {
    assert_eq!(anchor("top-left"), "top;left");
    assert_eq!(anchor("top-right"), "top;right");
    assert_eq!(anchor("bottom-left"), "bottom;left");
    assert_eq!(anchor("bottom-right"), "bottom;right");
    assert_eq!(anchor("middle"), "top;right");
}

#[test]
fn a_path_is_loaded_as_a_file_and_anything_else_as_an_icon_name() {
    assert_eq!(icon_property("/tmp/a.png"), "file");
    assert_eq!(icon_property("firefox"), "icon-name");
}
