//! Watch the directory, since editors commonly replace the whole file.
//! Coalesce saves by re-reading the final contents. Never block the compiler
//! on a slow consumer or keep a queue of old builds and their diagnostics.
use super::{Report, Rule, Session, compiler, native};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
use rustix::io::Errno;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::prelude::v1::*;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

type Output = Result<Report, String>;
type Latest = Arc<Mutex<Option<Output>>>;

struct Reporter {
    latest: Latest,
    signal: mpsc::Sender<()>,
}

impl Reporter {
    fn send(&self, result: Output) {
        if let Err(error) = &result {
            std::eprintln!("craft rules: {error}");
        }
        // There is one outstanding notification iff a result is buffered.
        if self.latest.lock().unwrap().replace(result).is_none() {
            let _ = self.signal.send(());
        }
        native::wake();
    }
}

struct Events {
    directory: rustix::fd::OwnedFd,
    stop: UnixStream,
}

impl Events {
    fn start(path: &Path) -> std::io::Result<(Self, UnixStream)> {
        let directory = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?;
        inotify::add_watch(
            &directory,
            path.parent().ok_or(std::io::ErrorKind::InvalidInput)?,
            WatchFlags::CLOSE_WRITE | WatchFlags::MOVED_TO | WatchFlags::DELETE,
        )?;
        let (stop, owner) = UnixStream::pair()?;
        Ok((Self { directory, stop }, owner))
    }

    // Check shutdown while a compiler subprocess was running too.
    fn stopped(&self) -> std::io::Result<bool> {
        let mut fd = [PollFd::new(&self.stop, PollFlags::IN)];
        Ok(poll(&mut fd, Some(&Timespec::default()))? != 0)
    }

    fn wait(&self) -> std::io::Result<bool> {
        let mut fds = [
            PollFd::new(&self.stop, PollFlags::IN),
            PollFd::new(&self.directory, PollFlags::IN),
        ];
        // A periodic rescan covers dropped notifications and saves by
        // software that doesn't trigger inotify on the underlying filesystem.
        let rescan = Timespec {
            tv_sec: 2,
            tv_nsec: 0,
        };
        loop {
            match poll(&mut fds, Some(&rescan)) {
                Err(Errno::INTR) => continue,
                Err(e) => return Err(e.into()),
                Ok(0) => return Ok(true),
                Ok(_) if !fds[0].revents().is_empty() => return Ok(false),
                Ok(_) => {
                    // The contents decide which file changed, including
                    // equal-length edits, queue overflow and rapid undo.
                    rustix::io::read(&self.directory, &mut [0_u8; 8192])?;
                    return Ok(true);
                }
            }
        }
    }

    fn run(
        &self,
        mut session: Session,
        path: &Path,
        initial: String,
        reporter: &Reporter,
    ) -> std::io::Result<()> {
        let mut previous = Some(initial);
        let mut unreadable = false;
        loop {
            match std::fs::read_to_string(path) {
                Ok(source) => {
                    unreadable = false;
                    if previous.as_ref() != Some(&source) {
                        let generation =
                            super::NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let result = compiler::compile(&session.rules, &source, generation);
                        if self.stopped()? {
                            break;
                        }
                        if std::fs::read_to_string(path).ok().as_ref() != Some(&source) {
                            // A save while rustc ran supersedes this build.
                            previous = None;
                            continue;
                        }
                        previous = Some(source);
                        reporter.send(result.and_then(|build| session.publish(generation, build)));
                    }
                }
                Err(e) if !unreadable => {
                    unreadable = true;
                    previous = None;
                    reporter.send(Err(e.to_string()));
                }
                Err(_) => {}
            }
            if !self.wait()? {
                break;
            }
        }
        Ok(())
    }
}

/// Watches one self-contained Rust file on a background thread. Drop the
/// watcher to return to the statically linked implementation at next flush.
/// If the consumer falls behind, only the latest outcome is retained.
pub struct Watcher {
    stop: UnixStream,
    thread: Option<thread::JoinHandle<()>>,
    latest: Latest,
    results: mpsc::Receiver<()>,
}

impl Watcher {
    /// Start watching. Supply the host's compiled source (e.g. include_str!)
    /// so edits between building and starting the process are not lost.
    ///
    /// # Safety
    /// Only watch trusted local Rust sources with a trusted compiler and
    /// build environment. Loading native code may run initializers. Rules
    /// must be pure and panic-free. Do not retain pointers, register
    /// callbacks or destructors, use TLS, spawn threads, export symbols,
    /// or otherwise let execution escape the synchronous scalar call.
    pub unsafe fn start(
        path: impl AsRef<Path>,
        initial_source: &str,
        rules: &[&'static Rule],
    ) -> Result<Self, String> {
        let path = std::path::absolute(path.as_ref()).map_err(|e| e.to_string())?;
        compiler::validate(rules, initial_source)?;
        let session = Session::reserve(rules)?;
        let initial = initial_source.to_owned();
        let (events, stop) = Events::start(&path).map_err(|e| e.to_string())?;
        if !path.is_file() {
            return Err("missing rule source".into());
        }
        let latest = Latest::default();
        let (signal, results) = mpsc::channel();
        let reporter = Reporter {
            latest: latest.clone(),
            signal,
        };
        let worker = thread::Builder::new()
            .name("craft-rules".into())
            .spawn(move || {
                if let Err(e) = events.run(session, &path, initial, &reporter) {
                    reporter.send(Err(e.to_string()));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            stop,
            thread: Some(worker),
            latest,
            results,
        })
    }

    /// Wait for a compile result. The UI itself wakes through its normal
    /// task notifier and need not block on this receiver.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<Output, mpsc::RecvTimeoutError> {
        self.results.recv_timeout(timeout)?;
        Ok(self.latest.lock().unwrap().take().unwrap())
    }

    /// Retrieve a pending compile result without blocking the event loop.
    pub fn try_recv(&self) -> Result<Output, mpsc::TryRecvError> {
        self.results.try_recv()?;
        Ok(self.latest.lock().unwrap().take().unwrap())
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.stop.shutdown(std::net::Shutdown::Both);
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}
