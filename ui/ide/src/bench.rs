//! Measure a fixed interaction sequence on the real application, without a window.
use super::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    time::Instant,
};
use view::Tag;

thread_local! {
    static COUNT: Cell<usize> = const { Cell::new(0) };
}
#[global_allocator]
static ALLOC: Counting = Counting;
struct Counting;

// SAFETY: forward the exact arguments to System. The counter is a const
// thread-local integer and does not allocate or touch any allocated memory.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNT.set(COUNT.get().wrapping_add(1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        COUNT.set(COUNT.get().wrapping_add(1));
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        COUNT.set(COUNT.get().wrapping_add(1));
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn timed<T>(round: usize, name: &str, f: impl FnOnce() -> T) -> T {
    COUNT.set(0);
    let start = Instant::now();
    let result = f();
    let elapsed = start.elapsed().as_nanos();
    let allocations = COUNT.get();
    if round >= 4 {
        println!("sample,{round},{name},{elapsed},{allocations}");
    }
    result
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let body = (0..2000)
        .map(|i| format!("pub fn value_{i}() -> usize {{ {i} }}\n"))
        .collect::<String>();
    std::fs::write(dir.path().join("lib.rs"), &body).unwrap();
    std::fs::write(dir.path().join("notes.md"), "# Notes").unwrap();
    dir
}

#[test]
#[ignore = "run alone with --features bench-ide -- --ignored --nocapture"]
fn workspace_workflow() {
    let dir = fixture();
    for round in 0..35 {
        let root = dir.path().to_owned();
        let mut a = timed(round, "mount", || {
            Harness::rx(1160., 760., move |cx| app(cx, root, Some("lib.rs".into())))
        });
        timed(round, "edit", || {
            a.type_text("// edited\n");
        });
        assert!(a.text_input_state().unwrap().text.starts_with("// edited"));
        timed(round, "palette", || {
            a.click(Tag::Commands)
                .type_text("format")
                .press(Key::Escape);
        });
        timed(round, "open", || {
            a.click("@notes.md");
        });
        assert_eq!(a.text_input_state().unwrap().text, "# Notes");
        timed(round, "switch", || {
            a.click(Tag::Tab(1));
        });
        timed(round, "split", || {
            a.click(Tag::Split);
        });
        assert!(a.exists(Tag::Editor(1, 1)));
    }
}

// A wall-clock outlier may be CPU work, an I/O stall or preemption.
// Take the thread clock outside the measured interval to distinguish them.
#[cfg(target_os = "linux")]
fn thread_ns() -> u64 {
    use rustix::time::{ClockId, clock_gettime};
    let t = clock_gettime(ClockId::ThreadCPUTime);
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

#[cfg(not(target_os = "linux"))]
fn thread_ns() -> u64 {
    0
}

fn record_frame(round: usize, trace: bool, name: &str, a: &mut Harness, start: Instant, cpu: u64) {
    let input = start.elapsed();
    std::hint::black_box(a.frame());
    let total = start.elapsed();
    let cpu = thread_ns() - cpu;
    let allocations = COUNT.get();
    if round >= 4 {
        println!(
            "frame,{round},{name},{},{},{allocations}",
            input.as_nanos(),
            total.as_nanos()
        );
        if cpu > 0 {
            println!("cpu,{round},{name},{cpu}");
        }
    }
    if trace {
        for (stage, ms, calls) in craft_ui::debug::take_stages() {
            if round >= 4 {
                println!("stage,{round},{name},{stage},{ms},{calls}");
            }
        }
    }
}

/// Time each input through CPU frame production. Keep the original workflow
/// above for comparison with the pre-migration numbers. Stage tracing is
/// opt-in because collecting nested timings changes the cost of a frame.
#[test]
#[ignore = "run alone with --features bench-ide -- --ignored --nocapture"]
fn workspace_frames() {
    let dir = fixture();
    let trace = std::env::var_os("CRAFT_BENCH_STAGES").is_some();
    craft_ui::debug::set_stages(trace);
    for round in 0..35 {
        let root = dir.path().to_owned();
        COUNT.set(0);
        let cpu = thread_ns();
        let start = Instant::now();
        let mut a = Harness::measured(1160., 760., move |cx| app(cx, root, Some("lib.rs".into())));
        record_frame(round, trace, "mount", &mut a, start, cpu);
        interactions(round, trace, &mut a);
        if trace {
            craft_ui::debug::take_stages();
        }
    }
    craft_ui::debug::set_stages(false);
}

fn interactions(round: usize, trace: bool, a: &mut Harness) {
    let mut step = |name: &str, input: fn(&mut Harness) -> &mut Harness| {
        COUNT.set(0);
        let cpu = thread_ns();
        let start = Instant::now();
        input(a);
        record_frame(round, trace, name, a, start, cpu);
    };
    step("edit", |a| a.type_text("// edited\n"));
    step("palette_open", |a| a.click(Tag::Commands));
    step("palette_filter", |a| a.type_text("format"));
    step("palette_close", |a| a.press(Key::Escape));
    step("open", |a| a.click("@notes.md"));
    step("switch", |a| a.click(Tag::Tab(1)));
    step("split", |a| a.click(Tag::Split));
    assert!(a.exists(Tag::Editor(1, 1)));
    assert!(a.text_input_state().unwrap().text.starts_with("// edited"));
}

/// Repeat the same actions after Git status has arrived in a single window.
/// Close the new pane and Markdown tab and undo the edit between samples.
#[test]
#[ignore = "run alone with --features bench-ide -- --ignored --nocapture"]
fn git_session() {
    let dir = fixture();
    let root = dir.path().to_owned();
    project::git(&root, &["init", "-q"], None).unwrap();
    let mut a = Harness::measured(1160., 760., move |cx| app(cx, root, Some("lib.rs".into())));
    let start = Instant::now();
    while !a
        .accessibility()
        .iter()
        .any(|n| n.name == "notes.md" && n.description == "Untracked")
    {
        assert!(start.elapsed().as_secs() < 10, "Git status did not arrive");
        std::thread::sleep(std::time::Duration::from_millis(5));
        a.advance(5.);
    }
    a.frame();
    for round in 0..35 {
        interactions(round, false, &mut a);
        a.click(Tag::Split)
            .click("@notes.md")
            .press_with(Key::Char('w'), Modifiers::primary())
            .press_with(Key::Char('z'), Modifiers::primary());
        assert!(
            a.text_input_state()
                .unwrap()
                .text
                .starts_with("pub fn value_0")
        );
        a.frame();
    }
}
