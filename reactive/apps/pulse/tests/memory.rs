//! A monitor runs for weeks: its heap must not follow what it has seen.

use craft_pulse::notify::Channel;
use craft_pulse::{Event, Limits, Monitor};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

struct Counted;
static LIVE: AtomicIsize = AtomicIsize::new(0);
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        LIVE.fetch_add(l.size() as isize, Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size() as isize, Relaxed);
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static HEAP: Counted = Counted;

fn main() {
    let mut m = Monitor::new(5, Limits::default(), Channel::none());
    let service: Arc<str> = "api".into();
    let route: Arc<str> = "/".into();
    let second = |m: &mut Monitor, s: u32| {
        m.ingest((0..200).map(|i| Event { ts: s as f64, service: service.clone(), route: route.clone(), failed: false, ms: i as f64 }).collect());
        std::hint::black_box(m.report());
        m.log();
    };
    (0..100).for_each(|s| second(&mut m, s));
    let early = LIVE.load(Relaxed);
    (100..5_000).for_each(|s| second(&mut m, s));
    let grown = LIVE.load(Relaxed) - early;
    println!("980,000 more requests of one service: {grown} bytes more");
    assert!(grown.abs() < 20_000, "{grown}");
}
