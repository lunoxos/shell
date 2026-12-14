use super::{OsdKind, OsdLevel, osd_fill, osd_icon, parse_osd};

fn level(kind: OsdKind, percent: u32, muted: bool) -> OsdLevel {
    OsdLevel { kind, percent, muted }
}

#[test]
fn the_compositor_line_is_read_back_into_a_level() {
    assert_eq!(parse_osd("volume 45 1"), Some(level(OsdKind::Volume, 45, true)));
    assert_eq!(parse_osd("brightness 80 0"), Some(level(OsdKind::Brightness, 80, false)));
    assert_eq!(parse_osd("bass 3 0"), None);
    assert_eq!(parse_osd("volume loud 0"), None);
}

#[test]
fn icons_follow_gnomes_volume_steps() {
    assert_eq!(osd_icon(level(OsdKind::Volume, 0, false)), "audio-volume-muted-symbolic");
    assert_eq!(osd_icon(level(OsdKind::Volume, 80, true)), "audio-volume-muted-symbolic");
    assert_eq!(osd_icon(level(OsdKind::Volume, 20, false)), "audio-volume-low-symbolic");
    assert_eq!(osd_icon(level(OsdKind::Volume, 50, false)), "audio-volume-medium-symbolic");
    assert_eq!(osd_icon(level(OsdKind::Volume, 90, false)), "audio-volume-high-symbolic");
    assert_eq!(osd_icon(level(OsdKind::Microphone, 90, true)), "microphone-sensitivity-muted-symbolic");
}

#[test]
fn a_muted_or_overdriven_level_fills_the_bar_sensibly() {
    assert_eq!(osd_fill(level(OsdKind::Volume, 60, true)), 0.0);
    assert_eq!(osd_fill(level(OsdKind::Volume, 150, false)), 1.0);
    assert_eq!(osd_fill(level(OsdKind::Brightness, 50, false)), 0.5);
}
