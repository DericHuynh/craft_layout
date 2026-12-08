//! What the tests share: `craft_flat`'s declarations as `LayoutTree`'s
//! parameters, and the content `LayoutTree` measures.
#![allow(dead_code)]

use craft_flat::{Align, Bound, Arrange as FlatArrange, Decl, Len, Size, Spec, Stack};
use craft_layout::{Anchor, Arrange, Axis, ChildrenLayout, LayoutParams, Lu, Pos, TextContent, Xy};

pub fn lu(v: Len) -> Lu { Lu::from_units(v) }

/// `spec` as `LayoutTree`'s parameters.
pub fn params(spec: &Spec) -> LayoutParams {
    let mut p = LayoutParams::DEFAULT;
    let size = |s: Size| match s {
        Size::Px(v) => craft_layout::Size::Pixels(lu(v)),
        Size::Frac(f) => craft_layout::Size::Frac(craft_layout::Factor::from_units(f)),
        Size::Fill => craft_layout::Size::Fill,
        Size::Fit => craft_layout::Size::FitContent,
        Size::Aspect(r) => craft_layout::Size::AspectRatio(craft_layout::Factor::from_units(r)),
    };
    let (frame, axis, gap, arrange, text) = match spec.decl {
        Decl::Stack(stack) => (stack.frame, stack.axis, stack.gap, stack.arrange, TextContent::None),
        Decl::Leaf(leaf) => (leaf.frame, 1, 0, FlatArrange::Start, if leaf.content.is_some() { TextContent::Fixed } else { TextContent::None }),
        Decl::Text(text) => (text.frame, 1, 0, FlatArrange::Start, TextContent::Wrapping),
        Decl::Grid(grid) => (grid.frame, 0, 0, FlatArrange::Start, TextContent::None),
    };
    p.rules.size = Xy::new(size(frame.size[0]), size(frame.size[1]));
    p.rules.padding = Xy::new(frame.padding[0].map(lu), frame.padding[1].map(lu));
    let bound = |b: Option<Bound>| b.map(|b| match b { Bound::Px(v) => craft_layout::Size::Pixels(lu(v)), Bound::Fill => craft_layout::Size::Fill, Bound::MinContent => craft_layout::Size::MinContent, Bound::Automatic => craft_layout::Size::Automatic });
    p.rules.min = Xy::new(bound(frame.min[0]), bound(frame.min[1]));
    p.rules.max = Xy::new(bound(frame.max[0]), bound(frame.max[1]));
    p.layout.arrangement = ChildrenLayout::Sequence {
        axis: if axis == 0 { Axis::X } else { Axis::Y },
        arrange: match arrange {
            FlatArrange::Start => Arrange::Start,
            FlatArrange::Center => Arrange::Center,
            FlatArrange::End => Arrange::End,
            FlatArrange::SpaceBetween => Arrange::SpaceBetween,
            FlatArrange::SpaceAround => Arrange::SpaceAround,
            FlatArrange::SpaceEvenly => Arrange::SpaceEvenly,
        },
        spacing: lu(gap),
        lines: match spec.decl {
            Decl::Stack(Stack { wrap: Some(line_gap), line_align, line_stretch, .. }) => Some(craft_layout::Lines { align: arrange_of(line_align), stretch: line_stretch, ..craft_layout::Lines::new(lu(line_gap)) }),
            _ => None,
        },
    };
    if let Decl::Grid(grid) = spec.decl {
        p.layout.arrangement = ChildrenLayout::Grid {
            columns: match grid.template {
                Some(template) => craft_layout::MainAxisCellSize::Tracks(craft_layout::GridTracks::new(&template[..grid.columns as usize].iter().map(|t| match t {
                    craft_flat::Track::Px(px) => craft_layout::Track::px(lu(*px)),
                    craft_flat::Track::Fr(w) => craft_layout::Track::fr(craft_layout::Factor::whole(*w as i32)),
                    craft_flat::Track::Content => craft_layout::Track::max_content(),
                }).collect::<Vec<_>>()).unwrap()),
                None => craft_layout::MainAxisCellSize::Count(grid.columns),
            },
            spacing_x: lu(grid.gap[0]),
            spacing_y: lu(grid.gap[1]),
            main_axis: Axis::X,
            backfill: false,
            lanes: false,
        };
    }
    let pos = |a: Align| match a {
        Align::Start => (Pos::Start, Anchor::Start),
        Align::Center => (Pos::Center, Anchor::Center),
        Align::End => (Pos::End, Anchor::End),
    };
    let [x, y] = spec.item.align.map(pos);
    p.item.position = Xy::new(x.0, y.0);
    p.item.anchor = Xy::new(x.1, y.1);
    p.item.fill_weight = craft_layout::Factor::from_units(spec.item.fill_weight);
    let m = |v: Len| craft_layout::Margin::px(craft_layout::Lu::from_units(v)).expect("a finite margin");
    let [mx, my] = spec.item.margin;
    p.item.margin = Xy::new([m(mx[0]), m(mx[1])], [m(my[0]), m(my[1])]);
    for (axis, rule) in frame.rule.iter().enumerate() {
        let r = if axis == 0 { &mut p.rules.rule.x } else { &mut p.rules.rule.y };
        if rule.content_unit { r.fill_unit = craft_layout::FillUnit::Content; }
        if rule.stretch { r.base = craft_layout::SizeBase::Maximum; }
    }
    p.measure.text = text;
    p.node.disabled = frame.hidden;
    p.layout.origin_flipped = Xy::new(frame.flipped[0], frame.flipped[1]);
    p.item.free_placement = spec.item.free;
    p.item.free_margins = spec.item.free_margins;
    p
}

/// What `LayoutTree` measures: fixed content, or words that wrap.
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

/// A craft_flat arrangement as craft_layout's.
pub fn arrange_of(arrange: FlatArrange) -> Arrange {
    match arrange {
        FlatArrange::Start => Arrange::Start,
        FlatArrange::Center => Arrange::Center,
        FlatArrange::End => Arrange::End,
        FlatArrange::SpaceBetween => Arrange::SpaceBetween,
        FlatArrange::SpaceAround => Arrange::SpaceAround,
        FlatArrange::SpaceEvenly => Arrange::SpaceEvenly,
    }
}
