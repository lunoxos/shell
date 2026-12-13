use super::{admin_uids, default_user, prompt_hint};

#[test]
fn only_users_named_by_polkit_are_offered_and_each_only_once() {
    let identities = vec![
        ("unix-user".to_string(), Some(1000)),
        ("unix-group".to_string(), Some(10)),
        ("unix-user".to_string(), None),
        ("unix-user".to_string(), Some(0)),
        ("unix-user".to_string(), Some(1000)),
    ];
    assert_eq!(admin_uids(&identities), [1000, 0]);
}

#[test]
fn the_logged_in_user_is_picked_first_then_root_then_the_first_admin() {
    let names = vec!["alice".to_string(), "root".to_string(), "test".to_string()];
    assert_eq!(default_user(&names, "test"), 2);
    assert_eq!(default_user(&names, "bob"), 1);
    assert_eq!(default_user(&names[..1], "bob"), 0);
}

#[test]
fn pam_prompts_become_short_entry_hints() {
    assert_eq!(prompt_hint("Password: "), "Password");
    assert_eq!(prompt_hint("Verification code:"), "Verification code");
}
