//! Headless gallery, from input through frame encoding, without test fixtures.
//! CRAFT_THREADS=1 cargo run --release --no-default-features --example bench_gallery -- 31
//! Time and allocation measurements use separate passes. Reallocations count
//! as requests at their new size. Window teardown and assertions are excluded.
use craft_ui::{a11y::Role, prelude::Key, web::WebApp};
use craft_ui_gallery::{Page, ShellMsg, Story, app};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    time::Instant,
};

struct Counting;
#[global_allocator]
static ALLOCATOR: Counting = Counting;
static TRACK: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

fn record(p: *mut u8, bytes: usize) -> *mut u8 {
    if !p.is_null() && TRACK.load(Relaxed) {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(bytes, Relaxed);
    }
    p
}

// SAFETY: all memory operations go through System with the original
// pointers and layouts. The counters do not allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        record(unsafe { System.alloc(l) }, l.size())
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        record(unsafe { System.alloc_zeroed(l) }, l.size())
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        record(unsafe { System.realloc(p, l, n) }, n)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

const NAMES: [&str; 10] = [
    "first frame",
    "resize sidebar",
    "collapse",
    "expand",
    "filter",
    "clear filter",
    "open story",
    "open 10k list",
    "return dashboard",
    "revisit 10k list",
];
#[derive(Default)]
struct Results {
    times: Vec<u128>,
    requests: Vec<usize>,
    bytes: Vec<usize>,
}

fn measure<T>(out: &mut Results, count: bool, op: impl FnOnce() -> T) -> T {
    if count {
        CALLS.store(0, Relaxed);
        BYTES.store(0, Relaxed);
        TRACK.store(true, Relaxed);
    }
    let start = Instant::now();
    let result = std::hint::black_box(op());
    let elapsed = start.elapsed().as_nanos();
    if count {
        TRACK.store(false, Relaxed);
        out.requests.push(CALLS.load(Relaxed));
        out.bytes.push(BYTES.load(Relaxed));
    } else {
        out.times.push(elapsed);
    }
    result
}

fn sample(rows: &mut [Results], count: bool) {
    let mut web = measure(&mut rows[0], count, || {
        let mut web = WebApp::rx(1280., 820., app);
        web.frame(0.);
        web
    });
    let grip = Role::Separator.named(ShellMsg::ResizeNavigation);
    for (i, out) in rows.iter_mut().enumerate().skip(1) {
        measure(out, count, || {
            let h = web.harness();
            match i {
                1 => {
                    h.drag_by(grip, (16., 0.));
                }
                2 | 3 => {
                    h.click("#Ids::Menu");
                }
                4 => {
                    h.click("#Ids::Search").type_text("slid");
                }
                5 => {
                    h.press(Key::Escape);
                }
                6 => {
                    h.click(Story::Sidebar);
                }
                7 | 9 => {
                    h.click(Page::Lists);
                }
                8 => {
                    h.click(Page::Dashboard);
                }
                _ => unreachable!(),
            }
            std::hint::black_box(web.frame(i as f64 * 16.));
        });
        let h = web.harness();
        match i {
            1 | 3 => assert_eq!(h.bounds("#Ids::Sidebar").width, 288.),
            2 => assert_eq!(h.bounds("#Ids::Sidebar").width, 56.),
            4 => assert!(!h.exists(Page::Tasks) && h.exists(Story::Slider)),
            5 => assert!(h.exists(Page::Tasks)),
            6 => assert!(h.exists("#Ids::Stage")),
            7 | 9 => assert!(h.exists("10000 of 10000")),
            8 => assert!(h.exists("Revenue")),
            _ => unreachable!(),
        }
    }
}

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .map(|s| s.parse().unwrap())
        .unwrap_or(31);
    assert!(n > 0);
    let rows = || std::array::from_fn::<Results, { NAMES.len() }, _>(|_| Results::default());
    for _ in 0..3 {
        sample(&mut rows(), false);
    }
    let mut data = rows();
    for _ in 0..n {
        sample(&mut data, false);
    }
    for _ in 0..5 {
        sample(&mut data, true);
    }
    println!("operation,p50_ns,p95_ns,requests,requested_bytes");
    for (name, r) in NAMES.iter().zip(&mut data) {
        r.times.sort_unstable();
        r.requests.sort_unstable();
        r.bytes.sort_unstable();
        println!(
            "{name},{},{},{},{}",
            r.times[n / 2],
            r.times[(95 * n).div_ceil(100) - 1],
            r.requests[2],
            r.bytes[2]
        );
    }
}
