//! Live heap bytes per thing, Dioxus' signals against craft_reactive and
//! craft_planes, by a counting allocator, at two sizes (the difference over
//! the extra things): `cargo run --release --features dioxus --example dioxus_memory`.

include!("common/dioxus.rs");

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicIsize, Ordering};

static LIVE: AtomicIsize = AtomicIsize::new(0);
static COUNT: AtomicIsize = AtomicIsize::new(0);

struct Counting;
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 { LIVE.fetch_add(layout.size() as isize, Ordering::Relaxed); COUNT.fetch_add(1, Ordering::Relaxed); unsafe { System.alloc(layout) } }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) { LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed); COUNT.fetch_sub(1, Ordering::Relaxed); unsafe { System.dealloc(ptr, layout) } }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 { LIVE.fetch_add(size as isize - layout.size() as isize, Ordering::Relaxed); unsafe { System.realloc(ptr, layout, size) } }
}

#[global_allocator]
static ALLOC: Counting = Counting;

fn snapshot() -> (isize, isize) { (LIVE.load(Ordering::Relaxed), COUNT.load(Ordering::Relaxed)) }

/// Bytes and allocations per thing: `measure(n)` at two sizes.
fn per(measure: impl Fn(usize) -> (isize, isize)) -> (f64, f64) {
    let (a, b) = (measure(4100), measure(8200));
    ((b.0 - a.0) as f64 / 4100.0, (b.1 - a.1) as f64 / 4100.0)
}

/// What `body` keeps live, in a fresh app (Dioxus: everything is owned by
/// the app scope; its tasks run once, as after a frame).
fn dioxus(n: usize, body: impl Fn(usize)) -> (isize, isize) {
    let mut dx = Dx::new();
    let s = snapshot();
    dx.in_app(|| body(n));
    dx.process();
    let e = snapshot();
    drop(dx);
    (e.0 - s.0, e.1 - s.1)
}

macro_rules! engine { ($root:path, $n:ident, $cx:ident, $body:block) => { per(|$n| $root(|$cx| { let s = snapshot(); $body; let e = snapshot(); (e.0 - s.0, e.1 - s.1) })) } }

fn row(name: &str, d: (f64, f64), r: (f64, f64), p: (f64, f64)) {
    println!("{name:<40} {:>7.1} B {:>4.1} al. {:>7.1} B {:>4.1} al. {:>7.1} B {:>4.1} al. {:>6.1}x", d.0, d.1, r.0, r.1, p.0, p.1, d.0 / p.0.max(0.01));
}

fn main() {
    println!("{:<40} {:>17} {:>17} {:>17} {:>7}", "live heap per thing", "dioxus", "craft_reactive", "craft_planes", "planes");
    row("signal / input u64",
        per(|n| dioxus(n, |n| { let v: Vec<_> = (0..n as u64).map(Signal::new).collect(); std::mem::forget(v); })),
        engine!(craft_reactive::root, n, cx, { let v: Vec<_> = (0..n as u64).map(|i| cx.input(i)).collect(); black_box(v); }),
        engine!(craft_planes::root, n, cx, { let v: Vec<_> = (0..n as u64).map(|i| cx.input(i)).collect(); black_box(v); }));
    row("memo over one signal (with it, read)",
        per(|n| dioxus(n, |n| for i in 0..n as u64 { let a = Signal::new(i); let m = Memo::new(move || a() + 1); black_box(m()); })),
        engine!(craft_reactive::root, n, cx, { for i in 0..n as u64 { let x = cx.input(i); let d = cx.derive(move |cx| cx[x] + 1); black_box(cx[d]); } }),
        engine!(craft_planes::root, n, cx, { for i in 0..n as u64 { let x = cx.input(i); let d = cx.derive(move |cx| cx[x] + 1); black_box(cx[d]); } }));
    row("effect over one signal (with it, run)",
        per(|n| dioxus(n, |n| for i in 0..n as u64 { let a = Signal::new(i); effect(move || { black_box(a()); }); })),
        engine!(craft_reactive::root, n, cx, { for i in 0..n as u64 { let x = cx.input(i); cx.effect(move |cx| cx[x], |_, v| { black_box(v); }); } cx.flush(); }),
        engine!(craft_planes::root, n, cx, { for i in 0..n as u64 { let x = cx.input(i); cx.effect(move |cx| cx[x], |_, v| { black_box(v); }); } cx.flush(); }));
    row("memos over one shared signal (/memo)",
        per(|n| dioxus(n, |n| { let a = Signal::new(1u64); for i in 0..n as u64 { let m = Memo::new(move || a() * i); black_box(m()); } })),
        engine!(craft_reactive::root, n, cx, { let x = cx.input(1u64); for i in 0..n as u64 { let d = cx.derive(move |cx| cx[x] * i); black_box(cx[d]); } }),
        engine!(craft_planes::root, n, cx, { let x = cx.input(1u64); for i in 0..n as u64 { let d = cx.derive(move |cx| cx[x] * i); black_box(cx[d]); } }));
}
