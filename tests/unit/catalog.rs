use super::{Descriptor, Edge, ExclusiveZone, Keyboard, Layer, Parsed, Permission, Slot, children_of, discover, parse, parse_permission, place, split_entry};
use std::path::{Path, PathBuf};

fn plugin(id: &str, text: &str) -> Descriptor {
    match parse(id, Path::new("/plugins").join(id).as_path(), text) {
        Ok(Parsed::Plugin(descriptor)) => descriptor,
        other => panic!("{id} did not parse as a plugin: {other:?}"),
    }
}

#[test]
fn a_slot_plugin_names_its_parent_widget_binary_and_layout() {
    let clock = plugin(
        "clock",
        "[Desktop Entry]\nType=Application\nName=Clock\nComment=Shows the time\nIcon=clock\nExec=lunox-clock --twelve-hour\nX-Lunox-Plugin=true\nX-Lunox-Ui=clock.ui\nX-Lunox-Slot=panel:right\nX-Lunox-Order=30\n",
    );
    assert_eq!(clock.name, "Clock");
    assert_eq!(clock.description, "Shows the time");
    assert_eq!(clock.icon, "clock");
    assert_eq!(
        clock.exec,
        Some(vec!["/plugins/clock/lunox-clock".into(), "--twelve-hour".into()])
    );
    assert_eq!(clock.ui, Some(PathBuf::from("/plugins/clock/clock.ui")));
    assert_eq!(clock.slot, Some(Slot { plugin: "panel".into(), widget: "right".into() }));
    assert_eq!(clock.order, 30);
    assert!(clock.windows.is_empty());
}

#[test]
fn an_absolute_exec_is_kept_as_it_is() {
    let clock = plugin(
        "clock",
        "[Desktop Entry]\nExec=/usr/libexec/lunox/plugins/lunox-clock\nX-Lunox-Plugin=true\nX-Lunox-Ui=clock.ui\nX-Lunox-Slot=panel:right\n",
    );
    assert_eq!(clock.exec, Some(vec!["/usr/libexec/lunox/plugins/lunox-clock".into()]));
}

#[test]
fn a_top_level_plugin_describes_each_of_its_windows() {
    let wallpaper = plugin(
        "wallpaper",
        "[Desktop Entry]\nX-Lunox-Plugin=true\nX-Lunox-Ui=wallpaper.ui\n\n[X-Lunox Window root]\nLayer=background\nAnchor=top;bottom;left;right\nExclusiveZone=-1\nMonitors=all\nKeyboard=on-demand\n\n[X-Lunox Window osd]\nLayer=overlay\nAnchor=bottom\nMarginBottom=96\nExclusiveZone=auto\nShow=false\nNamespace=lushell-osd\n",
    );
    assert!(wallpaper.per_monitor());
    let root = &wallpaper.windows[0];
    assert_eq!(root.id, "root");
    assert_eq!(root.layer, Layer::Background);
    assert_eq!(root.anchors, [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right]);
    assert_eq!(root.exclusive_zone, ExclusiveZone::Fixed(-1));
    assert_eq!(root.keyboard, Keyboard::OnDemand);
    assert_eq!(root.namespace, "lunox-wallpaper-root");
    assert!(root.show);
    let osd = &wallpaper.windows[1];
    assert_eq!(osd.layer, Layer::Overlay);
    assert_eq!(osd.margins, [(Edge::Bottom, 96)]);
    assert_eq!(osd.exclusive_zone, ExclusiveZone::Auto);
    assert_eq!(osd.keyboard, Keyboard::None);
    assert_eq!(osd.namespace, "lushell-osd");
    assert!(!osd.show);
}

#[test]
fn broken_plugins_are_refused_with_a_reason() {
    let refused = |text: &str| parse("broken", Path::new("/plugins/broken"), text).is_err();
    assert!(refused("[Desktop Entry]\nName=No marker\nX-Lunox-Ui=a.ui\n"));
    assert!(refused("[Desktop Entry]\nX-Lunox-Plugin=true\n"));
    assert!(refused("[Desktop Entry]\nX-Lunox-Plugin=true\nX-Lunox-Slot=panel:left\n"));
    assert!(refused("[Desktop Entry]\nX-Lunox-Plugin=true\nX-Lunox-Ui=a.ui\nX-Lunox-Slot=panel\n"));
    assert!(refused("[Desktop Entry]\nX-Lunox-Plugin=true\nX-Lunox-Ui=a.ui\nX-Lunox-Slot=broken:left\n"));
    assert!(refused(
        "[Desktop Entry]\nX-Lunox-Plugin=true\nX-Lunox-Ui=a.ui\nX-Lunox-Slot=panel:left\n\n[X-Lunox Window root]\n"
    ));
    assert!(refused("[Desktop Entry]\nX-Lunox-Plugin=true\nX-Lunox-Ui=a.ui\n\n[X-Lunox Window root]\nLayer=sky\n"));
    assert!(refused("[Desktop Entry]\nX-Lunox-Plugin=true\nX-Lunox-Ui=a.ui\n\n[X-Lunox Window root]\nAnchor=up\n"));
}

#[test]
fn a_hidden_entry_turns_a_plugin_off() {
    let parsed = parse("clock", Path::new("/plugins/clock"), "[Desktop Entry]\nHidden=true\n").unwrap();
    assert!(matches!(parsed, Parsed::Hidden));
}

