//! The prototype against web-platform-tests' layout cases: the expected
//! boxes the test authors wrote (`check-layout-th.js`), not another
//! engine's. Each case goes through the conformance runner's CSS
//! translation (`tests/conformance/translate.rs`, `craft_css`'s block flow)
//! into `LayoutParams`; each node's parameters become a `craft_flat`
//! declaration where they map back exactly (the round trip through the
//! parity test's `params`), else the case is unsupported, by the first
//! field that did not. `LayoutTree` is solved on the same case, for
//! comparison. Cases: `tests/wpt/fetch.sh` and `tests/wpt/extract.mjs`
//! (`target/wpt-cases`); then, from `flat/`:
//!
//! ```sh
//! cargo test --release --test wpt                       # scoreboard
//! cargo test --release --test wpt -- --filter flexbox   # restrict by path
//! cargo test --release --test wpt -- --verbose          # every failure
//! cargo test --release --test wpt -- --unsupported      # every unsupported case's reason
//! ```

#[path = "../../tests/conformance/ahem.rs"]
mod ahem;
#[path = "../../tests/conformance/css.rs"]
mod css;
#[path = "../../tests/conformance/grid_lines.rs"]
mod grid_lines;
#[path = "../../tests/conformance/translate.rs"]
mod translate;
mod common;

use craft_flat::{Bound, Rule, Align, Arrange, Decl, Frame, Grid, Item, Len, Node, Size, Spec, Stack, Text, Track};
use craft_layout::{ChildrenLayout, LayoutParams, Lu, MainAxisCellSize, NodeId, PixelScale, Pos, TextContent, Xy};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use translate::{Built, Parent};

/// check-layout-th.js's tolerance: a value within a pixel passes.
const TOLERANCE: f64 = 1.0;
/// Stands in for an unbounded max-content viewport.
const UNBOUNDED: Lu = Lu::px(1_000_000);

#[derive(Clone)]
enum Outcome {
    Pass,
    Fail(String),
    Unsupported(String),
}

/// The first field where `a` and `b` differ, as `part.field`.
thread_local! {
    /// What the translation of one node could not carry: every reason, so
    /// the scoreboard can tell what would unblock a case wholly.
    static MISSES: core::cell::RefCell<Vec<String>> = const { core::cell::RefCell::new(Vec::new()) };
}

/// Records `reason` as a feature the prototype lacks; `default` stands in.
fn miss<T>(reason: String, default: T) -> T {
    MISSES.with(|m| { let mut m = m.borrow_mut(); if !m.contains(&reason) { m.push(reason); } });
    default
}

/// A `Debug` struct's top-level fields: `Name { a: x, b: y }` as
/// `[(a, x), (b, y)]`; `None` for anything else.
fn fields(s: &str) -> Option<Vec<(String, String)>> {
    let open = s.find(" { ")?;
    if !s.ends_with(" }") || s[..open].contains(['(', '[', '{']) { return None; }
    let body = &s[open + 3..s.len() - 2];
    let (mut out, mut depth, mut start) = (Vec::new(), 0i32, 0);
    let bytes = body.as_bytes();
    for (k, &b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 && bytes.get(k + 1) == Some(&b' ') => { out.push(&body[start..k]); start = k + 2; }
            _ => {}
        }
    }
    out.push(&body[start..]);
    out.into_iter().map(|f| f.split_once(": ").map(|(n, v)| (n.to_string(), v.to_string()))).collect()
}

