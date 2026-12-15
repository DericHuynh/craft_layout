//! `craft_flat`'s declarations as `craft_layout`'s `LayoutParams` and back
//! (feature `layout`): the one translation the parity tests, the
//! web-platform-tests runner and craft_ui's census share. A declaration is
//! taken from parameters only where the round trip gives them back
//! exactly; else the fields it could not carry are the reasons.

use crate::{Align, At, Place, Arrange as FlatArrange, Bound, Decl, Frame, Grid, Item, Leaf, Len, Rule, Size, Spec, Stack, Text, Track, Tracks};
use crate::geometry::{Containment, Fit, Linear, Outline, Shape, Transform, Turn};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_layout::{Anchor, Arrange, Axis, ChildrenLayout, LayoutParams, Lu, MainAxisCellSize, Pos, TextContent, Xy};

fn lu(v: Len) -> Lu { Lu::from_units(v) }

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

/// craft_layout's last line of a wrap for a flat one's (`None`: as the
/// others; any arrangement but these three is read as the start).
fn last_line_of(last_line: Option<FlatArrange>) -> craft_layout::LastLine {
    match last_line {
        None => craft_layout::LastLine::Same,
        Some(FlatArrange::Center) => craft_layout::LastLine::Center,
        Some(FlatArrange::End) => craft_layout::LastLine::End,
        Some(_) => craft_layout::LastLine::Start,
    }
}

/// A flat wrap's last line for craft_layout's.
fn last_line_from(last_line: craft_layout::LastLine) -> Option<FlatArrange> {
    match last_line {
        craft_layout::LastLine::Same => None,
        craft_layout::LastLine::Start => Some(FlatArrange::Start),
        craft_layout::LastLine::Center => Some(FlatArrange::Center),
        craft_layout::LastLine::End => Some(FlatArrange::End),
    }
}

