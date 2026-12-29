//! One owner and two bounded queues per local PTY. Only the system shell
//! and the validated OpenSSH and Zellij launchers can start a process.
use async_channel::{Receiver, Sender};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(windows)]
use std::sync::mpsc;

mod status;
pub(super) use status::Program;
use status::Status;

/// Ghostty multiplexes committed text, paste, key events and terminal replies
/// on Data. Only classify unambiguous typing here: don't swallow VT reports
/// (including DSR and focus out) just because a pane lost the selection.
pub(super) fn is_typing(data: &[u8]) -> bool {
    !data.starts_with(b"\x1b")
        || data == b"\x1b"
        || data.starts_with(b"\x1b[200~")
        || (data.starts_with(b"\x1b[13") && data.ends_with(b"u"))
}

pub(super) enum Output {
    Started,
    Bytes(Vec<u8>),
    Program(Option<Program>),
    Exited(u32),
    Failed,
}

enum Command {
    Input(Vec<u8>),
    Resize(PtySize),
}

const MAX_INPUT_BYTES: usize = 1024 * 1024;
const MAX_COMMANDS: usize = 256;

/// Keep input atomic (including bracketed paste) and preserve resize ordering.
/// Consecutive resizes can collapse, but a resize after input is never dropped
/// even when the queue is full. The worker never holds the lock during I/O.
#[derive(Default)]
struct Queue {
    items: VecDeque<Command>,
    bytes: usize,
}

impl Queue {
    fn push(&mut self, bytes: &[u8]) -> bool {
        if self.items.len() >= MAX_COMMANDS || bytes.len() > MAX_INPUT_BYTES - self.bytes {
            return false;
        }
        self.bytes += bytes.len();
        self.items.push_back(Command::Input(bytes.to_vec()));
        true
    }

    fn resize(&mut self, size: PtySize) {
        if let Some(Command::Resize(last)) = self.items.back_mut() {
            *last = size;
        } else {
            self.items.push_back(Command::Resize(size));
        }
    }

    fn pop(&mut self) -> Option<Command> {
        let item = self.items.pop_front()?;
        if let Command::Input(bytes) = &item {
            self.bytes -= bytes.len();
        }
        Some(item)
    }
}

pub(super) struct Pty {
    queue: Arc<Mutex<Queue>>,
    #[cfg(windows)]
    wake: mpsc::SyncSender<()>,
    closed: Arc<AtomicBool>,
    #[cfg(unix)]
    wake: UnixStream,
}

struct Worker {
    queue: Arc<Mutex<Queue>>,
    #[cfg(windows)]
    wake: mpsc::Receiver<()>,
    events: Sender<Output>,
    closed: Arc<AtomicBool>,
    #[cfg(unix)]
    wake: UnixStream,
}

impl Pty {
    pub fn launch(size: PtySize) -> io::Result<(Self, Receiver<Output>)> {
        let mut shell = CommandBuilder::new_default_prog();
        #[cfg(unix)]
        if shell
            .get_env("SHELL")
            .is_some_and(|path| !std::path::Path::new(path).is_absolute())
        {
            shell.env_remove("SHELL");
        }
        #[cfg(windows)]
        if let Some(home) = std::env::var_os("USERPROFILE") {
            shell.cwd(home);
        }
        Self::start(size, shell)
    }

    pub(super) fn launch_program(
        size: PtySize,
        command: CommandBuilder,
    ) -> io::Result<(Self, Receiver<Output>)> {
        Self::start(size, command)
    }

    fn start(size: PtySize, mut shell: CommandBuilder) -> io::Result<(Self, Receiver<Output>)> {
        shell.env("TERM", "xterm-256color");
        shell.env("COLORTERM", "truecolor");
        shell.env_remove("LINES");
        shell.env_remove("COLUMNS");
        let queue = Arc::new(Mutex::new(Queue::default()));
        #[cfg(windows)]
        let (wake, read) = mpsc::sync_channel(1);
        let (events, rx) = async_channel::bounded(32);
        let closed = Arc::new(AtomicBool::new(false));
        #[cfg(unix)]
        let (wake, read) = UnixStream::pair()?;
        #[cfg(unix)]
        wake.set_nonblocking(true)?;
        let worker = Worker {
            queue: queue.clone(),
            events,
            closed: closed.clone(),
            wake: read,
        };
        thread::Builder::new()
            .name("local-pty".into())
            .spawn(move || {
                let end = worker
                    .run(size, shell)
                    .map(Output::Exited)
                    .unwrap_or(Output::Failed);
                worker.closed.store(true, Ordering::Release);
                let _ = worker.events.send_blocking(end);
            })?;
        Ok((
            Self {
                queue,
                closed,
                wake,
            },
            rx,
        ))
    }

