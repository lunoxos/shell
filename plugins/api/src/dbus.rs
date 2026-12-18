pub use gio;

use gio::prelude::*;
use glib::{Variant, VariantDict, variant::FromVariant};

pub fn bus(system: bool) -> Option<gio::DBusConnection> {
    let bus_type = if system { gio::BusType::System } else { gio::BusType::Session };
    gio::bus_get_sync(bus_type, None::<&gio::Cancellable>)
        .inspect_err(|error| eprintln!("no {} bus: {error}", if system { "system" } else { "session" }))
        .ok()
}

pub fn call(
    connection: &gio::DBusConnection,
    name: &str,
    path: &str,
    interface: &str,
    method: &str,
    arguments: Option<&Variant>,
) -> Result<Variant, String> {
    connection
        .call_sync(
            Some(name),
            path,
            interface,
            method,
            arguments,
            None,
            gio::DBusCallFlags::NONE,
            3000,
            None::<&gio::Cancellable>,
        )
        .map_err(|error| format!("{name} {method}: {error}"))
}

pub fn properties(connection: &gio::DBusConnection, name: &str, path: &str, interface: &str) -> Option<VariantDict> {
    let reply = call(connection, name, path, "org.freedesktop.DBus.Properties", "GetAll", Some(&(interface,).to_variant())).ok()?;
    Some(VariantDict::new(Some(&reply.child_value(0))))
}

pub fn set_property(
    connection: &gio::DBusConnection,
    name: &str,
    path: &str,
    interface: &str,
    property: &str,
    value: Variant,
) -> Result<(), String> {
    let arguments = (interface, property, value).to_variant();
    call(connection, name, path, "org.freedesktop.DBus.Properties", "Set", Some(&arguments)).map(|_| ())
}

pub fn value<T: FromVariant>(dict: &VariantDict, key: &str) -> Option<T> {
    dict.lookup_value(key, None)?.get()
}