/// Every field `a` and `b` differ in, as `group.field` (the innermost
/// struct field holding the difference).
fn differences(a: &LayoutParams, b: &LayoutParams) -> Vec<String> {
    fn walk(group: &str, field: &str, x: &str, y: &str, out: &mut Vec<String>) {
        if x == y { return; }
        // Inside an option on both sides: its fields.
        if let (Some(u), Some(v)) = (x.strip_prefix("Some(").and_then(|r| r.strip_suffix(')')), y.strip_prefix("Some(").and_then(|r| r.strip_suffix(')'))) {
            return walk(group, field, u, v, out);
        }
        match (fields(x), fields(y)) {
            (Some(p), Some(q)) if p.len() == q.len() && p.iter().zip(&q).all(|(a, b)| a.0 == b.0) => {
                for ((name, u), (_, v)) in p.iter().zip(&q) { walk(&format!("{group}.{field}"), name, u, v, out); }
            }
            _ => {
                // A size base is reported as such where it is translated.
                if field == "base" && group.starts_with("rules.rule") { return; }
                let d = format!("{group}.{field}").replacen("rules.rules.", "rules.", 1).replacen("layout.layout.", "layout.", 1).replacen("item.item.", "item.", 1).replacen("measure.measure.", "measure.", 1).replacen("node.node.", "node.", 1);
                if !out.contains(&d) { out.push(d); }
            }
        }
    }
    let mut out = Vec::new();
    for (name, x, y) in [
        ("rules", format!("{:?}", a.rules), format!("{:?}", b.rules)),
        ("measure", format!("{:?}", a.measure), format!("{:?}", b.measure)),
        ("layout", format!("{:?}", a.layout), format!("{:?}", b.layout)),
        ("item", format!("{:?}", a.item), format!("{:?}", b.item)),
        ("node", format!("{:?}", a.node), format!("{:?}", b.node)),
    ] { walk(name, name, &x, &y, &mut out); }
    out
}

#[allow(dead_code)]
fn first_difference(a: &LayoutParams, b: &LayoutParams) -> String {
    let parts = [
        ("rules", format!("{:?}", a.rules), format!("{:?}", b.rules)),
        ("measure", format!("{:?}", a.measure), format!("{:?}", b.measure)),
        ("layout", format!("{:?}", a.layout), format!("{:?}", b.layout)),
        ("item", format!("{:?}", a.item), format!("{:?}", b.item)),
        ("node", format!("{:?}", a.node), format!("{:?}", b.node)),
    ];
    for (name, x, y) in parts {
        if x == y { continue; }
        let at = x.bytes().zip(y.bytes()).position(|(p, q)| p != q).unwrap_or(x.len().min(y.len()));
        let before = &x[..at];
        let field = before.rfind(": ").map(|colon| {
            let head = &before[..colon];
            let start = head.rfind(|c: char| !(c.is_alphanumeric() || c == '_')).map_or(0, |k| k + 1);
            head[start..].to_string()
        }).unwrap_or_default();
        return format!("{name}.{field}");
    }
    "same".into()
}

