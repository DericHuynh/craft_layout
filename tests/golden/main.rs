//! Golden layouts recorded from the full solver before craft 0.2 removed it.
//!
//! Each corpus replays the original fuzzers' random trees and edits. A frame
//! is the FNV-1a hash of every reachable node's disabled flag and exact
//! rectangle bits in a fixed order, marked `CYCLE:` when the solve reported a
//! sizing cycle. Verification solves the same frames with the current solver
//! and requires identical hashes, cyclic layouts included. It also requires
//! every enabled node to have a nonnegative width and height: the corpora
//! declare no negative size, so a negative extent is a solver bug. The
//! frames with negative Fill shares were re-recorded on 2026-11-29 after the
//! share resolver stopped going below zero.
//!
//! The rounding corpus's block group became a column lowered by
//! `craft_css::BlockFlow` when CSS block flow left the engine (`docs/history/LAYOUT.md`
//! step 5). Its 202 frames under a pixel scale were re-recorded on
//! 2026-11-29. They were checked before re-recording, side by side with the
//! engine's former `Block`:
//! - every other group's rectangles were bit-identical in all 303 frames;
//! - the 101 unscaled frames still matched the reference.
//! What differs is a random `Fill` height in the block group, which `Block`
//! read as the container's inner height less the item's margins; a column
//! reads it as a share of the free space, and CSS has no such height.
//!
//! Every corpus was re-recorded on 2026-12-02 when a stack's content size
//! moved to summing its children's extents in exact layout units (1/64 px,
//! `docs/history/FRAMEWORK.md` §7) instead of a float sum in child order. Checked before
//! re-recording: every ratcheted Chrome conformance fixture still passed
//! (2,953), and the differential fuzzers (incremental against full solves)
//! passed; the frames that changed differ by the rounding of those sums.
//!
//! Every corpus was re-recorded on 2026-12-03 when the API's lengths became
//! `Lu` and a frame's hash moved to 64-bit words (an edge's units). The
//! generator draws the same numbers, so every frame's label is unchanged,
//! and no frame's cycle status changed.
//!
//! ```sh
//! cargo test --test golden              # verify
//! cargo test --test golden -- --record  # rewrite (only meaningful with the full solver)
//! ```

mod corpus;

use corpus::*;
use craft_layout::*;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Frame {
    Layout(u64),
    Cycle(u64),
}

impl Frame {
    fn token(self) -> String {
        match self {
            Self::Layout(hash) => format!("{hash:016x}"),
            Self::Cycle(hash) => format!("CYCLE:{hash:016x}"),
        }
    }

    fn parse(token: &str) -> Self {
        match token.strip_prefix("CYCLE:") {
            Some(hash) => Self::Cycle(u64::from_str_radix(hash, 16).expect("golden hash")),
            None => Self::Layout(u64::from_str_radix(token, 16).expect("golden hash")),
        }
    }
}

/// Whether some enabled node has a negative width or height.
fn has_negative_extent(tree: &Tree) -> bool {
    reachable(tree).iter().any(|node| {
        if tree.params(node).unwrap().node.disabled { return false; }
        let rect = tree.layout(node).unwrap();
        rect.x[1] - rect.x[0] < Lu::ZERO || rect.y[1] - rect.y[0] < Lu::ZERO
    })
}

