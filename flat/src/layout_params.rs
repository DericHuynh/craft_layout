//! `craft_flat`'s declarations as `craft_flat::declare`'s `LayoutParams` and back
//! (feature `layout`): the one translation the parity tests, the
//! web-platform-tests runner and craft_ui's census share. A declaration is
//! taken from parameters only where the round trip gives them back
//! exactly; else the fields it could not carry are the reasons.

use crate::{Align, At, Place, Arrange as FlatArrange, Bound, Decl, Frame, Grid, Item, Leaf, Len, Rule, Size, Spec, Stack, Text, Track, Tracks};
use crate::geometry::{Containment, Shape, Turn};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::declare::{Anchor, Arrange, Axis, ChildrenLayout, LayoutParams, Lu, MainAxisCellSize, Pos, TextContent, Xy};

fn lu(v: Len) -> Lu { Lu::from_units(v) }

/// A craft_flat arrangement as the declarations'.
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

/// the declarations' last line of a wrap for a flat one's (`None`: as the
/// others; any arrangement but these three is read as the start).
fn last_line_of(last_line: Option<FlatArrange>) -> crate::declare::LastLine {
    match last_line {
        None => crate::declare::LastLine::Same,
        Some(FlatArrange::Center) => crate::declare::LastLine::Center,
        Some(FlatArrange::End) => crate::declare::LastLine::End,
        Some(_) => crate::declare::LastLine::Start,
    }
}

/// A flat wrap's last line for the declarations'.
fn last_line_from(last_line: crate::declare::LastLine) -> Option<FlatArrange> {
    match last_line {
        crate::declare::LastLine::Same => None,
        crate::declare::LastLine::Start => Some(FlatArrange::Start),
        crate::declare::LastLine::Center => Some(FlatArrange::Center),
        crate::declare::LastLine::End => Some(FlatArrange::End),
    }
}

/// the declarations' arrangement as craft_flat's.
pub fn arrange_from(arrange: Arrange) -> FlatArrange {
    match arrange {
        Arrange::Start => FlatArrange::Start,
        Arrange::Center => FlatArrange::Center,
        Arrange::End => FlatArrange::End,
        Arrange::SpaceBetween => FlatArrange::SpaceBetween,
        Arrange::SpaceAround => FlatArrange::SpaceAround,
        Arrange::SpaceEvenly => FlatArrange::SpaceEvenly,
    }
}

