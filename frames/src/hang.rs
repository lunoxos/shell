use std::{cell::RefCell, collections::HashMap};

use gtk::{glib, prelude::*};

pub const RESPONSE_WAIT: i32 = 1;
pub const RESPONSE_FORCE_QUIT: i32 = 2;

thread_local! {
    static DIALOGS: RefCell<HashMap<u32, gtk::MessageDialog>> = RefCell::new(HashMap::new());
}

pub fn texts(app_name: &str) -> (String, String) {
    let title = glib::dgettext(Some("mutter"), "“%s” is not responding.").replace("%s", app_name);
    let body = glib::dgettext(
        Some("mutter"),
        "You may choose to wait a short while for it to continue or force the app to quit entirely.",
    )
    .to_string();
    (title, body)
}

pub fn response_action(response: i32) -> &'static str {
    match response {
        RESPONSE_FORCE_QUIT => "force-quit",
        _ => "wait",
    }
}

pub fn show_hang_dialog(id: u32, app_name: &str, done: impl Fn(&str) + 'static) {
    let (title, body) = texts(app_name);
    let dialog = gtk::MessageDialog::new(
        None::<&gtk::Window>,
        gtk::DialogFlags::empty(),
        gtk::MessageType::Warning,
        gtk::ButtonsType::None,
        &title,
    );
    dialog.set_secondary_text(Some(&body));
    dialog.add_button(&glib::dgettext(Some("mutter"), "_Force Quit"), gtk::ResponseType::Other(RESPONSE_FORCE_QUIT as u16));
    dialog.add_button(&glib::dgettext(Some("mutter"), "_Wait"), gtk::ResponseType::Other(RESPONSE_WAIT as u16));
    dialog.set_default_response(gtk::ResponseType::Other(RESPONSE_WAIT as u16));
    if let Some(button) = dialog.widget_for_response(gtk::ResponseType::Other(RESPONSE_FORCE_QUIT as u16)) {
        button.style_context().add_class("destructive-action");
    }
    dialog.connect_response(move |dialog, response| {
        let code = match response {
            gtk::ResponseType::Other(code) => i32::from(code),
            _ => RESPONSE_WAIT,
        };
        done(response_action(code));
        DIALOGS.with(|dialogs| dialogs.borrow_mut().remove(&id));
        dialog.close();
    });
    dialog.show_all();
    DIALOGS.with(|dialogs| dialogs.borrow_mut().insert(id, dialog));
}

pub fn close_hang_dialog(id: u32) {
    let dialog = DIALOGS.with(|dialogs| dialogs.borrow_mut().remove(&id));
    if let Some(dialog) = dialog {
        dialog.close();
    }
}

#[cfg(test)]
#[path = "../tests/hang.rs"]
mod tests;
