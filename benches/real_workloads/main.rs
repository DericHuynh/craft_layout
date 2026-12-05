mod browser;
mod cad;
mod compositor;
mod telemetry;

use craft_layout::{BoxRules, ChildrenParams, Measure};
use craft_layout::{
    Arrange, Axis, BatchLayoutError, BatchLayoutStats, ChildrenLayout, LayoutParams, LayoutTree, NodeId, Size, TextContent, TreeError, Xy,
    measure_monospace_text,
};
use std::hint::black_box;
use std::num::NonZeroUsize;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use craft_layout::Lu;

const DEFAULT_FRAMES: usize = 120;
const WARMUP_FRAMES: usize = 24;
const USAGE: &str = "Usage: cargo bench --bench real_workloads -- [--frames N] [--filter NAME] [--verify-only] [--phase-timings [--runs N]] [--cold [--runs N]] [--golden | --record-golden] [--scheduled] [--graph] [--isolated]";

/// `--scheduled`: run every frame on the batch scheduler, even those whose
/// sizing follows the tree (ordered frames), to compare the two evaluators.
static SCHEDULED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/workloads.txt");

type Edit = dyn FnMut(&mut LayoutTree<String>, usize) -> Xy<Lu>;

struct Case {
    name: &'static str,
    period: usize,
    tree: LayoutTree<String>,
    viewport: Xy<Lu>,
    edit: Box<Edit>,
}

impl Case {
    fn apply_frame(&mut self, frame: usize) {
        self.viewport = (self.edit)(&mut self.tree, frame);
    }

    fn layout_batch(&mut self) -> BatchLayoutStats {
        self.tree
            .solve_layout_with_measure(self.viewport, measure_monospace_text)
            .unwrap_or_else(|error| panic!("{} batch layout: {error}", self.name))
    }