/// `spec` as `LayoutTree`'s parameters.
pub fn params(spec: &Spec) -> LayoutParams {
    let mut p = LayoutParams::DEFAULT;
    let size = |s: Size| match s {
        Size::Px(v) => crate::declare::Size::Pixels(lu(v)),
        Size::Frac(f) => crate::declare::Size::Frac(crate::declare::Factor::from_units(f)),
        Size::Fill => crate::declare::Size::Fill,
        Size::Fit => crate::declare::Size::FitContent,
        Size::Aspect(r) => crate::declare::Size::AspectRatio(crate::declare::Factor::from_units(r)),
    };
    let (frame, axis, gap, arrange, text) = match spec.decl {
        Decl::Stack(stack) => (stack.frame, stack.axis, stack.gap, stack.arrange, TextContent::None),
        Decl::Leaf(leaf) => (leaf.frame, 1, 0, FlatArrange::Start, if leaf.content.is_some() { TextContent::Fixed } else { TextContent::None }),
        Decl::Text(text) => (text.frame, 1, 0, FlatArrange::Start, TextContent::Wrapping),
        Decl::Grid(grid) => (grid.frame, 0, 0, FlatArrange::Start, TextContent::None),
    };
    p.rules.size = Xy::new(size(frame.size[0]), size(frame.size[1]));
    p.rules.padding = Xy::new(frame.padding[0].map(lu), frame.padding[1].map(lu));
    let bound = |b: Option<Bound>| b.map(|b| match b { Bound::Px(v) => crate::declare::Size::Pixels(lu(v)), Bound::Fill => crate::declare::Size::Fill, Bound::MinContent => crate::declare::Size::MinContent, Bound::Automatic => crate::declare::Size::Automatic, Bound::Frac(f) => crate::declare::Size::Frac(crate::declare::Factor::from_units(f)), Bound::Aspect(r) => crate::declare::Size::AspectRatio(crate::declare::Factor::from_units(r)) });
    p.rules.min = Xy::new(bound(frame.min[0]), bound(frame.min[1]));
    p.rules.max = Xy::new(bound(frame.max[0]), bound(frame.max[1]));
    p.layout.arrangement = ChildrenLayout::Sequence {
        axis: if axis == 0 { Axis::X } else { Axis::Y },
        arrange: arrange_of(arrange),
        spacing: lu(gap),
        lines: match spec.decl {
            Decl::Stack(Stack { wrap: Some(line_gap), line_align, line_stretch, balance, last_line, .. }) => Some(crate::declare::Lines {
                align: arrange_of(line_align), stretch: line_stretch, balance, last_line: last_line_of(last_line), ..crate::declare::Lines::new(lu(line_gap))
            }),
            _ => None,
        },
    };
    if let Decl::Grid(grid) = spec.decl {
        p.layout.arrangement = ChildrenLayout::Grid {
            columns: match grid.template {
                Some(template) => MainAxisCellSize::Tracks(tracks_of(&template)),
                None => match (grid.fill, grid.fit) {
                    (Some(track), false) => MainAxisCellSize::Width(lu(track)),
                    (Some(track), true) => MainAxisCellSize::FitWidth(lu(track)),
                    (None, _) => MainAxisCellSize::Count(grid.columns),
                },
            },
            spacing_x: lu(grid.gap[0]),
            spacing_y: lu(grid.gap[1]),
            main_axis: Axis::X,
            backfill: false,
            lanes: grid.lanes,
        };
        p.layout.grid_rows = grid.rows.as_ref().map(tracks_of);
        p.layout.subgrid_rows = grid.subgrid_rows;
    }
    let pos = |a: Align| match a {
        Align::Start => (Pos::Start, Anchor::Start),
        Align::Center => (Pos::Center, Anchor::Center),
        Align::End => (Pos::End, Anchor::End),
    };
    let [mut x, mut y] = spec.item.align.map(pos);
    for (axis, out) in [&mut x, &mut y].into_iter().enumerate() {
        let Some(place) = spec.item.place[axis] else { continue };
        let at = match place.at {
            At::Px(v) => Pos::Pixels(lu(v)),
            At::FromEnd(v) => Pos::PixelsFromEnd(lu(v)),
            At::Frac(f) => Pos::Frac(crate::declare::Factor::from_units(f)),
        };
        let anchor = match place.anchor { 0 => Anchor::Start, 32768 => Anchor::Center, 65536 => Anchor::End, f => Anchor::Frac(crate::declare::Factor::from_units(f)) };
        *out = (at, anchor);
    }
    p.item.position = Xy::new(x.0, y.0);
    p.item.anchor = Xy::new(x.1, y.1);
    p.item.fill_weight = crate::declare::Factor::from_units(spec.item.fill_weight);
    let m = |v: Len| crate::declare::Margin::px(lu(v)).expect("a finite margin");
    let [mx, my] = spec.item.margin;
    p.item.margin = Xy::new([m(mx[0]), m(mx[1])], [m(my[0]), m(my[1])]);
    for (axis, rule) in frame.rule.iter().enumerate() {
        let r = if axis == 0 { &mut p.rules.rule.x } else { &mut p.rules.rule.y };
        if rule.content_unit { r.fill_unit = crate::declare::FillUnit::Content; }
        if rule.stretch { r.base = crate::declare::SizeBase::Maximum; }
    }
    p.measure.text = text;
    p.node.disabled = frame.hidden;
    p.layout.origin_flipped = Xy::new(frame.flipped[0], frame.flipped[1]);
    p.item.free_placement = spec.item.free;
    p.item.free_margins = spec.item.free_margins;
    p.item.grid_span = Xy::new(spec.item.span[0], spec.item.span[1]);
    p.item.grid_start = Xy::new(spec.item.start[0], spec.item.start[1]);
    shape_params(&frame.shape, &mut p);
    p
}

/// A template as the declarations'.
fn tracks_of(template: &Tracks) -> crate::declare::GridTracks {
    let tracks: Vec<crate::declare::Track> = template.as_slice().iter().map(|t| match *t {
        Track::Px(px) => crate::declare::Track::px(lu(px)),
        Track::Fr(w) => crate::declare::Track::fr(crate::declare::Factor::whole(w as i32)),
        Track::Content => crate::declare::Track::max_content(),
    }).collect();
    crate::declare::GridTracks::new(&tracks).expect("a template of one to eight tracks")
}

