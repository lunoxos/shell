use super::{order, shows_buttons};

#[test]
fn workspace_buttons_follow_the_workspace_coordinates() {
    let coordinates = vec![vec![2], vec![0], vec![], vec![1]];
    assert_eq!(order(&coordinates), [1, 3, 0, 2]);
}

#[test]
fn the_buttons_hide_only_when_asked_and_down_to_one_workspace() {
    assert!(shows_buttons(false, 1));
    assert!(shows_buttons(true, 2));
    assert!(!shows_buttons(true, 1));
    assert!(!shows_buttons(true, 0));
}