    pub fn resize(&self, size: PtySize) -> bool {
        if self.closed.load(Ordering::Acquire) {
            return false;
        }
        self.queue.lock().unwrap().resize(size);
        self.notify();
        true
    }

    pub fn input(&self, bytes: &[u8]) -> bool {
        if self.closed.load(Ordering::Acquire) || !self.queue.lock().unwrap().push(bytes) {
            return false;
        }
        self.notify();
        true
    }

    fn notify(&self) {
        // A full wake buffer means the worker is already scheduled.
        #[cfg(unix)]
        let _ = (&self.wake).write(&[1]);
        #[cfg(windows)]
        let _ = self.wake.try_send(());
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        // Dropping the socket wakes poll even if a child isn't reading input.
    }
}

impl Worker {
    fn run(&self, size: PtySize, shell: CommandBuilder) -> Option<u32> {
        let pair = native_pty_system().openpty(size).ok()?;
        if self.closed.load(Ordering::Acquire) {
            return None;
        }
        let mut child = pair.slave.spawn_command(shell).ok()?;
        drop(pair.slave);
        let mut status = Status::default();
        status.resize(size);
        let result = self.pump(pair.master, child.as_mut(), status);
        if result.is_none() && !matches!(child.try_wait(), Ok(Some(_))) {
            let _ = child.kill();
            let _ = child.wait();
        }
        result
    }