    fn layout(&mut self) -> Result<BatchLayoutStats, BatchLayoutError> {
        self.tree.solve_layout_with_measure(self.viewport, measure_monospace_text)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct NodeOutput {
    children: usize,
    edges: Option<[i64; 4]>,
}

fn snapshot(tree: &LayoutTree<String>) -> Vec<NodeOutput> {
    let mut output = Vec::new();
    let mut pending = vec![tree.root()];
    while let Some(id) = pending.pop() {
        let edges = match tree.layout(&id) {
            Ok(rect) => {
                let edges = [rect.x[0], rect.x[1], rect.y[0], rect.y[1]];
                assert!(edges.iter().all(|edge| edge.is_finite()), "{id:?} {rect:?}");
                Some(edges.map(Lu::units))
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

fn time_layout(case: &mut Case) -> (Duration, Result<BatchLayoutStats, BatchLayoutError>) {
    let start = Instant::now();
    let outcome = black_box(case.layout());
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
) {
    assert_eq!(incremental.name, full.name);
    incremental.layout().unwrap();
    full.layout().unwrap();
    let mut previous = verify(&incremental, &full, "initial");
    let initial_nodes = previous.len();
    let mut changed = false;
    for frame in 0..WARMUP_FRAMES {
        incremental.apply_frame(frame);
        full.apply_frame(frame);
        full.tree.invalidate();
        incremental.layout().unwrap();
        full.layout().unwrap();
        let current = verify(&incremental, &full, &format!("warmup frame {frame}"));
        changed |= previous != current;
        previous = current;
    }
    assert!(changed, "{} did not change geometry", incremental.name);

    if verify_only {
        for frame in (WARMUP_FRAMES..).take(frames.get()) {
            incremental.apply_frame(frame);
            full.apply_frame(frame);
            full.tree.invalidate();
            incremental.layout().unwrap();
            full.layout().unwrap();
            verify(&incremental, &full, &format!("verified frame {frame}"));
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
                time_layout(&mut incremental),
                time_layout(&mut full),
            )
        } else {
            let full_sample = time_layout(&mut full);
            (time_layout(&mut incremental), full_sample)
        };
        assert!(full_sample.1.is_ok());
        // Frames that captured the dependency graph again.
        fallback_frames += usize::from(incremental_sample.1.map_or(true, |stats| stats.rebuilt_graph));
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
        let edges = node.edges.map_or([i64::MIN; 4], |edges| edges);
        for word in std::iter::once(node.children as i64).chain(edges) {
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
fn golden(record: bool) -> Result<(), String> {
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
            case.layout().unwrap();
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

/// Time a fresh tree's first solve and the solve after its first edit: how
/// long until a new tree's edits are incremental.
fn cold(filter: &str, runs: usize) -> Result<(), String> {
    let names: Vec<&str> = cases().map(|case| case.name).filter(|name| name.contains(filter)).collect();
    if names.is_empty() {
        return Err(format!("no workloads matched {filter:?}"));
    }
    println!("workload\tinitial_nodes\truns\tfirst_p50_us\tfirst_edit_p50_us\tready_p50_us\tordered");
    for name in names {
        let (mut first, mut edit, mut ready) = (Vec::new(), Vec::new(), Vec::new());
        let mut nodes = 0;
        let mut ordered = false;
        for _ in 0..runs {
            let mut case = cases().find(|case| case.name == name).expect("a listed workload");
            let start = Instant::now();
            let stats = black_box(case.layout().unwrap());
            let solved = start.elapsed();
            ordered = stats.ordered;
            case.apply_frame(0);
            let start = Instant::now();
            black_box(case.layout().unwrap());
            let edited = start.elapsed();
            nodes = snapshot(&case.tree).len();
            first.push(solved);
            edit.push(edited);
            ready.push(solved + edited);
        }
        let (first, _) = percentiles(first);
        let (edit, _) = percentiles(edit);
        let (ready, _) = percentiles(ready);
        println!("{name}\t{nodes}\t{runs}\t{first:.3}\t{edit:.3}\t{ready:.3}\t{ordered}");
    }
    Ok(())
}

fn cases() -> impl Iterator<Item = Case> {
    let scheduled = SCHEDULED.load(std::sync::atomic::Ordering::Relaxed);
    browser::cases()
        .into_iter()
        .chain(compositor::cases())
        .chain(cad::cases())
        .map(move |mut case| {
            case.tree.set_ordered_frames(!scheduled).unwrap();
            case
        })
}

/// `--isolated`: each workload twice, one tree evaluating its slots in
/// isolation (`LayoutTree::set_isolated_evaluation`), on both evaluators;
/// every frame's rectangles must match bit for bit.
fn isolated_check(filter: &str, frames: usize) -> Result<(), String> {
    println!("workload\tevaluator\tframes\tstatus");
    for scheduled in [false, true] {
        SCHEDULED.store(scheduled, std::sync::atomic::Ordering::Relaxed);
        for (mut direct, mut isolated) in cases().zip(cases()).filter(|(case, _)| case.name.contains(filter)) {
            isolated.tree.set_isolated_evaluation(true).map_err(|error| error.to_string())?;
            direct.layout_batch();
            isolated.layout_batch();
            verify(&direct, &isolated, "initial");
            for frame in 0..frames {
                direct.apply_frame(frame);
                isolated.apply_frame(frame);
                direct.layout_batch();
                isolated.layout_batch();
                verify(&direct, &isolated, &format!("frame {frame}"));
            }
            println!("{}\t{}\t{frames}\tequal", direct.name, if scheduled { "scheduled" } else { "ordered" });
        }
    }
    Ok(())
}

/// `--graph`: each workload's first scheduled solve, as a dependency graph:
/// slots, edges, critical path, and their ratio, the parallelism a
/// dependency-ordered schedule has.
fn graph_profiles(filter: &str) -> Result<(), String> {
    SCHEDULED.store(true, std::sync::atomic::Ordering::Relaxed);
    println!("workload\tnodes\tslots\tedges\tcritical_path\tparallelism");
    for mut case in cases().filter(|case| case.name.contains(filter)) {
        case.layout_batch();
        let nodes = snapshot(&case.tree).len();
        let profile = case.tree.dependency_profile().ok_or_else(|| format!("{} ran no scheduled frame", case.name))?;
        println!("{}\t{nodes}\t{}\t{}\t{}\t{:.1}", case.name, profile.slots, profile.edges, profile.critical_path,
            profile.slots as f64 / profile.critical_path.max(1) as f64);
    }
    // Large documents: a column of rows, each a wrapping label, a fixed
    // label and an icon, with its cold first-solve time.
    println!("\nrows\tnodes\tslots\tedges\tcritical_path\tparallelism\tcold_us\tfull_us");
    for rows in [1_000, 5_000, 20_000] {
        let mut tree: LayoutTree<String> = LayoutTree::new();
        tree.set_ordered_frames(false).unwrap();
        let root = tree.root();
        let column = tree.add_node(&root, LayoutParams {
            rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(800)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
            layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::px(4), lines: None }, ..LayoutParams::DEFAULT.layout },
            ..LayoutParams::DEFAULT
        }).unwrap();
        for row in 0..rows {
            let line = tree.add_node(&column, LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules },
                layout: ChildrenParams { arrangement: ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::px(8), lines: None }, ..LayoutParams::DEFAULT.layout },
                ..LayoutParams::DEFAULT
            }).unwrap();
            tree.add_node_with_context(&line, LayoutParams { rules: BoxRules { size: Xy::new(Size::Fill, Size::FitContent), ..LayoutParams::DEFAULT.rules }, measure: Measure { text: TextContent::Wrapping, ..LayoutParams::DEFAULT.measure }, ..LayoutParams::DEFAULT },
                format!("row {row} has a description long enough to wrap across the label")).unwrap();
            tree.add_node_with_context(&line, LayoutParams { rules: BoxRules { size: Xy::new(Size::FitContent, Size::FitContent), ..LayoutParams::DEFAULT.rules }, measure: Measure { text: TextContent::Fixed, ..LayoutParams::DEFAULT.measure }, ..LayoutParams::DEFAULT },
                format!("{row}")).unwrap();
            tree.add_node(&line, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(16)), Size::Pixels(Lu::px(16))), ..LayoutParams::DEFAULT.rules }, ..LayoutParams::DEFAULT }).unwrap();
        }
        let start = Instant::now();
        tree.solve_layout_with_measure(Xy::new(Lu::px(800), Lu::px(600)), measure_monospace_text).map_err(|error| error.to_string())?;
        let cold = start.elapsed().as_secs_f64() * 1e6;
        let profile = tree.dependency_profile().ok_or("no scheduled frame")?;
        // Every slot again over the retained graph: the evaluation alone.
        let mut full = f64::MAX;
        for _ in 0..5 {
            tree.invalidate();
            let start = Instant::now();
            tree.solve_layout_with_measure(Xy::new(Lu::px(800), Lu::px(600)), measure_monospace_text).map_err(|error| error.to_string())?;
            full = full.min(start.elapsed().as_secs_f64() * 1e6);
        }
        println!("{rows}\t{}\t{}\t{}\t{}\t{:.1}\t{cold:.0}\t{full:.0}", rows * 4 + 1, profile.slots, profile.edges, profile.critical_path,
            profile.slots as f64 / profile.critical_path.max(1) as f64);
    }
    Ok(())
}