#[test]
fn children_of_a_slot_are_ordered_by_their_order_then_their_id() {
    let child = |id: &str, order: i32| {
        plugin(
            id,
            &format!("[Desktop Entry]\nX-Lunox-Plugin=true\nX-Lunox-Ui=a.ui\nX-Lunox-Slot=panel:left\nX-Lunox-Order={order}\n"),
        )
    };
    let plugins = vec![child("workspaces", 20), child("menu", 10), child("apps", 20)];
    assert_eq!(children_of(&plugins, "panel"), [1, 2, 0]);
    assert!(children_of(&plugins, "wallpaper").is_empty());
}

#[test]
fn a_users_plugin_hides_the_system_one_with_the_same_id() {
    let root = std::env::temp_dir().join(format!("lunox-catalog-{}", std::process::id()));
    let user = root.join("user");
    let system = root.join("system");
    let write = |dir: &Path, id: &str, text: &str| {
        std::fs::create_dir_all(dir.join(id)).unwrap();
        std::fs::write(dir.join(id).join(format!("{id}.desktop")), text).unwrap();
    };
    write(&user, "clock", "[Desktop Entry]\nHidden=true\n");
    write(&system, "clock", "[Desktop Entry]\nX-Lunox-Plugin=true\nExec=clock\n");
    write(&system, "panel", "[Desktop Entry]\nX-Lunox-Plugin=true\nExec=panel\n");
    write(&system, "broken", "[Desktop Entry]\nName=Broken\n");

    let (plugins, errors) = discover(&[user, system]);
    std::fs::remove_dir_all(&root).unwrap();

    let ids: Vec<&str> = plugins.iter().map(|plugin| plugin.id.as_str()).collect();
    assert_eq!(ids, ["panel"]);
    assert_eq!(errors.len(), 1);
}

#[test]
fn permissions_name_exactly_what_a_plugin_may_reach() {
    let home = Path::new("/home/test");
    assert_eq!(parse_permission("network", home), Ok(Permission::Network));
    assert_eq!(parse_permission("switcher", home), Ok(Permission::Switcher));
    assert_eq!(parse_permission("wayland:workspaces", home), Ok(Permission::Wayland("workspaces".into())));
    assert_eq!(parse_permission("read:~/Pictures", home), Ok(Permission::Read("/home/test/Pictures".into())));
    assert_eq!(parse_permission("read:/usr/share/backgrounds", home), Ok(Permission::Read("/usr/share/backgrounds".into())));
    assert_eq!(parse_permission("pipewire", home), Ok(Permission::PipeWire));
    assert_eq!(
        parse_permission("dbus-system:org.freedesktop.NetworkManager", home),
        Ok(Permission::Bus { system: true, name: "org.freedesktop.NetworkManager".into() })
    );
    assert_eq!(
        parse_permission("dbus-session:org.mpris.MediaPlayer2.*", home),
        Ok(Permission::Bus { system: false, name: "org.mpris.MediaPlayer2.*".into() })
    );
    for refused in [
        "read:Pictures",
        "read:~/../.ssh",
        "wayland:",
        "wayland:Work,spaces",
        "root",
        "network:all",
        "dbus-session:*",
        "dbus-system:org",
        "dbus-system:org..x",
        "dbus-session:org.a b",
    ] {
        assert!(parse_permission(refused, home).is_err(), "{refused} should be refused");
    }
}

#[test]
fn a_plugin_with_an_unknown_permission_is_refused_and_settings_default_to_its_id() {
    let refused = parse("x", Path::new("/plugins/x"), "[Desktop Entry]\nX-Lunox-Plugin=true\nExec=x\nX-Lunox-Permissions=everything;\n");
    assert!(refused.is_err());
    let clock = plugin("clock", "[Desktop Entry]\nX-Lunox-Plugin=true\nExec=x\nX-Lunox-Permissions=network;\n");
    assert_eq!(clock.permissions, [Permission::Network]);
    assert_eq!(clock.settings, "org.lunox.plugins.clock");
}

fn applet(id: &str, slot: &str) -> Descriptor {
    plugin(id, &format!("[Desktop Entry]\nX-Lunox-Plugin=true\nX-Lunox-Ui={id}.ui\nX-Lunox-Slot={slot}\n"))
}

#[test]
fn a_layout_entry_is_a_plugin_id_with_an_optional_instance_name() {
    assert_eq!(split_entry("clock"), Some(("clock", None)));
    assert_eq!(split_entry("separator:2"), Some(("separator", Some("2"))));
    assert_eq!(split_entry("separator:"), None);
    assert_eq!(split_entry("a/b"), None);
}

#[test]
fn a_parent_layout_places_each_listed_instance_in_its_area_and_order() {
    let layouts = std::collections::BTreeMap::from([(
        "panel".to_string(),
        vec![
            ("left".to_string(), vec!["separator:1".to_string()]),
            ("right".to_string(), vec!["clock".to_string(), "separator:2".to_string(), "separator:1".to_string()]),
        ],
    )]);
    let placed = place(
        vec![
            applet("clock", "panel:right"),
            applet("separator", "panel:right"),
            applet("weather", "panel:right"),
            applet("icons", "wallpaper:desktop"),
        ],
        &layouts,
    );
    let ids: Vec<&str> = placed.iter().map(|descriptor| descriptor.id.as_str()).collect();
    assert_eq!(ids, ["clock", "separator:1", "separator:2", "icons"]);
    assert_eq!(placed[1].slot, Some(Slot { plugin: "panel".into(), widget: "left".into() }));
    assert_eq!(placed[2].order, 1);
    assert_eq!(placed[2].base_id(), "separator");
    assert_eq!(placed[2].settings_path(), "/org/lunox/plugins/separator/2/");
    assert_eq!(placed[0].settings_path(), "/org/lunox/plugins/clock/");
}
