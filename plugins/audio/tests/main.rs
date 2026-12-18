use super::{Playing, fraction, parse_volume, pick, volume_icon};

#[test]
fn wpctl_output_gives_a_percentage_and_the_mute_state() {
    assert_eq!(parse_volume("Volume: 0.40\n"), Some((40.0, false)));
    assert_eq!(parse_volume("Volume: 1.00 [MUTED]\n"), Some((100.0, true)));
    assert_eq!(parse_volume("nothing"), None);
}

#[test]
fn the_icon_follows_the_level_and_mute() {
    assert_eq!(volume_icon(80.0, true), "audio-volume-muted-symbolic");
    assert_eq!(volume_icon(0.0, false), "audio-volume-muted-symbolic");
    assert_eq!(volume_icon(20.0, false), "audio-volume-low-symbolic");
    assert_eq!(volume_icon(50.0, false), "audio-volume-medium-symbolic");
    assert_eq!(volume_icon(90.0, false), "audio-volume-high-symbolic");
}

#[test]
fn progress_stays_between_zero_and_one() {
    assert_eq!(fraction(30, 120), 0.25);
    assert_eq!(fraction(30, 0), 0.0);
    assert_eq!(fraction(200, 100), 1.0);
}

#[test]
fn a_playing_player_wins_over_a_paused_one() {
    let paused = Playing { name: "a".into(), ..Playing::default() };
    let playing = Playing { name: "b".into(), playing: true, ..Playing::default() };
    assert_eq!(pick(&[paused.clone(), playing]).map(|player| player.name.as_str()), Some("b"));
    assert_eq!(pick(&[paused]).map(|player| player.name.as_str()), Some("a"));
    assert_eq!(pick(&[]), None);
}
