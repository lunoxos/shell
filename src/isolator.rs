use gtk4::glib;
use std::{
    cell::Cell,
    ffi::{OsString, c_int, c_ulong},
    io,
    os::{
        fd::AsRawFd,
        unix::process::{CommandExt, ExitStatusExt},
    },
    process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio},
    rc::Rc,
    time::{Duration, Instant},
};

const MAX_RESTART_DELAY: Duration = Duration::from_secs(30);
const HEALTHY_UPTIME: Duration = Duration::from_secs(60);
const PR_SET_PDEATHSIG: c_int = 1;
const SIGKILL: c_int = 9;
const SIGTERM: c_int = 15;
const ESRCH: i32 = 3;
const F_GETFL: c_int = 3;
const F_SETFL: c_int = 4;
const O_NONBLOCK: c_int = 0o4000;

unsafe extern "C" {
    fn prctl(option: c_int, ...) -> c_int;
    fn getppid() -> c_int;
    fn kill(pid: c_int, signal: c_int) -> c_int;
    fn fcntl(fd: c_int, command: c_int, ...) -> c_int;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Crashed,
    Quit,
}

type OnStart = Box<dyn Fn(ChildStdin, ChildStdout)>;
type OnExit = Box<dyn Fn(Ending)>;

pub struct Isolated {
    name: String,
    argv: Vec<OsString>,
    env: Vec<(String, OsString)>,
    failures: Cell<u32>,
    pid: Cell<Option<c_int>>,
    stopped: Cell<bool>,
    on_start: OnStart,
    on_exit: OnExit,
}

pub fn restart_delay(failures: u32) -> Duration {
    Duration::from_secs(1u64 << failures.min(5)).min(MAX_RESTART_DELAY)
}

pub fn failures_after(failures: u32, uptime: Duration) -> u32 {
    if uptime >= HEALTHY_UPTIME { 0 } else { failures }
}

impl Isolated {
    pub fn new(
        name: impl Into<String>,
        argv: Vec<OsString>,
        env: Vec<(String, OsString)>,
        on_start: impl Fn(ChildStdin, ChildStdout) + 'static,
        on_exit: impl Fn(Ending) + 'static,
    ) -> Rc<Self> {
        Rc::new(Self {
            name: name.into(),
            argv,
            env,
            failures: Cell::new(0),
            pid: Cell::new(None),
            stopped: Cell::new(false),
            on_start: Box::new(on_start),
            on_exit: Box::new(on_exit),
        })
    }

    pub fn start(self: &Rc<Self>) {
        if self.stopped.get() || self.pid.get().is_some() {
            return;
        }
        let mut child = match spawn(&self.argv, &self.env) {
            Ok(child) => child,
            Err(error) => {
                eprintln!("lushell: could not start the {} plugin: {error}", self.name);
                (self.on_exit)(Ending::Quit);
                return;
            }
        };
        let pid = child.id() as c_int;
        self.pid.set(Some(pid));
        let started = Instant::now();
        let isolated = self.clone();
        glib::child_watch_add_local(glib::Pid(pid), move |_, status| {
            isolated.exited(started, ExitStatus::from_raw(status));
        });
        if let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) {
            (self.on_start)(stdin, stdout);
        }
    }

    pub fn stop(&self) {
        self.stopped.set(true);
        self.signal(SIGTERM);
    }

    pub fn kill(&self) {
        self.signal(SIGKILL);
    }

    fn signal(&self, signal: c_int) {
        if let Some(pid) = self.pid.get() {
            unsafe {
                kill(pid, signal);
            }
        }
    }

    fn exited(self: &Rc<Self>, started: Instant, status: ExitStatus) {
        self.pid.set(None);
        if self.stopped.get() {
            return;
        }
        if status.success() {
            eprintln!("lushell: the {} plugin quit; not restarting it", self.name);
            (self.on_exit)(Ending::Quit);
            return;
        }
        let failures = failures_after(self.failures.get(), started.elapsed());
        let delay = restart_delay(failures);
        self.failures.set(failures + 1);
        eprintln!(
            "lushell: the {} plugin crashed ({status}); restarting it in {} s",
            self.name,
            delay.as_secs()
        );
        (self.on_exit)(Ending::Crashed);
        let isolated = self.clone();
        glib::timeout_add_local_once(delay, move || isolated.start());
    }
}

pub fn spawn(argv: &[OsString], env: &[(String, OsString)]) -> io::Result<Child> {
    let (program, args) = argv
        .split_first()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the plugin has no command"))?;
    let parent = std::process::id() as c_int;
    let mut command = Command::new(program);
    command.args(args).envs(env.iter().map(|(key, value)| (key, value))).stdin(Stdio::piped()).stdout(Stdio::piped());
    unsafe {
        command.pre_exec(move || die_with_parent(parent));
    }
    let child = command.spawn()?;
    if let Some(stdin) = child.stdin.as_ref() {
        set_nonblocking(stdin.as_raw_fd())?;
    }
    Ok(child)
}

fn set_nonblocking(fd: c_int) -> io::Result<()> {
    let flags = unsafe { fcntl(fd, F_GETFL) };
    if flags < 0 || unsafe { fcntl(fd, F_SETFL, flags | O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(crate) fn die_with_parent(parent: c_int) -> io::Result<()> {
    if unsafe { prctl(PR_SET_PDEATHSIG, SIGTERM as c_ulong) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if unsafe { getppid() } != parent {
        return Err(io::Error::from_raw_os_error(ESRCH));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/isolator.rs"]
mod tests;
