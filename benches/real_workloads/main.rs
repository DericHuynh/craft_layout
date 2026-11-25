mod browser;
mod cad;
mod compositor;
#[cfg(feature = "batch-pilot")]
mod telemetry;

use keru_layout::{
    IncrementalRelayoutOutcome, LayoutTree, NodeId, TreeError, Xy, measure_monospace_text,
};
use std::hint::black_box;
use std::num::NonZeroUsize;
use std::process::ExitCode;
use std::time::{Duration, Instant};

const DEFAULT_FRAMES: usize = 120;
const WARMUP_FRAMES: usize = 24;
const USAGE: &str = "Usage: cargo bench --bench real_workloads -- [--frames N] [--filter NAME] [--verify-only] [--batch-pilot] [--phase-timings [--runs N]] [--golden | --record-golden]";
const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/workloads.txt");

type Edit = dyn FnMut(&mut LayoutTree<String>, usize) -> Xy<f32>;

struct Case {
    name: &'static str,
    #[cfg_attr(not(feature = "batch-pilot"), allow(dead_code))]
    period: usize,
    tree: LayoutTree<String>,
    viewport: Xy<f32>,
    edit: Box<Edit>,
}

impl Case {
    fn apply_frame(&mut self, frame: usize) {
        self.viewport = (self.edit)(&mut self.tree, frame);
    }

    #[cfg(feature = "batch-pilot")]
    fn layout_batch(&mut self) -> keru_layout::BatchLayoutStats {
        self.tree
            .solve_layout_batch_with_measure(self.viewport, measure_monospace_text)
            .unwrap_or_else(|error| panic!("{} batch layout: {error}", self.name))
    }