    #[cfg(unix)]
    fn pump(
        &self,
        master: Box<dyn MasterPty + Send>,
        child: &mut dyn Child,
        mut status: Status,
    ) -> Option<u32> {
        use nix::{
            fcntl::{FcntlArg, OFlag, fcntl},
            poll::{PollFd, PollFlags, poll},
        };
        use std::os::fd::{AsFd, BorrowedFd};
        // SAFETY: master owns this fd and outlives the borrow. Take a CLOEXEC
        // duplicate before any I/O; never own or close portable-pty's raw fd.
        let borrowed = unsafe { BorrowedFd::borrow_raw(master.as_raw_fd()?) };
        let mut file = std::fs::File::from(borrowed.try_clone_to_owned().ok()?);
        let flags = OFlag::from_bits_retain(fcntl(&file, FcntlArg::F_GETFL).ok()?);
        fcntl(&file, FcntlArg::F_SETFL(flags | OFlag::O_NONBLOCK)).ok()?;
        self.events.send_blocking(Output::Started).ok()?;
        let mut block = [0; 16 * 1024];
        let mut pending = Vec::new();
        let mut offset = 0;
        let mut exit = None;
        while !self.closed.load(Ordering::Acquire) {
            if exit.is_none() {
                exit = child.try_wait().ok()?.map(|status| status.exit_code());
            }
            let mut events = PollFlags::POLLIN;
            if offset < pending.len() {
                events |= PollFlags::POLLOUT;
            }
            let mut fds = [
                PollFd::new(file.as_fd(), events),
                PollFd::new(self.wake.as_fd(), PollFlags::POLLIN),
            ];
            match poll(&mut fds, if exit.is_some() { 0u16 } else { 200u16 }) {
                Err(nix::errno::Errno::EINTR) => continue,
                Err(_) => return None,
                Ok(0) if exit.is_some() => return exit,
                Ok(_) => {}
            }
            // Also sample on idle polls: a wrapper can exec an agent (or a
            // job return to the shell) without writing another byte.
            #[cfg(target_os = "linux")]
            status.foreground(master.as_ref());
            let ready = fds[0].revents()?;
            if fds[1].revents()?.contains(PollFlags::POLLIN) {
                let _ = (&self.wake).read(&mut [0; 256]);
            }
            if ready.intersects(PollFlags::POLLIN | PollFlags::POLLHUP | PollFlags::POLLERR) {
                match file.read(&mut block) {
                    Ok(0) => break,
                    Ok(n) => {
                        status.observe(&block[..n]);
                        self.events
                            .send_blocking(Output::Bytes(block[..n].to_vec()))
                            .ok()?;
                    }
                    Err(error) if error.raw_os_error() == Some(nix::libc::EIO) => break,
                    Err(error) if retry(&error) => {}
                    Err(_) => return None,
                }
            }
            while exit.is_none() && !self.closed.load(Ordering::Acquire) {
                if offset == pending.len() {
                    let command = self.queue.lock().ok()?.pop();
                    match command {
                        Some(Command::Resize(size)) => {
                            master.resize(size).ok()?;
                            status.resize(size);
                            continue;
                        }
                        Some(Command::Input(bytes)) => {
                            pending = bytes;
                            offset = 0;
                        }
                        None => break,
                    }
                }
                if self.closed.load(Ordering::Acquire) {
                    return None;
                }
                match file.write(&pending[offset..]) {
                    Ok(0) => return None,
                    Ok(n) => {
                        status.input(&pending, offset..offset + n);
                        offset += n;
                    }
                    Err(error) if retry(&error) => break,
                    Err(_) => return None,
                }
            }
            status.publish(&self.events);
        }
        // The kernel can signal PTY EOF before waitpid observes the child.
        // Do not turn an orderly `exit N` into a transport error, or block
        // teardown indefinitely if a program just closed its stdio.
        for _ in 0..50 {
            if exit.is_some() || self.closed.load(Ordering::Acquire) {
                break;
            }
            exit = child.try_wait().ok()?.map(|status| status.exit_code());
            if exit.is_none() {
                thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        exit
    }

    #[cfg(windows)]
    fn pump(
        &self,
        master: Box<dyn MasterPty + Send>,
        child: &mut dyn Child,
        status: Status,
    ) -> Option<u32> {
        use std::time::Duration;
        // ConPTY uses synchronous pipes. Keep draining output while closing
        // the console, even if the writer is blocked in a large paste.
        let mut reader = master.try_clone_reader().ok()?;
        let mut writer = master.take_writer().ok()?;
        self.events.send_blocking(Output::Started).ok()?;
        // ConPTY has no foreground detector. Share the portable tracker only
        // between the pipe workers, never across a pipe read/write or with UI.
        let status = Arc::new(Mutex::new(status));
        let read_status = status.clone();
        let events = self.events.clone();
        let read = thread::Builder::new()
            .name("conpty-read".into())
            .spawn(move || {
                let mut block = [0; 16 * 1024];
                loop {
                    match reader.read(&mut block) {
                        Ok(0) => return true,
                        Ok(n) => {
                            let mut status = read_status.lock().unwrap();
                            status.observe(&block[..n]);
                            let _ = events.send_blocking(Output::Bytes(block[..n].to_vec()));
                            status.publish(&events);
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(error) => return error.kind() == io::ErrorKind::BrokenPipe,
                    }
                }
            })
            .ok()?;
        let (send, receive) = mpsc::sync_channel::<Vec<u8>>(1);
        let closed = self.closed.clone();
        let events = self.events.clone();
        let write = thread::Builder::new()
            .name("conpty-write".into())
            .spawn(move || {
                while let Ok(bytes) = receive.recv() {
                    if closed.load(Ordering::Acquire) || writer.write_all(&bytes).is_err() {
                        break;
                    }
                    let mut status = status.lock().unwrap();
                    if closed.load(Ordering::Acquire) {
                        break;
                    }
                    status.input(&bytes, 0..bytes.len());
                    status.publish(&events);
                }
            })
            .ok()?;
        let mut pending = None;
        while !self.closed.load(Ordering::Acquire) {
            if let Some(status) = child.try_wait().ok()? {
                self.closed.store(true, Ordering::Release);
                drop(send);
                drop(master);
                return read.join().ok()?.then(|| status.exit_code());
            }
            if write.is_finished() {
                return None;
            }
            let command = pending.take().or_else(|| self.queue.lock().ok()?.pop());
            match command {
                Some(Command::Resize(size)) => master.resize(size).ok()?,
                Some(Command::Input(bytes)) => match send.try_send(bytes) {
                    Ok(()) => (),
                    Err(mpsc::TrySendError::Full(bytes)) => {
                        // Backpressure from ConPTY must not kill the shell.
                        pending = Some(Command::Input(bytes));
                        thread::sleep(Duration::from_millis(1));
                    }
                    Err(mpsc::TrySendError::Disconnected(_)) => return None,
                },
                None => {
                    let _ = self.wake.recv_timeout(Duration::from_millis(50));
                }
            }
        }
        None
    }
}

#[cfg(unix)]
fn retry(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

#[cfg(test)]
mod status_tests;
#[cfg(test)]
#[path = "pty_tests.rs"]
mod tests;
