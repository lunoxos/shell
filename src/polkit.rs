use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    ffi::{CStr, CString, c_char, c_int, c_void},
    rc::{Rc, Weak},
};

use gtk4::{
    Application, Box as GtkBox, Button, DropDown, Entry, Image, InputPurpose, Justification, Label, Orientation,
    gdk, gio,
    glib::{self, gobject_ffi::GObject, translate::FromGlibPtrFull},
    prelude::*,
};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};

const AGENT_PATH: &str = "/org/freedesktop/PolicyKit1/AuthenticationAgent";
const POLKIT_NAME: &str = "org.freedesktop.PolicyKit1";
const ERROR_FAILED: &str = "org.freedesktop.PolicyKit1.Error.Failed";
const ERROR_CANCELLED: &str = "org.freedesktop.PolicyKit1.Error.Cancelled";
const RETRY_MESSAGE: &str = "Sorry, that didn’t work. Please try again.";
const INTERFACE_XML: &str = r#"<node>
  <interface name="org.freedesktop.PolicyKit1.AuthenticationAgent">
    <method name="BeginAuthentication">
      <arg type="s" name="action_id" direction="in"/>
      <arg type="s" name="message" direction="in"/>
      <arg type="s" name="icon_name" direction="in"/>
      <arg type="a{ss}" name="details" direction="in"/>
      <arg type="s" name="cookie" direction="in"/>
      <arg type="a(sa{sv})" name="identities" direction="in"/>
    </method>
    <method name="CancelAuthentication">
      <arg type="s" name="cookie" direction="in"/>
    </method>
  </interface>
</node>"#;

unsafe extern "C" {
    fn polkit_unix_user_new(uid: c_int) -> *mut GObject;
    fn polkit_unix_user_get_name(user: *mut GObject) -> *const c_char;
    fn polkit_unix_session_new_for_process_sync(
        pid: c_int,
        cancellable: *mut c_void,
        error: *mut *mut glib::ffi::GError,
    ) -> *mut GObject;
    fn polkit_unix_session_get_session_id(session: *mut GObject) -> *const c_char;
    fn polkit_agent_session_new(identity: *mut GObject, cookie: *const c_char) -> *mut GObject;
    fn polkit_agent_session_initiate(session: *mut GObject);
    fn polkit_agent_session_response(session: *mut GObject, response: *const c_char);
    fn polkit_agent_session_cancel(session: *mut GObject);
}

type Identities = Vec<(String, HashMap<String, glib::Variant>)>;
type Shared = Rc<RefCell<Agent>>;

pub fn admin_uids(identities: &[(String, Option<u32>)]) -> Vec<u32> {
    let mut uids = Vec::new();
    for (kind, uid) in identities {
        if kind != "unix-user" {
            continue;
        }
        if let Some(uid) = uid
            && !uids.contains(uid)
        {
            uids.push(*uid);
        }
    }
    uids
}

pub fn default_user(names: &[String], me: &str) -> usize {
    names
        .iter()
        .position(|name| name == me)
        .or_else(|| names.iter().position(|name| name == "root"))
        .unwrap_or(0)
}

pub fn prompt_hint(request: &str) -> String {
    match request.trim() {
        "Password:" | "Password" => "Password".to_string(),
        other => other.trim_end_matches(':').trim().to_string(),
    }
}

struct User {
    uid: u32,
    name: String,
}

struct Request {
    cookie: String,
    message: String,
    icon_name: String,
    users: Vec<User>,
    invocation: gio::DBusMethodInvocation,
}

#[derive(Clone)]
struct Dialog {
    window: gtk4::Window,
    entry: Entry,
    error: Label,
    info: Label,
    authenticate: Button,
}

struct Current {
    request: Request,
    user: usize,
    session: Option<glib::Object>,
    waiting_for_answer: bool,
    dialog: Dialog,
}

struct Agent {
    app: Application,
    queue: VecDeque<Request>,
    current: Option<Current>,
    generation: u64,
}

