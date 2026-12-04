use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering::Relaxed};
struct C; static B: AtomicIsize = AtomicIsize::new(0); static N: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for C {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { B.fetch_add(l.size() as isize, Relaxed); N.fetch_add(1, Relaxed); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { B.fetch_sub(l.size() as isize, Relaxed); unsafe { System.dealloc(p, l) } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { B.fetch_add(n as isize - l.size() as isize, Relaxed); N.fetch_add(1, Relaxed); unsafe { System.realloc(p, l, n) } }
}
#[global_allocator] static A: C = C;
fn main() {
    const K: u32 = 100_000;
    craft_reactive::root(|cx| {
        let keyed = cx.keyed::<u32, reactive_compare::CraftModel>();
        let (b, n) = (B.load(Relaxed), N.load(Relaxed));
        for k in 0..K { cx.insert(keyed, k, reactive_compare::CraftModel { a: k as u64, b: 0 }); }
        println!("entry (2-field model): {:.1} B, {:.2} allocs", (B.load(Relaxed) - b) as f64 / K as f64, (N.load(Relaxed) - n) as f64 / K as f64);
        let (b, n) = (B.load(Relaxed), N.load(Relaxed));
        for k in 0..K { let e = cx.entry(keyed, k); std::hint::black_box(cx[e.a]); }
        println!("its field cells, once asked for: {:.1} B, {:.2} allocs", (B.load(Relaxed) - b) as f64 / K as f64, (N.load(Relaxed) - n) as f64 / K as f64);
        let (b, n) = (B.load(Relaxed), N.load(Relaxed));
        let readers: Vec<_> = (0..K).map(|k| { let e = cx.entry(keyed, k); cx.derive(move |cx| cx[e.a] * 2) }).collect();
        for &r in &readers { std::hint::black_box(cx[r]); }
        println!("a reader of one field per entry: {:.1} B, {:.2} allocs", (B.load(Relaxed) - b) as f64 / K as f64, (N.load(Relaxed) - n) as f64 / K as f64);
    });
}
