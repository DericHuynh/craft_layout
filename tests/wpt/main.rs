//! Scores craft_layout against web-platform-tests' layout tests: the ones
//! that check boxes with `check-layout-th.js` (`data-expected-width`,
//! `data-offset-x` and the like), whose expected values are the test
//! authors', not a browser's (`tests/wpt/README.md`).
//!
//! `tests/wpt/fetch.sh` fetches the tests, `tests/wpt/extract.mjs` turns
//! them into cases with Chromium (`target/wpt-cases`); then:
//!
//! ```sh
//! cargo test --test wpt                       # scoreboard + ratchet check
//! cargo test --test wpt -- --filter css-grid  # restrict by path
//! cargo test --test wpt -- --verbose          # print every failure
//! cargo test --test wpt -- --unsupported      # print every unsupported case's reason
//! cargo test --test wpt -- --update           # rewrite the ratchet
//! cargo test --test wpt -- --dump "ID"        # print one case's nodes (an id from --verbose)
//! ```
//!
//! Cases listed in `tests/wpt/passing.txt` must keep passing.

#[path = "../conformance/ahem.rs"]
mod ahem;
#[path = "../conformance/css.rs"]
mod css;
#[path = "../conformance/grid_lines.rs"]
mod grid_lines;
#[path = "../conformance/translate.rs"]
mod translate;

use craft_layout::{Lu, NodeId, PixelScale, Xy};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use translate::{Built, Parent, Tree};

/// check-layout-th.js's tolerance: a value within a pixel passes.
const TOLERANCE: f64 = 1.0;
/// Stands in for an unbounded max-content viewport.
const UNBOUNDED: Lu = Lu::px(1_000_000);

enum Outcome {
    Pass,
    Fail(String),
    Unsupported(String),
}

struct Case {
    id: String,
    outcome: Outcome,
    /// Whether Chrome itself misses one of the case's expectations.
    chrome_fails: bool,
}

fn measure(_: NodeId, text: Option<&mut ahem::AhemText>, wrap: Option<Lu>) -> Xy<Lu> {
    let Some(text) = text else { return Xy::new(Lu::ZERO, Lu::ZERO) };
    let (width, height) = text.wrap(wrap.unwrap_or(Lu::INFINITY));
    Xy::new(width, height)
}

/// The built nodes and their XML elements in preorder.
fn preorder<'a, 'i>(built: &'a Built, xml: roxmltree::Node<'a, 'i>, out: &mut Vec<(&'a Built, roxmltree::Node<'a, 'i>)>) {
    out.push((built, xml));
    for (child, element) in built.children.iter().zip(xml.children().filter(|n| n.is_element())) {
        preorder(child, element, out);
    }
}

fn px_attribute(node: roxmltree::Node, name: &str) -> f64 {
    node.attribute(name).and_then(|v| v.strip_suffix("px")).and_then(|v| v.parse().ok()).unwrap_or(0.0)
}

fn number(raw: Option<&str>) -> Option<f64> {
    raw.and_then(|v| v.trim().parse().ok())
}