/// the declarations' template as craft_flat's, where each track is one it
/// has (a fixed length, a whole positive share of the rest, or as long as
/// its longest item); else the reasons.
fn template_of(tracks: &crate::declare::GridTracks, what: &str) -> Result<Tracks, Vec<String>> {
    let mut misses = Vec::new();
    let list: Vec<Track> = tracks.tracks().iter().map(|track| {
        if *track == crate::declare::Track::max_content() { return Track::Content; }
        match (track.min, track.max) {
            (crate::declare::TrackMin::Px(a), crate::declare::TrackMax::Px(b)) if a == b => Track::Px(a.units()),
            (_, crate::declare::TrackMax::Fr(f)) if f.units() % 65536 == 0 && f.units() > 0 => Track::Fr((f.units() / 65536) as u32),
            _ => { misses.push(format!("{what} track {}", variant(&format!("{track:?}")))); Track::Px(0) }
        }
    }).collect();
    match Tracks::new(&list) {
        Some(template) if misses.is_empty() => Ok(template),
        Some(_) => Err(misses),
        None => Err(alloc::vec![format!("{} {what}s in a template", list.len())]),
    }
}

/// A shape as declarations: its outline, containment, contour spacing,
/// turn or layout transform.
fn shape_params(shape: &Shape, p: &mut LayoutParams) {
    p.node.outline = shape.outline;
    p.layout.containment = shape.containment;
    p.layout.contour_spacing = shape.contour;
    match shape.turn {
        Turn::None => {}
        Turn::Quarter => p.node.turned = true,
        Turn::Linear(transform) => p.node.transform = Some(transform),
    }
}

/// The shape declarations state, where craft_flat carries it; else what it
/// does not.
fn shape_of(params: &LayoutParams, miss: &mut dyn FnMut(String)) -> Shape {
    let turn = match (params.node.turned, params.node.transform) {
        (false, None) => Turn::None,
        (true, None) => Turn::Quarter,
        (false, Some(transform)) => Turn::Linear(transform),
        (true, Some(_)) => { miss("turned and transformed".into()); Turn::None }
    };
    Shape { outline: params.node.outline, containment: params.layout.containment, contour: params.layout.contour_spacing, turn }
}

/// Why craft_flat cannot lay out `frame`'s shape on a node declared as
/// `decl`, if it cannot.
fn shape_refusal(decl: &Decl, params: &LayoutParams) -> Option<&'static str> {
    let frame = match decl { Decl::Stack(s) => &s.frame, Decl::Leaf(l) => &l.frame, Decl::Text(t) => &t.frame, Decl::Grid(g) => &g.frame };
    let shape = &frame.shape;
    // A grid keeps its items off its corners with equal tracks alone.
    if let Decl::Grid(grid) = decl && shape.avoids_corners() && (grid.template.is_some() || grid.fill.is_some() || grid.lanes) {
        return Some("containment of a grid with a template, filled columns or lanes");
    }
    // Per-cell containment where its rows are its parent's: its items
    // would be sized in their cells but placed past them.
    if let Decl::Grid(grid) = decl && shape.containment == Containment::AvoidCornersPerItem && grid.subgrid_rows {
        return Some("containment item by item of a grid of its parent's rows");
    }
    // A ratio minimum on an item spanning grid tracks: what it gives the
    // tracks it spans differs.
    if frame.min.iter().any(|b| matches!(b, Some(Bound::Aspect(_)))) && (params.item.grid_span.x > 1 || params.item.grid_span.y > 1) {
        return Some("bound AspectRatio on an item spanning grid tracks");
    }
    if shape.turn != Turn::None {
        let fixed = (0..2).all(|axis| crate::geometry::exact_extent(frame, axis).is_some());
        if matches!(decl, Decl::Grid(_)) { return Some("a grid turned or transformed"); }
        if !fixed && params.node.turned { return Some("node.turned of a size its declarations do not fix"); }
        if !fixed && let Some(reason) = transform_refusal(decl, frame) { return Some(reason); }
    }
    // A minimum from a ratio: where its node fits its content, with no
    // maximum from its min-content and its other size no ratio.
    for axis in 0..2 {
        if matches!(frame.max[axis], Some(Bound::Aspect(_))) { return Some("bound AspectRatio as a maximum"); }
        if matches!(frame.min[axis], Some(Bound::Aspect(_))) && (frame.size[axis] != Size::Fit || matches!(frame.max[axis], Some(Bound::MinContent | Bound::Automatic)) || frame.rule[axis].stretch || matches!(frame.size[1 - axis], Size::Aspect(_)) || matches!(frame.min[1 - axis], Some(Bound::Aspect(_)))) {
            return Some("bound AspectRatio but as the minimum of a size that fits its content");
        }
        // A text's width from its height, which its width wraps: a cycle.
        if axis == 0 && matches!(frame.min[0], Some(Bound::Aspect(_))) && matches!(decl, Decl::Text(_)) { return Some("bound AspectRatio on a text's width"); }
    }
    None
}

