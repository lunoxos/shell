use super::{describe, enabled, flag, parse_rules, short_name};

const RULES: &str = r#"
<layoutList>
    <layout>
      <configItem>
        <name>us</name>
        <shortDescription>en</shortDescription>
        <description>English (US)</description>
        <countryList>
          <iso3166Id>US</iso3166Id>
        </countryList>
      </configItem>
      <variantList>
        <variant>
          <configItem>
            <name>intl</name>
            <description>English (US, intl., with dead keys)</description>
          </configItem>
        </variant>
      </variantList>
    </layout>
    <layout>
      <configItem>
        <name>gr</name>
        <shortDescription>el</shortDescription>
        <description>Greek</description>
        <countryList>
          <iso3166Id>GR</iso3166Id>
        </countryList>
      </configItem>
      <variantList>
        <variant>
          <configItem>
            <name>polytonic</name>
            <description>Greek (polytonic) &amp; more</description>
          </configItem>
        </variant>
      </variantList>
    </layout>
</layoutList>
"#;

#[test]
fn layouts_and_variants_are_read_from_the_xkb_rules() {
    let rules = parse_rules(RULES);
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].name, "us");
    assert_eq!(rules[0].country.as_deref(), Some("US"));
    assert_eq!(rules[1].variants[0].description, "Greek (polytonic) & more");
}

#[test]
fn each_enabled_layout_gets_its_variant_and_none_means_us() {
    assert_eq!(
        enabled("us,gr", ",polytonic"),
        [("us".to_string(), String::new()), ("gr".to_string(), "polytonic".to_string())]
    );
    assert_eq!(enabled("", ""), [("us".to_string(), String::new())]);
}

#[test]
fn a_variant_has_its_own_name_and_the_layout_flag() {
    let rules = parse_rules(RULES);
    assert_eq!(describe(&rules, "gr", "polytonic"), ("Greek (polytonic) & more".to_string(), Some("GR".to_string())));
    assert_eq!(describe(&rules, "us", ""), ("English (US)".to_string(), Some("US".to_string())));
    assert_eq!(describe(&rules, "xx", ""), ("xx".to_string(), None));
}

#[test]
fn country_codes_become_flag_emoji() {
    assert_eq!(flag("GR").as_deref(), Some("🇬🇷"));
    assert_eq!(flag("us").as_deref(), Some("🇺🇸"));
    assert_eq!(flag("USA"), None);
}

#[test]
fn the_panel_shows_the_short_name_of_the_layout() {
    let rules = parse_rules(RULES);
    assert_eq!(short_name(&rules, "gr", "polytonic"), "el");
    assert_eq!(short_name(&rules, "us", ""), "en");
    assert_eq!(short_name(&rules, "xx", ""), "xx");
}
