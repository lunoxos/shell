use gtk4::{
    Builder, BuilderRustScope, Widget, gdk, gdk_pixbuf, gio,
    glib::{
        self, EnumClass, EnumValue, ParamFlags, Type, Value, gobject_ffi,
        subclass::signal::SignalId, translate::ToGlibPtr,
    },
    prelude::*,
};
use gtk4_layer_shell::{Edge, LayerShell};
use std::collections::BTreeMap;

pub type Objects = BTreeMap<String, glib::Object>;

pub fn builder() -> Builder {
    let builder = Builder::new();
    builder.set_scope(Some(&BuilderRustScope::new()));
    builder
}

pub fn build(xml: &str) -> Result<Objects, String> {
    let builder = builder();
    builder.add_from_string(xml).map_err(|error| error.to_string())?;
    Ok(named_objects(&builder, xml, None))
}

pub fn build_copy(xml: &str, template: &str, number: u32) -> Result<(Widget, Objects), String> {
    let builder = builder();
    builder
        .add_objects_from_string(xml, &[template])
        .map_err(|error| error.to_string())?;
    let copy = builder
        .object::<Widget>(template)
        .ok_or_else(|| format!("{template} is not a widget"))?;
    Ok((copy, named_objects(&builder, xml, Some(number))))
}

pub fn object_ids(xml: &str) -> Vec<String> {
    xml.split("<object")
        .skip(1)
        .filter_map(|tag| {
            let tag = &tag[..tag.find('>')?];
            let start = tag.find(" id=\"")? + 5;
            let length = tag[start..].find('"')?;
            Some(tag[start..start + length].to_string())
        })
        .collect()
}

fn named_objects(builder: &Builder, xml: &str, number: Option<u32>) -> Objects {
    object_ids(xml)
        .into_iter()
        .filter_map(|id| {
            let object = builder.object::<glib::Object>(id.as_str())?;
            let key = match number {
                Some(number) => format!("{id}#{number}"),
                None => id,
            };
            Some((key, object))
        })
        .collect()
}

fn load_image(path: &str) -> Result<gdk::Texture, String> {
    match gdk_pixbuf::Pixbuf::from_file(path) {
        Ok(pixbuf) => Ok(gdk::Texture::for_pixbuf(&pixbuf.apply_embedded_orientation().unwrap_or(pixbuf))),
        Err(_) => gdk::Texture::from_filename(path).map_err(|error| format!("{path}: {error}")),
    }
}

pub fn value_from_text(value_type: Type, text: &str) -> Result<Value, String> {
    let parsed = |what: &str| format!("{text:?} is not {what}");
    let value = if value_type == Type::STRING {
        text.to_value()
    } else if value_type == Type::BOOL {
        match text {
            "true" | "1" => true.to_value(),
            "false" | "0" => false.to_value(),
            _ => return Err(parsed("true or false")),
        }
    } else if value_type == Type::I32 {
        text.parse::<i32>().map_err(|_| parsed("a whole number"))?.to_value()
    } else if value_type == Type::U32 {
        text.parse::<u32>().map_err(|_| parsed("a positive whole number"))?.to_value()
    } else if value_type == Type::I64 {
        text.parse::<i64>().map_err(|_| parsed("a whole number"))?.to_value()
    } else if value_type == Type::U64 {
        text.parse::<u64>().map_err(|_| parsed("a positive whole number"))?.to_value()
    } else if value_type == Type::F64 {
        text.parse::<f64>().map_err(|_| parsed("a number"))?.to_value()
    } else if value_type == Type::F32 {
        text.parse::<f32>().map_err(|_| parsed("a number"))?.to_value()
    } else if value_type.is_a(Type::ENUM) {
        let class = EnumClass::with_type(value_type).ok_or_else(|| parsed("a known value"))?;
        class
            .to_value_by_nick(text)
            .or_else(|| class.to_value_by_name(text))
            .ok_or_else(|| parsed(&format!("a {value_type} value")))?
    } else if value_type == gdk::Paintable::static_type() {
        if text.is_empty() {
            None::<gdk::Paintable>.to_value()
        } else if let Some(path) = text.strip_prefix("tile:") {
            super::tiled::Tiled::new(load_image(path)?).upcast::<gdk::Paintable>().to_value()
        } else {
            load_image(text)?.upcast::<gdk::Paintable>().to_value()
        }
    } else if value_type == gio::File::static_type() {
        if text.is_empty() {
            None::<gio::File>.to_value()
        } else if text.contains("://") {
            gio::File::for_uri(text).to_value()
        } else {
            gio::File::for_path(text).to_value()
        }
    } else if value_type == gio::Icon::static_type() {
        if text.is_empty() {
            None::<gio::Icon>.to_value()
        } else {
            gio::Icon::for_string(text).map_err(|error| error.to_string())?.to_value()
        }
    } else {
        return Err(format!("properties of type {value_type} cannot be set"));
    };
    Ok(value)
}