/// The case whose nodes `--dump <id>` prints.
static DUMP: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn run_case(case: roxmltree::Node, id: &str) -> (Outcome, bool) {
    let checks: Vec<_> = case.children().filter(|n| n.has_tag_name("check")).collect();
    let chrome_fails = checks.iter().any(|c| match (number(c.attribute("expected")), number(c.attribute("chrome"))) {
        (Some(e), Some(g)) => (e - g).abs() >= TOLERANCE,
        _ => false,
    });
    if let Some(reason) = case.attribute("unsupported") {
        return (Outcome::Unsupported(reason.to_string()), chrome_fails);
    }
    let Some(wrapper) = case.children().find(|n| n.has_tag_name("input")).and_then(|i| i.first_element_child()) else {
        return (Outcome::Fail("no input".into()), chrome_fails);
    };
    let mut tree = Tree::new();
    let root = tree.root();
    let mut flow = craft_css::BlockFlow::new();
    let context = Parent::Viewport { definite: Xy::new(false, false) };
    let built = match translate::build(&mut tree, &mut flow, &root, wrapper, context) {
        Ok(built) => built,
        Err(reason) => return (Outcome::Unsupported(reason), chrome_fails),
    };
    if let Err(error) = flow.lower(&mut tree) {
        return (Outcome::Fail(format!("block flow: {error}")), chrome_fails);
    }
    tree.set_pixel_scale(Some(PixelScale::ONE));
    if let Err(error) = tree.solve_layout_with_measure(Xy::new(UNBOUNDED, UNBOUNDED), measure) {
        return (Outcome::Fail(format!("solve: {error:?}")), chrome_fails);
    }
    let mut nodes = Vec::new();
    preorder(&built, wrapper, &mut nodes);
    // Node indices count from the case's root, the wrapper's child.
    let nodes = &nodes[1..];
    // Positions count from the case root's border box (the recorder's anchors do too).
    let origin = tree.layout(&nodes[0].0.node).map(|r| [r.x[0], r.y[0]]).unwrap_or([Lu::ZERO; 2]);
    let rect = |index: usize| -> Option<[f64; 4]> {
        let (built, _) = nodes.get(index)?;
        let r = tree.layout(&built.node).ok()?;
        let f = |v: Lu| v.to_px();
        Some([f(r.x[0] - origin[0]), f(r.y[0] - origin[1]), f(r.x[1] - r.x[0]), f(r.y[1] - r.y[0])])
    };
    if DUMP.get().is_some_and(|wanted| id.contains(wanted.as_str())) {
        println!("== {id}");
        for (index, (built, _)) in nodes.iter().enumerate() {
            let params = tree.params(&built.node).unwrap();
            println!("node {index}: rect {:?}\n  rules {:?}\n  layout {:?}\n  item pos {:?} anchor {:?} weight {:?}", rect(index), params.rules, params.layout.arrangement, params.item.position, params.item.anchor, params.item.fill_weight);
        }
        for warning in tree.warnings() { println!("  warning: {warning}"); }
    }
    let mut failures = Vec::new();
    let mut checked = 0;
    for check in &checks {
        let (Some(index), Some(attribute)) = (number(check.attribute("node")).map(|n| n as usize), check.attribute("attribute")) else { continue };
        let Some(expected) = number(check.attribute("expected")) else { continue };
        let Some(r) = rect(index) else {
            failures.push(format!("node {index} has no box"));
            continue;
        };
        let xml = nodes[index].1;
        let got = match attribute {
            "width" | "bounding-client-rect-width" => r[2],
            "height" | "bounding-client-rect-height" => r[3],
            "client-width" => r[2] - px_attribute(xml, "border-left") - px_attribute(xml, "border-right"),
            "client-height" => r[3] - px_attribute(xml, "border-top") - px_attribute(xml, "border-bottom"),
            "offset-x" | "offset-y" => {
                let x = attribute == "offset-x";
                let own = if x { r[0] } else { r[1] };
                match (number(check.attribute("parent")), number(check.attribute("anchor"))) {
                    (Some(parent), _) => {
                        let Some(p) = rect(parent as usize) else { continue };
                        let border = px_attribute(nodes[parent as usize].1, if x { "border-left" } else { "border-top" });
                        own - if x { p[0] } else { p[1] } - border
                    }
                    (None, Some(anchor)) => own + anchor,
                    _ => continue,
                }
            }
            // Scroll sizes, totals and computed values: not compared.
            _ => continue,
        };
        checked += 1;
        if (got - expected).abs() >= TOLERANCE {
            failures.push(format!("node {index} {attribute}: expected {expected}, got {got}"));
        }
    }
    let outcome = if !failures.is_empty() {
        Outcome::Fail(failures.join("; "))
    } else if checked == 0 {
        Outcome::Unsupported("no check craft compares (scroll sizes, totals, computed values)".into())
    } else {
        Outcome::Pass
    };
    (outcome, chrome_fails)
}

