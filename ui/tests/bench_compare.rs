//! An inbox app, timed natively op by op, for comparing with other
//! frameworks' headless runs (the same app is in Rune's
//! `examples/craft_compare_bench.rs`): mount, edit one message's preview,
//! move the selection, mark 10% read, insert at the top, remove one,
//! filter to unread and back, resize, unmount. Medians in ms.
//!
//! Also printed: `EXTRA` (a frame with nothing to do, a wheel step over the
//! list and the frames after it, the pointer moving between rows), `MEM`
//! (bytes live after mount, at peak, after the ops and after unmount, from a
//! counting allocator, and the process's resident set) and `COLD` (the first
//! window in the process). `compare-zgui` is the same app in zgui, printing
//! the same lines.
//!
//! `cargo test --release --test bench_compare -- --ignored --nocapture`.
//! `BENCH_ROWS=own|virtual`, `BC_N`, `BC_ROUNDS`, `BC_REPS`, `BC_MARK`,
//! `BC_CHECK`, `BC_SETTLE`, `BC_SHOWN`, `BC_VERIFY` (frames per scroll), `CRAFT_THREADS`, `BC_STAGES`
//! (time per stage), `BC_MEM=0` (no allocation counting: measuring threads).

use craft_ui::prelude::*;
use craft_ui::rx::{Shared, run_action};
use craft_ui::web::WebApp;

