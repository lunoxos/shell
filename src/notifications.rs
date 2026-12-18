use crate::plugin_protocol::Event;
use gtk4::{gio, glib, prelude::*};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const ERROR_FAILED: &str = "org.freedesktop.DBus.Error.Failed";
const DEFAULT_TIMEOUT_MS: u32 = 5000;
const CRITICAL: u8 = 2;
pub const EXPIRED: u32 = 1;
pub const DISMISSED: u32 = 2;
pub const CLOSED_BY_CALL: u32 = 3;
const INTERFACE_XML: &str = r#"<node>
  <interface name="org.freedesktop.Notifications">
    <method name="Notify">
      <arg type="s" name="app_name" direction="in"/>
      <arg type="u" name="replaces_id" direction="in"/>
      <arg type="s" name="app_icon" direction="in"/>
      <arg type="s" name="summary" direction="in"/>
      <arg type="s" name="body" direction="in"/>
      <arg type="as" name="actions" direction="in"/>
      <arg type="a{sv}" name="hints" direction="in"/>
      <arg type="i" name="expire_timeout" direction="in"/>
      <arg type="u" name="id" direction="out"/>
    </method>
    <method name="CloseNotification">
      <arg type="u" name="id" direction="in"/>
    </method>
    <method name="GetCapabilities">
      <arg type="as" name="capabilities" direction="out"/>
    </method>
    <method name="GetServerInformation">
      <arg type="s" name="name" direction="out"/>
      <arg type="s" name="vendor" direction="out"/>
      <arg type="s" name="version" direction="out"/>
      <arg type="s" name="spec_version" direction="out"/>
    </method>
    <signal name="NotificationClosed">
      <arg type="u" name="id"/>
      <arg type="u" name="reason"/>
    </signal>
    <signal name="ActionInvoked">
      <arg type="u" name="id"/>
      <arg type="s" name="action_key"/>
    </signal>
  </interface>
</node>"#;

type NotifyArguments = (String, u32, String, String, String, Vec<String>, HashMap<String, glib::Variant>, i32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub id: u32,
    pub icon: String,
    pub summary: String,
    pub body: String,
    pub expired: bool,
}

impl Notification {
    fn event(&self) -> Event {
        Event::Notification {
            id: self.id,
            icon: self.icon.clone(),
            summary: self.summary.clone(),
            body: self.body.clone(),
            expired: self.expired,
        }
    }
}

pub struct Notifications {
    connection: Option<gio::DBusConnection>,
    shown: Vec<Notification>,
    timers: HashMap<u32, glib::SourceId>,
    next_id: u32,
    report: Box<dyn Fn(Event)>,
}

pub type SharedNotifications = Rc<RefCell<Notifications>>;

pub fn timeout_ms(expire_timeout: i32, urgency: u8) -> Option<u32> {
    match expire_timeout {
        0 => None,
        timeout if timeout > 0 => Some(timeout as u32),
        _ if urgency == CRITICAL => None,
        _ => Some(DEFAULT_TIMEOUT_MS),
    }
}

pub fn icon(app_icon: &str, image_path: Option<&str>) -> String {
    let chosen = image_path.filter(|path| !path.is_empty()).unwrap_or(app_icon);
    if chosen.starts_with("file://") {
        return glib::filename_from_uri(chosen)
            .map(|(path, _)| path.to_string_lossy().into_owned())
            .unwrap_or_default();
    }
    chosen.to_string()
}

impl Notifications {
    pub fn snapshot(&self) -> Vec<Event> {
        self.shown.iter().map(Notification::event).collect()
    }

    fn take_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).unwrap_or(1);
        id
    }
}

pub fn start(report: impl Fn(Event) + 'static) -> SharedNotifications {
    let shared = Rc::new(RefCell::new(Notifications {
        connection: None,
        shown: Vec::new(),
        timers: HashMap::new(),
        next_id: 1,
        report: Box::new(report),
    }));
    let weak = Rc::downgrade(&shared);
    gio::bus_own_name(
        gio::BusType::Session,
        NAME,
        gio::BusNameOwnerFlags::REPLACE,
        move |connection, _| {
            if let Some(shared) = weak.upgrade() {
                publish(&shared, connection);
            }
        },
        |_, _| eprintln!("lushell: showing notifications"),
        |_, _| eprintln!("lushell: another program owns {NAME}, so lushell shows no notifications"),
    );
    shared
}