/// craft_layout's arrangement as craft_flat's.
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
    let bound = |b: Option<Bound>| b.map(|b| match b { Bound::Px(v) => craft_layout::Size::Pixels(lu(v)), Bound::Fill => craft_layout::Size::Fill, Bound::MinContent => craft_layout::Size::MinContent, Bound::Automatic => craft_layout::Size::Automatic, Bound::Frac(f) => craft_layout::Size::Frac(craft_layout::Factor::from_units(f)), Bound::Aspect(r) => craft_layout::Size::AspectRatio(craft_layout::Factor::from_units(r)) });
    p.rules.min = Xy::new(bound(frame.min[0]), bound(frame.min[1]));
    p.rules.max = Xy::new(bound(frame.max[0]), bound(frame.max[1]));
    p.layout.arrangement = ChildrenLayout::Sequence {
        axis: if axis == 0 { Axis::X } else { Axis::Y },
        arrange: arrange_of(arrange),
        spacing: lu(gap),
        lines: match spec.decl {
            Decl::Stack(Stack { wrap: Some(line_gap), line_align, line_stretch, balance, last_line, .. }) => Some(craft_layout::Lines {
                align: arrange_of(line_align), stretch: line_stretch, balance, last_line: last_line_of(last_line), ..craft_layout::Lines::new(lu(line_gap))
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
            At::Frac(f) => Pos::Frac(craft_layout::Factor::from_units(f)),
        };
        let anchor = match place.anchor { 0 => Anchor::Start, 32768 => Anchor::Center, 65536 => Anchor::End, f => Anchor::Frac(craft_layout::Factor::from_units(f)) };
        *out = (at, anchor);
    }
    p.item.position = Xy::new(x.0, y.0);
    p.item.anchor = Xy::new(x.1, y.1);
    p.item.fill_weight = craft_layout::Factor::from_units(spec.item.fill_weight);
    let m = |v: Len| craft_layout::Margin::px(lu(v)).expect("a finite margin");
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
    p.item.grid_span = Xy::new(spec.item.span[0], spec.item.span[1]);
    p.item.grid_start = Xy::new(spec.item.start[0], spec.item.start[1]);
    shape_params(&frame.shape, &mut p);
    p
}

/// A template as craft_layout's.
fn tracks_of(template: &Tracks) -> craft_layout::GridTracks {
    let tracks: Vec<craft_layout::Track> = template.as_slice().iter().map(|t| match *t {
        Track::Px(px) => craft_layout::Track::px(lu(px)),
        Track::Fr(w) => craft_layout::Track::fr(craft_layout::Factor::whole(w as i32)),
        Track::Content => craft_layout::Track::max_content(),
    }).collect();
    craft_layout::GridTracks::new(&tracks).expect("a template of one to eight tracks")
}

/// craft_layout's template as craft_flat's, where each track is one it
/// has (a fixed length, a whole positive share of the rest, or as long as
/// its longest item); else the reasons.
fn template_of(tracks: &craft_layout::GridTracks, what: &str) -> Result<Tracks, Vec<String>> {
    let mut misses = Vec::new();
    let list: Vec<Track> = tracks.tracks().iter().map(|track| {
        if *track == craft_layout::Track::max_content() { return Track::Content; }
        match (track.min, track.max) {
            (craft_layout::TrackMin::Px(a), craft_layout::TrackMax::Px(b)) if a == b => Track::Px(a.units()),
            (_, craft_layout::TrackMax::Fr(f)) if f.units() % 65536 == 0 && f.units() > 0 => Track::Fr((f.units() / 65536) as u32),
            _ => { misses.push(format!("{what} track {}", variant(&format!("{track:?}")))); Track::Px(0) }
        }
    }).collect();
    match Tracks::new(&list) {
        Some(template) if misses.is_empty() => Ok(template),
        Some(_) => Err(misses),
        None => Err(alloc::vec![format!("{} {what}s in a template", list.len())]),
    }
}

/// A craft_flat shape as craft_layout's parameters: its outline,
/// containment, contour spacing, turn or layout transform.
fn shape_params(shape: &Shape, p: &mut LayoutParams) {
    let factor = craft_layout::Factor::from_units;
    p.node.outline = match shape.outline {
        Outline::Rect => craft_layout::Outline::Rect,
        Outline::Rounded(radii) => craft_layout::Outline::Rounded(radii.map(lu)),
        Outline::Capsule => craft_layout::Outline::Capsule,
        Outline::Superellipse(radii, n) => craft_layout::Outline::Superellipse(radii.map(lu), factor(n)),
        Outline::Ellipse => craft_layout::Outline::Ellipse,
    };
    p.layout.containment = match shape.containment {
        Containment::Box => craft_layout::Containment::Box,
        Containment::AvoidCorners => craft_layout::Containment::AvoidCorners,
        Containment::AvoidCornersPerItem => craft_layout::Containment::AvoidCornersPerItem,
        Containment::FollowShape => craft_layout::Containment::FollowShape,
        Containment::FollowShapeCenter => craft_layout::Containment::FollowShapeCenter,
    };
    p.layout.contour_spacing = shape.contour;
    match shape.turn {
        Turn::None => {}
        Turn::Quarter => p.node.turned = true,
        Turn::Linear(Transform { linear, fit }) => p.node.transform = Some(craft_layout::LayoutTransform {
            linear: craft_layout::Linear { a: factor(linear.a), b: factor(linear.b), c: factor(linear.c), d: factor(linear.d) },
            fit: match fit { Fit::MaxArea => craft_layout::Fit::MaxArea, Fit::Scale => craft_layout::Fit::Scale, Fit::Reflow => craft_layout::Fit::Reflow },
        }),
    }
}

/// craft_layout's geometry parameters as a craft_flat shape, where it
/// carries them; else what it does not.
fn shape_of(params: &LayoutParams, miss: &mut dyn FnMut(String)) -> Shape {
    let outline = match params.node.outline {
        craft_layout::Outline::Rect => Outline::Rect,
        craft_layout::Outline::Rounded(radii) => Outline::Rounded(radii.map(|r| r.units())),
        craft_layout::Outline::Capsule => Outline::Capsule,
        craft_layout::Outline::Superellipse(radii, n) => Outline::Superellipse(radii.map(|r| r.units()), n.units()),
        craft_layout::Outline::Ellipse => Outline::Ellipse,
    };
    let containment = match params.layout.containment {
        craft_layout::Containment::Box => Containment::Box,
        craft_layout::Containment::AvoidCorners => Containment::AvoidCorners,
        craft_layout::Containment::AvoidCornersPerItem => Containment::AvoidCornersPerItem,
        craft_layout::Containment::FollowShape => Containment::FollowShape,
        craft_layout::Containment::FollowShapeCenter => Containment::FollowShapeCenter,
    };
    let turn = match (params.node.turned, params.node.transform) {
        (false, None) => Turn::None,
        (true, None) => Turn::Quarter,
        (false, Some(t)) => Turn::Linear(Transform {
            linear: Linear { a: t.linear.a.units(), b: t.linear.b.units(), c: t.linear.c.units(), d: t.linear.d.units() },
            fit: match t.fit { craft_layout::Fit::MaxArea => Fit::MaxArea, craft_layout::Fit::Scale => Fit::Scale, craft_layout::Fit::Reflow => Fit::Reflow },
        }),
        (true, Some(_)) => { miss("turned and transformed".into()); Turn::None }
    };
    Shape { outline, containment, contour: params.layout.contour_spacing, turn }
}

/// Why craft_flat cannot lay out `frame`'s shape as craft_layout does on a
/// node declared as `decl`, if it cannot.
fn shape_refusal(decl: &Decl, params: &LayoutParams) -> Option<&'static str> {
    let frame = match decl { Decl::Stack(s) => &s.frame, Decl::Leaf(l) => &l.frame, Decl::Text(t) => &t.frame, Decl::Grid(g) => &g.frame };
    let shape = &frame.shape;
    // A grid keeps its items off its corners with equal tracks alone.
    if let Decl::Grid(grid) = decl && shape.avoids_corners() && (grid.template.is_some() || grid.fill.is_some() || grid.lanes) {
        return Some("containment of a grid with a template, filled columns or lanes");
    }
    // Per-cell containment where its rows are its parent's: craft_layout
    // sizes its items in their cells but places them past.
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
        if !fixed { return Some(if params.node.turned { "node.turned of a size its declarations do not fix" } else { "node.transform of a size its declarations do not fix" }); }
        if matches!(decl, Decl::Grid(_)) { return Some("a grid turned or transformed"); }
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
/// as `part.field` or a short reason. A free layout (craft_layout's
/// default) of no children is a column: it places none alike.
pub fn spec_of(params: &LayoutParams, content: Content, children: usize) -> Result<Spec, Vec<String>> {
    let mut misses: Vec<String> = Vec::new();
    let mut miss = |reason: String| if !misses.contains(&reason) { misses.push(reason) };
    let mut normalized = *params;
    if matches!(params.layout.arrangement, ChildrenLayout::Free) && children == 0 {
        normalized.layout.arrangement = self::params(&Spec::from(Stack::DEFAULT)).layout.arrangement;
    }
    let params = &normalized;
    let mut size = |s: craft_layout::Size| match s {
        craft_layout::Size::Pixels(v) => Size::Px(v.units()),
        craft_layout::Size::Frac(f) => Size::Frac(f.units()),
        craft_layout::Size::Fill => Size::Fill,
        craft_layout::Size::FitContent => Size::Fit,
        craft_layout::Size::AspectRatio(r) => Size::Aspect(r.units()),
        other => { miss(format!("size {}", variant(&format!("{other:?}")))); Size::Fit }
    };
    let rules = &params.rules;
    let sizes = [size(rules.size.x), size(rules.size.y)];
    let mut bound = |b: Option<craft_layout::Size>| match b {
        None => None,
        Some(craft_layout::Size::Pixels(v)) => Some(Bound::Px(v.units())),
        Some(craft_layout::Size::Fill) => Some(Bound::Fill),
        Some(craft_layout::Size::MinContent) => Some(Bound::MinContent),
        Some(craft_layout::Size::Automatic) => Some(Bound::Automatic),
        Some(craft_layout::Size::Frac(f)) => Some(Bound::Frac(f.units())),
        Some(craft_layout::Size::AspectRatio(r)) => Some(Bound::Aspect(r.units())),
        Some(other) => { miss(format!("bound {}", variant(&format!("{other:?}")))); None }
    };
    let (min, max) = ([bound(rules.min.x), bound(rules.min.y)], [bound(rules.max.x), bound(rules.max.y)]);
    let mut rule = |r: craft_layout::SizeRule| {
        if !matches!(r.base, craft_layout::SizeBase::Regular | craft_layout::SizeBase::Maximum) { miss(format!("size base {:?}", r.base)); }
        Rule { content_unit: r.fill_unit == craft_layout::FillUnit::Content, stretch: r.base == craft_layout::SizeBase::Maximum }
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
    let mut margin = |m: [craft_layout::Margin; 2]| m.map(|m| m.as_px().map_or_else(|| { miss("margin auto".into()); 0 }, |v| v.units()));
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
