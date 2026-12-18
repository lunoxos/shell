use gio::{
    glib::{self, translate::*},
    prelude::*,
};
use std::ffi::{CStr, CString, c_char, c_int, c_void};

const INVALID: c_int = 0;
const DIRECTORY: c_int = 1;
const ENTRY: c_int = 2;
const MENU_FILE: &str = "applications.menu";

#[link(name = "gnome-menu-3")]
unsafe extern "C" {
    fn gmenu_tree_new(menu_basename: *const c_char, flags: c_int) -> *mut glib::gobject_ffi::GObject;
    fn gmenu_tree_load_sync(tree: *mut glib::gobject_ffi::GObject, error: *mut *mut glib::ffi::GError) -> glib::ffi::gboolean;
    fn gmenu_tree_get_root_directory(tree: *mut glib::gobject_ffi::GObject) -> *mut c_void;
    fn gmenu_tree_directory_iter(directory: *mut c_void) -> *mut c_void;
    fn gmenu_tree_iter_next(iter: *mut c_void) -> c_int;
    fn gmenu_tree_iter_get_directory(iter: *mut c_void) -> *mut c_void;
    fn gmenu_tree_iter_get_entry(iter: *mut c_void) -> *mut c_void;
    fn gmenu_tree_iter_unref(iter: *mut c_void);
    fn gmenu_tree_directory_get_name(directory: *mut c_void) -> *const c_char;
    fn gmenu_tree_directory_get_icon(directory: *mut c_void) -> *mut gio::ffi::GIcon;
    fn gmenu_tree_entry_get_app_info(entry: *mut c_void) -> *mut gio::ffi::GDesktopAppInfo;
    fn gmenu_tree_item_unref(item: *mut c_void);
}

pub struct Category {
    pub name: String,
    pub icon: String,
    pub apps: Vec<gio::DesktopAppInfo>,
}

pub fn icon_text(icon: Option<gio::Icon>) -> String {
    icon.and_then(|icon| IconExt::to_string(&icon)).map(|icon| icon.to_string()).unwrap_or_default()
}

unsafe fn collect(directory: *mut c_void, apps: &mut Vec<gio::DesktopAppInfo>) {
    unsafe {
        let iter = gmenu_tree_directory_iter(directory);
        loop {
            match gmenu_tree_iter_next(iter) {
                INVALID => break,
                DIRECTORY => {
                    let child = gmenu_tree_iter_get_directory(iter);
                    collect(child, apps);
                    gmenu_tree_item_unref(child);
                }
                ENTRY => {
                    let entry = gmenu_tree_iter_get_entry(iter);
                    let info = gmenu_tree_entry_get_app_info(entry);
                    if !info.is_null() {
                        apps.push(from_glib_none(info));
                    }
                    gmenu_tree_item_unref(entry);
                }
                _ => {}
            }
        }
        gmenu_tree_iter_unref(iter);
    }
}

pub fn load() -> Option<(Vec<Category>, Vec<gio::DesktopAppInfo>)> {
    let basename = CString::new(MENU_FILE).ok()?;
    unsafe {
        let tree = gmenu_tree_new(basename.as_ptr(), 0);
        if tree.is_null() {
            return None;
        }
        let tree: glib::Object = from_glib_full(tree);
        let mut error = std::ptr::null_mut();
        if gmenu_tree_load_sync(tree.as_ptr(), &mut error) == glib::ffi::GFALSE {
            if !error.is_null() {
                let error: glib::Error = from_glib_full(error);
                eprintln!("lunox-app-menu: cannot read the {MENU_FILE} menu: {error}");
            }
            return None;
        }
        let root = gmenu_tree_get_root_directory(tree.as_ptr());
        if root.is_null() {
            return None;
        }
        let mut categories = Vec::new();
        let mut loose = Vec::new();
        let iter = gmenu_tree_directory_iter(root);
        loop {
            match gmenu_tree_iter_next(iter) {
                INVALID => break,
                DIRECTORY => {
                    let directory = gmenu_tree_iter_get_directory(iter);
                    let mut apps = Vec::new();
                    collect(directory, &mut apps);
                    let name = gmenu_tree_directory_get_name(directory);
                    let name = if name.is_null() { String::new() } else { CStr::from_ptr(name).to_string_lossy().into_owned() };
                    let icon = icon_text(from_glib_none(gmenu_tree_directory_get_icon(directory)));
                    gmenu_tree_item_unref(directory);
                    if !apps.is_empty() {
                        categories.push(Category { name, icon, apps });
                    }
                }
                ENTRY => {
                    let entry = gmenu_tree_iter_get_entry(iter);
                    let info = gmenu_tree_entry_get_app_info(entry);
                    if !info.is_null() {
                        loose.push(from_glib_none(info));
                    }
                    gmenu_tree_item_unref(entry);
                }
                _ => {}
            }
        }
        gmenu_tree_iter_unref(iter);
        gmenu_tree_item_unref(root);
        Some((categories, loose))
    }
}