pub fn value_to_text(value: &Value) -> String {
    if let Ok(text) = value.get::<Option<String>>() {
        return text.unwrap_or_default();
    }
    if let Ok(flag) = value.get::<bool>() {
        return flag.to_string();
    }
    if let Ok(number) = value.get::<i32>() {
        return number.to_string();
    }
    if let Ok(number) = value.get::<u32>() {
        return number.to_string();
    }
    if let Ok(number) = value.get::<i64>() {
        return number.to_string();
    }
    if let Ok(number) = value.get::<u64>() {
        return number.to_string();
    }
    if let Ok(number) = value.get::<f64>() {
        return number.to_string();
    }
    if let Ok(number) = value.get::<f32>() {
        return number.to_string();
    }
    if let Some((_, enum_value)) = EnumValue::from_value(value) {
        return enum_value.nick().to_string();
    }
    String::new()
}

pub fn parse_anchor(text: &str) -> Result<[bool; 4], String> {
    let mut anchors = [false; 4];
    for edge in text.split([';', ',']).map(str::trim).filter(|edge| !edge.is_empty()) {
        let index = ["top", "bottom", "left", "right"]
            .iter()
            .position(|known| *known == edge)
            .ok_or_else(|| format!("{edge:?} is not top, bottom, left or right"))?;
        anchors[index] = true;
    }
    Ok(anchors)
}

fn set_layer_anchor(object: &glib::Object, text: &str) -> Result<(), String> {
    let window = object
        .downcast_ref::<gtk4::Window>()
        .filter(|window| window.is_layer_window())
        .ok_or_else(|| format!("{} is not a layer-shell window", object.type_()))?;
    let anchors = parse_anchor(text)?;
    for (edge, anchored) in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right].into_iter().zip(anchors) {
        window.set_anchor(edge, anchored);
    }
    Ok(())
}

pub fn set_property(object: &glib::Object, name: &str, text: &str) -> Result<(), String> {
    if name == "layer-anchor" {
        return set_layer_anchor(object, text);
    }
    let pspec = object
        .find_property(name)
        .ok_or_else(|| format!("{} has no property {name}", object.type_()))?;
    let flags = pspec.flags();
    if !flags.contains(ParamFlags::WRITABLE) || flags.contains(ParamFlags::CONSTRUCT_ONLY) {
        return Err(format!("{name} of {} cannot be changed", object.type_()));
    }
    let value = value_from_text(pspec.value_type(), text)?;
    unsafe {
        gobject_ffi::g_object_set_property(
            object.to_glib_none().0,
            pspec.name().as_ptr() as *const _,
            value.to_glib_none().0,
        );
    }
    Ok(())
}

pub fn readable_property(object: &glib::Object, name: &str) -> Result<(), String> {
    let pspec = object
        .find_property(name)
        .ok_or_else(|| format!("{} has no property {name}", object.type_()))?;
    if !pspec.flags().contains(ParamFlags::READABLE) {
        return Err(format!("{name} of {} cannot be read", object.type_()));
    }
    Ok(())
}

pub fn connect_signal(
    object: &glib::Object,
    signal: &str,
    callback: impl Fn() + 'static,
) -> Result<glib::SignalHandlerId, String> {
    let (id, detail) = SignalId::parse_name(signal, object.type_(), false)
        .ok_or_else(|| format!("{} has no signal {signal}", object.type_()))?;
    if id.query().return_type().type_() != Type::UNIT {
        return Err(format!("{signal} expects an answer, so it cannot be listened to"));
    }
    Ok(object.connect_local_id(id, detail, false, move |_| {
        callback();
        None
    }))
}

#[cfg(test)]
#[path = "../../tests/unit/widgets.rs"]
mod tests;
