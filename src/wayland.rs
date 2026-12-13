use std::{error::Error, ffi::c_void};

use gtk4::{gdk, glib::translate::ToGlibPtr, prelude::*};
use wayland_client::{
    Connection, EventQueue, Proxy,
    backend::{Backend, ObjectId, WaylandError},
    protocol::wl_surface::WlSurface,
};

pub struct Client<S> {
    pub connection: Connection,
    pub queue: EventQueue<S>,
    pub state: S,
}

unsafe extern "C" {
    fn gdk_wayland_display_get_wl_display(display: *mut gdk::ffi::GdkDisplay) -> *mut c_void;
    fn gdk_wayland_surface_get_wl_surface(surface: *mut gdk::ffi::GdkSurface) -> *mut c_void;
}

fn is_wayland(display: &gdk::Display) -> bool {
    display.type_().name() == "GdkWaylandDisplay"
}

pub fn gtk_connection() -> Option<Connection> {
    let display = gdk::Display::default().filter(is_wayland)?;
    let pointer = unsafe { gdk_wayland_display_get_wl_display(display.to_glib_none().0) };
    if pointer.is_null() {
        return None;
    }
    Some(Connection::from_backend(unsafe { Backend::from_foreign_display(pointer.cast()) }))
}

pub fn gtk_surface(connection: &Connection, surface: &gdk::Surface) -> Option<WlSurface> {
    if !is_wayland(&surface.display()) {
        return None;
    }
    let pointer = unsafe { gdk_wayland_surface_get_wl_surface(surface.to_glib_none().0) };
    if pointer.is_null() {
        return None;
    }
    let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), pointer.cast()) }.ok()?;
    WlSurface::from_id(connection, id).ok()
}

pub fn dispatch<S>(queue: &mut EventQueue<S>, state: &mut S) -> Result<(), Box<dyn Error>> {
    queue.dispatch_pending(state)?;
    if let Some(read_guard) = queue.prepare_read() {
        match read_guard.read() {
            Ok(_) => {}
            Err(WaylandError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error.into()),
        }
    }
    queue.dispatch_pending(state)?;
    Ok(())
}
