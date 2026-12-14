use super::order;

#[test]
fn workspace_buttons_follow_the_workspace_coordinates() {
    let coordinates = vec![vec![2], vec![0], vec![], vec![1]];
    assert_eq!(order(&coordinates), [1, 3, 0, 2]);
}
