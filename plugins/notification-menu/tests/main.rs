use super::icon_property;

#[test]
fn a_path_is_loaded_as_a_file_and_anything_else_as_an_icon_name() {
    assert_eq!(icon_property("/run/user/1000/a.png"), "file");
    assert_eq!(icon_property("mail-unread"), "icon-name");
}
