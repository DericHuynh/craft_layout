//! Snapshots of the traversal problems: layouts where Blink's tree passes
//! and craft's dependency graph can disagree (`tests/traversal/README.md`).
//!
//! Each fixture in `tests/traversal/xml` holds a CSS tree and the
//! rectangles Chrome computed for it (`tests/traversal/generate.sh` makes
//! them from `tests/traversal/fixtures`). The test lays each one out with
//! the conformance translator and compares craft's rectangles with
//! `tests/traversal/snapshots.txt`, which records them beside Chrome's for
//! every fixture where the two differ. A change to the graph's answer on
//! any of these problems fails the test until the snapshot is updated:
//!
//! ```sh
//! cargo test --test traversal                 # check the snapshots
//! cargo test --test traversal -- --update     # rewrite them
//! cargo test --test traversal -- --dump NAME  # print a fixture's parameters
//! ```

#[path = "../conformance/ahem.rs"]
mod ahem;
#[path = "../conformance/css.rs"]
mod css;
#[path = "../conformance/grid_lines.rs"]
mod grid_lines;
#[path = "../conformance/translate.rs"]
mod translate;

use craft_layout::{Lu, NodeId, PixelScale, Xy};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use translate::{Built, Parent, Tree};

/// Taffy's comparison tolerance for positions and sizes.
const TOLERANCE: Lu = Lu::from_px(0.1);
/// Stands in for an unbounded max-content viewport.
const UNBOUNDED: Lu = Lu::px(1_000_000);

/// One node's rectangle relative to its parent: x, y, width, height.
type Rect = [Lu; 4];

struct Node {
    rect: Rect,
    children: Vec<Node>,
}

fn here() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/traversal")
}

fn expected(node: roxmltree::Node) -> Node {
    let number = |name: &str| node.attribute(name).and_then(|v| v.parse::<Lu>().ok()).unwrap_or(Lu::ZERO);
    Node {
        rect: [number("x"), number("y"), number("width"), number("height")],
        children: node.children().filter(|n| n.is_element()).map(expected).collect(),
    }
}

fn measure(_: NodeId, text: Option<&mut ahem::AhemText>, wrap: Option<Lu>) -> Xy<Lu> {
    let Some(text) = text else { return Xy::new(Lu::ZERO, Lu::ZERO) };
    let (width, height) = text.wrap(wrap.unwrap_or(Lu::INFINITY));
    Xy::new(width, height)
}

fn laid_out(tree: &Tree, built: &Built, origin: [Lu; 2]) -> Node {
    let r = tree.layout(&built.node).map(|r| [r.x[0], r.y[0], r.x[1], r.y[1]]).unwrap_or([Lu::ZERO; 4]);
    Node {
        rect: [r[0] - origin[0], r[1] - origin[1], r[2] - r[0], r[3] - r[1]],
        children: built.children.iter().map(|child| laid_out(tree, child, [r[0], r[1]])).collect(),
    }
}

/// Craft's layout of a fixture and Chrome's, or why it cannot be built.
fn run(raw: &str) -> Result<(Node, Node), String> {
    let document = roxmltree::Document::parse(raw).map_err(|e| e.to_string())?;
    let test = document.root_element();
    let child = |tag: &str| test.children().find(|n| n.has_tag_name(tag));
    let (Some(viewport), Some(input), Some(expectations)) = (child("viewport"), child("input"), child("expectations")) else {
        return Err("malformed fixture".into());
    };
    let axis = |raw: Option<&str>| raw.and_then(|v| v.strip_suffix("px")).and_then(|v| v.parse::<Lu>().ok());
    let window = Xy::new(axis(viewport.attribute("width")), axis(viewport.attribute("height")));
    let mut tree = Tree::new();
    let root = tree.root();
    let input_root = input.first_element_child().ok_or("empty input")?;
    let context = Parent::Viewport { definite: Xy::new(window.x.is_some(), window.y.is_some()) };
    let mut flow = craft_css::BlockFlow::new();
    let built = translate::build(&mut tree, &mut flow, &root, input_root, context).map_err(|reason| format!("unsupported: {reason}"))?;
    flow.lower(&mut tree).map_err(|error| format!("block flow: {error}"))?;
    if test.attribute("use-rounding") != Some("false") {
        tree.set_pixel_scale(Some(PixelScale::ONE));
    }
    tree.solve_layout_with_measure(Xy::new(window.x.unwrap_or(UNBOUNDED), window.y.unwrap_or(UNBOUNDED)), measure)
        .map_err(|error| format!("solve: {error:?}"))?;
    let chrome = expected(expectations.first_element_child().ok_or("no expectations")?);
    if DUMP.get().is_some_and(|name| raw.contains(&format!("name=\"{name}__"))) {
        dump(&tree, &built, 0);
        for warning in tree.warnings() {
            println!("warning: {warning}");
        }
    }
    Ok((laid_out(&tree, &built, [Lu::ZERO, Lu::ZERO]), chrome))
}