    fn layout(&mut self, batch: bool) -> IncrementalRelayoutOutcome {
        #[cfg(feature = "batch-pilot")]
        if batch {
            let result = self.layout_batch();
            let computed = u32::try_from(result.computed).unwrap_or(u32::MAX);
            return IncrementalRelayoutOutcome::Success { computed };
        }
        #[cfg(not(feature = "batch-pilot"))]
        let _ = batch;
        self.tree
            .solve_layout_with_measure(self.viewport, measure_monospace_text)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct NodeOutput {
    children: usize,
    edges: Option<[u32; 4]>,
}

fn snapshot(tree: &LayoutTree<String>) -> Vec<NodeOutput> {
    let mut output = Vec::new();
    let mut pending = vec![tree.root()];
    while let Some(id) = pending.pop() {
        let edges = match tree.layout(&id) {
            Ok(rect) => {
                let edges = [rect.x[0], rect.x[1], rect.y[0], rect.y[1]];
                assert!(edges.iter().all(|edge| edge.is_finite()), "{id:?} {rect:?}");
                Some(edges.map(f32::to_bits))
            }
            Err(TreeError::LayoutUnavailable) => None,
            Err(error) => panic!("could not inspect {id:?}: {error}"),
        };
        let first_child = pending.len();
        pending.extend(tree.children(&id).unwrap().map(NodeId::from));
        pending[first_child..].reverse();
        output.push(NodeOutput {
            children: pending.len() - first_child,
            edges,
        });
    }
    output
}

fn verify(incremental: &Case, full: &Case, frame: &str) -> Vec<NodeOutput> {
    let name = incremental.name;
    assert_eq!(incremental.viewport, full.viewport, "{name} {frame}");
    assert!(
        incremental.tree.warnings().is_empty() && full.tree.warnings().is_empty(),
        "{name} {frame} layout warnings: {:?} / {:?}",
        incremental.tree.warnings(),
        full.tree.warnings(),
    );
    let actual = snapshot(&incremental.tree);
    let expected = snapshot(&full.tree);
    assert_eq!(actual.len(), expected.len(), "{name} {frame} node count");
    for (index, (actual, expected)) in actual.iter().zip(&expected).enumerate() {
        assert_eq!(actual, expected, "{name} {frame} preorder node {index}");
    }
    actual
}

fn time_layout(case: &mut Case, batch: bool) -> (Duration, IncrementalRelayoutOutcome) {
    let start = Instant::now();
    let outcome = black_box(case.layout(batch));
    (start.elapsed(), outcome)
}

fn percentiles(mut times: Vec<Duration>) -> (f64, f64) {
    times.sort_unstable();
    let mid = times.len() / 2;
    let micros = |duration: Duration| duration.as_secs_f64() * 1e6;
    let median = if times.len() % 2 == 0 {
        (micros(times[mid - 1]) + micros(times[mid])) / 2.0
    } else {
        micros(times[mid])
    };
    let p95 = times.len() - times.len() / 20 - 1;
    (median, micros(times[p95]))
}

fn run(
    mut incremental: Case,
    mut full: Case,
    frames: NonZeroUsize,
    verify_only: bool,
    batch: bool,
) {
    assert_eq!(incremental.name, full.name);
    incremental.layout(batch);
    full.layout(false);
    let mut previous = verify(&incremental, &full, "initial");
    let initial_nodes = previous.len();
    let mut changed = false;
    for frame in 0..WARMUP_FRAMES {
        incremental.apply_frame(frame);
        full.apply_frame(frame);
        full.tree.invalidate();
        incremental.layout(batch);
        full.layout(false);
        let current = verify(&incremental, &full, &format!("warmup frame {frame}"));
        changed |= previous != current;
        previous = current;
    }
    assert!(changed, "{} did not change geometry", incremental.name);

    if verify_only {
        if batch {
            for frame in (WARMUP_FRAMES..).take(frames.get()) {
                incremental.apply_frame(frame);
                full.apply_frame(frame);
                full.tree.invalidate();
                incremental.layout(true);
                full.layout(false);
                verify(&incremental, &full, &format!("verified frame {frame}"));
            }
        }
        println!("{}\t{initial_nodes}\tverified", incremental.name);
        return;
    }
    let frames = frames.get();
    let mut incremental_times = Vec::with_capacity(frames);
    let mut full_times = Vec::with_capacity(frames);
    let mut fallback_frames = 0;
    for (index, frame) in (WARMUP_FRAMES..).take(frames).enumerate() {
        incremental.apply_frame(frame);
        full.apply_frame(frame);
        full.tree.invalidate();
        let (incremental_sample, full_sample) = if index % 2 == 0 {
            (
                time_layout(&mut incremental, batch),
                time_layout(&mut full, false),
            )
        } else {
            let full_sample = time_layout(&mut full, false);
            (time_layout(&mut incremental, batch), full_sample)
        };
        assert_eq!(
            full_sample.1,
            IncrementalRelayoutOutcome::FallbackInvalidated
        );
        fallback_frames += usize::from(!matches!(
            incremental_sample.1,
            IncrementalRelayoutOutcome::Success { .. }
        ));
        incremental_times.push(incremental_sample.0);
        full_times.push(full_sample.0);
    }
    verify(&incremental, &full, "final measured frame");
    let (full_p50, full_p95) = percentiles(full_times);
    let (incremental_p50, incremental_p95) = percentiles(incremental_times);
    println!(
        "{}\t{initial_nodes}\t{frames}\t{full_p50:.3}\t{full_p95:.3}\t{incremental_p50:.3}\t{incremental_p95:.3}\t{fallback_frames}",
        incremental.name,
    );
}

/// FNV-1a over a frame's tree shape and exact rectangle bits.
fn frame_hash(tree: &LayoutTree<String>) -> u64 {
    let mut state = 0xcbf2_9ce4_8422_2325u64;
    for node in snapshot(tree) {
        let edges = node.edges.map_or([u32::MAX; 4], |edges| edges);
        for word in std::iter::once(node.children as u32).chain(edges) {
            for byte in word.to_le_bytes() {
                state ^= u64::from(byte);
                state = state.wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    state
}

/// Records the forced-full layout of every warmup and default measured frame,
/// or checks the current solver against that recording.
fn golden(record: bool, batch: bool) -> Result<(), String> {
    let frames = WARMUP_FRAMES + DEFAULT_FRAMES;
    let mut out = String::new();
    let expected = if record { String::new() } else { std::fs::read_to_string(GOLDEN).map_err(|e| format!("{GOLDEN}: {e}"))? };
    let mut expected = expected.lines();
    let mut mismatches = 0;
    for mut case in cases() {
        for frame in 0..=frames {
            if frame > 0 {
                case.apply_frame(frame - 1);
            }
            if record {
                case.tree.invalidate();
            }
            case.layout(batch && !record);
            if !case.tree.warnings().is_empty() {
                return Err(format!("{} frame {frame}: warnings {:?}", case.name, case.tree.warnings()));
            }
            let line = format!("{} {frame} {:016x}", case.name, frame_hash(&case.tree));
            if record {
                out.push_str(&line);
                out.push('\n');
            } else if expected.next() != Some(line.as_str()) {
                mismatches += 1;
                if mismatches <= 10 {
                    println!("golden mismatch: {line}");
                }
            }
        }
    }
    if record {
        std::fs::write(GOLDEN, out).map_err(|e| e.to_string())?;
        println!("recorded {GOLDEN}");
    } else if mismatches > 0 {
        return Err(format!("{mismatches} frames differ from {GOLDEN}"));
    } else {
        println!("workload goldens match");
    }
    Ok(())
}

fn cases() -> impl Iterator<Item = Case> {
    browser::cases()
        .into_iter()
        .chain(compositor::cases())
        .chain(cad::cases())
}

fn execute() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut frames = NonZeroUsize::new(DEFAULT_FRAMES).unwrap();
    let mut filter = String::new();
    let mut verify_only = false;
    let mut batch = false;
    let mut telemetry = false;
    let mut runs: Option<NonZeroUsize> = None;
    let mut golden_mode: Option<bool> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            // Cargo appends this argument to custom benchmark executables.
            "--bench" => {}
            "--frames" => {
                frames = args
                    .next()
                    .and_then(|value| value.parse().ok())
                    .ok_or("--frames expects a positive integer")?;
            }
            "--filter" => filter = args.next().ok_or("--filter expects a workload name")?,
            "--verify-only" => verify_only = true,
            "--phase-timings" => telemetry = true,
            "--golden" => golden_mode = Some(false),
            "--record-golden" => golden_mode = Some(true),
            "--runs" => {
                runs = Some(
                    args.next()
                        .and_then(|value| value.parse().ok())
                        .ok_or("--runs expects a positive integer")?,
                );
            }
            "--batch-pilot" => {
                if !cfg!(feature = "batch-pilot") {
                    return Err("--batch-pilot requires --features batch-pilot".into());
                }
                batch = true;
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(format!("unknown argument {arg}")),
        }
    }

    if let Some(record) = golden_mode {
        return golden(record, batch);
    }
    if telemetry {
        if batch || verify_only {
            return Err("--phase-timings already runs all three solver modes".into());
        }
        #[cfg(feature = "batch-pilot")]
        return telemetry::run(&filter, frames.get(), runs.map_or(5, NonZeroUsize::get));
        #[cfg(not(feature = "batch-pilot"))]
        return Err("--phase-timings requires --features batch-pilot".into());
    }
    if runs.is_some() {
        return Err("--runs requires --phase-timings".into());
    }

    let mut selected = cases()
        .zip(cases())
        .filter(|(incremental, _)| incremental.name.contains(&filter))
        .peekable();
    if selected.peek().is_none() {
        return Err(format!("no workloads matched {filter:?}"));
    }
    if verify_only {
        println!("workload\tinitial_nodes\tstatus");
    } else {
        println!(
            "workload\tinitial_nodes\tframes\tfull_p50_us\tfull_p95_us\tincremental_p50_us\tincremental_p95_us\tfallback_frames"
        );
    }
    for (incremental, full) in selected {
        run(incremental, full, frames, verify_only, batch);
    }
    Ok(())
}

fn main() -> ExitCode {
    match execute() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}
