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

#[derive(PartialEq, Clone, Debug, Default, Model)]
pub struct Note { pub title: u32, pub done: bool }

fn growth(cx: &mut Cx, mut f: impl FnMut(&mut Cx, u32)) -> isize {
    for k in 0..2000 { f(cx, k); }
    let b = LIVE.load(Relaxed);
    for k in 2000..22000 { f(cx, k); }
    (LIVE.load(Relaxed) - b) / 20000
}

#[test]
fn cells_of_entries_that_are_not_there_leave_nothing() {
    root(|cx| {
        let c = cx.keyed::<u32, Note>();
        let removed = growth(cx, |cx, k| { cx.insert(c, k, Note::default()); cx.remove(c, &k); let _ = cx.cells_of(c, &k); });
        let c = cx.keyed::<u32, Note>();
        let missing = growth(cx, |cx, k| { let _ = cx.cells_of(c, &k); });
        assert!(removed < 8 && missing < 8, "{removed} bytes kept for each asked of just after its removal, {missing} for each never there");
    });
}
