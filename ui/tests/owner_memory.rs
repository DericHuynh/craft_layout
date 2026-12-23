//! What `cx.this()` keeps: once for a scope and the values provided there,
//! however often it is asked.
use craft_ui::env::{self, EnvKey};
use craft_ui::prelude::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

static HELD: AtomicIsize = AtomicIsize::new(0);
struct Counting;
// SAFETY: the system's own, counted.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        HELD.fetch_add(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.dealloc(at, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

struct Density;
impl EnvKey for Density {
    type Value = u32;
    fn default() -> u32 { 1 }
}

#[test]
fn asked_by_two_parts_in_turn() {
    let turn = HostCell::new(0u32);
    let given = turn.clone();
    let mut app = Harness::rx(300.0, 200.0, move |_| env::provide(Density, 3, move |_| {
        column().children((0..2).map(|_| {
            let given = given.clone();
            show(|_| true).then(move |craft_ui::rx::Row { cx, .. }| {
                let given = given.clone();
                cx.effect(move |cx| given.get(cx), |cx, _| { cx.this(); });
                text(|_| Text::data("x")).into()
            })
        }))
    }));
    // Threads may start in one stretch: what each turn keeps is in them all.
    let grew = (0..5).map(|stretch| {
        let before = HELD.load(Ordering::Relaxed);
        for n in 1..=1000 { turn.set(stretch * 1000 + n); let _ = app.frame(); }
        HELD.load(Ordering::Relaxed) - before
    }).min().unwrap();
    assert!(grew < 1000, "{grew} bytes more after 1000 turns");
}
