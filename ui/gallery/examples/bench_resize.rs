//! Sustained dashboard resizing, once per simulated 120 Hz display tick.
//! CRAFT_THREADS=1 cargo run --release --no-default-features --example bench_resize -- 3
//!
//! Add --check to require p99 < 4 ms for both workloads. Set CRAFT_RESIZE_TRACE
//! to a CSV path to save wall and (on Linux) main-thread CPU time per step.
//! Set CRAFT_RESIZE_STAGES=1 for a separate instrumented run. --compositor
//! enables layer encoding. --validate checks each frame against a full paint
//! and should be run separately from timing.
//!
//! The argument counts one-second cycles after an untimed warmup cycle.
//! Each frame measures wall time from input dispatch through frame encoding.
//! The clock advances by a fixed step, without sleeping or dropping events.
//! Over-budget frames indicate CPU pressure. Actual GPU work, presentation,
//! browser scheduling and OS resize event coalescing are outside this test.
use craft_ui::{
    a11y::Role,
    events::{Modifiers, MouseButton},
    web::WebApp,
};
use craft_ui_gallery::{ShellMsg, app};
use std::{io::Write, time::Instant};

const TARGET_NS: u128 = 4_000_000;

#[cfg(target_os = "linux")]
fn cpu_ns() -> u128 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: t is valid writable storage for the whole system call.
    let status = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    assert_eq!(status, 0);
    t.tv_sec as u128 * 1_000_000_000 + t.tv_nsec as u128
}

#[cfg(not(target_os = "linux"))]
fn cpu_ns() -> u128 {
    0
}

// Nearest rank, including every over-budget frame.
fn percentile(sorted: &[u128], pct: usize) -> u128 {
    sorted[(pct * sorted.len()).div_ceil(100) - 1]
}

const HZ: usize = 120;
const HEIGHT: f32 = 820.;
const WIDTH: f32 = 1280.;
const MIN_WINDOW: f32 = 1160.;
const MIN_SIDEBAR: f32 = 240.;

fn tick(frame: usize) -> f64 {
    frame as f64 * 1000. / HZ as f64
}

#[derive(Clone, Copy)]
enum Resize {
    Sidebar,
    Window,
}