fn user_name(uid: u32) -> Option<String> {
    let user = unsafe { glib::Object::from_glib_full(polkit_unix_user_new(c_int::try_from(uid).ok()?)) };
    let name = unsafe { polkit_unix_user_get_name(user.as_ptr()) };
    (!name.is_null()).then(|| unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned())
}

fn session_id() -> Option<String> {
    let pid = c_int::try_from(std::process::id()).ok()?;
    let mut error = std::ptr::null_mut();
    let session = unsafe { polkit_unix_session_new_for_process_sync(pid, std::ptr::null_mut(), &mut error) };
    if !error.is_null() {
        unsafe { glib::ffi::g_error_free(error) };
    }
    if session.is_null() {
        return std::env::var("XDG_SESSION_ID").ok().filter(|id| !id.is_empty());
    }
    let session = unsafe { glib::Object::from_glib_full(session) };
    let id = unsafe { polkit_unix_session_get_session_id(session.as_ptr()) };
    (!id.is_null()).then(|| unsafe { CStr::from_ptr(id) }.to_string_lossy().into_owned())
}

fn locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .unwrap_or_else(|| "en_US.UTF-8".to_string())
}

pub fn start(app: &Application) -> Result<(), String> {
    if !gtk4_layer_shell::is_supported() {
        return Err("the password dialog needs a compositor with layer-shell support".into());
    }
    let session = session_id().ok_or("cannot find this login session")?;
    let bus = gio::bus_get_sync(gio::BusType::System, None::<&gio::Cancellable>)
        .map_err(|error| format!("no system bus: {error}"))?;
    let interface = gio::DBusNodeInfo::for_xml(INTERFACE_XML)
        .ok()
        .and_then(|node| node.lookup_interface("org.freedesktop.PolicyKit1.AuthenticationAgent"))
        .ok_or("the agent interface does not parse")?;
    let shared: Shared = Rc::new(RefCell::new(Agent {
        app: app.clone(),
        queue: VecDeque::new(),
        current: None,
        generation: 0,
    }));
    bus.register_object(AGENT_PATH, &interface)
        .method_call(move |connection, _, _, _, method, parameters, invocation| {
            handle_call(&shared, &connection, method, parameters, invocation);
        })
        .build()
        .map_err(|error| format!("cannot publish the agent: {error}"))?;

    let subject = (
        "unix-session".to_string(),
        HashMap::from([("session-id".to_string(), session.to_variant())]),
    );
    let parameters = (subject, locale(), AGENT_PATH.to_string()).to_variant();
    bus.call(
        Some(POLKIT_NAME),
        "/org/freedesktop/PolicyKit1/Authority",
        "org.freedesktop.PolicyKit1.Authority",
        "RegisterAuthenticationAgent",
        Some(&parameters),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        None::<&gio::Cancellable>,
        |result| match result {
            Ok(_) => eprintln!("lushell: polkit: password dialog registered"),
            Err(error) => eprintln!("lushell: polkit: could not register the password dialog: {error}"),
        },
    );
    Ok(())
}

