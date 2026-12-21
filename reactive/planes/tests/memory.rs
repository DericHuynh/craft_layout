//! Live heap bytes per thing, both engines, by a counting allocator over
//! two sizes (fixed costs cancel), as craft_reactive's `tests/memory.rs`:
//! `cargo test --release --test memory -- --ignored --nocapture`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicIsize, Ordering};

struct Counting;
static LIVE: AtomicIsize = AtomicIsize::new(0);
static COUNT: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 { LIVE.fetch_add(layout.size() as isize, Ordering::Relaxed); COUNT.fetch_add(1, Ordering::Relaxed); unsafe { System.alloc(layout) } }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) { LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed); COUNT.fetch_sub(1, Ordering::Relaxed); unsafe { System.dealloc(ptr, layout) } }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 { LIVE.fetch_add(size as isize - layout.size() as isize, Ordering::Relaxed); unsafe { System.realloc(ptr, layout, size) } }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// Bytes and allocations per unit, made by `measure(n)` at two sizes.
fn per(measure: impl Fn(usize) -> (isize, isize)) -> (f64, f64) {
    let (a, b) = (measure(4100), measure(8200));
    ((b.0 - a.0) as f64 / 4100.0, (b.1 - a.1) as f64 / 4100.0)
}

fn snapshot() -> (isize, isize) { (LIVE.load(Ordering::Relaxed), COUNT.load(Ordering::Relaxed)) }

macro_rules! craft { ($n:ident, $cx:ident, $body:block) => { per(|$n| craft_reactive::root(|$cx| { let s = snapshot(); $body; let e = snapshot(); (e.0 - s.0, e.1 - s.1) })) } }
macro_rules! planes { ($n:ident, $cx:ident, $body:block) => { per(|$n| craft_planes::root(|$cx| { let s = snapshot(); $body; let e = snapshot(); (e.0 - s.0, e.1 - s.1) })) } }

fn row(name: &str, theirs: (f64, f64), ours: (f64, f64)) {
    println!("{name:<44} {:>8.1} B {:>5.2} al. {:>8.1} B {:>5.2} al. {:>6.1}x", theirs.0, theirs.1, ours.0, ours.1, theirs.0 / ours.0.max(0.01));
}

#[test]
#[ignore]
fn costs() {
    use craft_reactive::Chain;
    println!("{:<44} {:>19} {:>19}", "", "craft_reactive", "craft_planes");
    row("input u64",
        craft!(n, cx, { let v: Vec<_> = (0..n as u64).map(|i| cx.input(i)).collect(); black_box(v); }),
        planes!(n, cx, { let v: Vec<_> = (0..n as u64).map(|i| cx.input(i)).collect(); black_box(v); }));
    row("derive over one input (with the input)",
        craft!(n, cx, { for i in 0..n as u64 { let x = cx.input(i); let d = cx.derive(move |cx| cx[x] + 1); black_box(cx[d]); } }),
        planes!(n, cx, { for i in 0..n as u64 { let x = cx.input(i); let d = cx.derive(move |cx| cx[x] + 1); black_box(cx[d]); } }));
    row("effect over one input (with the input)",
        craft!(n, cx, { for i in 0..n as u64 { let x = cx.input(i); cx.effect(move |cx| cx[x], |_, v| { black_box(v); }); } cx.flush(); }),
        planes!(n, cx, { for i in 0..n as u64 { let x = cx.input(i); cx.effect(move |cx| cx[x], |_, v| { black_box(v); }); } cx.flush(); }));
    row("bool flag at its default (input / state)",
        craft!(n, cx, { let v: Vec<_> = (0..n).map(|_| cx.input(false)).collect(); black_box(v); }),
        planes!(n, cx, { let v: Vec<_> = (0..n).map(|_| cx.state::<bool>()).collect(); black_box(v); }));
    row("keyed entry u32 -> u64, unread",
        craft!(n, cx, { let c = cx.keyed::<u32, u64>(); for i in 0..n as u32 { cx.insert(c, i, i as u64); } }),
        planes!(n, cx, { let c = cx.keyed::<u32, u64>(); for i in 0..n as u32 { cx.insert(c, i, i as u64); } }));
    row("keyed entry, read by key in a derive",
        craft!(n, cx, { let c = cx.keyed::<u32, u64>(); for i in 0..n as u32 { cx.insert(c, i, i as u64); } for i in 0..n as u32 { let d = cx.derive(move |cx| cx.get(c, &i).copied()); black_box(cx[d]); } }),
        planes!(n, cx, { let c = cx.keyed::<u32, u64>(); for i in 0..n as u32 { cx.insert(c, i, i as u64); } for i in 0..n as u32 { let d = cx.derive(move |cx| cx.get(c, &i).copied()); black_box(cx[d]); } }));
    row("keyed entry under map + sum",
        craft!(n, cx, { let c = cx.keyed::<u32, u64>(); for i in 0..n as u32 { cx.insert(c, i, i as u64); } let s = c.incremental().map(|_, _, &v| v * 2).sum(cx); black_box(cx[s]); }),
        planes!(n, cx, { let c = cx.keyed::<u32, u64>(); for i in 0..n as u32 { cx.insert(c, i, i as u64); } let s = c.incremental().map(|_, _, &v| v * 2).sum(cx); black_box(cx[s]); }));
    row("keyed entry under map + sum, reading a cell",
        craft!(n, cx, { let c = cx.keyed::<u32, u64>(); let k = cx.input(3u64); for i in 0..n as u32 { cx.insert(c, i, i as u64); } let s = c.incremental().map(move |cx, _, &v| v * cx[k]).sum(cx); black_box(cx[s]); }),
        planes!(n, cx, { let c = cx.keyed::<u32, u64>(); let k = cx.input(3u64); for i in 0..n as u32 { cx.insert(c, i, i as u64); } let s = c.incremental().map(move |cx, _, &v| v * cx[k]).sum(cx); black_box(cx[s]); }));
    row("family member u32 -> u64 (read)",
        craft!(n, cx, { let x = cx.input(2u64); let f = cx.family(move |cx, &k: &u32| cx[x] * k as u64); for i in 0..n as u32 { black_box(*cx.at(f, &i)); } }),
        planes!(n, cx, { let x = cx.input(2u64); let f = cx.family(move |cx, &k: &u32| cx[x] * k as u64); for i in 0..n as u32 { black_box(*cx.at(f, &i)); } }));
}