fn hash(tree: &Tree) -> u64 {
    let mut state = 0xcbf2_9ce4_8422_2325u64;
    let mut feed = |word: u64| {
        for byte in word.to_le_bytes() {
            state ^= u64::from(byte);
            state = state.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for node in reachable(tree) {
        let disabled = tree.params(&node).unwrap().node.disabled;
        feed(u64::from(disabled));
        if !disabled {
            let rect = tree.layout(&node).unwrap();
            for value in [rect.x[0], rect.x[1], rect.y[0], rect.y[1]] {
                feed(value.units() as u64);
            }
        }
    }
    state
}

/// The solver under test. Recording uses the full solver on a clone, so the
/// recorded frame never depends on retained state.
trait Solver {
    fn solve(tree: &mut Tree, window: Xy<Lu>) -> Frame;
}

fn has_cycle(tree: &Tree) -> bool {
    tree.warnings().iter().any(|warning| matches!(warning, LayoutWarning::Cycle { .. }))
}

struct FullSolve;
impl Solver for FullSolve {
    fn solve(tree: &mut Tree, window: Xy<Lu>) -> Frame {
        let mut full = tree.clone();
        full.invalidate();
        full.solve_layout_with_measure(window, measure).unwrap();
        if has_cycle(&full) { Frame::Cycle(hash(&full)) } else { Frame::Layout(hash(&full)) }
    }
}

/// The solver that craft currently ships, solving the tree in place so warm
/// frames reuse retained state.
struct Current;
impl Solver for Current {
    fn solve(tree: &mut Tree, window: Xy<Lu>) -> Frame {
        match tree.solve_layout_with_measure(window, measure) {
            Ok(_) if !has_cycle(tree) => Frame::Layout(hash(tree)),
            Ok(_) => Frame::Cycle(hash(tree)),
            Err(error) => panic!("batch solve failed: {error}"),
        }
    }
}

/// Records or checks frames in order.
enum Tape {
    Record(String),
    Verify { expected: Vec<String>, at: usize, mismatches: Vec<String> },
}

impl Tape {
    fn frame<S: Solver>(&mut self, label: impl FnOnce() -> String, tree: &mut Tree, window: Xy<Lu>) {
        match self {
            Self::Record(out) => {
                let frame = S::solve(tree, window);
                writeln!(out, "{} {}", label(), frame.token()).unwrap();
            }
            Self::Verify { expected, at, mismatches } => {
                let line = expected.get(*at).unwrap_or_else(|| panic!("golden file ends before frame {at}"));
                *at += 1;
                let (name, token) = line.rsplit_once(' ').expect("golden line");
                let label = label();
                assert_eq!(name, label, "golden files and generator disagree on frame order");
                let actual = S::solve(tree, window);
                if actual != Frame::parse(token) && mismatches.len() < 100_000 {
                    mismatches.push(format!("{label}: expected {token}, got {}", actual.token()));
                } else if has_negative_extent(tree) && mismatches.len() < 100_000 {
                    mismatches.push(format!("{label}: a node has a negative extent"));
                }
            }
        }
    }

    /// A value the generator derived from a solve, such as how many cyclic
    /// trees it skipped. Recording stores it; verification replays it.
    fn decision(&mut self, label: &str, record: impl FnOnce() -> usize) -> usize {
        match self {
            Self::Record(out) => {
                let value = record();
                writeln!(out, "{label} ={value}").unwrap();
                value
            }
            Self::Verify { expected, at, .. } => {
                let line = &expected[*at];
                *at += 1;
                let (name, value) = line.rsplit_once(" =").expect("golden decision");
                assert_eq!(name, label);
                value.parse().unwrap()
            }
        }
    }
}

fn single_edits<S: Solver>(tape: &mut Tape) {
    let mut rng = StdRng::seed_from_u64(0x2545_f491_4f6c_dd1d);
    for &mutation in VALUE_MUTATIONS.iter().chain(&STRUCTURAL_MUTATIONS) {
        for case in 0..1000 {
            let mut window = Xy::new(Lu::px(800), Lu::px(600));
            let mut tree = random_tree(&mut rng);
            tape.frame::<S>(|| format!("{mutation:?}.{case}.before"), &mut tree, window);
            mutate(&mut tree, &mut window, &mut rng, mutation, &[]);
            tape.frame::<S>(|| format!("{mutation:?}.{case}.after"), &mut tree, window);
        }
    }
}

fn sequences<S: Solver>(tape: &mut Tape) {
    let mut rng = StdRng::seed_from_u64(0x9e37_79b9_7f4a_7c15);
    for sequence in 0..200 {
        let mut window = Xy::new(Lu::px(800), Lu::px(600));
        // The original fuzzer starts each sequence from the first acyclic tree.
        let mut probe = rng.clone();
        let attempts = tape.decision(&format!("seq{sequence}.attempts"), || {
            let mut attempts = 0;
            loop {
                attempts += 1;
                let mut tree = random_tree(&mut probe);
                if !matches!(FullSolve::solve(&mut tree, window), Frame::Cycle(_)) {
                    return attempts;
                }
            }
        });
        let mut tree = random_tree(&mut rng);
        for _ in 1..attempts {
            tree = random_tree(&mut rng);
        }
        tape.frame::<S>(|| format!("seq{sequence}.start"), &mut tree, window);
        let nodes = reachable(&tree);
        let hot: Vec<NodeId> = (0..3).map(|_| nodes[rng.random_range(0..nodes.len())].clone()).collect();
        for frame in 0..50 {
            let n_mutations = rng.random_range(1..=4);
            let mut mutations: Vec<Mutation> =
                (0..n_mutations).map(|_| VALUE_MUTATIONS[rng.random_range(0..VALUE_MUTATIONS.len())]).collect();
            if rng.random_bool(0.05) {
                mutations.push(STRUCTURAL_MUTATIONS[rng.random_range(0..STRUCTURAL_MUTATIONS.len())]);
            }
            for &mutation in &mutations {
                mutate(&mut tree, &mut window, &mut rng, mutation, &hot);
            }
            tape.frame::<S>(|| format!("seq{sequence}.{frame}"), &mut tree, window);
        }
    }
}

fn rounding<S: Solver>(tape: &mut Tape) {
    let mut rng = StdRng::seed_from_u64(0x8e47_35ca_ec51_2f90);
    let window = Xy::new(Lu::px(640), Lu::px(480));
    for (index, scale) in [None, Some(PixelScale::ONE), Some(PixelScale::new(Factor::from_f64(1.25)).unwrap())].into_iter().enumerate() {
        let mut tree = Tree::new();
        tree.set_pixel_scale(scale);
        let root = tree.root();
        let mut root_params = *tree.params(&root).unwrap();
        root_params.layout.arrangement = ChildrenLayout::Free;
        tree.update_node_params(&root, root_params).unwrap();
        let mut groups = [
            ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::from_px(0.25), lines: None },
            ChildrenLayout::Sequence { axis: Axis::X, arrange: Arrange::Start, spacing: Lu::from_px(0.25), lines: Some(craft_layout::Lines::new(Lu::HALF)) },
            // CSS block flow: a column whose margins `craft_css` collapses.
            ChildrenLayout::Sequence { axis: Axis::Y, arrange: Arrange::Start, spacing: Lu::ZERO, lines: None },
            ChildrenLayout::Grid {
                columns: MainAxisCellSize::Width(Lu::px(20)), spacing_x: Lu::from_px(0.25), spacing_y: Lu::HALF,
                main_axis: Axis::X, backfill: true, lanes: false
            },
        ]
        .map(|children_layout| {
            let group = tree
                .add_node(&root, LayoutParams { rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(120)), Size::Pixels(Lu::px(90))), ..LayoutParams::DEFAULT.rules }, layout: ChildrenParams { arrangement: children_layout, ..LayoutParams::DEFAULT.layout }, ..LayoutParams::DEFAULT })
                .unwrap();
            let children = std::array::from_fn::<_, 4, _>(|_| {
                tree.add_node_with_context(&group, random_params(&mut rng), rng.random_range(0..80)).unwrap()
            });
            (group, children)
        });
        // The block group's parameters as written, which its lowering reads.
        let mut flow = craft_css::BlockFlow::new();
        flow.container(&groups[2].0);
        let mut raw: Vec<(NodeId, LayoutParams)> = groups[2].1.iter().map(|child| ((**child).clone(), *tree.params(child).unwrap())).collect();
        let lower = |tree: &mut Tree, raw: &[(NodeId, LayoutParams)]| flow.lower_from(tree, |node| raw.iter().find(|(id, _)| id == node).map(|(_, params)| *params)).unwrap();
        lower(&mut tree, &raw);
        tape.frame::<S>(|| format!("scale{index}.start"), &mut tree, window);
        for frame in 0..100 {
            for (group_index, (group, children)) in groups.iter_mut().enumerate() {
                let slot = frame % children.len();
                let old = &children[slot];
                let written = raw.iter().find(|(id, _)| id == &**old).map(|(_, params)| *params);
                let mut params = if group_index == 2 { written.unwrap() } else { *tree.params(old).unwrap() };
                params.item.margin.x = [Margin::px(-Lu::HALF).unwrap(), Margin::px(Lu::HALF).unwrap()];
                params.item.margin.y = [Margin::px(Lu::from_px(1.5)).unwrap(), Margin::px(Lu::from_px(-0.25)).unwrap()];
                if frame % 3 == 0 {
                    params.rules.size.x = Size::Pixels(Lu::ZERO);
                    tree.update_node_params(old, params).unwrap();
                    tree.move_node(old, Destination::Before(&children[(slot + 1) % children.len()])).unwrap();
                    if group_index == 2 {
                        raw.retain(|(id, _)| id != &**old);
                        raw.push(((**old).clone(), params));
                    }
                } else {
                    let gone = (**old).clone();
                    tree.remove(old).unwrap();
                    children[slot] = tree.add_node_with_context(group, params, rng.random_range(0..80)).unwrap();
                    if group_index == 2 {
                        raw.retain(|(id, _)| id != &gone);
                        raw.push(((*children[slot]).clone(), params));
                    }
                }
            }
            lower(&mut tree, &raw);
            tape.frame::<S>(|| format!("scale{index}.{frame}"), &mut tree, window);
        }
    }
}

