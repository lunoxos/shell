use std::{
    cell::RefCell,
    io::{Read, Write},
    os::{fd::AsRawFd, unix::net::UnixStream},
    path::Path,
    rc::Rc,
};

use gtk::{glib, prelude::*};

use crate::{
    protocol::{self, Request},
    render::{self, RENDER_SETTLE, STARTUP_SETTLE},
};

fn send(writer: &Rc<RefCell<UnixStream>>, message: &[u8]) {
    if let Err(error) = writer.borrow_mut().write_all(message) {
        eprintln!("lunox-frames: lost the connection to Lunox: {error}");
        gtk::main_quit();
    }
}

struct Painter {
    writer: Rc<RefCell<UnixStream>>,
    menu_open: std::cell::Cell<bool>,
    held: RefCell<Vec<Request>>,
}

fn answer(painter: &Rc<Painter>, request: Request) {
    if painter.menu_open.get() {
        painter.held.borrow_mut().push(request);
        return;
    }
    let writer = &painter.writer;
    let (id, frame) = match request {
        Request::Render { id, frame } => (id, frame),
        Request::Hang { id, app_name } => {
            let painter = painter.clone();
            crate::hang::show_hang_dialog(id, &app_name, move |action| {
                send(&painter.writer, &protocol::encode_action(id, action));
            });
            return;
        }
        Request::Close { id } => {
            crate::hang::close_hang_dialog(id);
            return;
        }
        Request::Menu {
            id,
            x,
            y,
            maximized,
            above,
            monitor,
        } => {
            painter.menu_open.set(true);
            let painter = painter.clone();
            crate::menu::show_window_menu(&monitor, x, y, maximized, above, move |action| {
                send(&painter.writer, &protocol::encode_action(id, action));
                painter.menu_open.set(false);
                let held: Vec<Request> = painter.held.borrow_mut().drain(..).collect();
                for request in held {
                    answer(&painter, request);
                }
            });
            return;
        }
        Request::Shadow { id, scale, active, tiled } => {
            match render::render_shadow(scale, active, tiled) {
                Ok(shadow) => send(writer, &protocol::encode_shadow(id, &shadow)),
                Err(error) => eprintln!("lunox-frames: shadow {id}: {error}"),
            }
            return;
        }
    };
    let rendered = match render::render_titlebar(&frame, RENDER_SETTLE) {
        Ok(rendered) => rendered,
        Err(error) => {
            eprintln!("lunox-frames: frame {id}: {error}");
            return;
        }
    };
    let logical_height = rendered.logical_height;
    let buttons = rendered.buttons;
    match render::tight_pixels(rendered.surface) {
        Ok((width, height, pixels)) => send(
            writer,
            &protocol::encode_frame(id, width, height, logical_height, &buttons, &pixels),
        ),
        Err(error) => eprintln!("lunox-frames: frame {id}: {error}"),
    }
}

pub fn serve(socket: &Path) -> Result<(), String> {
    let stream = UnixStream::connect(socket)
        .map_err(|error| format!("cannot connect to {}: {error}", socket.display()))?;
    let writer = Rc::new(RefCell::new(
        stream
            .try_clone()
            .map_err(|error| format!("cannot duplicate the Lunox connection: {error}"))?,
    ));
    render::settle(STARTUP_SETTLE);
    let painter = Rc::new(Painter {
        writer: writer.clone(),
        menu_open: std::cell::Cell::new(false),
        held: RefCell::new(Vec::new()),
    });

    if let Some(settings) = gtk::Settings::default() {
        let notify = {
            let writer = writer.clone();
            move |_: &gtk::Settings| send(&writer, protocol::THEME_CHANGED)
        };
        settings.connect_gtk_theme_name_notify(notify.clone());
        settings.connect_gtk_icon_theme_name_notify(notify.clone());
        settings.connect_gtk_font_name_notify(notify.clone());
        settings.connect_gtk_decoration_layout_notify(notify.clone());
        settings.connect_gtk_application_prefer_dark_theme_notify(notify);
    }

    let fd = stream.as_raw_fd();
    let mut reader = stream;
    let mut buffer = Vec::new();
    glib::source::unix_fd_add_local(
        fd,
        glib::IOCondition::IN | glib::IOCondition::HUP | glib::IOCondition::ERR,
        move |_, _| {
            let mut chunk = [0u8; 8192];
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => {
                    gtk::main_quit();
                    return glib::ControlFlow::Break;
                }
                Ok(read) => buffer.extend_from_slice(&chunk[..read]),
            }
            loop {
                match protocol::take_request(&mut buffer) {
                    Ok(Some(request)) => answer(&painter, request),
                    Ok(None) => break,
                    Err(error) => {
                        eprintln!("lunox-frames: bad request from Lunox: {error}");
                        gtk::main_quit();
                        return glib::ControlFlow::Break;
                    }
                }
            }
            glib::ControlFlow::Continue
        },
    );
    gtk::main();
    Ok(())
}
