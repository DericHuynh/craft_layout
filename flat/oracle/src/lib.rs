//! craft_layout as craft_flat's tests' oracle, with its solver compiled
//! once, here.
//!
//! `LayoutTree<T>` is generic, so a test that calls its solver directly
//! compiles the whole solver into its own binary, again at every change
//! to craft_flat (optimized builds share no generic code between crates).
//! The tests instead solve through [`solve`], a plain function: its
//! instantiation lives in this crate, which changes only with
//! craft_layout.

pub use craft_layout;
use craft_layout::{BatchLayoutError, BatchLayoutStats, LayoutTree, Lu, NodeId, Xy};

/// A length in units of 1/65536 px, as `craft_flat::Len`.
pub type Len = i64;

/// `v` as craft_layout's length.
pub fn lu(v: Len) -> Lu { Lu::from_units(v) }

/// What the oracle measures: fixed content, or words that wrap.
pub enum Content {
    Fixed([Len; 2]),
    Words { words: Vec<Len>, space: Len, line: Len },
}

/// Words broken greedily at `wrap`, directly: the widest line and the
/// height.
pub fn measure(content: &Content, wrap: Option<Lu>) -> Xy<Lu> {
    match content {
        Content::Fixed(size) => Xy::new(lu(size[0]), lu(size[1])),
        Content::Words { words, space, line } => {
            let wrap = wrap.map_or(Len::MAX, |w| w.units());
            let (mut lines, mut widest, mut width) = (0, 0, None::<Len>);
            for &word in words {
                width = Some(match width {
                    Some(w) if w + space + word <= wrap => w + space + word,
                    Some(w) => { widest = widest.max(w); lines += 1; word }
                    None => word,
                });
            }
            if let Some(w) = width { widest = widest.max(w); lines += 1; }
            Xy::new(lu(widest), lu(line * lines))
        }
    }
}

/// A tree whose contents the oracle measures.
pub type Tree = LayoutTree<Content>;

/// `tree` solved in `window`, each content measured by [`measure`].
#[inline(never)]
pub fn solve(tree: &mut Tree, window: Xy<Lu>) -> Result<BatchLayoutStats, BatchLayoutError> {
    tree.solve_layout_with_measure(window, |_: NodeId, content: Option<&mut Content>, wrap| {
        content.map_or(Xy::new(Lu::ZERO, Lu::ZERO), |c| measure(c, wrap))
    })
}

/// The web-platform-tests runner's translation (the conformance suite's
/// `ahem`, `css`, `grid_lines` and `translate`, `../../tests/conformance`),
/// compiled here for the same reason.
#[path = "../../../tests/conformance/ahem.rs"]
pub mod ahem;
#[path = "../../../tests/conformance/css.rs"]
pub mod css;
#[path = "../../../tests/conformance/grid_lines.rs"]
pub mod grid_lines;
#[path = "../../../tests/conformance/translate.rs"]
pub mod translate;

/// A translated tree solved in `window`, its texts in Ahem.
#[inline(never)]
pub fn solve_ahem(tree: &mut translate::Tree, window: Xy<Lu>) -> Result<BatchLayoutStats, BatchLayoutError> {
    tree.solve_layout_with_measure(window, |_: NodeId, text: Option<&mut ahem::AhemText>, wrap: Option<Lu>| {
        let Some(text) = text else { return Xy::new(Lu::ZERO, Lu::ZERO) };
        let (width, height) = text.wrap(wrap.unwrap_or(Lu::INFINITY));
        Xy::new(width, height)
    })
}
