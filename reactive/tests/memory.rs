//! FAMILIES.md step 0: live heap bytes per reactive thing, by a counting
//! allocator over two sizes (fixed costs cancel). Run natively and on
//! wasm32 (where `usize` is 4 bytes):
//! `cargo test --release --test memory -- --ignored --nocapture`, and with
//! `CARGO_TARGET_WASM32_WASIP1_RUNNER="node ../tools/wasi-run.mjs"
//! cargo test --release --target wasm32-wasip1 --test memory -- --ignored --nocapture`.
use craft_reactive::{root, Chain, Cx};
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

/// Bytes and allocations per unit: `build(cx, n)` makes n units, measured
/// at two sizes. Vectors grow by doubling, so the sizes are a power of two
/// apart and both just past one (each doubling then counted the same).
fn per(name: &str, build: impl Fn(&mut Cx<'_, '_>, usize)) {
    let measure = |n: usize| root(|cx| {
        let (bytes, allocs) = (LIVE.load(Ordering::Relaxed), COUNT.load(Ordering::Relaxed));
        build(cx, n);
        (LIVE.load(Ordering::Relaxed) - bytes, COUNT.load(Ordering::Relaxed) - allocs)
    });
    let (a, b) = (measure(4100), measure(8200));
    println!("{name:<48} {:>7.1} B  {:>5.2} allocations", (b.0 - a.0) as f64 / 4100.0, (b.1 - a.1) as f64 / 4100.0);
}

#[test]
#[ignore]
fn costs() {
    println!("usize is {} bytes", core::mem::size_of::<usize>());
    per("input u64", |cx, n| { let v: Vec<_> = (0..n as u64).map(|i| cx.input(i)).collect(); black_box(v); });
    per("derive over one input (read once)", |cx, n| for i in 0..n as u64 { let x = cx.input(i); let d = cx.derive(move |cx| cx[x] + 1); black_box(cx[d]); });
    per("  (an input alone, to subtract)", |cx, n| for i in 0..n as u64 { let x = cx.input(i); black_box(x); });
    per("effect over one input", |cx, n| for i in 0..n as u64 { let x = cx.input(i); cx.effect(move |cx| cx[x], |_, v| { black_box(v); }); });
    per("binding over one input (a family's slot)", |cx, n| { let family = cx.bindings(|_, _: &mut u32, _: &u64| {}); for i in 0..n as u64 { let x = cx.input(i); family.bind(cx, i as u32, move |cx| cx[x]); } });
    per("scoped effect over one input, in one scope", |cx, n| { cx.scope(|cx| for i in 0..n as u64 { let x = cx.input(i); cx.effect(move |cx| cx[x], |_, v| { black_box(v); }); }); });
    per("scoped binding over one input, in one scope", |cx, n| { let family = cx.bindings(|_, _: &mut u32, _: &u64| {}); cx.scope(|cx| for i in 0..n as u64 { let x = cx.input(i); cx.bind(family, i as u32, move |cx| cx[x]); }); });
    per("keyed entry u32 -> u64, unread", |cx, n| { let c = cx.keyed::<u32, u64>(); for i in 0..n as u32 { cx.insert(c, i, i as u64); } });
    per("keyed entry, read by key in a derive", |cx, n| { let c = cx.keyed::<u32, u64>(); for i in 0..n as u32 { cx.insert(c, i, i as u64); } for i in 0..n as u32 { let d = cx.derive(move |cx| cx.get(c, &i).copied()); black_box(cx[d]); } });
    per("keyed entry under map + sum", |cx, n| { let c = cx.keyed::<u32, u64>(); for i in 0..n as u32 { cx.insert(c, i, i as u64); } let s = c.incremental().map(|_, _, &v| v * 2).sum(cx); black_box(cx[s]); });
    per("keyed entry under map + sum, reading a cell", |cx, n| { let c = cx.keyed::<u32, u64>(); let k = cx.input(3u64); for i in 0..n as u32 { cx.insert(c, i, i as u64); } let s = c.incremental().map(move |cx, _, &v| v * cx[k]).sum(cx); black_box(cx[s]); });
    per("keyed entry under map + collect", |cx, n| { let c = cx.keyed::<u32, u64>(); for i in 0..n as u32 { cx.insert(c, i, i as u64); } let out = c.incremental().map(|_, _, &v| v * 2).collect(cx); black_box(cx.len(out)); });
    per("keyed entry under sort_by_key + first", |cx, n| { let c = cx.keyed::<u32, u64>(); for i in 0..n as u32 { cx.insert(c, i, i as u64); } let f = c.incremental().sort_by_key(|_, _, &v| v).first(cx); black_box(cx[f].is_some()); });
    per("family member u32 -> u64 (read)", |cx, n| { let x = cx.input(2u64); let f = cx.family(move |cx, &k: &u32| cx[x] * k as u64); for i in 0..n as u32 { black_box(*cx.at(f, &i)); } });
}
