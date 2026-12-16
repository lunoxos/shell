use super::{decision_in, remember_in, requests};
use crate::plugins::catalog::{Parsed, parse};
use std::path::Path;

#[test]
fn a_decision_holds_only_for_the_exact_files_it_was_made_for() {
    let file = std::env::temp_dir().join(format!("lunox-approvals-{}", std::process::id()));
    let _ = std::fs::remove_file(&file);
    assert_eq!(decision_in(&file, "weather", "aaa"), None);
    remember_in(&file, "weather", "aaa", true).unwrap();
    remember_in(&file, "spy", "bbb", false).unwrap();
    assert_eq!(decision_in(&file, "weather", "aaa"), Some(true));
    assert_eq!(decision_in(&file, "spy", "bbb"), Some(false));
    assert_eq!(decision_in(&file, "weather", "changed"), None);
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn the_dialog_lists_every_permission_and_service_in_plain_words() {
    let text = "[Desktop Entry]\nX-Lunox-Plugin=true\nExec=x\nX-Lunox-Permissions=network;read:/srv/photos;\nX-Lunox-Services=apps;\n";
    let Ok(Parsed::Plugin(descriptor)) = parse("weather", Path::new("/p/weather"), text) else {
        panic!("weather should parse");
    };
    assert_eq!(requests(&descriptor), ["use the network", "read /srv/photos", "start apps"]);
}