/// `params` (and a text's Ahem runs) as a `craft_flat` declaration and a
/// text's words, where the round trip through [`common::params`] gives
/// `params` back exactly. A free layout (the default) of no children, or of
/// the viewport's one, is a column: it places them alike.
/// The viewport's one child is placed free at its corner: in its flow,
/// alike.
fn spec_of(params: &LayoutParams, text: Option<&ahem::AhemText>, children: usize, root: bool, under_root: bool) -> Result<(Spec, Vec<Len>), String> {
    MISSES.with(|m| m.borrow_mut().clear());
    let mut normalized = *params;
    if under_root {
        normalized.item.free_placement = LayoutParams::DEFAULT.item.free_placement;
        normalized.item.free_margins = LayoutParams::DEFAULT.item.free_margins;
    }
    if matches!(params.layout.arrangement, ChildrenLayout::Free) && (children == 0 || (root && children == 1)) {
        normalized.layout.arrangement = common::params(&Stack::DEFAULT.into()).layout.arrangement;
    }
    let params = &normalized;
    let size = |s: craft_layout::Size| -> Result<Size, String> {
        Ok(match s {
            craft_layout::Size::Pixels(v) => Size::Px(v.units()),
            craft_layout::Size::Frac(f) => Size::Frac(f.units()),
            craft_layout::Size::Fill => Size::Fill,
            craft_layout::Size::FitContent => Size::Fit,
            craft_layout::Size::AspectRatio(r) => Size::Aspect(r.units()),
            other => miss(format!("size {other:?}"), Size::Fit),
        })
    };
    let bound = |b: Option<craft_layout::Size>| -> Result<Option<Bound>, String> {
        match b {
            None => Ok(None),
            Some(craft_layout::Size::Pixels(v)) => Ok(Some(Bound::Px(v.units()))),
            Some(craft_layout::Size::Fill) => Ok(Some(Bound::Fill)),
            Some(craft_layout::Size::MinContent) => Ok(Some(Bound::MinContent)),
            Some(craft_layout::Size::Automatic) => Ok(Some(Bound::Automatic)),
            Some(other) => Ok(miss(format!("bound {other:?}"), None)),
        }
    };
    let rule = |r: craft_layout::SizeRule| -> Result<Rule, String> {
        if !matches!(r.base, craft_layout::SizeBase::Regular | craft_layout::SizeBase::Maximum) { miss(format!("size base {:?}", r.base), ()); }
        Ok(Rule { content_unit: r.fill_unit == craft_layout::FillUnit::Content, stretch: r.base == craft_layout::SizeBase::Maximum })
    };
    let rules = &params.rules;
    let frame = Frame {
        size: [size(rules.size.x)?, size(rules.size.y)?],
        padding: [rules.padding.x.map(|v| v.units()), rules.padding.y.map(|v| v.units())],
        min: [bound(rules.min.x)?, bound(rules.min.y)?],
        max: [bound(rules.max.x)?, bound(rules.max.y)?],
        hidden: params.node.disabled,
        rule: [rule(rules.rule.x)?, rule(rules.rule.y)?],
        flipped: [params.layout.origin_flipped.x, params.layout.origin_flipped.y],
    };
    let align = |p: Pos| match p {
        Pos::Start => Ok::<Align, String>(Align::Start),
        Pos::Center => Ok(Align::Center),
        Pos::End => Ok(Align::End),
        other => Ok(miss(format!("position {other:?}"), Align::Start)),
    };
    let margin = |m: [craft_layout::Margin; 2]| m.map(|m| m.as_px().map_or_else(|| miss("margin auto".into(), 0), |v| v.units()));
    let item = Item { align: [align(params.item.position.x)?, align(params.item.position.y)?], fill_weight: params.item.fill_weight.units(), margin: [margin(params.item.margin.x), margin(params.item.margin.y)], free: params.item.free_placement, free_margins: params.item.free_margins };
    let mut words = Vec::new();
    let decl = match (&params.layout.arrangement, params.measure.text) {
        (_, TextContent::Wrapping) => {
            let Some(text) = text else { return Err("text without content".into()) };
            // Words a space glyph apart: runs joined without one (broken
            // at zero-width spaces) have no counterpart.
            if text.runs.iter().skip(1).any(|&(_, spaced)| !spaced) { return Err("text runs without spaces".into()); }
            words = text.runs.iter().map(|&(count, _)| count as Len * text.glyph.units()).collect();
            Decl::Text(Text { frame, line: text.line.units(), space: text.glyph.units() })
        }
        (ChildrenLayout::Sequence { axis, arrange, spacing, lines }, _) => Decl::Stack(Stack {
            frame,
            axis: if *axis == craft_layout::Axis::X { 0 } else { 1 },
            gap: spacing.units(),
            arrange: match arrange {
                craft_layout::Arrange::Start => Arrange::Start,
                craft_layout::Arrange::Center => Arrange::Center,
                craft_layout::Arrange::End => Arrange::End,
                craft_layout::Arrange::SpaceBetween => Arrange::SpaceBetween,
                craft_layout::Arrange::SpaceAround => Arrange::SpaceAround,
                craft_layout::Arrange::SpaceEvenly => Arrange::SpaceEvenly,
            },
            wrap: lines.map(|lines| lines.gap.units()),
            line_align: lines.map_or(Arrange::Start, |lines| match lines.align {
                craft_layout::Arrange::Start => Arrange::Start,
                craft_layout::Arrange::Center => Arrange::Center,
                craft_layout::Arrange::End => Arrange::End,
                craft_layout::Arrange::SpaceBetween => Arrange::SpaceBetween,
                craft_layout::Arrange::SpaceAround => Arrange::SpaceAround,
                craft_layout::Arrange::SpaceEvenly => Arrange::SpaceEvenly,
            }),
            line_stretch: lines.is_some_and(|lines| lines.stretch),
        }),
        (ChildrenLayout::Grid { columns, spacing_x, spacing_y, .. }, _) => {
            let (count, template) = match columns {
                MainAxisCellSize::Count(n) => (*n, None),
                MainAxisCellSize::Tracks(tracks) => {
                    let tracks = tracks.tracks();
                    if tracks.is_empty() || tracks.len() > 4 { miss(format!("{} columns in a template", tracks.len()), ()); }
                    let mut template = [Track::Px(0); 4];
                    for (k, track) in tracks.iter().take(4).enumerate() {
                        template[k] = if *track == craft_layout::Track::max_content() { Track::Content } else {
                            match (track.min, track.max) {
                                (craft_layout::TrackMin::Px(a), craft_layout::TrackMax::Px(b)) if a == b => Track::Px(a.units()),
                                (_, craft_layout::TrackMax::Fr(f)) if f.units() % 65536 == 0 && f.units() > 0 => Track::Fr((f.units() / 65536) as u32),
                                _ => miss(format!("track {}", format!("{track:?}").split([' ', '{', '(']).next().unwrap_or("")), Track::Px(0)),
                            }
                        };
                    }
                    (tracks.len().clamp(1, 4) as u32, Some(template))
                }
                other => miss(format!("grid columns {}", format!("{other:?}").split([' ', '{', '(']).next().unwrap_or("")), (2, None)),
            };
            Decl::Grid(Grid { frame, columns: count, gap: [spacing_x.units(), spacing_y.units()], template })
        }
        (other, _) => return Err(format!("arrangement {}", format!("{other:?}").split([' ', '{', '(']).next().unwrap_or(""))),
    };
    let spec = Spec { decl, item };
    let back = common::params(&spec);
    if back != *params { for d in differences(params, &back) { miss(d, ()); } }
    let misses = MISSES.with(|m| core::mem::take(&mut *m.borrow_mut()));
    if !misses.is_empty() { return Err(misses.join(" + ")); }
    Ok((spec, words))
}

