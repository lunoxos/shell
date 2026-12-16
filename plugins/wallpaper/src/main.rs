mod settings;
mod slideshow;

use lunox_plugin::{Event, Shell, glib, scoped};
use settings::{Settings, WallpaperMode};
use std::{cell::RefCell, path::Path, rc::Rc};

pub fn content_fit(mode: WallpaperMode) -> &'static str {
    match mode {
        WallpaperMode::Zoom | WallpaperMode::Spanned | WallpaperMode::None => "cover",
        WallpaperMode::Stretched | WallpaperMode::Mosaic => "fill",
        WallpaperMode::Scaled => "contain",
        WallpaperMode::Centered => "scale-down",
    }
}

pub fn paintable(file: &str, mode: WallpaperMode) -> String {
    match mode {
        WallpaperMode::None => String::new(),
        WallpaperMode::Mosaic if !file.is_empty() => format!("tile:{file}"),
        _ => file.to_string(),
    }
}

#[derive(Default)]
struct State {
    settings: Settings,
    scopes: Vec<String>,
    slides: Vec<String>,
    slide: Option<usize>,
    timer: Option<glib::SourceId>,
}

impl State {
    fn apply(&self, scope: &str) {
        let slide = self.slide.and_then(|index| self.slides.get(index)).map(String::as_str);
        let (file, mode) = self.settings.for_monitor(scope, slide);
        let picture = scoped("picture", scope);
        Shell.set(&picture, "paintable", paintable(&file, mode));
        Shell.set(&picture, "content-fit", content_fit(mode));
        Shell.set(&scoped("wallpaper", scope), "visible", mode != WallpaperMode::None);
    }

    fn apply_all(&self) {
        for scope in &self.scopes {
            self.apply(scope);
        }
    }

    fn advance(&mut self) {
        self.slide = slideshow::next(self.slide, self.slides.len(), self.settings.random, slideshow::random_below);
    }
}

fn restart_slideshow(state: &Rc<RefCell<State>>, rescan: bool) {
    let mut current = state.borrow_mut();
    if let Some(timer) = current.timer.take() {
        timer.remove();
    }
    if !current.settings.slideshow || current.settings.folder.is_empty() {
        current.slides.clear();
        current.slide = None;
        return;
    }
    if rescan {
        current.slides = slideshow::images_in(Path::new(&current.settings.folder));
        current.slide = None;
    }
    if current.slide.is_none() {
        current.advance();
    }
    let weak = Rc::downgrade(state);
    current.timer = Some(glib::timeout_add_seconds_local(current.settings.delay * 60, move || {
        let Some(state) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let mut current = state.borrow_mut();
        current.advance();
        current.apply_all();
        glib::ControlFlow::Continue
    }));
}

fn main() {
    let state = Rc::new(RefCell::new(State::default()));
    lunox_plugin::run(move |event| match event {
        Event::ScopeAdded { scope } => {
            let mut current = state.borrow_mut();
            current.apply(&scope);
            current.scopes.push(scope);
        }
        Event::ScopeRemoved { scope } => state.borrow_mut().scopes.retain(|known| *known != scope),
        Event::Setting { key, value } => {
            let Some(value) = lunox_plugin::variant(&value) else {
                return;
            };
            if !state.borrow_mut().settings.apply(&key, &value) {
                return;
            }
            if key.starts_with("slideshow") {
                restart_slideshow(&state, matches!(key.as_str(), "slideshow" | "slideshow-folder"));
            }
            state.borrow().apply_all();
        }
        _ => {}
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