/// The fixture whose parameters `--dump <name>` prints.
static DUMP: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn dump(tree: &Tree, built: &Built, depth: usize) {
    println!("{:indent$}{:?}", "", tree.params(&built.node).unwrap(), indent = depth * 2);
    for child in &built.children {
        dump(tree, child, depth + 1);
    }
}

fn same(craft: &Node, chrome: &Node) -> bool {
    craft.rect.iter().zip(chrome.rect).all(|(&a, b)| (a - b).abs() < TOLERANCE)
        && craft.children.len() == chrome.children.len()
        && craft.children.iter().zip(&chrome.children).all(|(a, b)| same(a, b))
}

fn rect(r: &Rect) -> String {
    format!("{} {} {}x{}", r[0], r[1], r[2], r[3])
}

/// Every node, craft's rectangle first, then Chrome's where it differs.
fn describe(craft: &Node, chrome: &Node, path: &str, out: &mut String) {
    let differs = craft.rect.iter().zip(chrome.rect).any(|(&a, b)| (a - b).abs() >= TOLERANCE);
    let _ = write!(out, "  {path}: {}", rect(&craft.rect));
    if differs {
        let _ = write!(out, "  (chrome {})", rect(&chrome.rect));
    }
    out.push('\n');
    for (index, (a, b)) in craft.children.iter().zip(&chrome.children).enumerate() {
        describe(a, b, &format!("{path}.{index}"), out);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let update = args.iter().any(|a| a == "--update");
    if let Some(at) = args.iter().position(|a| a == "--dump") {
        let _ = DUMP.set(args.get(at + 1).cloned().unwrap_or_default());
    }
    let mut names: Vec<PathBuf> = std::fs::read_dir(here().join("xml"))
        .expect("tests/traversal/xml")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "xml"))
        .collect();
    names.sort();
    let mut snapshot = String::from(
        "# Craft's layout of each traversal fixture (tests/traversal), with Chrome's\n\
         # rectangle beside any that differs. Rewrite with\n\
         # `cargo test --test traversal -- --update` after reviewing the change.\n",
    );
    let (mut agree, mut differ) = (0, 0);
    for path in &names {
        let name = path.file_stem().unwrap().to_string_lossy();
        let raw = std::fs::read_to_string(path).unwrap();
        match run(&raw) {
            Ok((craft, chrome)) if same(&craft, &chrome) => {
                agree += 1;
                let _ = writeln!(snapshot, "\n{name}: same as chrome");
                describe(&craft, &chrome, "root", &mut snapshot);
            }
            Ok((craft, chrome)) => {
                differ += 1;
                let _ = writeln!(snapshot, "\n{name}: differs from chrome");
                describe(&craft, &chrome, "root", &mut snapshot);
            }
            Err(reason) => {
                let _ = writeln!(snapshot, "\n{name}: {reason}");
            }
        }
    }
    println!("{} fixtures: {agree} same as chrome, {differ} differ", names.len());
    let file = here().join("snapshots.txt");
    if update {
        std::fs::write(&file, &snapshot).unwrap();
        return;
    }
    let recorded = std::fs::read_to_string(&file).unwrap_or_default();
    if recorded != snapshot {
        let changed: Vec<_> = snapshot.lines().zip(recorded.lines()).filter(|(a, b)| a != b).take(20).collect();
        for (now, before) in &changed {
            println!("- {before}\n+ {now}");
        }
        eprintln!("traversal snapshots changed (or fixtures were added): review, then run with -- --update");
        std::process::exit(1);
    }
}