fn run(
    mode: Resize,
    cycles: usize,
    trace: Option<&mut dyn Write>,
    stages: bool,
    validate: bool,
) -> u128 {
    let mut web = WebApp::rx(WIDTH, HEIGHT, app);
    if validate {
        web.check_frames();
    }
    web.frame(0.);
    let initial = web.harness().bounds("#Ids::Sidebar").width;
    assert_eq!(initial, 272.);
    let (x, y) = web
        .harness()
        .bounds(Role::Separator.named(ShellMsg::ResizeNavigation))
        .center();
    let left = x + MIN_SIDEBAR - initial;
    let modifiers = Modifiers::default();
    match mode {
        Resize::Sidebar => {
            // Keep pointer capture through both directions and all cycles.
            web.pointer_down(x, y, MouseButton::Left, modifiers);
            web.pointer_move_held(left, y, true, modifiers);
        }
        Resize::Window => web.resize(MIN_WINDOW, HEIGHT),
    }
    web.frame(tick(1));

    let count = cycles * HZ;
    let mut samples = Vec::with_capacity(count);
    let mut details = Vec::with_capacity(if trace.is_some() { count } else { 0 });
    for i in 1..=HZ + count {
        if stages && i == HZ + 1 {
            craft_ui::debug::take_stages();
            craft_ui::debug::set_stages(true);
        }
        // The sidebar travels 240..300..240 in single-pixel steps.
        // The window travels 1160..1400..1160 in four-pixel steps.
        let phase = i % HZ;
        let offset = phase.min(HZ - phase) as f32;
        let (sidebar, window) = match mode {
            Resize::Sidebar => (MIN_SIDEBAR + offset, WIDTH),
            Resize::Window => (initial, MIN_WINDOW + 4. * offset),
        };
        let now = tick(i + 1);
        let cpu_start = trace.as_ref().map(|_| cpu_ns());
        let start = Instant::now();
        match mode {
            Resize::Sidebar => web.pointer_move_held(left + offset, y, true, modifiers),
            Resize::Window => web.resize(window, HEIGHT),
        }
        let dispatched = trace.as_ref().map(|_| start.elapsed().as_nanos());
        let frame = std::hint::black_box(web.frame(now));
        let elapsed = start.elapsed().as_nanos();
        let cpu_elapsed = cpu_start.map(|start| cpu_ns() - start);

        // A missing update must never look like a fast frame.
        assert!(frame.is_some(), "no frame for resize step {i}");
        let h = web.harness();
        assert_eq!(h.bounds("#Ids::Sidebar").width, sidebar, "step {i}");
        assert_eq!(
            h.bounds("#Ids::Content").width,
            window - sidebar,
            "step {i}"
        );
        if i > HZ {
            if let (Some(cpu), Some(input)) = (cpu_elapsed, dispatched) {
                details.push((cpu, input));
            }
            samples.push(elapsed);
        }
    }
    if stages {
        craft_ui::debug::set_stages(false);
    }
    let name = match mode {
        Resize::Sidebar => {
            web.pointer_up(left, y, MouseButton::Left, modifiers);
            web.frame(tick(HZ + count + 2));
            assert_eq!(web.harness().bounds("#Ids::Sidebar").width, MIN_SIDEBAR);
            "sidebar_drag"
        }
        Resize::Window => "window_resize",
    };

    if stages {
        let mut timings = craft_ui::debug::take_stages();
        timings.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (stage, value, calls) in timings {
            eprintln!(
                "{name},{stage},{:.5},{:.2}",
                value / count as f64,
                calls as f64 / count as f64
            );
        }
    }
    if let Some(out) = trace {
        for (i, (wall, (cpu, input))) in samples.iter().zip(details).enumerate() {
            write!(out, "{name},{},{wall},", i + 1).unwrap();
            if cfg!(target_os = "linux") {
                write!(out, "{cpu}").unwrap();
            }
            writeln!(out, ",{input},{}", wall - input).unwrap();
        }
    }
    samples.sort_unstable();
    let over = samples
        .iter()
        .filter(|&&ns| ns * HZ as u128 > 1_000_000_000)
        .count();
    let p99 = percentile(&samples, 99);
    let misses = samples.iter().filter(|&&ns| ns >= TARGET_NS).count();
    println!(
        "{name},{count},{},{},{},{over},{:.2},{p99},{misses}",
        samples[count / 2],
        percentile(&samples, 95),
        samples[count - 1],
        100. * over as f64 / count as f64,
    );
    p99
}

fn main() {
    let mut cycles = 4;
    let mut check = false;
    let mut validate = false;
    let mut compositor = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--check" => check = true,
            "--validate" => validate = true,
            "--compositor" => compositor = true,
            _ => {
                cycles = arg
                    .parse::<usize>()
                    .expect("expected a cycle count or a resize benchmark flag")
            }
        }
    }
    assert!(cycles > 0);
    assert!(
        !(check && validate),
        "run --validate separately from --check"
    );
    craft_ui::debug::set_compositing(compositor);
    if validate {
        eprintln!("Full paint checks enabled. Ignore timing results for this run.");
    }
    let stages = std::env::var_os("CRAFT_RESIZE_STAGES").is_some();
    let mut trace = std::env::var_os("CRAFT_RESIZE_TRACE").map(|path| {
        let mut out = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        writeln!(
            out,
            "operation,step,wall_ns,thread_cpu_ns,input_ns,frame_ns"
        )
        .unwrap();
        out
    });
    println!(
        "operation,frames,p50_ns,p95_ns,max_ns,over_budget,over_budget_pct,p99_ns,at_least_4ms"
    );
    let mut worst = 0;
    for mode in [Resize::Sidebar, Resize::Window] {
        let out = trace.as_mut().map(|t| t as &mut dyn Write);
        worst = worst.max(run(mode, cycles, out, stages, validate));
    }
    if let Some(mut out) = trace {
        out.flush().unwrap();
    }
    if check && worst >= TARGET_NS {
        eprintln!("Resize p99 must be below 4 ms. Worst p99 was {worst} ns.");
        std::process::exit(1);
    }
}

#[test]
fn p99_keeps_outliers_and_uses_nearest_rank() {
    let mut samples = vec![1; 480];
    samples[475..].fill(TARGET_NS);
    assert_eq!(percentile(&samples, 99), TARGET_NS);
    samples[475] = 1;
    assert_eq!(percentile(&samples, 99), 1);
    assert_eq!(percentile(&samples, 95), 1);
}
