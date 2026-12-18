use super::{object_ids, parse_anchor};

#[test]
fn layer_anchors_are_read_from_edge_lists() {
    assert_eq!(parse_anchor("bottom;left;right"), Ok([false, true, true, true]));
    assert_eq!(parse_anchor(" top , left ;"), Ok([true, false, true, false]));
    assert_eq!(parse_anchor(""), Ok([false; 4]));
    assert!(parse_anchor("middle").is_err());
}

#[test]
fn every_object_id_is_found_even_on_objects_that_are_not_widgets() {
    let xml = r#"<interface><object class="GtkButton" id="app"><child><object class="GtkGestureClick" id="secondary"/></child><child><object class="GtkLabel"/></child></object><object id="first" class="GtkBox"/></interface>"#;
    assert_eq!(object_ids(xml), ["app", "secondary", "first"]);
}