/// Why craft_flat cannot fit a transformed node of a size its
/// declarations do not fix in its parent's room, if it cannot: it carries
/// one whose lengths are fixed, fill or are fractions of that room, one
/// from the other by a ratio, and a text's height that fits its content;
/// unbounded, and reflowed only where it is text.
fn transform_refusal(decl: &Decl, frame: &Frame) -> Option<&'static str> {
    let text = matches!(decl, Decl::Text(_));
    let reads = |s: Size| matches!(s, Size::Px(_) | Size::Fill | Size::Frac(_));
    let [x, y] = frame.size;
    let carried = match (x, y) {
        (x, y) if reads(x) && reads(y) => true,
        (Size::Aspect(_), y) => reads(y),
        (x, Size::Aspect(_)) => reads(x),
        (x, Size::Fit) => text && reads(x),
        _ => false,
    };
    if !carried { return Some("node.transform of a size that neither its declarations fix nor its parent's room gives"); }
    if frame.min.iter().chain(&frame.max).any(Option::is_some) || frame.rule.iter().any(|r| r.stretch) { return Some("node.transform of a bounded size its declarations do not fix"); }
    if !text && matches!(frame.shape.turn, Turn::Linear(t) if t.fit == crate::geometry::Fit::Reflow) { return Some("Fit::Reflow of no text"); }
    None
}

/// Whether a node declared as `spec` is transformed with a size its
/// declarations do not fix: one that reads its parent's room.
pub fn reads_room(spec: &Spec) -> bool {
    let frame = match &spec.decl { Decl::Stack(s) => &s.frame, Decl::Leaf(l) => &l.frame, Decl::Text(t) => &t.frame, Decl::Grid(g) => &g.frame };
    matches!(frame.shape.turn, Turn::Linear(_)) && !(0..2).all(|axis| crate::geometry::exact_extent(frame, axis).is_some())
}

/// Why craft_flat cannot lay out a node declared as `spec`, transformed
/// with a size that reads its parent's room, in a parent of `parent`'s
/// parameters, if it cannot: a parent that fits its content (whose content
/// box would read the child's footprint, which reads that box: a cycle),
/// wraps its children or is a grid. `None` for any other node.
pub fn parent_refusal(spec: &Spec, parent: &LayoutParams) -> Option<&'static str> {
    if !reads_room(spec) { return None; }
    let room = |s: crate::declare::Size| matches!(s, crate::declare::Size::Pixels(_) | crate::declare::Size::Fill | crate::declare::Size::Frac(_));
    let bound = |b: Option<crate::declare::Size>| b.is_none_or(|b| room(b));
    let p = &parent.rules;
    let sized = |size: crate::declare::Size, across: crate::declare::Size| room(size) || matches!(size, crate::declare::Size::AspectRatio(_)) && room(across);
    if !(sized(p.size.x, p.size.y) && sized(p.size.y, p.size.x) && bound(p.min.x) && bound(p.max.x) && bound(p.min.y) && bound(p.max.y)) {
        return Some("node.transform of a size that reads a parent that fits its content");
    }
    match parent.layout.arrangement {
        ChildrenLayout::Sequence { lines: None, .. } | ChildrenLayout::Free => None,
        _ => Some("node.transform of a size that reads a parent that wraps or is a grid"),
    }
}

/// What a node's text is, for [`spec_of`]: craft_flat's text is words a
/// space apart at one line height, its fixed content a size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    /// No content of its own.
    None,
    /// Words a `space` apart in lines `line` high.
    Words { line: Len, space: Len },
    /// A size that does not wrap.
    Fixed([Len; 2]),
    /// Measured by the caller (shaped text): a text given as its steps
    /// (`Tree::add_shaped`); fixed, one step.
    Measured,
}

