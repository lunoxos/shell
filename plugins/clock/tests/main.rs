use super::Format;
use lunox_plugin::glib::Variant;

#[test]
fn the_pattern_follows_the_toggles_unless_a_custom_format_is_set() {
    let mut format = Format::default();
    assert_eq!(format.pattern(), "%a %d %b  %H:%M");
    let parse = |text: &str| Variant::parse(None, text).unwrap();
    assert!(format.apply("show-seconds", &parse("true")));
    assert_eq!(format.pattern(), "%a %d %b  %H:%M:%S");
    assert!(format.apply("use-24h", &parse("false")));
    assert!(format.apply("show-date", &parse("false")));
    assert_eq!(format.pattern(), "%I:%M:%S %p");
    assert!(format.apply("format", &parse("'%H'")));
    assert_eq!(format.pattern(), "%H");
    assert!(!format.apply("first-day-of-week", &parse("'monday'")));
    assert!(format.apply("format", &parse("''")));
    assert!(format.apply("show-date", &parse("true")));
    assert!(format.apply("vertical", &parse("true")));
    assert_eq!(format.pattern(), "%a %d %b\n%I:%M:%S %p");
}
