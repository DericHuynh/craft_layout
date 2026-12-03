//! craft's side of the Chrome comparison (`benchmarks/chrome/README.md`).
//!
//! Reads the workloads `benchmarks/chrome/workloads.py` generates, builds
//! each through the conformance translator (the same CSS-to-craft mapping
//! the browser conformance suite scores), and replays the scenarios the
//! Chrome driver replays: a first solve of a new tree, the root's width
//! changing back and forth, and one box in the middle changing back and
//! forth. Each tree's rectangles and timings go to `<name>.craft.json`.
//!
//! ```sh
//! python3 benchmarks/chrome/workloads.py target/chrome-bench
//! taskset -c 4 cargo bench --bench chrome_compare -- target/chrome-bench
//! ```
#![allow(dead_code)]

#[path = "../../tests/conformance/ahem.rs"]
mod ahem;
#[path = "../../tests/conformance/css.rs"]
mod css;
#[path = "../../tests/conformance/grid_lines.rs"]
mod grid_lines;
#[path = "../../tests/conformance/translate.rs"]
mod translate;

use craft_layout::{LayoutParams, NodeId, Xy};
use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;
use translate::{Built, Parent, Tree};
use craft_layout::Lu;

/// Stands in for an unbounded max-content viewport, as in the conformance runner.
const UNBOUNDED: Lu = Lu::px(1000000);

fn measure(_: NodeId, text: Option<&mut ahem::AhemText>, wrap: Option<Lu>) -> Xy<Lu> {
    let Some(text) = text else { return Xy::new(Lu::ZERO, Lu::ZERO) };
    let (width, height) = text.wrap(wrap.unwrap_or(Lu::INFINITY));
    Xy::new(width, height)
}

struct Scenario {
    node: usize,
    property: String,
    values: [String; 2],
}

struct Workload {
    name: String,
    nodes: usize,
    resize: Scenario,
    edit: Scenario,
}

fn workloads(dir: &Path) -> Vec<Workload> {
    let table = std::fs::read_to_string(dir.join("workloads.tsv")).expect("run benchmarks/chrome/workloads.py first");
    table.lines().filter(|line| !line.is_empty()).map(|line| {
        let f: Vec<&str> = line.split('\t').collect();
        let scenario = |at: usize| Scenario { node: f[at].parse().unwrap(), property: f[at + 1].into(), values: [f[at + 2].into(), f[at + 3].into()] };
        Workload { name: f[0].into(), nodes: f[1].parse().unwrap(), resize: scenario(2), edit: scenario(6) }
    }).collect()
}

/// `xml` with `property` of its `node`th element (in document order) set to `value`.
fn with_property(xml: &str, node: usize, property: &str, value: &str) -> String {
    let mut at = 0;
    for _ in 0..=node {
        at += xml[at..].find("<div").expect("the element") + 4;
    }
    let end = at + xml[at..].find('>').unwrap();
    let key = format!(" {property}=\"");
    let mut out = String::with_capacity(xml.len() + 16);
    match xml[at..end].find(&key) {
        Some(found) => {
            let start = at + found + key.len();
            let stop = start + xml[start..].find('"').unwrap();
            out.push_str(&xml[..start]);
            out.push_str(value);
            out.push_str(&xml[stop..]);
        }
        None => {
            out.push_str(&xml[..at]);
            let _ = write!(out, " {property}=\"{value}\"");
            out.push_str(&xml[at..]);
        }
    }
    out
}

/// The fixture's tree, as the conformance runner builds it, and its nodes
/// in document order.
fn build(xml: &str) -> (Tree, Vec<NodeId>) {
    let document = roxmltree::Document::parse(xml).unwrap();
    let test = document.root_element();
    let input = test.children().find(|n| n.has_tag_name("input")).unwrap().first_element_child().unwrap();
    let mut tree = Tree::new();
    let root = tree.root();
    let mut flow = craft_css::BlockFlow::new();
    let built = translate::build(&mut tree, &mut flow, &root, input, Parent::Viewport { definite: Xy::new(false, false) })
        .unwrap_or_else(|reason| panic!("the translator does not support: {reason}"));
    flow.lower(&mut tree).unwrap();
    let mut nodes = Vec::new();
    fn walk(built: &Built, nodes: &mut Vec<NodeId>) {
        nodes.push(built.node.clone());
        for child in &built.children {
            walk(child, nodes);
        }
    }
    walk(&built, &mut nodes);
    (tree, nodes)
}

fn solve(tree: &mut Tree) {
    tree.solve_layout_with_measure(Xy::new(UNBOUNDED, UNBOUNDED), measure).unwrap();
}

/// Each node's `[x, y, width, height]` in the window.
fn rects(tree: &Tree, nodes: &[NodeId]) -> Vec<[Lu; 4]> {
    nodes.iter().map(|node| {
        let r = tree.layout(node).unwrap();
        [r.x[0], r.y[0], r.x[1] - r.x[0], r.y[1] - r.y[0]]
    }).collect()
}

/// What `scenario` changes: for each of its two values, the parameters of
/// every node that differ between the two translations of the fixture.
fn edits(base: &str, scenario: &Scenario) -> [Vec<(usize, LayoutParams)>; 2] {
    let translated: Vec<(Tree, Vec<NodeId>)> = scenario.values.iter()
        .map(|value| build(&with_property(base, scenario.node, &scenario.property, value)))
        .collect();
    let params = |which: usize, index: usize| *translated[which].0.params(&translated[which].1[index]).unwrap();
    let differing: Vec<usize> = (0..translated[0].1.len()).filter(|&index| params(0, index) != params(1, index)).collect();
    assert!(!differing.is_empty(), "the edit changes nothing in craft's parameters");
    [0, 1].map(|which| differing.iter().map(|&index| (index, params(which, index))).collect())
}