fn execute() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut frames = NonZeroUsize::new(DEFAULT_FRAMES).unwrap();
    let mut filter = String::new();
    let mut verify_only = false;
    let mut telemetry = false;
    let mut runs: Option<NonZeroUsize> = None;
    let mut golden_mode: Option<bool> = None;
    let mut cold_mode = false;
    let mut graph = false;
    let mut isolated = false;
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
            "--cold" => cold_mode = true,
            "--scheduled" => SCHEDULED.store(true, std::sync::atomic::Ordering::Relaxed),
            "--graph" => graph = true,
            "--isolated" => isolated = true,
            "--golden" => golden_mode = Some(false),
            "--record-golden" => golden_mode = Some(true),
            "--runs" => {
                runs = Some(
                    args.next()
                        .and_then(|value| value.parse().ok())
                        .ok_or("--runs expects a positive integer")?,
                );
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(format!("unknown argument {arg}")),
        }
    }

    if let Some(record) = golden_mode {
        return golden(record);
    }
    if cold_mode {
        return cold(&filter, runs.map_or(41, NonZeroUsize::get));
    }
    if graph {
        return graph_profiles(&filter);
    }
    if isolated {
        return isolated_check(&filter, frames.get());
    }
    if telemetry {
        if verify_only {
            return Err("--phase-timings already runs both solver modes".into());
        }
        return telemetry::run(&filter, frames.get(), runs.map_or(5, NonZeroUsize::get));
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
        run(incremental, full, frames, verify_only);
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
