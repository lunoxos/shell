use super::parse_anchor;

#[test]
fn layer_anchors_are_read_from_edge_lists() {
    assert_eq!(parse_anchor("bottom;left;right"), Ok([false, true, true, true]));
    assert_eq!(parse_anchor(" top , left ;"), Ok([true, false, true, false]));
    assert_eq!(parse_anchor(""), Ok([false; 4]));
    assert!(parse_anchor("middle").is_err());
}