/// `tree` as a `craft_flat` tree: each node of `tree` and its `craft_flat`
/// node, by preorder.
fn flat_of(tree: &translate::Tree) -> Result<(craft_flat::Tree, Vec<(NodeId, Node)>), String> {
    let root = tree.root();
    // Every node's blockers, not only the first's.
    let mut blockers: Vec<String> = Vec::new();
    let mut walk = vec![(root, None::<NodeId>)];
    while let Some((id, parent)) = walk.pop() {
        let text = if parent.is_some() { tree.context(&id).ok().flatten() } else { None };
        if let Err(reasons) = spec_of(tree.params(&id).unwrap(), text, tree.children(&id).unwrap().count(), parent.is_none(), parent == Some(root)) {
            for r in reasons.split(" + ") { if !blockers.iter().any(|b| b == r) { blockers.push(r.to_string()); } }
        }
        for child in tree.children(&id).unwrap() { walk.push((child.into(), Some(id))); }
    }
    if !blockers.is_empty() { return Err(blockers.join(" + ")); }
    let (spec, _) = spec_of(tree.params(&root).unwrap(), None, tree.children(&root).unwrap().count(), true, false)?;
    let Decl::Stack(stack) = spec.decl else { return Err("root not a stack".into()) };
    let (mut flat, r) = craft_flat::Tree::new(stack);
    let mut pairs = vec![(root, r)];
    let mut at = 0;
    while at < pairs.len() {
        let (id, node) = pairs[at];
        at += 1;
        for child in tree.children(&id).unwrap() {
            let child: NodeId = child.into();
            let (spec, words) = spec_of(tree.params(&child).unwrap(), tree.context(&child).ok().flatten(), tree.children(&child).unwrap().count(), false, id == root)?;
            let added = match spec.decl {
                Decl::Text(text) => flat.add_text(node, None, text, spec.item, &words),
                _ => flat.add(node, None, spec),
            };
            let Some(added) = added else { return Err("children under a leaf or text".into()) };
            pairs.push((child, added));
        }
    }
    Ok((flat, pairs))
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

/// The case's checks against the boxes `rect` gives (x, y, width, height
/// by node index, positions from the case root's border box).
fn judge(checks: &[roxmltree::Node], nodes: &[(&Built, roxmltree::Node)], rect: &dyn Fn(usize) -> Option<[f64; 4]>) -> Outcome {
    let mut failures = Vec::new();
    let mut checked = 0;
    for check in checks {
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
            _ => continue,
        };
        checked += 1;
        if (got - expected).abs() >= TOLERANCE {
            failures.push(format!("node {index} {attribute}: expected {expected}, got {got}"));
        }
    }
    if !failures.is_empty() { Outcome::Fail(failures.join("; ")) }
    else if checked == 0 { Outcome::Unsupported("no check compared".into()) }
    else { Outcome::Pass }
}