fn publish(shared: &SharedNotifications, connection: gio::DBusConnection) {
    let Some(interface) = gio::DBusNodeInfo::for_xml(INTERFACE_XML)
        .ok()
        .and_then(|node| node.lookup_interface(NAME))
    else {
        eprintln!("lushell: the notification interface does not parse");
        return;
    };
    let weak = Rc::downgrade(shared);
    let registered = connection
        .register_object(PATH, &interface)
        .method_call(move |_, _, _, _, method, parameters, invocation| match weak.upgrade() {
            Some(shared) => handle_call(&shared, method, &parameters, invocation),
            None => invocation.return_dbus_error(ERROR_FAILED, "The shell is stopping"),
        })
        .build();
    match registered {
        Ok(_) => shared.borrow_mut().connection = Some(connection),
        Err(error) => eprintln!("lushell: cannot publish notifications: {error}"),
    }
}

fn handle_call(shared: &SharedNotifications, method: &str, parameters: &glib::Variant, invocation: gio::DBusMethodInvocation) {
    match method {
        "Notify" => {
            let Some((_, replaces, app_icon, summary, body, _, hints, expire_timeout)) = parameters.get::<NotifyArguments>()
            else {
                invocation.return_dbus_error(ERROR_FAILED, "Malformed notification");
                return;
            };
            let urgency = hints.get("urgency").and_then(|value| value.get::<u8>()).unwrap_or(1);
            let image_path = ["image-path", "image_path"]
                .iter()
                .find_map(|key| hints.get(*key).and_then(|value| value.get::<String>()));
            let notification = Notification { id: 0, icon: icon(&app_icon, image_path.as_deref()), summary, body, expired: false };
            let id = notify(shared, replaces, notification, timeout_ms(expire_timeout, urgency));
            invocation.return_value(Some(&(id,).to_variant()));
        }
        "CloseNotification" => {
            if let Some((id,)) = parameters.get::<(u32,)>() {
                close(shared, id, CLOSED_BY_CALL);
            }
            invocation.return_value(None);
        }
        "GetCapabilities" => invocation.return_value(Some(&(vec!["body"],).to_variant())),
        "GetServerInformation" => {
            invocation.return_value(Some(&("Lushell", "Lunox", env!("CARGO_PKG_VERSION"), "1.2").to_variant()))
        }
        _ => invocation.return_dbus_error(ERROR_FAILED, "Unknown method"),
    }
}

fn notify(shared: &SharedNotifications, replaces: u32, mut notification: Notification, timeout: Option<u32>) -> u32 {
    let mut this = shared.borrow_mut();
    let id = if replaces != 0 && this.shown.iter().any(|shown| shown.id == replaces) {
        replaces
    } else {
        this.take_id()
    };
    notification.id = id;
    if let Some(timer) = this.timers.remove(&id) {
        timer.remove();
    }
    (this.report)(notification.event());
    match this.shown.iter().position(|shown| shown.id == id) {
        Some(position) => this.shown[position] = notification,
        None => this.shown.push(notification),
    }
    if let Some(timeout) = timeout {
        let weak = Rc::downgrade(shared);
        let timer = glib::timeout_add_local_once(Duration::from_millis(timeout.into()), move || {
            if let Some(shared) = weak.upgrade() {
                shared.borrow_mut().timers.remove(&id);
                expire(&shared, id);
            }
        });
        this.timers.insert(id, timer);
    }
    id
}

fn expire(shared: &SharedNotifications, id: u32) {
    let mut this = shared.borrow_mut();
    let Some(shown) = this.shown.iter_mut().find(|shown| shown.id == id) else {
        return;
    };
    shown.expired = true;
    (this.report)(Event::NotificationExpired { id });
    this.emit_closed(id, EXPIRED);
}

pub fn clear(shared: &SharedNotifications) {
    let ids: Vec<u32> = shared.borrow().shown.iter().map(|shown| shown.id).collect();
    for id in ids {
        close(shared, id, DISMISSED);
    }
}

pub fn close(shared: &SharedNotifications, id: u32, reason: u32) {
    let mut this = shared.borrow_mut();
    let Some(position) = this.shown.iter().position(|shown| shown.id == id) else {
        return;
    };
    if let Some(timer) = this.timers.remove(&id) {
        timer.remove();
    }
    let expired = this.shown.remove(position).expired;
    (this.report)(Event::NotificationClosed { id });
    if !expired {
        this.emit_closed(id, reason);
    }
}

impl Notifications {
    fn emit_closed(&self, id: u32, reason: u32) {
        if let Some(connection) = &self.connection
            && let Err(error) = connection.emit_signal(None, PATH, NAME, "NotificationClosed", Some(&(id, reason).to_variant()))
        {
            eprintln!("lushell: cannot tell apps notification {id} closed: {error}");
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/notifications.rs"]
mod tests;
