//! A single-threaded executor for the UI's async work, with a clock the
//! backend drives: the headless harness advances it virtually, so async
//! examples and tests are deterministic. Wakers carry only a task id and
//! push it to the UI's ready queue; they are woken on the UI thread.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::task::Wake;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};
use slotmap::{SlotMap, new_key_type};

new_key_type! { struct TaskId; }

/// A task, as a scope records it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TaskKey(TaskId);

/// Drop `tasks` unfinished (their scope is going).
pub(crate) fn cancel(tasks: Vec<TaskKey>) {
    for TaskKey(id) in tasks {
        // Dropped outside the executor's borrow: its destructor is user code.
        let task = EXECUTOR.with(|executor| executor.tasks.borrow_mut().remove(id));
        drop(task);
    }
}

type Task = Pin<Box<dyn Future<Output = ()>>>;

#[derive(Default)]
struct Executor {
    tasks: RefCell<SlotMap<TaskId, Option<Task>>>,
    ready: RefCell<Vec<TaskId>>,
    timers: RefCell<Vec<(f64, Waker)>>,
    now: Cell<f64>,
}

ui_local! {
    static EXECUTOR: Executor = Executor::default();
}

struct TaskWaker {
    id: TaskId,
}

impl Wake for TaskWaker {
    fn wake(self: Arc<Self>) {
        EXECUTOR.with(|executor| executor.ready.borrow_mut().push(self.id));
    }
}

/// Run `future` on the UI thread, in `scope`: when the scope is disposed,
/// the task is dropped unfinished. It is polled when it is woken.
///
/// # Safety
/// `future` borrows only what outlives `scope` (or, without a scope, it
/// borrows nothing that ends).
pub(crate) unsafe fn spawn_raw<'a>(scope: Option<super::RawScope>, future: impl Future<Output = ()> + 'a) {
    let boxed: Pin<Box<dyn Future<Output = ()> + 'a>> = Box::pin(future);
    // SAFETY: the caller's contract; the task is removed when its scope is
    // disposed, before the scope's memory is freed.
    let task: Task = unsafe { core::mem::transmute::<Pin<Box<dyn Future<Output = ()> + 'a>>, Task>(boxed) };
    let id = EXECUTOR.with(|executor| {
        let id = executor.tasks.borrow_mut().insert(Some(task));
        executor.ready.borrow_mut().push(id);
        id
    });
    if let Some(scope) = scope {
        let kept = super::rt(|rt| {
            rt.with_data(scope.0, |data| {
                // Forget the scope's finished tasks, then record this one.
                EXECUTOR.with(|executor| {
                    let tasks = executor.tasks.borrow();
                    data.tasks.retain(|TaskKey(task)| tasks.contains_key(*task));
                });
                data.tasks.push(TaskKey(id));
            })
        });
        // The scope is gone: the task never runs.
        if kept.is_none() {
            cancel(alloc::vec![TaskKey(id)]);
        }
    }
    super::rt(|rt| rt.request_flush());
}

/// Poll every woken task once. Returns whether any task ran.
pub(crate) fn poll_tasks() -> bool {
    // A poll may dispose the task's own scope: its memory waits.
    let _hold = super::Hold::new();
    let ready: Vec<TaskId> = EXECUTOR.with(|executor| core::mem::take(&mut *executor.ready.borrow_mut()));
    let mut ran = false;
    for id in ready {
        let task = EXECUTOR.with(|executor| executor.tasks.borrow_mut().get_mut(id).and_then(Option::take));
        let Some(mut task) = task else { continue };
        ran = true;
        let waker = Waker::from(Arc::new(TaskWaker { id }));
        let done = task.as_mut().poll(&mut Context::from_waker(&waker)).is_ready();
        EXECUTOR.with(|executor| {
            let mut tasks = executor.tasks.borrow_mut();
            if done {
                tasks.remove(id);
            } else if let Some(slot) = tasks.get_mut(id) {
                *slot = Some(task);
            }
        });
    }
    ran
}

/// The UI clock in milliseconds.
pub fn now() -> f64 {
    EXECUTOR.with(|executor| executor.now.get())
}

/// The earliest pending timer deadline.
pub(crate) fn next_timer() -> Option<f64> {
    EXECUTOR.with(|executor| executor.timers.borrow().iter().map(|(deadline, _)| *deadline).reduce(f64::min))
}

/// Move the clock to `time` and wake the timers that are due.
pub(crate) fn advance_time(time: f64) {
    let due: Vec<Waker> = EXECUTOR.with(|executor| {
        executor.now.set(executor.now.get().max(time));
        let now = executor.now.get();
        let mut timers = executor.timers.borrow_mut();
        let (due, rest): (Vec<_>, Vec<_>) = timers.drain(..).partition(|(deadline, _)| *deadline <= now);
        *timers = rest;
        due.into_iter().map(|(_, waker)| waker).collect()
    });
    for waker in due {
        waker.wake();
    }
}

/// A future that completes `ms` milliseconds of UI time from now.
pub fn sleep(ms: f64) -> impl Future<Output = ()> {
    Sleep { deadline: now() + ms }
}

struct Sleep {
    deadline: f64,
}

impl Future for Sleep {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        EXECUTOR.with(|executor| {
            if executor.now.get() >= self.deadline {
                Poll::Ready(())
            } else {
                executor.timers.borrow_mut().push((self.deadline, cx.waker().clone()));
                Poll::Pending
            }
        })
    }
}
