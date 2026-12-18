use super::alignment;

#[test]
fn the_line_position_becomes_a_gtk_alignment() {
    assert_eq!(alignment("left"), "start");
    assert_eq!(alignment("center"), "center");
    assert_eq!(alignment("right"), "end");
    assert_eq!(alignment("middle"), "center");
}