fn handle_call(
    shared: &Shared,
    connection: &gio::DBusConnection,
    method: &str,
    parameters: glib::Variant,
    invocation: gio::DBusMethodInvocation,
) {
    let sender = invocation.sender().map(|sender| sender.to_string());
    let method = method.to_string();
    let weak = Rc::downgrade(shared);
    connection.call(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "GetNameOwner",
        Some(&(POLKIT_NAME,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        None::<&gio::Cancellable>,
        move |reply| {
            let owner = reply.ok().and_then(|reply| reply.get::<(String,)>()).map(|(owner,)| owner);
            if owner.is_none() || owner != sender {
                invocation.return_dbus_error(ERROR_FAILED, "Only polkit may ask for a password");
                return;
            }
            let Some(shared) = weak.upgrade() else {
                invocation.return_dbus_error(ERROR_FAILED, "The password dialog is gone");
                return;
            };
            match method.as_str() {
                "BeginAuthentication" => begin(&shared, &parameters, invocation),
                "CancelAuthentication" => cancel_by_polkit(&shared, &parameters, invocation),
                _ => invocation.return_dbus_error(ERROR_FAILED, "Unknown method"),
            }
        },
    );
}

fn begin(shared: &Shared, parameters: &glib::Variant, invocation: gio::DBusMethodInvocation) {
    let Some((_, message, icon_name, _, cookie, identities)) =
        parameters.get::<(String, String, String, HashMap<String, String>, String, Identities)>()
    else {
        invocation.return_dbus_error(ERROR_FAILED, "Malformed authentication request");
        return;
    };
    let identities: Vec<(String, Option<u32>)> = identities
        .into_iter()
        .map(|(kind, details)| (kind, details.get("uid").and_then(|uid| uid.get::<u32>())))
        .collect();
    let users: Vec<User> = admin_uids(&identities)
        .into_iter()
        .map(|uid| User {
            uid,
            name: user_name(uid).unwrap_or_else(|| uid.to_string()),
        })
        .collect();
    if users.is_empty() {
        invocation.return_dbus_error(ERROR_FAILED, "No user can authenticate this request");
        return;
    }
    shared.borrow_mut().queue.push_back(Request {
        cookie,
        message,
        icon_name,
        users,
        invocation,
    });
    show_next(shared);
}

fn cancel_by_polkit(shared: &Shared, parameters: &glib::Variant, invocation: gio::DBusMethodInvocation) {
    let Some((cookie,)) = parameters.get::<(String,)>() else {
        invocation.return_dbus_error(ERROR_FAILED, "Malformed cancel request");
        return;
    };
    let is_current = shared
        .borrow()
        .current
        .as_ref()
        .is_some_and(|current| current.request.cookie == cookie);
    if is_current {
        finish(shared, false);
        invocation.return_value(None);
        return;
    }
    let queued = {
        let mut agent = shared.borrow_mut();
        let index = agent.queue.iter().position(|request| request.cookie == cookie);
        index.and_then(|index| agent.queue.remove(index))
    };
    match queued {
        Some(request) => {
            request.invocation.return_dbus_error(ERROR_CANCELLED, "Polkit cancelled the authentication");
            invocation.return_value(None);
        }
        None => invocation.return_dbus_error(ERROR_FAILED, "No pending authentication request for this cookie"),
    }
}

fn show_next(shared: &Shared) {
    let (request, app) = {
        let mut agent = shared.borrow_mut();
        if agent.current.is_some() {
            return;
        }
        let Some(request) = agent.queue.pop_front() else {
            return;
        };
        (request, agent.app.clone())
    };
    let names: Vec<String> = request.users.iter().map(|user| user.name.clone()).collect();
    let user = default_user(&names, &glib::user_name().to_string_lossy());
    let dialog = build_dialog(shared, &app, &request, user);
    shared.borrow_mut().current = Some(Current {
        request,
        user,
        session: None,
        waiting_for_answer: false,
        dialog: dialog.clone(),
    });
    dialog.window.present();
    start_session(shared);
}

fn new_session(uid: u32, cookie: &str) -> Option<glib::Object> {
    let cookie = CString::new(cookie).ok()?;
    let identity = unsafe { glib::Object::from_glib_full(polkit_unix_user_new(c_int::try_from(uid).ok()?)) };
    let session = unsafe { polkit_agent_session_new(identity.as_ptr(), cookie.as_ptr()) };
    (!session.is_null()).then(|| unsafe { glib::Object::from_glib_full(session) })
}

fn start_session(shared: &Shared) {
    let (uid, cookie, generation) = {
        let mut agent = shared.borrow_mut();
        agent.generation += 1;
        let generation = agent.generation;
        let Some(current) = agent.current.as_mut() else {
            return;
        };
        current.waiting_for_answer = false;
        (current.request.users[current.user].uid, current.request.cookie.clone(), generation)
    };
    let Some(session) = new_session(uid, &cookie) else {
        eprintln!("lushell: polkit: could not start a password conversation");
        finish(shared, false);
        return;
    };
    let weak = Rc::downgrade(shared);
    session.connect_local("request", false, move |values| {
        let request: String = values.get(1)?.get().ok()?;
        let echo_on: bool = values.get(2)?.get().ok()?;
        on_request(&weak.upgrade()?, generation, &request, echo_on);
        None
    });
    let weak = Rc::downgrade(shared);
    session.connect_local("show-error", false, move |values| {
        let text: String = values.get(1)?.get().ok()?;
        on_message(&weak.upgrade()?, generation, &text, true);
        None
    });
    let weak = Rc::downgrade(shared);
    session.connect_local("show-info", false, move |values| {
        let text: String = values.get(1)?.get().ok()?;
        on_message(&weak.upgrade()?, generation, &text, false);
        None
    });
    let weak = Rc::downgrade(shared);
    session.connect_local("completed", false, move |values| {
        let gained: bool = values.get(1)?.get().ok()?;
        on_completed(&weak.upgrade()?, generation, gained);
        None
    });
    if let Some(current) = shared.borrow_mut().current.as_mut() {
        current.session = Some(session.clone());
    }
    unsafe { polkit_agent_session_initiate(session.as_ptr()) };
}

fn current_dialog(shared: &Shared, generation: u64) -> Option<Dialog> {
    let agent = shared.borrow();
    if agent.generation != generation {
        return None;
    }
    agent.current.as_ref().map(|current| current.dialog.clone())
}

fn on_request(shared: &Shared, generation: u64, request: &str, echo_on: bool) {
    let Some(dialog) = current_dialog(shared, generation) else {
        return;
    };
    if let Some(current) = shared.borrow_mut().current.as_mut() {
        current.waiting_for_answer = true;
    }
    dialog.entry.set_visibility(echo_on);
    dialog.entry.set_placeholder_text(Some(&prompt_hint(request)));
    dialog.entry.set_text("");
    dialog.entry.set_sensitive(true);
    dialog.authenticate.set_sensitive(true);
    dialog.entry.grab_focus();
}

fn on_message(shared: &Shared, generation: u64, text: &str, is_error: bool) {
    let Some(dialog) = current_dialog(shared, generation) else {
        return;
    };
    dialog.entry.set_text("");
    let (shown, hidden) = if is_error {
        (&dialog.error, &dialog.info)
    } else {
        (&dialog.info, &dialog.error)
    };
    shown.set_text(text);
    shown.set_visible(true);
    hidden.set_visible(false);
}

fn on_completed(shared: &Shared, generation: u64, gained: bool) {
    let Some(dialog) = current_dialog(shared, generation) else {
        return;
    };
    if let Some(current) = shared.borrow_mut().current.as_mut() {
        current.session = None;
        current.waiting_for_answer = false;
    }
    if gained {
        finish(shared, true);
        return;
    }
    if !dialog.error.is_visible() {
        dialog.error.set_text(RETRY_MESSAGE);
        dialog.error.set_visible(true);
        dialog.info.set_visible(false);
    }
    start_session(shared);
}

fn respond(shared: &Shared) {
    let (session, dialog) = {
        let mut agent = shared.borrow_mut();
        let Some(current) = agent.current.as_mut() else {
            return;
        };
        if !current.waiting_for_answer {
            return;
        }
        let Some(session) = current.session.clone() else {
            return;
        };
        current.waiting_for_answer = false;
        (session, current.dialog.clone())
    };
    let answer = CString::new(dialog.entry.text().as_str()).unwrap_or_default();
    dialog.entry.set_text("");
    dialog.entry.set_sensitive(false);
    dialog.authenticate.set_sensitive(false);
    dialog.error.set_visible(false);
    dialog.info.set_visible(false);
    unsafe { polkit_agent_session_response(session.as_ptr(), answer.as_ptr()) };
}

fn switch_user(shared: &Shared, user: usize) {
    let old = {
        let mut agent = shared.borrow_mut();
        let Some(current) = agent.current.as_mut() else {
            return;
        };
        if current.user == user || user >= current.request.users.len() {
            return;
        }
        current.user = user;
        current.dialog.error.set_visible(false);
        current.dialog.info.set_visible(false);
        current.session.take()
    };
    start_session(shared);
    if let Some(old) = old {
        unsafe { polkit_agent_session_cancel(old.as_ptr()) };
    }
}

fn finish(shared: &Shared, gained: bool) {
    let current = {
        let mut agent = shared.borrow_mut();
        agent.generation += 1;
        agent.current.take()
    };
    let Some(current) = current else {
        return;
    };
    current.dialog.entry.set_text("");
    current.dialog.window.destroy();
    if gained {
        current.request.invocation.return_value(None);
    } else {
        current
            .request
            .invocation
            .return_dbus_error(ERROR_CANCELLED, "The user cancelled the authentication");
    }
    if let Some(session) = current.session {
        unsafe { polkit_agent_session_cancel(session.as_ptr()) };
    }
    show_next(shared);
}

fn with_agent(weak: &Weak<RefCell<Agent>>, action: impl Fn(&Shared)) {
    if let Some(shared) = weak.upgrade() {
        action(&shared);
    }
}

fn build_dialog(shared: &Shared, app: &Application, request: &Request, user: usize) -> Dialog {
    let window = gtk4::Window::new();
    window.set_application(Some(app));
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some("lushell-polkit"));
    window.set_keyboard_mode(KeyboardMode::Exclusive);

    let content = GtkBox::new(Orientation::Vertical, 12);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);
    content.set_width_request(360);

    let icon_name = if request.icon_name.is_empty() {
        "dialog-password-symbolic"
    } else {
        request.icon_name.as_str()
    };
    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(48);
    content.append(&icon);

    let title = Label::new(None);
    title.set_markup("<big><b>Authentication Required</b></big>");
    content.append(&title);

    let message = Label::new(Some(&request.message));
    message.set_wrap(true);
    message.set_max_width_chars(48);
    message.set_justify(Justification::Center);
    content.append(&message);

    let weak = Rc::downgrade(shared);
    if request.users.len() > 1 {
        let names: Vec<&str> = request.users.iter().map(|user| user.name.as_str()).collect();
        let users = DropDown::from_strings(&names);
        users.set_selected(u32::try_from(user).unwrap_or(0));
        let weak = weak.clone();
        users.connect_selected_notify(move |users| {
            let selected = usize::try_from(users.selected()).unwrap_or(usize::MAX);
            with_agent(&weak, |shared| switch_user(shared, selected));
        });
        content.append(&users);
    } else {
        content.append(&Label::new(Some(&request.users[0].name)));
    }

    let entry = Entry::new();
    entry.set_visibility(false);
    entry.set_input_purpose(InputPurpose::Password);
    entry.set_placeholder_text(Some("Password"));
    entry.set_sensitive(false);
    let respond_weak = weak.clone();
    entry.connect_activate(move |_| with_agent(&respond_weak, respond));
    content.append(&entry);

    let error = Label::new(None);
    error.add_css_class("error");
    error.set_wrap(true);
    error.set_visible(false);
    content.append(&error);

    let info = Label::new(None);
    info.set_wrap(true);
    info.set_visible(false);
    content.append(&info);

    let buttons = GtkBox::new(Orientation::Horizontal, 12);
    buttons.set_homogeneous(true);
    let cancel = Button::with_label("Cancel");
    let cancel_weak = weak.clone();
    cancel.connect_clicked(move |_| with_agent(&cancel_weak, |shared| finish(shared, false)));
    let authenticate = Button::with_label("Authenticate");
    authenticate.add_css_class("suggested-action");
    authenticate.set_sensitive(false);
    let authenticate_weak = weak.clone();
    authenticate.connect_clicked(move |_| with_agent(&authenticate_weak, respond));
    buttons.append(&cancel);
    buttons.append(&authenticate);
    content.append(&buttons);

    let keys = gtk4::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            with_agent(&weak, |shared| finish(shared, false));
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);
    window.set_child(Some(&content));

    Dialog {
        window,
        entry,
        error,
        info,
        authenticate,
    }
}

#[cfg(test)]
#[path = "../tests/unit/polkit.rs"]
mod tests;