/// The case for the prototype, and for `LayoutTree` (`None` where the
/// translation itself fails).
fn run_case(case: roxmltree::Node) -> (Outcome, Option<Outcome>) {
    if let Some(reason) = case.attribute("unsupported") {
        return (Outcome::Unsupported(format!("translation: {reason}")), None);
    }
    let checks: Vec<_> = case.children().filter(|n| n.has_tag_name("check")).collect();
    let Some(wrapper) = case.children().find(|n| n.has_tag_name("input")).and_then(|i| i.first_element_child()) else {
        return (Outcome::Fail("no input".into()), None);
    };
    let mut tree = translate::Tree::new();
    let root = tree.root();
    let mut flow = craft_css::BlockFlow::new();
    let built = match translate::build(&mut tree, &mut flow, &root, wrapper, Parent::Viewport { definite: Xy::new(false, false) }) {
        Ok(built) => built,
        Err(reason) => return (Outcome::Unsupported(format!("translation: {reason}")), None),
    };
    if let Err(error) = flow.lower(&mut tree) {
        return (Outcome::Unsupported(format!("translation: block flow {error}")), None);
    }
    let mut nodes = Vec::new();
    preorder(&built, wrapper, &mut nodes);
    let nodes = &nodes[1..];
    // The prototype, from the parameters as translated.
    let flat = flat_of(&tree);
    // LayoutTree, as the conformance runner solves it.
    tree.set_pixel_scale(Some(PixelScale::ONE));
    let theirs = match tree.solve_layout_with_measure(Xy::new(UNBOUNDED, UNBOUNDED), measure) {
        Err(error) => Outcome::Fail(format!("solve: {error:?}")),
        Ok(_) => {
            let origin = tree.layout(&nodes[0].0.node).map(|r| [r.x[0], r.y[0]]).unwrap_or([Lu::ZERO; 2]);
            judge(&checks, nodes, &|index| {
                let r = tree.layout(&nodes.get(index)?.0.node).ok()?;
                Some([(r.x[0] - origin[0]).to_px(), (r.y[0] - origin[1]).to_px(), (r.x[1] - r.x[0]).to_px(), (r.y[1] - r.y[0]).to_px()])
            })
        }
    };
    let ours = match flat {
        Err(reason) => Outcome::Unsupported(reason),
        Ok((mut flat, pairs)) => {
            flat.solve([UNBOUNDED.units(); 2]);
            let mut rects = std::collections::HashMap::new();
            flat.walk(|node, rect| { rects.insert(node, rect); });
            let of = |id: NodeId| pairs.iter().find(|(i, _)| *i == id).and_then(|(_, n)| rects.get(n).copied());
            match of(nodes[0].0.node) {
                None => Outcome::Fail("the case root has no box".into()),
                Some(origin) => {
                    let px = |v: Len| v as f64 / 65536.0;
                    judge(&checks, nodes, &|index| {
                        let r = of(nodes.get(index)?.0.node)?;
                        Some([px(r[0] - origin[0]), px(r[2] - origin[2]), px(r[1] - r[0]), px(r[3] - r[2])])
                    })
                }
            }
        }
    };
    (ours, Some(theirs))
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
    let dir = std::env::var_os("CRAFT_WPT_CASES").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/wpt-cases"));
    let mut paths = Vec::new();
    files(&dir, &mut paths);
    if paths.is_empty() {
        println!("no cases in {}: run tests/wpt/fetch.sh and tests/wpt/extract.mjs; skipping", dir.display());
        return;
    }
    paths.sort();
    let mut cases: Vec<(String, Outcome, Option<Outcome>)> = Vec::new();
    for path in &paths {
        let raw = std::fs::read_to_string(path).unwrap();
        let Ok(document) = roxmltree::Document::parse(&raw) else { continue };
        let test = document.root_element().attribute("path").unwrap_or_default().to_string();
        if !test.contains(&filter) { continue; }
        for case in document.root_element().children().filter(|n| n.has_tag_name("case")) {
            let id = format!("{test} {} {}", case.attribute("selector").unwrap_or(""), case.attribute("ordinal").unwrap_or(""));
            let (ours, theirs) = std::panic::catch_unwind(|| run_case(case))
                .unwrap_or_else(|_| (Outcome::Fail("panicked".into()), None));
            cases.push((id, ours, theirs));
        }
    }
    // By directory under css/: the prototype's pass, fail and unsupported;
    // and on the cases it supports, LayoutTree's passes.
    let mut table: BTreeMap<String, [usize; 4]> = BTreeMap::new();
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    // What keeps the prototype from the cases LayoutTree passes.
    let mut blocking: BTreeMap<String, usize> = BTreeMap::new();
    let (mut target, mut reached) = (0, 0);
    let (mut only_ours, mut only_theirs) = (Vec::new(), Vec::new());
    for (id, ours, theirs) in &cases {
        let group = id.split('/').take(2).collect::<Vec<_>>().join("/");
        let row = table.entry(group).or_default();
        match ours {
            Outcome::Pass => row[0] += 1,
            Outcome::Fail(_) => row[1] += 1,
            Outcome::Unsupported(reason) => {
                row[2] += 1;
                let key = if reason.starts_with("translation") { "translation".to_string() } else { reason.split(['(', ' ']).take(2).collect::<Vec<_>>().join(" ") };
                *reasons.entry(key.clone()).or_default() += 1;
                if matches!(theirs, Some(Outcome::Pass)) { *blocking.entry(key).or_default() += 1; }
            }
        }
        if matches!(theirs, Some(Outcome::Pass)) {
            target += 1;
            reached += usize::from(matches!(ours, Outcome::Pass));
            if matches!(ours, Outcome::Fail(_)) { *blocking.entry("fails".into()).or_default() += 1; }
        }
        if !matches!(ours, Outcome::Unsupported(_)) {
            let theirs_pass = matches!(theirs, Some(Outcome::Pass));
            row[3] += usize::from(theirs_pass);
            match (matches!(ours, Outcome::Pass), theirs_pass) {
                (true, false) => only_ours.push(id.clone()),
                (false, true) => only_theirs.push(id.clone()),
                _ => {}
            }
        }
    }
    println!("{:<24} {:>6} {:>6} {:>12} {:>22}", "craft_flat", "pass", "fail", "unsupported", "LayoutTree passes (of supported)");
    let mut total = [0; 4];
    for (group, row) in &table {
        println!("{group:<24} {:>6} {:>6} {:>12} {:>22}", row[0], row[1], row[2], row[3]);
        for i in 0..4 { total[i] += row[i]; }
    }
    println!("{:<24} {:>6} {:>6} {:>12} {:>22}", "all", total[0], total[1], total[2], total[3]);
    println!("passes only craft_flat: {}; only LayoutTree: {}", only_ours.len(), only_theirs.len());
    println!("of the {target} cases LayoutTree passes, craft_flat passes {reached}");
    let mut block: Vec<_> = blocking.into_iter().collect();
    block.sort_by(|a, b| b.1.cmp(&a.1));
    println!("blocking them: {}", block.iter().take(30).map(|(r, n)| format!("{r} ({n})")).collect::<Vec<_>>().join(", "));
    let mut top: Vec<_> = reasons.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1));
    println!("unsupported by: {}", top.iter().take(20).map(|(r, n)| format!("{r} ({n})")).collect::<Vec<_>>().join(", "));
    for (id, ours, theirs) in &cases {
        match ours {
            Outcome::Fail(why) if flag("--verbose") => println!("FAIL {id}: {why}{}", if matches!(theirs, Some(Outcome::Pass)) { " [LayoutTree passes]" } else { "" }),
            Outcome::Unsupported(why) if flag("--unsupported") && (!flag("--target") || matches!(theirs, Some(Outcome::Pass))) => println!("UNSUPPORTED {id}: {why}"),
            _ => {}
        }
    }
}