// Bytes live and the high-water mark, for the `MEM` line (the same
// counting allocator as the zgui port in `compare-zgui`).
struct Counting;
static LIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Whether allocations are counted: `BC_MEM=0` turns it off for measuring
/// threads (every thread's allocations would meet on the counters' line).
static COUNT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        let p = unsafe { std::alloc::System.alloc(layout) };
        if !p.is_null() && COUNT.load(Relaxed) { let now = LIVE.fetch_add(layout.size(), Relaxed) + layout.size(); PEAK.fetch_max(now, Relaxed); }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: std::alloc::Layout) {
        unsafe { std::alloc::System.dealloc(p, layout) };
        if COUNT.load(Relaxed) { LIVE.fetch_sub(layout.size(), Relaxed); }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: std::alloc::Layout, new: usize) -> *mut u8 {
        let q = unsafe { std::alloc::System.realloc(p, layout, new) };
        if !q.is_null() && COUNT.load(Relaxed) {
            if new >= layout.size() { let now = LIVE.fetch_add(new - layout.size(), Relaxed) + new - layout.size(); PEAK.fetch_max(now, Relaxed); }
            else { LIVE.fetch_sub(layout.size() - new, Relaxed); }
        }
        q
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;
use std::sync::atomic::Ordering::Relaxed;

fn rss_kib() -> usize {
    std::fs::read_to_string("/proc/self/statm").ok().and_then(|s| s.split_whitespace().nth(1).and_then(|v| v.parse::<usize>().ok())).map_or(0, |pages| pages * 4)
}

#[path = "support/inbox.rs"]
mod inbox;
use inbox::{Act, Msg, SENTENCES, inbox, msg};

fn ms(t: std::time::Instant) -> f64 { t.elapsed().as_secs_f64() * 1e3 }
fn median(mut v: Vec<f64>) -> f64 { v.sort_by(f64::total_cmp); v[v.len() / 2] }

const OPS: [&str; 9] = ["mount", "edit_text", "select", "mark_10pct", "insert_top", "remove", "filter", "resize", "unmount"];

static OP_COUNTS: [std::sync::atomic::AtomicUsize; 9] = [const { std::sync::atomic::AtomicUsize::new(0) }; 9];

/// One op's frame, a function per op so a profile can single it out
/// (`--toggle-collect='bench_compare::op::<2>'`).
#[inline(never)]
fn op<const K: usize>(app: &mut WebApp, now: f64) -> f64 {
    // Its own count: the copies differ, so none is merged into another and
    // a profile toggled on one sees that op alone.
    OP_COUNTS[K].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let s = std::time::Instant::now();
    let _ = app.frame(now + std::hint::black_box(K as f64) * 0.0);
    // Not a tail call: the profile sees this op return.
    std::hint::black_box(ms(s))
}

/// `BC_STAGES=1`: this thread's stage totals since the last take, added
/// to `into`.
fn absorb(into: &mut std::collections::BTreeMap<&'static str, (f64, u64)>) {
    for (name, ms, n) in craft_ui::debug::take_stages() {
        let e = into.entry(name).or_default();
        e.0 += ms;
        e.1 += n;
    }
}

fn case(n: usize, rounds: usize, reps: usize) {
    let stages = std::env::var("BC_STAGES").is_ok();
    craft_ui::debug::set_stages(stages);
    let mut st: Vec<std::collections::BTreeMap<&'static str, (f64, u64)>> = vec![Default::default(); OPS.len()];
    let mut t: Vec<Vec<f64>> = vec![vec![]; OPS.len()];
    let mut now = 0.0;
    let (mut live_mount, mut peak_mount, mut live_ops, mut live_unmount, mut rss) = (vec![], vec![], vec![], vec![], vec![]);
    let mut ex: [Vec<f64>; 3] = [vec![], vec![], vec![]];
    for _ in 0..rounds {
        let base = LIVE.load(Relaxed);
        PEAK.store(base, Relaxed);
        let store: Shared<u32, Msg> = Shared::new();
        // Keys in display order: a new message gets a smaller key (the top).
        let mut keys: Vec<u32> = (0..n as u32).map(|i| 1_000_000 + i).collect();
        for (i, &k) in keys.iter().enumerate() { store.insert(k, msg(i)); }
        let s = store.clone();
        // `BC_SHOWN=<rows>|all`: from how many rows the list mounts only
        // the rows near the window (`holes::rows_shown_from`); `all`: never.
        if let Ok(v) = std::env::var("BC_SHOWN") { craft_ui::rx::holes::rows_shown_from(v.parse::<usize>().ok()); }
        let _ = craft_ui::debug::take_stages();
        let start = std::time::Instant::now();
        // `BC_MEASURED=1`: without the inspector's records (`WebApp::measured`).
        let mut app = if std::env::var("BC_MEASURED").is_ok() { WebApp::measured(1280.0, 800.0, move |cx| inbox(cx, &s)) } else { WebApp::rx(1280.0, 800.0, move |cx| inbox(cx, &s)) };
        // `BC_SCALE=<devicePixelRatio>`: edges snapped to device pixels, as
        // the browser host sets them.
        if let Some(scale) = std::env::var("BC_SCALE").ok().and_then(|v| v.parse::<f32>().ok()) { app.set_pixel_scale(scale); }
        // `BC_CHECK=1`: each incremental frame against a full repaint.
        if std::env::var("BC_CHECK").is_ok() { app.check_frames(); }
        now += 16.0;
        let _ = app.frame(now);
        t[0].push(ms(start));
        absorb(&mut st[0]);
        live_mount.push(LIVE.load(Relaxed) as f64 - base as f64);
        peak_mount.push(PEAK.load(Relaxed) as f64 - base as f64);
        rss.push(rss_kib() as f64);
        // An op's frame, then frames while the app asks for one (work
        // spread over frames, as rows measured again out of the window):
        // the op settled, as the egui port runs it.
        macro_rules! frame { ($k:literal, $app:expr) => {{
            now += 16.0;
            let mut v = op::<$k>($app, now);
            // `BC_SETTLE=0`: the op's first frame alone (its latency).
            for _ in 0..if std::env::var("BC_SETTLE").as_deref() == Ok("0") { 0 } else { 240 } {
                let s = std::time::Instant::now();
                let more = matches!($app.next_wakeup(), craft_ui::app::Wakeup::Frame);
                if more { now += 16.0; let _ = $app.frame(now); }
                v += ms(s);
                if !more { break; }
            }
            absorb(&mut st[$k]);
            v
        }} }
        let mut top = 999_999u32;
        let mut xs: Vec<Vec<f64>> = vec![vec![]; OPS.len()];
        for r in 0..reps {
            store.update(&keys[2], |m| m.preview = format!("{} (edited {r})", SENTENCES[r % SENTENCES.len()]));
            xs[1].push(frame!(1, &mut app));
            run_action(Act::Next);
            xs[2].push(frame!(2, &mut app));
            // `BC_MARK=<k>`: mark k rows, spread over the list, instead of n/10.
            let marks = std::env::var("BC_MARK").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(n / 10);
            for k in 0..marks {
                let i = (k * (keys.len() / marks.max(1)) + r) % keys.len();
                store.update(&keys[i], |m| m.unread = !m.unread);
            }
            xs[3].push(frame!(3, &mut app));
            store.insert(top, msg(r));
            keys.insert(0, top);
            top -= 1;
            xs[4].push(frame!(4, &mut app));
            let mid = keys.len() / 2;
            store.remove(&keys[mid]);
            keys.remove(mid);
            xs[5].push(frame!(5, &mut app));
            run_action(Act::ToggleUnread);
            let a = frame!(6, &mut app);
            run_action(Act::ToggleUnread);
            xs[6].push((a + frame!(6, &mut app)) / 2.0);
            // The resize's own work counts: `resize` lays out at once.
            let s = std::time::Instant::now();
            app.resize(if r & 1 == 0 { 1180.0 } else { 1280.0 }, 800.0);
            let before = ms(s);
            xs[7].push(before + frame!(7, &mut app));
        }
        for k in 1..8 { t[k].push(median(std::mem::take(&mut xs[k]))); }
        // Input with no model write: a frame with nothing to do, a wheel
        // step over the list (down and back), the pointer moving between
        // rows (hit testing; the rows have no hover style).
        for r in 0..reps.max(5) {
            now += 16.0;
            let s = std::time::Instant::now();
            let _ = app.frame(now);
            ex[0].push(ms(s));
            // Then frames until one has nothing to draw (an animated
            // scroll's tail), as the zgui port runs its clock until quiet.
            let quiet = |app: &mut WebApp, now: &mut f64| -> usize {
                let mut frames = 0;
                loop {
                    *now += 16.0;
                    frames += 1;
                    if app.frame(*now).is_none() || frames > 240 { return frames; }
                }
            };
            let s = std::time::Instant::now();
            app.wheel(800.0, 500.0, 0.0, if r & 1 == 0 { 120.0 } else { -120.0 }, Default::default());
            let f1 = quiet(&mut app, &mut now);
            ex[1].push(ms(s));
            let s = std::time::Instant::now();
            app.pointer_move(800.0, 300.0 + (r % 10) as f32 * 37.0, Default::default());
            let f2 = quiet(&mut app, &mut now);
            ex[2].push(ms(s));
            if std::env::var("BC_VERIFY").is_ok() { println!("  scroll frames {f1}, hover frames {f2}"); }
        }
        let _ = craft_ui::debug::take_stages();
        live_ops.push(LIVE.load(Relaxed) as f64 - base as f64);
        let s = std::time::Instant::now();
        drop(app);
        t[8].push(ms(s));
        absorb(&mut st[8]);
        drop(store);
        live_unmount.push(LIVE.load(Relaxed) as f64 - base as f64);
    }
    let cells: Vec<String> = OPS.iter().zip(&t).map(|(op, v)| format!("{op} {:.3}", median(v.clone()))).collect();
    println!("craft_ui n={n}\t{}", cells.join("\t"));
    if stages {
        for (k, op) in OPS.iter().enumerate() {
            let per = if k == 0 || k == 8 { rounds } else { rounds * reps } as f64;
            let mut v: Vec<_> = st[k].iter().map(|(n, (ms, c))| (*n, ms / per, *c as f64 / per)).collect();
            v.sort_by(|a, b| b.1.total_cmp(&a.1));
            let cells: Vec<String> = v.iter().filter(|e| e.1 >= 0.005).map(|(n, ms, c)| format!("{n} {ms:.3}{}", if *c > 1.5 { format!("x{c:.0}") } else { String::new() })).collect();
            println!("STAGES {op}\t{}", cells.join("\t"));
        }
    }
    println!("EXTRA craft_ui n={n}\tidle {:.3}\tscroll {:.3}\thover {:.3}", median(ex[0].clone()), median(ex[1].clone()), median(ex[2].clone()));
    println!(
        "MEM craft_ui n={n}\tlive_mount={:.0}\tpeak_mount={:.0}\tlive_after_ops={:.0}\tlive_after_unmount={:.0}\trss_kib={:.0}",
        median(live_mount), median(peak_mount), median(live_ops), median(live_unmount), median(rss)
    );
}

#[test]
#[ignore = "a benchmark: run with --release --ignored --nocapture"]
fn bench_compare() {
    // `BC_N=5000 BC_ROUNDS=1 BC_REPS=2` for a profile.
    if std::env::var("BC_MEM").as_deref() == Ok("0") { COUNT.store(false, Relaxed); }
    let var = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<usize>().ok());
    let ns = var("BC_N").map_or(vec![1000, 5000], |n| vec![n]);
    // Warm, as the zgui port does: fonts and other once-only state made
    // before any measured round.
    let start = std::time::Instant::now();
    {
        let store: Shared<u32, Msg> = Shared::new();
        store.insert(1, msg(1));
        let s = store.clone();
        let mut app = WebApp::rx(1280.0, 800.0, move |cx| inbox(cx, &s));
        let _ = app.frame(16.0);
        println!("COLD craft_ui\tfirst_window {:.3}", ms(start));
    }
    println!("COLD craft_ui\tfirst_window_and_close {:.3}\trss_kib {}", ms(start), rss_kib());
    for n in ns {
        let (rounds, reps) = if n > 1000 { (3, 5) } else { (5, 15) };
        case(n, var("BC_ROUNDS").unwrap_or(rounds), var("BC_REPS").unwrap_or(reps));
    }
}
