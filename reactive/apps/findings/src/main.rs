//! What building `sheet` and `pulse` found in `craft_planes`, each measured.
//! `cargo run --release` prints them; run it again after a fix.
//! See `reports/2026-12-22-planes-core-review.md`.

use craft_planes::{Cx, root};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

struct Counted;
static LIVE: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        LIVE.fetch_add(l.size(), Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size(), Relaxed);
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static HEAP: Counted = Counted;

/// Scopes that own `build`'s cells, made and disposed one after another.
fn churn(name: &str, build: impl Fn(&mut Cx, u64)) {
    root(|cx| {
        for (from, to) in [(0u64, 1_000), (1_000, 10_000), (10_000, 20_000)] {
            let start = Instant::now();
            for n in from..to {
                let (scope, ()) = cx.scope(|cx| build(cx, n));
                cx.flush();
                cx.dispose(scope);
            }
            println!("   {name:<22} {to:>6} disposed  {:>11} bytes held  {:>7} ns each", LIVE.load(Relaxed), start.elapsed().as_nanos() / (to - from) as u128);
        }
    });
}

/// A member read first when it is `depth` reads deep.
fn first_read(depth: u32) {
    root(|cx| {
        let depths = cx.recursive_family(|cx, this, k: &u32| if *k == 0 { 0u32 } else { cx.at(this, &(k - 1)) + 1 });
        assert_eq!(*cx.at(depths, &depth), depth);
    });
}

fn main() {
    if let Some(depth) = std::env::args().nth(1) {
        return first_read(depth.parse().unwrap());
    }

    println!("1. A disposed scope's collections and families stay");
    churn("input, derive, effect", |cx, n| {
        let x = cx.input(n);
        let d = cx.derive(move |cx| cx[x] + 1);
        cx.effect(move |cx| cx[d], |_, _| {});
    });
    churn("keyed", |cx, n| {
        let rows = cx.keyed::<u64, u64>();
        cx.insert(rows, n, n);
    });
    churn("family", |cx, n| {
        let f = cx.family(move |_, k: &u64| k + n);
        black_box(cx.at(f, &1));
    });

    println!("2. A removed key's place stays: 1,000 entries, keys never used twice");
    root(|cx| {
        let rows = cx.keyed::<u64, u64>();
        let empty = LIVE.load(Relaxed);
        for n in 0..1_000_000u64 {
            cx.insert(rows, n, n);
            if n >= 1_000 {
                cx.remove(rows, &(n - 1_000));
            }
            if n + 1 == 10_000 || n + 1 == 1_000_000 {
                let start = Instant::now();
                let len = black_box(cx.iter(rows).count());
                println!("   after {:>7} inserts  {:>9} bytes  iter over {len}: {} ns", n + 1, LIVE.load(Relaxed) - empty, start.elapsed().as_nanos());
            }
        }
    });

    println!("3. `sum()` of floats does not come back");
    root(|cx| {
        let rows = cx.keyed::<u32, f64>();
        let sum = rows.incremental().sum(cx);
        cx.insert(rows, 1, 0.1);
        for passing in [1e17, f64::NAN] {
            cx.insert(rows, 2, passing);
            black_box(cx[sum]);
            cx.remove(rows, &2);
            println!("   0.1 left after {passing:e} came and went: sum() = {}", cx[sum]);
        }
    });

    println!("4. A family's first read recurses");
    for depth in [10_000, 100_000] {
        let me = std::env::current_exe().unwrap();
        let out = std::process::Command::new(me).arg(depth.to_string()).output().unwrap();
        println!("   {depth:>6} deep: {}", if out.status.success() { "read".into() } else { format!("process killed ({})", out.status) });
    }

    println!("5. A cycle's panic names no cell");
    std::panic::set_hook(Box::new(|_| {}));
    root(|cx| {
        let next = cx.recursive_family(|cx, this, k: &u32| cx.at(this, &((k + 1) % 3)) + 0u32);
        let panic = catch_unwind(AssertUnwindSafe(|| *cx.at(next, &0))).unwrap_err();
        println!("   0 -> 1 -> 2 -> 0: {:?}", panic.downcast_ref::<&str>().unwrap());
    });
}