fn golden_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(format!("{name}.txt"))
}

fn main() {
    let record = std::env::args().any(|arg| arg == "--record");
    let corpora: [(&str, fn(&mut Tape), fn(&mut Tape)); 3] = [
        ("single_edits", single_edits::<FullSolve>, single_edits::<Current>),
        ("sequences", sequences::<FullSolve>, sequences::<Current>),
        ("rounding", rounding::<FullSolve>, rounding::<Current>),
    ];
    let mut failed = 0;
    for (name, record_corpus, verify_corpus) in corpora {
        let path = golden_path(name);
        if record {
            let mut tape = Tape::Record(String::new());
            record_corpus(&mut tape);
            let Tape::Record(out) = tape else { unreachable!() };
            std::fs::write(&path, &out).unwrap();
            println!("{name}: recorded {} lines", out.lines().count());
            continue;
        }
        let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("missing {}", path.display()));
        let mut tape = Tape::Verify { expected: expected.lines().map(String::from).collect(), at: 0, mismatches: Vec::new() };
        verify_corpus(&mut tape);
        let Tape::Verify { at, mismatches, expected } = tape else { unreachable!() };
        assert_eq!(at, expected.len(), "{name}: golden file has extra frames");
        let cycles = mismatches.iter().filter(|m| m.contains("CYCLE")).count();
        println!("{name}: {} frames, {} mismatches ({} on cycle reporting)", at, mismatches.len(), cycles);
        for mismatch in mismatches.iter().take(20) {
            println!("  {mismatch}");
        }
        failed += mismatches.len();
    }
    assert_eq!(failed, 0, "{failed} frames differ from the golden layouts");
}
