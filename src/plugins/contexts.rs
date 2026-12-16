use std::{
    io::{self, PipeWriter},
    os::{fd::AsFd, unix::net::UnixListener},
    path::{Path, PathBuf},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    protocol::wl_registry::{self, WlRegistry},
};
use wayland_protocols::wp::security_context::v1::client::{
    wp_security_context_manager_v1::WpSecurityContextManagerV1,
    wp_security_context_v1::WpSecurityContextV1,
};

pub const SANDBOX_ENGINE: &str = "org.lunox.shell";

#[derive(Default)]
pub struct State {
    manager: Option<WpSecurityContextManagerV1>,
}

pub struct Contexts {
    connection: Connection,
    queue: EventQueue<State>,
    state: State,
}

pub struct Socket {
    pub path: PathBuf,
    _listener: UnixListener,
    _close: PipeWriter,
    context: WpSecurityContextV1,
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.context.destroy();
        let _ = std::fs::remove_file(&self.path);
    }
}

fn failed(error: impl std::fmt::Display) -> String {
    error.to_string()
}

impl Contexts {
    pub fn connect() -> Result<Self, String> {
        let connection = Connection::connect_to_env().map_err(failed)?;
        let mut queue = connection.new_event_queue();
        let handle = queue.handle();
        let mut state = State::default();
        connection.display().get_registry(&handle, ());
        queue.roundtrip(&mut state).map_err(failed)?;
        if state.manager.is_none() {
            return Err("the compositor does not offer wp_security_context_v1".into());
        }
        Ok(Self { connection, queue, state })
    }

    pub fn socket(&mut self, path: &Path, app_id: &str, grants: &[String]) -> Result<Socket, String> {
        let manager = self.state.manager.clone().ok_or("the compositor does not offer wp_security_context_v1")?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        let _ = std::fs::remove_file(path);
        let listener = UnixListener::bind(path).map_err(failed)?;
        let (close_read, close_write) = io::pipe().map_err(failed)?;
        let context = manager.create_listener(listener.as_fd(), close_read.as_fd(), &self.queue.handle(), ());
        context.set_sandbox_engine(SANDBOX_ENGINE.to_string());
        context.set_app_id(app_id.to_string());
        context.set_instance_id(grants.join(","));
        context.commit();
        self.queue.roundtrip(&mut self.state).map_err(failed)?;
        drop(close_read);
        self.connection.flush().map_err(failed)?;
        Ok(Socket { path: path.to_path_buf(), _listener: listener, _close: close_write, context })
    }
}

impl Dispatch<WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _connection: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, .. } = event
            && interface == "wp_security_context_manager_v1"
            && state.manager.is_none()
        {
            state.manager = Some(registry.bind::<WpSecurityContextManagerV1, _, _>(name, 1, handle, ()));
        }
    }
}

impl Dispatch<WpSecurityContextManagerV1, ()> for State {
    fn event(
        _state: &mut Self,
        _manager: &WpSecurityContextManagerV1,
        _event: <WpSecurityContextManagerV1 as Proxy>::Event,
        _data: &(),
        _connection: &Connection,
        _handle: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WpSecurityContextV1, ()> for State {
    fn event(
        _state: &mut Self,
        _context: &WpSecurityContextV1,
        _event: <WpSecurityContextV1 as Proxy>::Event,
        _data: &(),
        _connection: &Connection,
        _handle: &QueueHandle<Self>,
    ) {
    }
}