fn apply(tree: &mut Tree, nodes: &[NodeId], edit: &[(usize, LayoutParams)]) {
    for &(index, params) in edit {
        tree.update_node_params(&nodes[index], params).unwrap();
    }
}

fn json_rects(out: &mut String, name: &str, rects: &[[Lu; 4]]) {
    let _ = write!(out, "\"{name}\":[");
    for (i, r) in rects.iter().enumerate() {
        let _ = write!(out, "{}[{},{},{},{}]", if i == 0 { "" } else { "," }, r[0], r[1], r[2], r[3]);
    }
    out.push(']');
}

fn json_numbers(out: &mut String, name: &str, values: &[u64]) {
    let _ = write!(out, "\"{name}\":[");
    for (i, v) in values.iter().enumerate() {
        let _ = write!(out, "{}{v}", if i == 0 { "" } else { "," });
    }
    out.push(']');
}

fn median(values: &[u64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let n = sorted.len();
    if n % 2 == 1 { sorted[n / 2] as f64 } else { (sorted[n / 2 - 1] + sorted[n / 2]) as f64 / 2.0 }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).filter(|arg| arg != "--bench").collect();
    let mut dir = String::from("target/chrome-bench");
    let (mut filter, mut cold_runs, mut frames) = (None, 60usize, 400usize);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--filter" => filter = it.next().cloned(),
            "--cold" => cold_runs = it.next().unwrap().parse().unwrap(),
            "--frames" => frames = it.next().unwrap().parse().unwrap(),
            other => dir = other.into(),
        }
    }
    let dir = Path::new(&dir);
    println!("workload\tnodes\tcold_us\tresize_us\tedit_us");
    for workload in workloads(dir) {
        if filter.as_ref().is_some_and(|f| !workload.name.contains(f.as_str())) {
            continue;
        }
        let xml = std::fs::read_to_string(dir.join(format!("{}.xml", workload.name))).unwrap();
        let mut out = String::from("{");
        let _ = write!(out, "\"nodes\":{},", workload.nodes);

        // The states both engines are compared in: as built, after the
        // resize's second value, and after the edit's second value. Each is
        // reached by editing the solved tree and checked against a tree
        // built that way, so what is timed below is what a fresh solve gives.
        let (mut tree, nodes) = build(&xml);
        assert_eq!(nodes.len(), workload.nodes, "{}: one craft node per element", workload.name);
        solve(&mut tree);
        assert!(tree.warnings().is_empty(), "{}: {:?}", workload.name, tree.warnings().first());
        let initial = rects(&tree, &nodes);
        json_rects(&mut out, "initial", &initial);
        let mut scenario_edits = Vec::new();
        for (label, scenario) in [("resize", &workload.resize), ("edit", &workload.edit)] {
            let edit = edits(&xml, scenario);
            apply(&mut tree, &nodes, &edit[1]);
            solve(&mut tree);
            let edited = rects(&tree, &nodes);
            let (mut fresh, fresh_nodes) = build(&with_property(&xml, scenario.node, &scenario.property, &scenario.values[1]));
            solve(&mut fresh);
            assert!(edited == rects(&fresh, &fresh_nodes), "{}: the {label} edit differs from a tree built with it", workload.name);
            assert!(edited != initial, "{}: the {label} edit moves nothing", workload.name);
            out.push(',');
            json_rects(&mut out, label, &edited);
            apply(&mut tree, &nodes, &edit[0]);
            solve(&mut tree);
            assert!(rects(&tree, &nodes) == initial, "{}: the {label} edit does not undo", workload.name);
            scenario_edits.push(edit);
        }

        // A first solve: a new tree each time, built outside the timer.
        let mut cold = Vec::with_capacity(cold_runs);
        for _ in 0..cold_runs {
            let (mut fresh, _) = build(&xml);
            let start = Instant::now();
            solve(&mut fresh);
            cold.push(start.elapsed().as_nanos() as u64);
        }
        // An edit and the solve after it, back and forth.
        let mut timings = Vec::new();
        for edit in &scenario_edits {
            for warm in 0..16 {
                apply(&mut tree, &nodes, &edit[(warm + 1) % 2]);
                solve(&mut tree);
            }
            let mut samples = Vec::with_capacity(frames);
            for frame in 0..frames {
                let start = Instant::now();
                apply(&mut tree, &nodes, &edit[(frame + 1) % 2]);
                solve(&mut tree);
                samples.push(start.elapsed().as_nanos() as u64);
            }
            timings.push(samples);
        }
        out.push_str(",\"ns\":{");
        json_numbers(&mut out, "cold", &cold);
        out.push(',');
        json_numbers(&mut out, "resize", &timings[0]);
        out.push(',');
        json_numbers(&mut out, "edit", &timings[1]);
        out.push_str("}}");
        std::fs::write(dir.join(format!("{}.craft.json", workload.name)), out).unwrap();
        println!("{}\t{}\t{:.1}\t{:.1}\t{:.1}", workload.name, workload.nodes, median(&cold) / 1000.0, median(&timings[0]) / 1000.0, median(&timings[1]) / 1000.0);
    }
}
