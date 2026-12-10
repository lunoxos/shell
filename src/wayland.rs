use std::error::Error;

use wayland_client::{Connection, EventQueue};

pub struct Client<S> {
    pub connection: Connection,
    pub queue: EventQueue<S>,
    pub state: S,
}

pub fn dispatch<S>(queue: &mut EventQueue<S>, state: &mut S) -> Result<(), Box<dyn Error>> {
    queue.dispatch_pending(state)?;
    if let Some(read_guard) = queue.prepare_read() {
        read_guard.read()?;
    }
    queue.dispatch_pending(state)?;
    Ok(())
}
