use super::{SourceKind, parse_source};

#[test]
fn portal_lines_become_readable_names_and_keep_the_exact_line() {
    let screen = parse_source("Monitor: Virtual-1 Red Hat, Inc. QEMU Monitor").unwrap();
    assert_eq!(screen.kind, SourceKind::Screen);
    assert_eq!(screen.name, "Red Hat, Inc. QEMU Monitor (Virtual-1)");
    assert_eq!(screen.line, "Monitor: Virtual-1 Red Hat, Inc. QEMU Monitor");

    let bare = parse_source("Monitor: DP-1 ").unwrap();
    assert_eq!(bare.name, "DP-1");

    let window = parse_source("Window: Home (vjFc9ykhH5HyZesx6pvCdbnyH73pkq0l)").unwrap();
    assert_eq!(window.kind, SourceKind::Window);
    assert_eq!(window.name, "Home");

    let nested = parse_source("Window: Notes (draft) (abc)").unwrap();
    assert_eq!(nested.name, "Notes (draft)");

    assert!(parse_source("Something else").is_none());
}
