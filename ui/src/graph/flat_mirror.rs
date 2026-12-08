//! craft_flat as craft_ui's layout, checked (`STORAGE.md` §6g, task 6):
//! `CRAFT_FLAT=<dir>` builds, after each layout pass, a craft_flat tree of
//! the element store (each element's parameters through
//! `craft_flat::layout_params::spec_of`, its text as the staircase of its
//! measured sizes), solves it from scratch, and compares every rectangle
//! with the store's. Each test process writes what it saw to `<dir>`:
//! passes compared, and why the others could not be (the first field an
//! element's parameters could not carry, a snapped pixel grid); elements
//! equal and differing; the first few that differ.
//!
//! It panics on nothing: a survey of how far craft_flat is from laying
//! craft_ui out, before it does.

use super::{El, Graph};
use crate::alloc_prelude::*;
use craft_flat::layout_params::{spec_of, Content};
use craft_flat::{Decl, Len, Node, Shaped, Tree};
use craft_layout::{ChildrenLayout, LayoutParams, Lu, TextContent};

#[cfg(feature = "std")]
std::thread_local! {
    static DIR: Option<String> = std::env::var("CRAFT_FLAT").ok();
    static TALLY: core::cell::RefCell<Tally> = core::cell::RefCell::new(Tally::default());
}

#[derive(Default)]
struct Tally {
    passes: u64,
    compared: u64,
    /// Passes not compared, by reason.
    skipped: alloc::collections::BTreeMap<String, u64>,
    equal: u64,
    differing: u64,
    /// Elements the store shows that craft_flat does not, and the reverse.
    only_store: u64,
    only_flat: u64,
    examples: Vec<String>,
}

/// Steps past which a text is taken not to be a staircase.
const STEPS: usize = 4096;

/// Checks the store's last layout against craft_flat's.
pub(crate) fn check() {
    #[cfg(feature = "std")]
    {
        let Some(dir) = DIR.with(|d| d.clone()) else { return };
        let outcome = super::with(|g| compare(g));
        let Some(outcome) = outcome else { return };
        TALLY.with(|t| {
            let mut t = t.borrow_mut();
            t.passes += 1;
            match outcome {
                Err(reason) => *t.skipped.entry(reason).or_default() += 1,
                Ok(c) => {
                    t.compared += 1;
                    t.equal += c.equal;
                    t.differing += c.differing;
                    t.only_store += c.only_store;
                    t.only_flat += c.only_flat;
                    for e in c.examples { if t.examples.len() < 5 { t.examples.push(e); } }
                }
            }
            let mut text = format!("passes {}\ncompared {}\nequal {}\ndiffering {}\nonly_store {}\nonly_flat {}\n", t.passes, t.compared, t.equal, t.differing, t.only_store, t.only_flat);
            for (k, v) in &t.skipped { text += &format!("skipped\t{v}\t{k}\n"); }
            for e in &t.examples { text += &format!("example\t{e}\n"); }
            let name = std::env::args().next().unwrap_or_default();
            let name = name.rsplit('/').next().unwrap_or("x").split('-').next().unwrap_or("x").to_string();
            let _ = std::fs::write(format!("{dir}/{name}-{}.txt", std::process::id()), text);
        });
    }
}

#[derive(Default)]
struct Compared {
    equal: u64,
    differing: u64,
    only_store: u64,
    only_flat: u64,
    examples: Vec<String>,
}

/// The store's element `el` as a craft_flat declaration, and its steps
/// where it is text.
fn spec(g: &Graph, el: El, root: bool) -> Result<(craft_flat::Spec, Option<Vec<Shaped>>), String> {
    let mut params = g.tree.params(el).copied().unwrap_or(LayoutParams::DEFAULT);
    let children = g.tree.children(el).count();
    // The root places its one child free at its corner: in its flow, alike.
    if root && matches!(params.layout.arrangement, ChildrenLayout::Free) && children <= 1 {
        params.layout.arrangement = craft_flat::layout_params::params(&craft_flat::Stack::DEFAULT.into()).layout.arrangement;
    }
    let text = params.measure.text != TextContent::None;
    let spec = spec_of(&params, if text { Content::Measured } else { Content::None }, children).map_err(|m| m.join(" + "))?;
    if !text { return Ok((spec, None)); }
    let Some(node) = g.tree.context(el) else { return Err("text without content".into()) };
    let steps = craft_flat::shape_sized(STEPS, |wrap: Option<Len>| {
        let size = node.text_size(wrap.map(Lu::from_units));
        [size.x.units(), size.y.units()]
    }).ok_or_else(|| String::from("text that is no staircase"))?;
    Ok((spec, Some(steps)))
}

fn compare(g: &Graph) -> Result<Compared, String> {
    if g.pixel_scale.is_some() { return Err("a snapped pixel grid".into()); }
    let root = g.tree.root();
    let (root_spec, _) = spec(g, root, true)?;
    let (mut tree, r) = Tree::new(root_spec);
    let mut map: Vec<(Node, El)> = alloc::vec![(r, root)];
    let mut stack: Vec<(El, Node)> = alloc::vec![(root, r)];
    while let Some((el, n)) = stack.pop() {
        for c in g.tree.children(el) {
            let (spec, steps) = spec(g, c, false)?;
            let node = match (spec.decl, steps) {
                (Decl::Text(text), Some(steps)) => tree.add_shaped(n, None, text, spec.item, &steps),
                _ => tree.add(n, None, spec),
            }.ok_or_else(|| String::from("a child under a node that holds none"))?;
            map.push((node, c));
            stack.push((c, node));
        }
    }
    let window = [crate::math::lu(g.viewport.x).units(), crate::math::lu(g.viewport.y).units()];
    tree.solve(window);
    let mut rects: hashbrown::HashMap<Node, [Len; 4]> = hashbrown::HashMap::new();
    tree.walk(|n, r| { rects.insert(n, r); });
    let mut out = Compared::default();
    for (n, el) in map {
        match (g.tree.layout(el), rects.get(&n)) {
            (Some(store), Some(&flat)) => {
                let s = [store.x[0].units(), store.x[1].units(), store.y[0].units(), store.y[1].units()];
                if s == flat { out.equal += 1; } else {
                    out.differing += 1;
                    if out.examples.len() < 2 {
                        let px = |v: [Len; 4]| v.map(|v| v as f64 / 65536.0);
                        let p = g.tree.params(el).copied().unwrap_or(LayoutParams::DEFAULT);
                        let parent = g.tree.parent(el).and_then(|p| g.tree.params(p).copied());
                        out.examples.push(format!("{el:?}: store {:?}, flat {:?}; params {p:?}; parent {parent:?}", px(s), px(flat)));
                    }
                }
            }
            (Some(_), None) => out.only_store += 1,
            (None, Some(_)) => out.only_flat += 1,
            (None, None) => {}
        }
    }
    Ok(out)
}
