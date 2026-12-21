//! No allocation on reads or steady-state writes (§21).

use craft_reactive::Chain;
use craft_reactive::root;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;
thread_local!(static COUNT: Cell<usize> = const { Cell::new(0) });
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT.try_with(|c| c.set(c.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) { unsafe { System.dealloc(ptr, layout) } }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

fn allocations(f: impl FnOnce()) -> usize {
    let before = COUNT.with(Cell::get);
    f();
    COUNT.with(Cell::get) - before
}

#[test]
fn steady_state_writes_and_reads_do_not_allocate() {
    root(|cx| {
        let a = cx.input(1i64);
        let b = cx.input(2i64);
        let sum = cx.derive(|cx| cx[a] + cx[b]);
        let label = cx.derive(|cx| if cx[sum] % 2 == 0 { cx[a] } else { cx[b] });
        let watched = std::rc::Rc::new(Cell::new(0));
        let w = watched.clone();
        cx.effect(|cx| cx[label], move |_, v| w.set(v));
        // Warm up: buffers reach their steady sizes.
        for i in 0..4 { cx.transaction(|cx| { cx[a] = i; cx[b] += 1; }); let _ = cx[label]; }
        let n = allocations(|| {
            for i in 0..1000 {
                cx.transaction(|cx| { cx[a] = i; cx[b] += 1; });
                let _ = cx[label];
                let _ = cx[sum];
            }
        });
        assert_eq!(n, 0, "{n} allocations in 1000 transactions");
        let tasks = cx.keyed::<u32, i64>();
        for k in 0..10 { cx.insert(tasks, k, 0); }
        let total = tasks.incremental().sum(cx);
        let one = cx.derive(|cx| cx.get(tasks, &3).copied());
        for _ in 0..4 { *cx.get_mut(tasks, &3).unwrap() += 1; let _ = (cx[total], cx[one]); }
        let n = allocations(|| {
            for _ in 0..1000 { *cx.get_mut(tasks, &3).unwrap() += 1; let _ = (cx[total], cx[one]); }
        });
        assert_eq!(n, 0, "{n} allocations in 1000 entry writes");
    });
}
