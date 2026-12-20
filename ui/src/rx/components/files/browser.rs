//! Browser file capabilities. A request belongs to its future, and a
//! JavaScript File belongs to its last Rust handle, including a pending read.
use super::{File, FileError, FileHandle, FileSelection, Source};
use crate::json::Value;
use alloc::{
    collections::{BTreeMap, VecDeque},
    rc::Rc,
    string::String,
    vec::Vec,
};
use core::{
    cell::RefCell,
    future::Future,
    pin::Pin,
    task::{Context, Poll, Waker},
};

pub(super) struct Lease(u32);
impl Drop for Lease {
    fn drop(&mut self) {
        HOST.with(|host| {
            host.borrow_mut()
                .queue
                .push_back(Value::object([("release", Value::Number(self.0 as f64))]))
        });
    }
}
impl Lease {
    pub(super) async fn read(&self, offset: u64, len: usize) -> Result<Vec<u8>, FileError> {
        let request = request(|id| {
            Value::object([
                ("id", id),
                ("read", Value::Number(self.0 as f64)),
                ("offset", Value::Number(offset as f64)),
                ("length", Value::Number(len as f64)),
            ])
        });
        match request.await? {
            Reply::Bytes(data) => Ok(data),
            Reply::Selection(_) => Err(FileError::Read),
        }
    }
}

pub(crate) fn browser_pick(options: super::FileOptions) -> super::FileDialog {
    // Enqueue immediately. The host must call showPicker inside the gesture.
    let request = request(|id| {
        Value::object([
            ("id", id),
            ("pick", Value::str(options.accept.join(","))),
            ("multiple", Value::Bool(options.multiple)),
        ])
    });
    alloc::boxed::Box::pin(async move {
        match request.await? {
            Reply::Selection(files) => files,
            Reply::Bytes(_) => Err(FileError::Read),
        }
    })
}

pub(crate) fn browser_files(value: &Value) -> FileSelection {
    let Value::Array(files) = value else {
        return Err(FileError::Read);
    };
    files
        .iter()
        .map(|item| {
            let string = |field| {
                item.get(field)
                    .and_then(Value::as_str)
                    .map(String::from)
                    .ok_or(FileError::Read)
            };
            let number = |field| match item.get(field) {
                Some(Value::Number(n))
                    if (0.0..=9_007_199_254_740_991.0).contains(n) && *n == *n as u64 as f64 =>
                {
                    Ok(*n as u64)
                }
                _ => Err(FileError::Read),
            };
            Ok(FileHandle(Rc::new(File {
                name: string("name")?,
                mime: string("type")?,
                size: number("size")?,
                source: Source::Browser(Lease(
                    number("id")?.try_into().map_err(|_| FileError::Read)?,
                )),
            })))
        })
        .collect()
}

enum Reply {
    Bytes(Vec<u8>),
    Selection(FileSelection),
}
type Response = Result<Reply, FileError>;

#[derive(Default)]
struct Pending {
    value: Option<Response>,
    wake: Option<Waker>,
}
#[derive(Default)]
struct Host {
    next: u32,
    pending: BTreeMap<u32, Pending>,
    queue: VecDeque<Value>,
}
crate::local::ui_local! {
    static HOST: RefCell<Host> = RefCell::new(Host::default());
}

struct Request(u32);
fn request(build: impl FnOnce(Value) -> Value) -> Request {
    HOST.with(|host| {
        let mut host = host.borrow_mut();
        let id = host.next.wrapping_add(1);
        host.next = id;
        host.pending.insert(id, Pending::default());
        host.queue.push_back(build(Value::Number(id as f64)));
        Request(id)
    })
}

impl Future for Request {
    type Output = Response;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Response> {
        HOST.with(|host| {
            let mut host = host.borrow_mut();
            let slot = host.pending.get_mut(&self.0).unwrap();
            if let Some(reply) = slot.value.take() {
                return Poll::Ready(reply);
            }
            slot.wake = Some(cx.waker().clone());
            Poll::Pending
        })
    }
}
impl Drop for Request {
    fn drop(&mut self) {
        // Drop unclaimed replies outside the borrow (they may release leases).
        let _ = HOST.with(|host| host.borrow_mut().pending.remove(&self.0));
    }
}

pub(crate) fn next_file_request() -> Option<String> {
    HOST.with(|host| {
        let mut host = host.borrow_mut();
        while let Some(request) = host.queue.pop_front() {
            if let Some(Value::Number(id)) = request.get("id")
                && !host.pending.contains_key(&(*id as u32))
            {
                continue;
            }
            return Some(request.to_json());
        }
        None
    })
}

pub(crate) fn finish_file_request(id: u32, kind: u32, data: Vec<u8>) {
    let reply = match kind {
        0 => Err(FileError::Cancelled),
        1 => Ok(Reply::Selection(
            core::str::from_utf8(&data)
                .ok()
                .and_then(|s| crate::json::parse(s).ok())
                .ok_or(FileError::Read)
                .and_then(|files| browser_files(&files)),
        )),
        2 => Ok(Reply::Bytes(data)),
        _ => Err(FileError::Read),
    };
    // A reply arriving after cancellation releases its own files.
    let wake = HOST.with(|host| {
        let mut host = host.borrow_mut();
        let slot = host.pending.get_mut(&id)?;
        slot.value = Some(reply);
        slot.wake.take()
    });
    if let Some(waker) = wake {
        waker.wake();
    }
}
