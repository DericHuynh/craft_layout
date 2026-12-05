//! The same cached measurer runs natively and is checked with Verus.
#![allow(unexpected_cfgs)]
#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

use craft_layout::{BoxRules, ItemParams, Measure};
#[cfg(not(verus_keep_ghost))]
use craft_layout::measurement as craft_measurement;
#[cfg(verus_keep_ghost)]
use craft_measurement::Model;
use craft_measurement::{Axis, Measurer, Request, SizeBits};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// A widget has precomputed sizes and a height for one particular wrap width.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
struct Widget {
    width: u64,
    height: u64,
    sample_width: u64,
    sample_height: u64,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
struct Entry {
    node: u64,
    content: Widget,
    request: Request,
    size: SizeBits,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
struct CachedMeasurer {
    entry: Option<Entry>,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(returns left == right, no_unwind))]
fn same_widget(left: Widget, right: Widget) -> bool {
    left.width == right.width
        && left.height == right.height
        && left.sample_width == right.sample_width
        && left.sample_height == right.sample_height
}

#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns uncached(content, request), no_unwind))]
fn uncached(content: &Widget, request: Request) -> SizeBits {
    let wrap_width = match request {
        Request::TextHeight { wrap_width } => wrap_width,
        Request::Content {
            axis: Axis::Y,
            known_dimensions: [width, _],
            ..
        } => width,
        _ => None,
    };
    let height = match wrap_width {
        Some(width) if width == content.sample_width => content.sample_height,
        _ => content.height,
    };
    SizeBits {
        x: content.width,
        y: height,
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    impl Model<u64, Widget> for CachedMeasurer {
        closed spec fn cache_valid(&self) -> bool {
            match self.entry {
                Some(entry) => entry.size == Self::expected(entry.node, &entry.content, entry.request),
                None => true,
            }
        }

        closed spec fn expected(_node: u64, content: &Widget, request: Request) -> SizeBits {
            uncached(content, request)
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl CachedMeasurer {
    #[cfg_attr(verus_keep_ghost, verus_spec(cache => ensures cache.cache_valid()))]
    fn new() -> Self {
        Self { entry: None }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Measurer<u64, Widget> for CachedMeasurer {
    fn measure(&mut self, node: u64, content: &Widget, request: Request) -> SizeBits {
        match self.entry {
            Some(entry)
                if entry.node == node
                    && same_widget(entry.content, *content)
                    && entry.request.same_input(&request) =>
            {
                entry.size
            }
            _ => {
                let size = uncached(content, request);
                self.entry = Some(Entry {
                    node,
                    content: *content,
                    request,
                    size,
                });
                size
            }
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    // The initial cache states can differ and both calls use the real method.
    fn independent_caches_agree(
        a: &mut CachedMeasurer, b: &mut CachedMeasurer,
        node: u64, content: &Widget, request: Request,
    ) -> (outputs: (SizeBits, SizeBits))
        requires old(a).cache_valid(), old(b).cache_valid(),
        ensures final(a).cache_valid(), final(b).cache_valid(), outputs.0 == outputs.1,
        no_unwind
    {
        (a.measure(node, content, request), b.measure(node, content, request))
    }
}

#[cfg(not(verus_keep_ghost))]
fn main() {
    use craft_layout::Lu;
    // A length's word: its units' two's-complement bits.
    let word = |length: Lu| length.units() as u64;
    let mut measurer = CachedMeasurer::new();
    // An exact sample key tells widths one unit apart.
    let content = Widget {
        width: word(Lu::px(40)),
        height: word(Lu::px(12)),
        sample_width: word(Lu::from_units(1)),
        sample_height: word(Lu::px(24)),
    };
    let positive = Request::text_height(Some(Lu::ZERO));
    let negative = Request::text_height(Some(Lu::from_units(1)));
    assert_eq!(measurer.measure(0, &content, positive).y, content.height);
    assert_eq!(
        measurer.measure(0, &content, negative).y,
        content.sample_height
    );
    assert_eq!(
        measurer.measure(0, &content, negative).y,
        content.sample_height
    );

    {
        use craft_layout::{ContentMeasure, LayoutParams, LayoutTree, Pos, Size, Xy};
        let mut tree = LayoutTree::new();
        let widget = tree.add_node_with_context(
            &tree.root(),
            LayoutParams {
                rules: BoxRules { size: Xy::new(Size::Pixels(Lu::px(20)), Size::FitContent), ..LayoutParams::DEFAULT.rules },
                measure: Measure { custom: ContentMeasure::HeightForWidth, ..LayoutParams::DEFAULT.measure },
                item: ItemParams { position: Xy::new_symm(Pos::Start), ..LayoutParams::DEFAULT.item },
                ..LayoutParams::DEFAULT
            },
            Widget {
                sample_width: word(Lu::px(20)),
                ..content
            },
        ).unwrap();
        tree.solve_layout_with_content_measure(Xy::new(Lu::px(100), Lu::px(100)), |_, context, input| {
            measurer
                .measure(1, context.expect("widget content"), input.into())
                .to_size()
        }).unwrap();
        assert_eq!(tree.layout(&widget).unwrap().y, [Lu::ZERO, Lu::px(24)]);
    }
}
