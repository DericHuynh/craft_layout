//! Delivering alerts: a command per alert, tried again when it fails.

use crate::monitor::Notice;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::future::Future;
use std::io::Write;
use std::pin::Pin;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

pub type Answer = Pin<Box<dyn Future<Output = Result<(), String>>>>;

/// Where alerts go.
pub struct Channel {
    pub send: Box<dyn Fn(&Notice) -> Answer>,
    /// How often one is tried, and the wait after the first failure, which
    /// doubles each time.
    pub tries: u32,
    pub wait: Duration,
    pub timer: Timer,
}

impl Channel {
    /// Alerts are only logged.
    pub fn none() -> Channel {
        Channel { send: Box::new(|_| Box::pin(async { Ok(()) })), tries: 1, wait: Duration::ZERO, timer: Timer::default() }
    }

    /// Runs `command` in a shell for each alert, on a thread: its text on
    /// standard input, `PULSE_SERVICE` and `PULSE_HEALTH` in the
    /// environment. A failing exit is tried again.
    pub fn command(command: String) -> Channel {
        let send = move |notice: &Notice| -> Answer {
            let mut shell = Command::new("sh");
            shell.args(["-c", &command]).env("PULSE_SERVICE", &*notice.service).env("PULSE_HEALTH", notice.health.to_string());
            shell.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
            let text = format!("{} {}\n", notice.service, notice.text);
            let (done, answer) = promise();
            std::thread::spawn(move || done(run(shell, &text)));
            Box::pin(answer)
        };
        Channel { send: Box::new(send), tries: 5, wait: Duration::from_millis(500), timer: Timer::default() }
    }
}

fn run(mut shell: Command, text: &str) -> Result<(), String> {
    let mut child = shell.spawn().map_err(|e| e.to_string())?;
    // A command that does not read its input is no failure.
    let _ = child.stdin.take().unwrap().write_all(text.as_bytes());
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    Err(format!("{}: {}", out.status, said.trim()))
}

/// Sends a notice until it goes through: the try that did.
pub(crate) async fn deliver(channel: Rc<Channel>, notice: Notice) -> Result<u32, String> {
    let mut wait = channel.wait;
    let mut attempt = 1;
    loop {
        match (channel.send)(&notice).await {
            Ok(()) => return Ok(attempt),
            Err(why) if attempt >= channel.tries => return Err(format!("{why} ({attempt} tries)")),
            Err(_) => channel.timer.after(wait).await,
        }
        attempt += 1;
        wait *= 2;
    }
}

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
}

/// A future answered by the function, from any thread.
pub fn promise<T: Send + 'static>() -> (impl FnOnce(T) + Send, impl Future<Output = T>) {
    let slot = Arc::new(Mutex::new(Slot { value: None, waker: None }));
    let theirs = slot.clone();
    let done = move |value| {
        let waker = {
            let mut s = theirs.lock().unwrap();
            s.value = Some(value);
            s.waker.take()
        };
        // Not under the lock: waking may poll.
        if let Some(w) = waker {
            w.wake()
        }
    };
    (done, Promise(slot))
}

struct Promise<T>(Arc<Mutex<Slot<T>>>);

impl<T> Future for Promise<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut s = self.0.lock().unwrap();
        match s.value.take() {
            Some(v) => Poll::Ready(v),
            None => {
                s.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// Futures that wait, on one thread made at first use.
#[derive(Clone, Default)]
pub struct Timer(Arc<(Mutex<Alarms>, Condvar)>);

#[derive(Default)]
struct Alarms {
    running: bool,
    made: u64,
    queue: BinaryHeap<Reverse<Alarm>>,
}

struct Alarm {
    at: Instant,
    order: u64,
    ring: Box<dyn FnOnce(()) + Send>,
}
impl PartialEq for Alarm {
    fn eq(&self, o: &Self) -> bool {
        self.order == o.order
    }
}
impl Eq for Alarm {}
impl PartialOrd for Alarm {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Alarm {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        (self.at, self.order).cmp(&(o.at, o.order))
    }
}

impl Timer {
    pub fn after(&self, wait: Duration) -> impl Future<Output = ()> + use<> {
        let (ring, rung) = promise();
        let mut a = self.0.0.lock().unwrap();
        a.made += 1;
        let order = a.made;
        a.queue.push(Reverse(Alarm { at: Instant::now() + wait, order, ring: Box::new(ring) }));
        if !std::mem::replace(&mut a.running, true) {
            let timer = self.clone();
            std::thread::spawn(move || timer.run());
        }
        self.0.1.notify_one();
        rung
    }

    fn run(&self) {
        let (alarms, changed) = &*self.0;
        let mut a = alarms.lock().unwrap();
        loop {
            let now = Instant::now();
            a = match a.queue.peek().map(|r| r.0.at) {
                None => changed.wait(a).unwrap(),
                Some(at) if at > now => changed.wait_timeout(a, at - now).unwrap().0,
                Some(_) => {
                    let alarm = a.queue.pop().unwrap().0;
                    drop(a);
                    (alarm.ring)(());
                    alarms.lock().unwrap()
                }
            };
        }
    }
}
