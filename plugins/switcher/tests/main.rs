use super::{Line, SwitcherItem, badge, parse_line};
use crate::osd::{OsdKind, OsdLevel};

fn item(minimized: bool, app_id: &str, title: &str) -> SwitcherItem {
    SwitcherItem { minimized, app_id: app_id.into(), title: title.into() }
}

#[test]
fn the_compositor_lines_are_read_into_switcher_steps() {
    assert_eq!(parse_line("SHOW 2\n"), Some(Line::Show(2)));
    assert_eq!(
        parse_line("ITEM 1\torg.gnome.Nautilus\tHome\n"),
        Some(Line::Item(item(true, "org.gnome.Nautilus", "Home")))
    );
    assert_eq!(parse_line("END\n"), Some(Line::End));
    assert_eq!(parse_line("HIDE\r\n"), Some(Line::Hide));
    assert_eq!(
        parse_line("OSD volume 40 0\n"),
        Some(Line::Osd(OsdLevel { kind: OsdKind::Volume, percent: 40, muted: false }))
    );
    assert_eq!(parse_line("WAT\n"), None);
}

#[test]
fn the_badge_says_minimized_or_names_an_app_whose_title_differs() {
    assert_eq!(badge(&item(true, "files", "Home")).as_deref(), Some("Minimized"));
    assert_eq!(badge(&item(false, "files", "Home")).as_deref(), Some("files"));
    assert_eq!(badge(&item(false, "files", "")), None);
    assert_eq!(badge(&item(false, "", "Home")), None);
}
