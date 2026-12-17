use super::{anchor, edges};

fn owned(edges: &[&str]) -> Vec<String> {
    edges.iter().map(|edge| edge.to_string()).collect()
}

#[test]
fn panels_take_each_edge_once_and_default_to_the_bottom() {
    assert_eq!(edges(&owned(&["bottom", "top", "bottom", "middle", "left"])), ["bottom", "top", "left"]);
    assert_eq!(edges(&owned(&[])), ["bottom"]);
    assert_eq!(edges(&owned(&["nowhere"])), ["bottom"]);
    assert_eq!(edges(&owned(&["right", "left", "top", "bottom"])), ["right", "left", "top", "bottom"]);
}

#[test]
fn panels_stretch_along_their_edge() {
    assert_eq!(anchor("bottom"), "bottom;left;right");
    assert_eq!(anchor("top"), "top;left;right");
    assert_eq!(anchor("left"), "left;top;bottom");
    assert_eq!(anchor("right"), "right;top;bottom");
}