fn cases_dir() -> PathBuf {
    std::env::var_os("CRAFT_WPT_CASES").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("target/wpt-cases"))
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() { files(&path, out) } else if path.extension().is_some_and(|e| e == "xml") { out.push(path) }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| args.iter().any(|a| a == name);
    let filter = args.iter().position(|a| a == "--filter").and_then(|at| args.get(at + 1)).cloned().unwrap_or_default();
    if let Some(at) = args.iter().position(|a| a == "--dump") {
        let _ = DUMP.set(args.get(at + 1).cloned().unwrap_or_default());
    }
    let dir = cases_dir();
    let mut paths = Vec::new();
    files(&dir, &mut paths);
    if paths.is_empty() {
        println!("no cases in {}: run tests/wpt/fetch.sh and tests/wpt/extract.mjs; skipping", dir.display());
        return;
    }
    paths.sort();
    let mut cases = Vec::new();
    for path in &paths {
        let raw = std::fs::read_to_string(path).unwrap();
        let document = match roxmltree::Document::parse(&raw) {
            Ok(document) => document,
            Err(error) => { eprintln!("{}: {error}", path.display()); continue; }
        };
        let test = document.root_element().attribute("path").unwrap_or_default().to_string();
        if !test.contains(&filter) { continue; }
        for case in document.root_element().children().filter(|n| n.has_tag_name("case")) {
            let id = format!("{test} {} {}", case.attribute("selector").unwrap_or(""), case.attribute("ordinal").unwrap_or(""));
            let (outcome, chrome_fails) = std::panic::catch_unwind(|| run_case(case, &id))
                .unwrap_or_else(|_| (Outcome::Fail("panicked".into()), false));
            cases.push(Case { id, outcome, chrome_fails });
        }
    }

    // The scoreboard, by directory under css/.
    let mut table: BTreeMap<String, [usize; 4]> = BTreeMap::new();
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    for case in &cases {
        let group = case.id.split('/').take(2).collect::<Vec<_>>().join("/");
        let row = table.entry(group).or_default();
        let column = match &case.outcome { Outcome::Pass => 0, Outcome::Fail(_) => 1, Outcome::Unsupported(reason) => {
            for part in reason.split("; ") {
                let key = part.split(['=', ' ', ':']).next().unwrap_or(part).to_string();
                *reasons.entry(key).or_default() += 1;
            }
            2
        } };
        row[column] += 1;
        row[3] += usize::from(case.chrome_fails);
    }
    println!("{:<22} {:>6} {:>6} {:>12} {:>13}", "", "pass", "fail", "unsupported", "chrome fails");
    let mut total = [0; 4];
    for (group, row) in &table {
        println!("{group:<22} {:>6} {:>6} {:>12} {:>13}", row[0], row[1], row[2], row[3]);
        for i in 0..4 { total[i] += row[i]; }
    }
    println!("{:<22} {:>6} {:>6} {:>12} {:>13}", "all", total[0], total[1], total[2], total[3]);
    let mut top: Vec<_> = reasons.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1));
    println!("top unsupported: {}", top.iter().take(14).map(|(r, n)| format!("{r} ({n})")).collect::<Vec<_>>().join(", "));
    for case in &cases {
        match &case.outcome {
            Outcome::Fail(why) if flag("--verbose") => println!("FAIL {}: {why}", case.id),
            Outcome::Unsupported(why) if flag("--unsupported") => println!("UNSUPPORTED {}: {why}", case.id),
            _ => {}
        }
    }

    // The ratchet: what passed must keep passing.
    let ratchet = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wpt/passing.txt");
    let passing: Vec<&str> = cases.iter().filter(|c| matches!(c.outcome, Outcome::Pass)).map(|c| c.id.as_str()).collect();
    if flag("--update") {
        let mut text = String::from("# web-platform-tests cases craft passes (tests/wpt/main.rs). Regenerate with -- --update.\n");
        for id in &passing { text.push_str(id); text.push('\n'); }
        std::fs::write(&ratchet, text).unwrap();
        return;
    }
    let recorded = std::fs::read_to_string(&ratchet).unwrap_or_default();
    let regressions: Vec<_> = recorded.lines().filter(|l| !l.starts_with('#') && l.contains(&filter))
        .filter(|l| cases.iter().any(|c| c.id == *l) && !passing.contains(l)).collect();
    for id in &regressions {
        println!("REGRESSION {id}");
    }
    if !regressions.is_empty() {
        std::process::exit(1);
    }
}
