//! Tasks and actions that finished in a scope that lives on leave nothing.
use craft_planes::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

struct Count;
static LIVE: AtomicIsize = AtomicIsize::new(0);
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { LIVE.fetch_add(l.size() as isize, Relaxed); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { LIVE.fetch_sub(l.size() as isize, Relaxed); unsafe { System.dealloc(p, l) } }
}
#[global_allocator]
static A: Count = Count;

fn grows(work: impl Fn(&mut Cx)) -> isize {
    let mut cx: Cx = Cx::new();
    let cx = &mut cx;
    let (scope, _) = cx.scope(|_| ());
    for _ in 0..100 { cx.enter(scope, |cx| work(cx)); }
    cx.flush();
    let before = LIVE.load(Relaxed);
    for _ in 0..20_000 { cx.enter(scope, |cx| work(cx)); }
    cx.flush();
    let after = LIVE.load(Relaxed);
    after - before
}
#[test]
fn nothing_is_left() {
    let task = grows(|cx| { cx.task(async { 1 }, |_, _| {}); });
    let action = grows(|cx| { cx.action(|_| async { 1 }, |_, _| {}); });
    assert!(task < 20_000 && action < 20_000, "20,000 finished tasks left {task} bytes, actions {action}");
}
