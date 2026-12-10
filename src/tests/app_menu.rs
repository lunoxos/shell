use super::matches_query;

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
