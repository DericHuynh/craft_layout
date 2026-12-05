//! craft's side of the verified-fixture comparison
//! (`benchmarks/chrome/README.md`): every case `benchmarks/chrome/fixtures.py`
//! collected, built through the conformance translator, its first solve
//! timed `--runs` times (a new tree each time; building it is not timed,
//! as attaching a clone is outside Chrome's window), and its rectangles
//! recorded without pixel rounding, as Chrome reports them. Writes
//! `craft.json` beside the cases.
//!
//! ```sh
//! taskset -c 4 cargo bench --bench chrome_fixtures -- target/chrome-fixtures [--runs 15]
//! ```

#[path = "../../tests/conformance/ahem.rs"]
mod ahem;
#[path = "../../tests/conformance/css.rs"]
mod css;
#[path = "../../tests/conformance/grid_lines.rs"]
mod grid_lines;
#[path = "../../tests/conformance/translate.rs"]
mod translate;

use craft_layout::{Lu, NodeId, Xy};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;
use translate::{Built, Parent, Tree};

/// Stands in for an unbounded max-content viewport, as in the conformance runner.
const UNBOUNDED: Lu = Lu::px(1_000_000);
const WARMUP: usize = 2;

fn measure(_: NodeId, text: Option<&mut ahem::AhemText>, wrap: Option<Lu>) -> Xy<Lu> {
    let Some(text) = text else { return Xy::new(Lu::ZERO, Lu::ZERO) };
    let (width, height) = text.wrap(wrap.unwrap_or(Lu::INFINITY));
    Xy::new(width, height)
}

/// A case's tree, ready to solve, and its window.
fn build(raw: &str) -> Result<(Tree, Built, Xy<Lu>), String> {
    let document = roxmltree::Document::parse(raw).map_err(|e| e.to_string())?;
    let test = document.root_element();
    let child = |tag: &str| test.children().find(|n| n.has_tag_name(tag));
    let (viewport, input) = (child("viewport").ok_or("no viewport")?, child("input").ok_or("no input")?);
    let axis = |raw: Option<&str>| raw.and_then(|v| v.strip_suffix("px")).and_then(|v| v.parse::<Lu>().ok());
    let window = Xy::new(axis(viewport.attribute("width")), axis(viewport.attribute("height")));
    let mut tree = Tree::new();
    let root = tree.root();
    let mut flow = craft_css::BlockFlow::new();
    let context = Parent::Viewport { definite: Xy::new(window.x.is_some(), window.y.is_some()) };
    let built = translate::build(&mut tree, &mut flow, &root, input.first_element_child().ok_or("empty")?, context)?;
    flow.lower(&mut tree).map_err(|e| e.to_string())?;
    Ok((tree, built, Xy::new(window.x.unwrap_or(UNBOUNDED), window.y.unwrap_or(UNBOUNDED))))
}

fn rects(tree: &Tree, built: &Built, out: &mut Vec<[f64; 4]>) {
    let r = tree.layout(&built.node).map(|r| [r.x[0], r.y[0], r.x[1] - r.x[0], r.y[1] - r.y[0]]).unwrap_or([Lu::ZERO; 4]);
    out.push(r.map(Lu::to_px));
    for child in &built.children {
        rects(tree, child, out);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--bench").collect();
    let runs = args.iter().position(|a| a == "--runs").and_then(|at| args.get(at + 1)).and_then(|v| v.parse().ok()).unwrap_or(15usize);
    let dir = args.iter().find(|a| !a.starts_with("--") && a.parse::<usize>().is_err()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("target/chrome-fixtures"));
    let table = std::fs::read_to_string(dir.join("cases.tsv")).expect("run benchmarks/chrome/fixtures.py first");
    let mut json = String::from("{\"cases\":[");
    let mut first = true;
    for line in table.lines().filter(|l| !l.is_empty()) {
        let index: usize = line.split('\t').next().unwrap().parse().unwrap();
        let raw = std::fs::read_to_string(dir.join(format!("cases/{index}.xml"))).unwrap();
        let mut times = Vec::with_capacity(runs);
        let mut layout = Vec::new();
        let mut failed = None;
        for run in 0..WARMUP + runs {
            let (mut tree, built, window) = match build(&raw) {
                Ok(built) => built,
                Err(error) => { failed = Some(error); break; }
            };
            let start = Instant::now();
            let solved = tree.solve_layout_with_measure(window, measure);
            let elapsed = start.elapsed().as_secs_f64() * 1e6;
            if let Err(error) = solved { failed = Some(format!("{error:?}")); break; }
            if run >= WARMUP { times.push(elapsed); }
            if run == 0 { rects(&tree, &built, &mut layout); }
        }
        times.sort_by(f64::total_cmp);
        let median = if times.is_empty() { f64::NAN } else { times[times.len() / 2] };
        if !first { json.push(','); }
        first = false;
        let _ = write!(json, "{{\"index\":{index},\"us\":{},\"error\":{},\"rects\":[", if median.is_nan() { "null".into() } else { format!("{median:.3}") },
            failed.map_or("null".into(), |e| format!("{:?}", e)));
        for (k, r) in layout.iter().enumerate() {
            if k > 0 { json.push(','); }
            let _ = write!(json, "[{},{},{},{}]", r[0], r[1], r[2], r[3]);
        }
        json.push_str("]}");
    }
    json.push_str("]}");
    std::fs::write(dir.join("craft.json"), json).unwrap();
    println!("{} cases, {runs} runs each, in {}", table.lines().count(), dir.join("craft.json").display());
}