/// `params` as a craft_flat declaration, where the round trip through
/// [`params`] gives them back exactly; else every field it could not carry,
/// as `part.field` or a short reason. A free layout (the declarations'
/// default) of no children is a column: it places none alike.
pub fn spec_of(params: &LayoutParams, content: Content, children: usize) -> Result<Spec, Vec<String>> {
    let mut misses: Vec<String> = Vec::new();
    let mut miss = |reason: String| if !misses.contains(&reason) { misses.push(reason) };
    let mut normalized = *params;
    if matches!(params.layout.arrangement, ChildrenLayout::Free) && children == 0 {
        normalized.layout.arrangement = self::params(&Spec::from(Stack::DEFAULT)).layout.arrangement;
    }
    let params = &normalized;
    let mut size = |s: crate::declare::Size| match s {
        crate::declare::Size::Pixels(v) => Size::Px(v.units()),
        crate::declare::Size::Frac(f) => Size::Frac(f.units()),
        crate::declare::Size::Fill => Size::Fill,
        crate::declare::Size::FitContent => Size::Fit,
        crate::declare::Size::AspectRatio(r) => Size::Aspect(r.units()),
        other => { miss(format!("size {}", variant(&format!("{other:?}")))); Size::Fit }
    };
    let rules = &params.rules;
    let sizes = [size(rules.size.x), size(rules.size.y)];
    let mut bound = |b: Option<crate::declare::Size>| match b {
        None => None,
        Some(crate::declare::Size::Pixels(v)) => Some(Bound::Px(v.units())),
        Some(crate::declare::Size::Fill) => Some(Bound::Fill),
        Some(crate::declare::Size::MinContent) => Some(Bound::MinContent),
        Some(crate::declare::Size::Automatic) => Some(Bound::Automatic),
        Some(crate::declare::Size::Frac(f)) => Some(Bound::Frac(f.units())),
        Some(crate::declare::Size::AspectRatio(r)) => Some(Bound::Aspect(r.units())),
        Some(other) => { miss(format!("bound {}", variant(&format!("{other:?}")))); None }
    };
    let (min, max) = ([bound(rules.min.x), bound(rules.min.y)], [bound(rules.max.x), bound(rules.max.y)]);
    let mut rule = |r: crate::declare::SizeRule| {
        if !matches!(r.base, crate::declare::SizeBase::Regular | crate::declare::SizeBase::Maximum) { miss(format!("size base {:?}", r.base)); }
        Rule { content_unit: r.fill_unit == crate::declare::FillUnit::Content, stretch: r.base == crate::declare::SizeBase::Maximum }
    };
    let frame = Frame {
        size: sizes,
        padding: [rules.padding.x.map(|v| v.units()), rules.padding.y.map(|v| v.units())],
        min,
        max,
        hidden: params.node.disabled,
        rule: [rule(rules.rule.x), rule(rules.rule.y)],
        flipped: [params.layout.origin_flipped.x, params.layout.origin_flipped.y],
        shape: shape_of(params, &mut miss),
    };
    let free = params.item.free_placement;
    let mut place = [None; 2];
    let mut align = |axis: usize, p: Pos, anchor: Anchor| match p {
        Pos::Start => Align::Start,
        Pos::Center => Align::Center,
        Pos::End => Align::End,
        // Free children only: a position in a flow is the flow's.
        Pos::Pixels(_) | Pos::PixelsFromEnd(_) | Pos::Frac(_) if free => {
            let at = match p { Pos::Pixels(v) => At::Px(v.units()), Pos::PixelsFromEnd(v) => At::FromEnd(v.units()), Pos::Frac(f) => At::Frac(f.units()), _ => unreachable!() };
            let anchor = match anchor { Anchor::Start => 0, Anchor::Center => 32768, Anchor::End => 65536, Anchor::Frac(f) => f.units() };
            place[axis] = Some(Place { at, anchor });
            Align::Start
        }
        other => { miss(format!("position {} in a flow", variant(&format!("{other:?}")))); Align::Start }
    };
    let aligned = [align(0, params.item.position.x, params.item.anchor.x), align(1, params.item.position.y, params.item.anchor.y)];
    let mut margin = |m: [crate::declare::Margin; 2]| m.map(|m| m.as_px().map_or_else(|| { miss("margin auto".into()); 0 }, |v| v.units()));
    let margins = [margin(params.item.margin.x), margin(params.item.margin.y)];
    let item = Item {
        align: aligned,
        fill_weight: params.item.fill_weight.units(),
        margin: margins,
        free: params.item.free_placement,
        free_margins: params.item.free_margins,
        place,
        span: [params.item.grid_span.x, params.item.grid_span.y],
        start: [params.item.grid_start.x, params.item.grid_start.y],
    };
    let decl = match (&params.layout.arrangement, params.measure.text, content) {
        (_, TextContent::Wrapping, Content::Words { line, space }) => Decl::Text(Text { frame, line, space }),
        (_, TextContent::Fixed, Content::Fixed(size)) => Decl::Leaf(Leaf { frame, content: Some(size) }),
        (_, TextContent::Wrapping | TextContent::Fixed, Content::Measured) => Decl::Text(Text { frame, ..Text::DEFAULT }),
        (_, TextContent::Wrapping | TextContent::Fixed, _) => return Err(alloc::vec!["text without its content".into()]),
        (ChildrenLayout::Sequence { axis, arrange, spacing, lines }, ..) => Decl::Stack(Stack {
            frame,
            axis: if *axis == Axis::X { 0 } else { 1 },
            gap: spacing.units(),
            arrange: arrange_from(*arrange),
            wrap: lines.map(|lines| lines.gap.units()),
            line_align: lines.map_or(FlatArrange::Start, |lines| arrange_from(lines.align)),
            line_stretch: lines.is_some_and(|lines| lines.stretch),
            balance: lines.is_some_and(|lines| lines.balance),
            last_line: lines.and_then(|lines| last_line_from(lines.last_line)),
        }),
        (ChildrenLayout::Grid { columns, spacing_x, spacing_y, lanes, .. }, ..) => {
            let mut fill = None;
            let mut template = None;
            let count = match columns {
                MainAxisCellSize::Count(n) => *n,
                MainAxisCellSize::Width(track) => { fill = Some((track.units(), false)); 1 }
                MainAxisCellSize::FitWidth(track) => { fill = Some((track.units(), true)); 1 }
                MainAxisCellSize::Tracks(tracks) => match template_of(tracks, "column") {
                    Ok(tracks) => { template = Some(tracks); tracks.len() as u32 }
                    Err(reasons) => { for r in reasons { miss(r); } 2 }
                },
                other => { miss(format!("grid columns {}", variant(&format!("{other:?}")))); 2 }
            };
            // Lanes over content tracks: tracks sized by items whose lanes
            // their sizes choose, not carried.
            if *lanes && template.is_some_and(|t| t.reads_items()) { miss("lanes over content tracks".into()); }
            let rows = params.layout.grid_rows.and_then(|tracks| match template_of(&tracks, "row") {
                // Rows sized by their items size as CSS does: not carried.
                Ok(rows) if rows.reads_items() => { miss("rows sized by their items".into()); None }
                Ok(rows) => Some(rows),
                Err(reasons) => { for r in reasons { miss(r); } None }
            });
            Decl::Grid(Grid {
                frame,
                columns: count,
                gap: [spacing_x.units(), spacing_y.units()],
                template,
                rows,
                subgrid_rows: params.layout.subgrid_rows,
                fill: fill.map(|f| f.0),
                fit: fill.is_some_and(|f| f.1),
                lanes: *lanes,
            })
        }
        (other, ..) => return Err(alloc::vec![format!("arrangement {}", variant(&format!("{other:?}")))]),
    };
    let spec = Spec { decl, item };
    if let Some(reason) = shape_refusal(&spec.decl, params) { miss(reason.into()); }
    let mut back = self::params(&spec);
    // A shaped text is fixed where its steps are one.
    if content == Content::Measured && matches!(spec.decl, Decl::Text(_)) { back.measure.text = params.measure.text; }
    if back != *params { for d in differences(params, &back) { miss(d); } }
    if misses.is_empty() { Ok(spec) } else { Err(misses) }
}

/// A `Debug` value's name: `Name(..)` or `Name { .. }` as `Name`.
fn variant(debug: &str) -> &str { debug.split([' ', '{', '(']).next().unwrap_or("") }

/// The fields where `a` and `b` differ, as `part.field` (by their `Debug`
/// forms, into structs and options both sides share).
pub fn differences(a: &LayoutParams, b: &LayoutParams) -> Vec<String> {
    fn walk(group: &str, field: &str, x: &str, y: &str, out: &mut Vec<String>) {
        if x == y { return; }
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
                let mut d = format!("{group}.{field}");
                for part in ["rules", "layout", "item", "measure", "node"] { d = d.replacen(&format!("{part}.{part}."), &format!("{part}."), 1); }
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

/// A `Debug` struct's top-level fields: `Name { a: x, b: y }` as
/// `[(a, x), (b, y)]`.
fn fields(s: &str) -> Option<Vec<(String, String)>> {
    use alloc::string::ToString;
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
