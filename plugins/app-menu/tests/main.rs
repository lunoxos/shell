use super::{matches_query, shown};

#[test]
fn empty_query_matches_everything() {
    assert!(matches_query("files", ""));
    assert!(matches_query("files", "  "));
}

#[test]
fn query_matches_anywhere_in_the_name() {
    assert!(matches_query("text editor", "edit"));
    assert!(!matches_query("text editor", "term"));
}

#[test]
fn a_category_limits_the_list_until_something_is_searched() {
    assert!(shown(true, "", None));
    assert!(shown(true, "", Some(true)));
    assert!(!shown(true, "", Some(false)));
    assert!(shown(true, "fire", Some(false)));
    assert!(!shown(false, "fire", Some(true)));
}
