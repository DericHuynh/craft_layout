//! Translates fixture CSS into craft `LayoutParams`.
//!
//! The translation only uses craft features whose semantics coincide with the
//! CSS property. Anything else is reported as unsupported, so the scoreboard
//! separates "craft computes this differently" from "craft cannot express this".

use crate::ahem::AhemText;
use crate::css::{Style, Value};
use craft_layout::{
    Anchor, Arrange, Axis, ChildrenLayout, GridTemplate, GridTracks, LayoutParams, LayoutTree, MainAxisCellSize, Margin, NodeId, Pos,
    Factor, Lu, Size, SizeBase, TextContent, Track, TrackMax, TrackMin, Xy,
};

pub type Tree = LayoutTree<AhemText>;

/// How a parent lays out its in-flow children, as far as items need to know.
#[derive(Clone, Copy)]
pub enum Parent {
    /// The fixture root, placed in the window's top-left corner.
    Viewport { definite: Xy<bool> },
    /// `rtl`: the parent lays out right to left (its X origin flipped).
    /// `wraps`: its lines break (`flex-wrap`). `definite_cross`: its own
    /// cross size is definite (css-flexbox §9.8), so a single line's
    /// stretched items are too.
    /// `justify`: its `justify-content` keyword and whether its direction
    /// is reversed, for an absolute child's static position.
    /// `cross_reversed`: `wrap-reverse`, whose flipped cross axis
    /// `start` and `end` alignment does not follow.
    /// `align_safe`: its `align-items` is `safe`.
    Flex { main: Axis, align_items: Align, align_safe: bool, rtl: bool, wraps: bool, cross_reversed: bool, definite_cross: bool, definite_main: bool, justify: (&'static str, bool) },
    Block { rtl: bool },
    /// A grid: its items stretch on both axes unless they align. `content`:
    /// whether its tracks on each axis read their items.
    /// `self_justify`: the items' `justify-items` is `self-start` (true) or
    /// `self-end` (false), which follow each item's own direction.
    Grid { justify_items: Align, align_items: Align, rtl: bool, content: Xy<bool>, explicit: Xy<u16>, self_justify: Option<bool> },
}

/// A track's lower bound: px, `auto`, `min-content`, `max-content`.
fn track_min(text: &str) -> Option<TrackMin> {
    let text = text.trim();
    Some(match text {
        "auto" => TrackMin::Auto,
        "min-content" => TrackMin::MinContent,
        "max-content" => TrackMin::MaxContent,
        _ => match text.strip_suffix('%') {
            Some(percent) => TrackMin::Percent(percent.parse::<Lu>().ok()?.ratio_to(Lu::px(100))),
            None => TrackMin::Px(text.strip_suffix("px")?.parse().ok()?),
        },
    })
}

/// A track's upper bound: px, `fr`, `auto`, `min-content`, `max-content`.
fn track_max(text: &str) -> Option<TrackMax> {
    let text = text.trim();
    Some(match text {
        "auto" => TrackMax::Auto,
        "min-content" => TrackMax::MinContent,
        "max-content" => TrackMax::MaxContent,
        _ => match (text.strip_suffix("fr"), text.strip_suffix('%')) {
            (Some(fr), _) => TrackMax::Fr(fr.parse().ok()?),
            (_, Some(percent)) => TrackMax::Percent(percent.parse::<Lu>().ok()?.ratio_to(Lu::px(100))),
            _ => TrackMax::Px(text.strip_suffix("px")?.parse().ok()?),
        },
    })
}

/// A track list (`grid-template-columns`) in craft's tracks: px, `fr`
/// (CSS's `minmax(auto, fr)`), `auto`, `min-content`, `max-content`,
/// `fit-content(px)`, `minmax(min, max)` of those, and `repeat(n, …)`.
/// Percentages and `repeat(auto-fill | auto-fit, …)` have no counterpart.
fn tracks(raw: &str) -> Result<Vec<Track>> {
    Ok(crate::grid_lines::template(raw, &track)?.tracks)
}

/// One track of a list (`tracks`), as craft's tracks.
fn track(part: &str) -> Result<Vec<Track>> {
    let number = |text: &str, unit: &str| text.trim().strip_suffix(unit).and_then(|v| v.parse::<Lu>().ok());
    let mut out = Vec::new();
    if let Some(px) = number(part, "px") {
        out.push(Track::px(px));
    } else if let Some(fr) = part.trim().strip_suffix("fr").and_then(|v| v.parse::<Factor>().ok()) {
        out.push(Track::between(TrackMin::Auto, TrackMax::Fr(fr)));
    } else if let (Some(min), Some(max)) = (track_min(part), track_max(part)) {
        out.push(Track::between(min, max));
    } else if let Some(limit) = part.strip_prefix("fit-content(").and_then(|p| p.strip_suffix(')')).and_then(|p| number(p, "px")) {
        out.push(Track::fit_content(limit));
    } else if let Some(percent) = part.strip_prefix("fit-content(").and_then(|p| p.strip_suffix(')')).and_then(|p| number(p, "%")) {
        out.push(Track::between(TrackMin::Auto, TrackMax::FitContentPercent(percent.ratio_to(Lu::px(100)))));
    } else if let Some(inner) = part.strip_prefix("minmax(").and_then(|p| p.strip_suffix(')')) {
        let (min, max) = inner.split_once(',').ok_or("minmax")?;
        match (track_min(min), track_max(max)) {
            (Some(min), Some(max)) => out.push(Track::between(min, max)),
            _ => return unsupported(format!("track minmax({inner})")),
        }
    } else {
        return unsupported(format!("track {part}"));
    }
    Ok(out)
}

/// A grid line (`grid-column-start`, from 1) or span (`span n`), or auto.
fn line(raw: &str, explicit: u16) -> Result<Option<(u16, bool)>> {
    Ok(match raw.trim() {
        "auto" => None,
        other => match other.strip_prefix("span ") {
            Some(n) => Some((n.trim().parse().map_err(|_| format!("span {n}"))?, true)),
            None => match other.parse::<i32>() {
                Ok(n) if n >= 1 => Some((n as u16, false)),
                // From the end of the explicit grid: -1 is its last line.
                Ok(n) if n < 0 && explicit as i32 + 2 + n >= 1 => Some(((explicit as i32 + 2 + n) as u16, false)),
                _ => return unsupported(format!("grid line {other}")),
            },
        },
    })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Stretch,
    Start,
    Center,
    End,
}

pub struct Built {
    pub node: NodeId,
    pub children: Vec<Built>,
}

type Result<T> = std::result::Result<T, String>;

/// A text leaf's measurer: Taffy's convention, or with `breaks="spaces"`
/// (web-platform-tests) its font size, line height and white space.
fn text_of(style: &Style, text: &str) -> Result<AhemText> {
    if style.get("breaks") != Some("spaces") {
        return Ok(AhemText::new(text));
    }
    let glyph = style.number("font-size", Lu::px(10))?;
    let line = style.number("line-height", glyph)?;
    let nowrap = match style.keyword("white-space", "normal") {
        "normal" => false,
        "nowrap" => true,
        other => return unsupported(format!("white-space={other}")),
    };
    Ok(AhemText::styled(text, glyph, line, nowrap))
}

fn unsupported<T>(what: impl Into<String>) -> Result<T> {
    Err(what.into())
}

/// `Start` and `End` exchanged.
fn swapped(align: Align) -> Align {
    match align {
        Align::Start => Align::End,
        Align::End => Align::Start,
        other => other,
    }
}

fn align(raw: &str) -> Result<Option<Align>> {
    Ok(Some(match raw {
        "normal" | "stretch" => Align::Stretch,
        "flex-start" | "start" | "self-start" => Align::Start,
        "center" => Align::Center,
        "flex-end" | "end" | "self-end" => Align::End,
        "auto" => return Ok(None),
        other => return unsupported(format!("align={other}")),
    }))
}

/// A `justify-content` keyword kept for static positions: the ones
/// `arrange` accepts.
fn static_keyword(raw: &str) -> &'static str {
    match raw {
        "flex-end" => "flex-end",
        "end" => "end",
        "center" => "center",
        "space-around" => "space-around",
        "space-evenly" => "space-evenly",
        "start" => "start",
        _ => "flex-start",
    }
}

/// An alignment keyword without its overflow mode, and whether it is `safe`
/// (`unsafe` is the keyword itself).
fn strip_safe(raw: &str) -> (&str, bool) {
    if let Some(rest) = raw.strip_prefix("safe ") { (rest, true) }
    else if let Some(rest) = raw.strip_prefix("unsafe ") { (rest, false) }
    else { (raw, false) }
}

fn arrange(raw: &str) -> Result<Arrange> {
    Ok(match raw {
        "normal" | "flex-start" | "start" => Arrange::Start,
        "flex-end" | "end" => Arrange::End,
        "center" => Arrange::Center,
        "space-between" => Arrange::SpaceBetween,
        "space-around" => Arrange::SpaceAround,
        "space-evenly" => Arrange::SpaceEvenly,
        other => return unsupported(format!("justify-content={other}")),
    })
}

fn px(style: &Style, name: &str) -> Result<Lu> {
    match style.value(name) {
        None => Ok(Lu::ZERO),
        Some(Value::Px(v)) => Ok(v),
        Some(Value::Number(v)) if v == Factor::ZERO => Ok(Lu::ZERO),
        Some(other) => unsupported(format!("{name}={other:?}")),
    }
}

/// A box's parent's content size on `axis`, where it is in pixels (less a
/// scrollbar gutter across it).
fn parent_content(xml: roxmltree::Node, axis: Axis) -> Option<Lu> {
    let parent = Style::new(xml.parent_element()?);
    let (name, sides, across) = if axis == Axis::X { ("width", ["left", "right"], "overflow-y") } else { ("height", ["top", "bottom"], "overflow-x") };
    let Some(Value::Px(size)) = parent.value(name) else { return None };
    let sum = |kind: &str| sides.iter().map(|side| px(&parent, &format!("{kind}-{side}")).unwrap_or(Lu::ZERO)).fold(Lu::ZERO, |a, b| a + b);
    let gutter = if parent.keyword(across, "visible") == "scroll" { parent.number("scrollbar-width", Lu::ZERO).unwrap_or(Lu::ZERO) } else { Lu::ZERO };
    Some(match parent.keyword("box-sizing", "border-box") {
        "content-box" => size,
        _ => size - sum("padding") - sum("border"),
    } - gutter)
}

/// The width of a box's containing block where it is in pixels: its
/// parent's content box, or for an absolutely positioned box its padding
/// box; less a scrollbar gutter.
fn containing_width(xml: roxmltree::Node, positioned: bool) -> Option<Lu> {
    let parent = Style::new(xml.parent_element()?);
    // A grid item's containing block is its grid area.
    if !positioned && parent.keyword("display", "flex") == "grid" { return None; }
    let Some(Value::Px(width)) = parent.value("width") else { return None };
    let sum = |kind: &str| ["left", "right"].iter().map(|side| px(&parent, &format!("{kind}-{side}")).unwrap_or(Lu::ZERO)).fold(Lu::ZERO, |a, b| a + b);
    let gutter = if parent.keyword("overflow-y", "visible") == "scroll" { parent.number("scrollbar-width", Lu::ZERO).unwrap_or(Lu::ZERO) } else { Lu::ZERO };
    let content = match parent.keyword("box-sizing", "border-box") {
        "content-box" => width,
        _ => width - sum("padding") - sum("border"),
    } - gutter;
    Some(if positioned { content + sum("padding") } else { content })
}

fn margin(style: &Style, name: &str) -> Result<Margin> {
    match style.value(name) {
        None => Ok(Margin::ZERO),
        Some(Value::Px(v)) => Margin::px(v).ok_or_else(|| format!("{name}={v}")),
        Some(other) => unsupported(format!("{name}={other:?}")),
    }
}

/// A size declaration, with `extra` added to pixel values for content-box sizing.
fn size(value: Option<Value>, name: &str, extra: Lu) -> Result<Option<Size>> {
    Ok(match value {
        None | Some(Value::Auto) => None,
        Some(Value::Px(v)) => Some(Size::Pixels(v + extra)),
        Some(Value::Percent(p)) if extra == Lu::ZERO => Some(Size::Frac(p)),
        Some(Value::MaxContent) => Some(Size::FitContent),
        Some(Value::MinContent) => Some(Size::MinContent),
        // `stretch` fills the containing block less the margins, whatever
        // the box sizing: craft's `Fill`.
        Some(Value::Stretch) => Some(Size::Fill),
        Some(other) => return unsupported(format!("{name}={other:?}")),
    })
}

pub fn build(tree: &mut Tree, flow: &mut craft_css::BlockFlow, parent: &NodeId, xml: roxmltree::Node, context: Parent) -> Result<Built> {
    let style = Style::new(xml);
    let mut params = LayoutParams::DEFAULT;

    // Properties craft has no counterpart for yet.
    // Right to left, a container's X origin is flipped (craft's mirrored
    // frame): rows, a column's start, block children and grid columns start
    // at the right, while padding, margins and insets stay physical, as in CSS.
    let rtl = match style.keyword("direction", "ltr") {
        "ltr" => false,
        "rtl" => true,
        other => return unsupported(format!("direction={other}")),
    };
    for (name, initial) in [
        ("float", "none"),
        ("clear", "none"),
        ("contain", "none"),
        ("writing-mode", "horizontal-tb"),
        ("text-align", "auto"),
    ] {
        let value = style.keyword(name, initial);
        if value != initial {
            return unsupported(format!("{name}={value}"));
        }
    }
    // Overflow other than visible makes a scroll container; `scroll`
    // reserves its scrollbar inside the box, across the scrolling axis.
    let scrollbar = style.number("scrollbar-width", Lu::ZERO)?;
    let mut gutter = Xy::new(Lu::ZERO, Lu::ZERO);
    for (axis, name) in [(Axis::X, "overflow-x"), (Axis::Y, "overflow-y")] {
        match style.keyword(name, "visible") {
            "visible" => {}
            "hidden" | "clip" => params.rules.scrolls[axis] = true,
            "scroll" => {
                params.rules.scrolls[axis] = true;
                gutter[axis.other()] += scrollbar;
            }
            other => return unsupported(format!("{name}={other}")),
        }
    }

    // Box edges. Borders lay out exactly like padding.
    // Percentage paddings and margins, on every side, are of the
    // containing block's width (CSS 2 §8.3, §8.4): exact in pixels where
    // that width is.
    let containing = containing_width(xml, matches!(style.keyword("position", "relative"), "absolute"));
    let percent_px = |name: &str| -> Result<Lu> {
        match (style.value(name), containing) {
            (Some(Value::Percent(_)), Some(width)) => style.percent_of(name, width).ok_or_else(|| format!("{name}")),
            _ => px(&style, name),
        }
    };
    let percent_margin = |name: &str| -> Result<Margin> {
        match (style.value(name), containing) {
            (Some(Value::Percent(_)), Some(width)) => style.percent_of(name, width).and_then(Margin::px).ok_or_else(|| format!("{name}")),
            _ => margin(&style, name),
        }
    };
    let edges = |side: &str| -> Result<Lu> { Ok(percent_px(&format!("padding-{side}"))? + px(&style, &format!("border-{side}"))?) };
    // The vertical scrollbar sits at the inline end: the left, right to left.
    let (gutter_left, gutter_right) = if rtl { (gutter.x, Lu::ZERO) } else { (Lu::ZERO, gutter.x) };
    params.rules.padding = Xy::new([edges("left")? + gutter_left, edges("right")? + gutter_right], [edges("top")?, edges("bottom")? + gutter.y]);
    // A block item's `auto` inline margins share the spare space across its
    // container (`craft_css::BlockFlow::auto_margins`).
    let positioned = matches!(style.keyword("position", "relative"), "absolute");
    let block_item = matches!(context, Parent::Block { .. }) && !positioned;
    // A grid item's `auto` margins align it in its area.
    let grid_item = matches!(context, Parent::Grid { .. }) && !matches!(style.keyword("position", "relative"), "absolute");
    // A flex item's `auto` margins across its line align it there, and
    // along a single line share the space it leaves (`auto_margins`).
    let (flex_cross, flex_main) = match context {
        Parent::Flex { main, wraps, .. } if !matches!(style.keyword("position", "relative"), "absolute") =>
            (Some(main.other()), if wraps { None } else { Some(main) }),
        _ => (None, None),
    };
    let inline = |name: &str| -> Result<(Margin, bool)> {
        match style.value(name) {
            // An absolute box's `auto` margins take the space its insets
            // leave, where they do (below).
            Some(Value::Auto) if block_item || grid_item || flex_cross == Some(Axis::X) || flex_main == Some(Axis::X) || positioned => Ok((Margin::ZERO, true)),
            _ => Ok((percent_margin(name)?, false)),
        }
    };
    let ((left, left_auto), (right, right_auto)) = (inline("margin-left")?, inline("margin-right")?);
    let block_margin = |name: &str| -> Result<(Margin, bool)> {
        match style.value(name) {
            Some(Value::Auto) if grid_item || flex_cross == Some(Axis::Y) || flex_main == Some(Axis::Y) || positioned => Ok((Margin::ZERO, true)),
            // A block box's vertical `auto` margins are zero.
            Some(Value::Auto) if block_item => Ok((Margin::ZERO, false)),
            _ => Ok((percent_margin(name)?, false)),
        }
    };
    let ((top, top_auto), (bottom, bottom_auto)) = (block_margin("margin-top")?, block_margin("margin-bottom")?);
    params.item.margin = Xy::new([left, right], [top, bottom]);
    let content_box = match style.keyword("box-sizing", "border-box") {
        "border-box" => false,
        "content-box" => true,
        other => return unsupported(format!("box-sizing={other}")),
    };
    // A content-box size adds padding and borders, not the scrollbar
    // gutter, which comes out of the content box (css-overflow-3 §3.1).
    let extra = |axis: Axis| if content_box { params.rules.padding[axis][0] + params.rules.padding[axis][1] - gutter[axis] } else { Lu::ZERO };
    let (extra_x, extra_y) = (extra(Axis::X), extra(Axis::Y));

    let width = size(style.value("width"), "width", extra_x)?;
    let height = size(style.value("height"), "height", extra_y)?;
    params.rules.min = Xy::new(size(style.value("min-width"), "min-width", extra_x)?, size(style.value("min-height"), "min-height", extra_y)?);
    params.rules.max = Xy::new(size(style.value("max-width"), "max-width", extra_x)?, size(style.value("max-height"), "max-height", extra_y)?);

    // The node's own container behavior.
    let text = xml.first_element_child().is_none().then(|| xml.text()).flatten().map(str::trim);
    // `flow-root` is a block container that starts a formatting context of
    // its own (`BlockFlow::own_context`).
    let flow_root = style.keyword("display", "flex") == "flow-root";
    let display = if flow_root { "block" } else { style.keyword("display", "flex") };
    let mut own_flex_main = None;
    let mut own_justify_content = ("normal", false);
    let mut own_align = Align::Stretch;
    let mut cross_reversed = false;
    let mut own_align_safe = false;
    let mut own_justify = Align::Stretch;
    let mut own_self_justify = None;
    match display {
        "none" => params.node.disabled = true,
        "flex" => {
            let direction = style.keyword("flex-direction", "row");
            let (main, reverse) = match direction {
                "row" => (Axis::X, false),
                "row-reverse" => (Axis::X, true),
                "column" => (Axis::Y, false),
                "column-reverse" => (Axis::Y, true),
                other => return unsupported(format!("flex-direction={other}")),
            };
            params.layout.origin_flipped[main] = reverse;
            if rtl {
                // A row's start is the right (`row-reverse` then runs left to
                // right); a column's cross start is the right.
                params.layout.origin_flipped.x = !params.layout.origin_flipped.x || main == Axis::Y;
            }
            let gap = |name| px(&style, name);
            let (main_gap, cross_gap) = match main {
                Axis::X => (gap("column-gap")?, gap("row-gap")?),
                Axis::Y => (gap("row-gap")?, gap("column-gap")?),
            };
            // `safe` falls back to `start` where the subject overflows
            // (`LayoutParams::safe_arrange`, `LayoutParams::safe`).
            let (justify_raw, justify_safe) = strip_safe(style.keyword("justify-content", "normal"));
            let arrange = arrange(justify_raw)?;
            // `start` and `end` name the container's own sides, which a
            // reversed direction does not swap (unlike `flex-start`).
            let arrange = match (reverse, justify_raw, arrange) {
                (true, "start" | "end", Arrange::Start) => Arrange::End,
                (true, "start" | "end", Arrange::End) => Arrange::Start,
                (_, _, arrange) => arrange,
            };
            params.layout.safe_arrange = justify_safe;
            own_justify_content = (static_keyword(justify_raw), reverse);
            let (items_raw, items_safe) = strip_safe(style.keyword("align-items", "normal"));
            own_align = align(items_raw)?.unwrap_or(Align::Stretch);
            own_align_safe = items_safe;
            params.layout.arrangement = match style.keyword("flex-wrap", "nowrap") {
                "nowrap" => {
                    // A single-line container ignores `align-content`
                    // (css-flexbox §8.4).
                    let _ = style.keyword("align-content", "normal");
                    ChildrenLayout::Sequence { axis: main, arrange, spacing: main_gap, lines: None }
                }
                wrap @ ("wrap" | "wrap-reverse") => {
                    // `wrap-reverse` swaps cross-start and cross-end: the
                    // lines stack, and items align, from the cross end.
                    if wrap == "wrap-reverse" {
                        let cross = main.other();
                        params.layout.origin_flipped[cross] = !params.layout.origin_flipped[cross];
                        cross_reversed = true;
                        // `start` and `end` name the container's own sides,
                        // which the reversal does not swap.
                        if matches!(strip_safe(style.keyword("align-items", "normal")).0, "start" | "end") { own_align = swapped(own_align); }
                    }
                    // A cross size from the lines' own content leaves no free
                    // space between them, where every `align-content` packs
                    // them at the start: so for an `auto` cross size, without
                    // bounds, of a box its parent sizes to content.
                    let (size, min, max, start, end) = if main == Axis::X { ("height", "min-height", "max-height", "top", "bottom") } else { ("width", "min-width", "max-width", "left", "right") };
                    let free = |name: &str| matches!(style.value(name), None | Some(Value::Auto));
                    let positioned = style.keyword("position", "relative") == "absolute";
                    let content_cross = free(size) && style.value(min).is_none() && style.value(max).is_none()
                        && match context {
                            Parent::Viewport { .. } => true,
                            _ if positioned => free(start) || free(end),
                            Parent::Block { .. } => main == Axis::X,
                            _ => false,
                        };
                    // `align-content` arranges the lines across the wrap
                    // (`Lines::align`), `normal` stretching them
                    // (`Lines::stretch`). Stretched lines resize the items
                    // stretched across them, which craft does not yet: such
                    // a wrap with room to share is unsupported.
                    let (align, stretch) = match style.keyword("align-content", "normal") {
                        "normal" | "stretch" => (Arrange::Start, true),
                        "flex-start" | "start" => (Arrange::Start, false),
                        "flex-end" | "end" => (Arrange::End, false),
                        "center" => (Arrange::Center, false),
                        "space-between" => (Arrange::SpaceBetween, false),
                        "space-around" => (Arrange::SpaceAround, false),
                        "space-evenly" => (Arrange::SpaceEvenly, false),
                        other => return unsupported(format!("align-content={other}")),
                    };
                    // `start` and `end` keep the container's sides under
                    // `wrap-reverse`, as for `align-items`.
                    let align = match (cross_reversed, style.keyword("align-content", "normal"), align) {
                        (true, "start" | "end", Arrange::Start) => Arrange::End,
                        (true, "start" | "end", Arrange::End) => Arrange::Start,
                        (_, _, align) => align,
                    };
                    if stretch && !content_cross {
                        let parent_align = style.keyword("align-items", "normal");
                        let stretched = xml.children().filter(|c| c.is_element()).any(|child| {
                            let child = Style::new(child);
                            let own = child.keyword("align-self", "auto");
                            let how = if own == "auto" { parent_align } else { own };
                            let auto_size = matches!(child.value(size), None | Some(Value::Auto));
                            let auto_margin = [start, end].iter().any(|side| matches!(child.value(&format!("margin-{side}")), Some(Value::Auto)));
                            matches!(how, "normal" | "stretch") && auto_size && !auto_margin
                                && child.keyword("position", "relative") != "absolute"
                        });
                        if stretched {
                            return unsupported("multi-line align-content");
                        }
                    }
                    let lines = craft_layout::Lines { align, stretch, ..craft_layout::Lines::new(cross_gap) };
                    ChildrenLayout::Sequence { axis: main, arrange, spacing: main_gap, lines: Some(lines) }
                }
                other => return unsupported(format!("flex-wrap={other}")),
            };
            own_flex_main = Some(main);
        }
        "block" => {
            // A column, its margins collapsed by `craft_css::BlockFlow`.
            // `align-content` aligns its content as one subject in its
            // height (css-align-3 §5.4); distribution falls back as for a
            // single subject. `align-items` does not apply to it.
            let (content_raw, content_safe) = strip_safe(style.keyword("align-content", "normal"));
            params.layout.safe_arrange = content_safe;
            let arrange = match content_raw {
                "normal" | "start" | "flex-start" | "baseline" | "space-between" | "stretch" => Arrange::Start,
                "center" | "space-around" | "space-evenly" => Arrange::Center,
                "end" | "flex-end" => Arrange::End,
                other => return unsupported(format!("align-content={other}")),
            };
            let _ = style.keyword("align-items", "normal");
            params.layout.arrangement = ChildrenLayout::Sequence { axis: Axis::Y, arrange, spacing: Lu::ZERO, lines: None };
            params.layout.origin_flipped.x = rtl;
        }
        "grid" => {
            // Tracks past the templates (CSS `grid-auto-rows` and
            // `grid-auto-columns`, `auto` by default): one track each.
            let implicit = |name: &str| -> Result<Track> {
                match tracks(style.keyword(name, "auto"))?.as_slice() {
                    [track] => Ok(*track),
                    _ => unsupported(name.to_string()),
                }
            };
            params.layout.implicit_tracks = Xy::new(Some(implicit("grid-auto-columns")?), Some(implicit("grid-auto-rows")?));
            params.layout.grid_rows = match style.keyword("grid-template-rows", "none") {
                "none" => None,
                raw => Some(craft_layout::GridTracks::new(&tracks(raw)?).ok_or("more than 8 tracks")?),
            };
            let backfill = match style.keyword("grid-auto-flow", "row") {
                "row" => false,
                "row dense" | "dense" => true,
                other => return unsupported(format!("grid-auto-flow={other}")),
            };
            let template = match style.keyword("grid-template-columns", "none") {
                // No template: every column is implicit (one `auto` to start).
                "none" => GridTemplate::list(&[params.layout.implicit_tracks.x.unwrap_or(Track::auto())]).unwrap(),
                raw => GridTemplate::list(&tracks(raw)?).ok_or("more than 8 tracks")?,
            };
            // Content distribution of the tracks (`normal` and `stretch`
            // stretch `auto` tracks).
            for (axis, name) in [(Axis::X, "justify-content"), (Axis::Y, "align-content")] {
                params.layout.track_align[axis] = match style.keyword(name, "normal") {
                    "normal" | "stretch" => None,
                    "start" | "flex-start" => Some(Arrange::Start),
                    "end" | "flex-end" => Some(Arrange::End),
                    "center" => Some(Arrange::Center),
                    "space-between" => Some(Arrange::SpaceBetween),
                    "space-around" => Some(Arrange::SpaceAround),
                    "space-evenly" => Some(Arrange::SpaceEvenly),
                    other => return unsupported(format!("{name}={other}")),
                };
            }
            params.layout.arrangement = ChildrenLayout::Grid {
                columns: template.columns(),
                spacing_x: px(&style, "column-gap")?,
                spacing_y: px(&style, "row-gap")?,
                main_axis: Axis::X,
                backfill,
                lanes: false,
            };
            params.layout.origin_flipped.x = rtl;
            own_align = align(style.keyword("align-items", "normal"))?.unwrap_or(Align::Stretch);
            own_justify = align(style.keyword("justify-items", "normal"))?.unwrap_or(Align::Stretch);
            own_self_justify = match style.keyword("justify-items", "normal") { "self-start" => Some(true), "self-end" => Some(false), _ => None };
        }
        other => return unsupported(format!("display={other}")),
    }
    if let Some(text) = text {
        params.measure.text = TextContent::Wrapping;
        let _ = text;
    }

    // Placement as an item of its parent.
    let absolute = match style.keyword("position", "relative") {
        "relative" => {
            // Relative offsets move the placed box (CSS 2 §9.4.3): `left`
            // over `right` unless the containing block runs right to left,
            // `top` over `bottom`.
            let parent_rtl = matches!(context, Parent::Flex { rtl: true, .. } | Parent::Block { rtl: true } | Parent::Grid { rtl: true, .. });
            let inset = |name: &str| -> Result<Option<Lu>> {
                match style.value(name) {
                    None | Some(Value::Auto) => Ok(None),
                    Some(Value::Px(v)) => Ok(Some(v)),
                    _ => unsupported("relative offsets"),
                }
            };
            let (left, right, top, bottom) = (inset("left")?, inset("right")?, inset("top")?, inset("bottom")?);
            params.item.offset.x = match (left, right) {
                (Some(l), Some(r)) => if parent_rtl { -r } else { l },
                (Some(l), None) => l,
                (None, Some(r)) => -r,
                (None, None) => Lu::ZERO,
            };
            params.item.offset.y = match (top, bottom) {
                (Some(t), _) => t,
                (None, Some(b)) => -b,
                (None, None) => Lu::ZERO,
            };
            false
        }
        "absolute" => true,
        other => return unsupported(format!("position={other}")),
    };

    let grow = style.number("flex-grow", Factor::ZERO)?;
    let shrink = style.number("flex-shrink", Factor::ONE)?;
    let basis = style.value("flex-basis");
    let (self_raw, self_safe) = strip_safe(style.keyword("align-self", "auto"));
    let align_self = align(self_raw)?;
    // Under `wrap-reverse`, `start`, `end`, `self-start` and `self-end` keep
    // the container's sides while the flipped cross axis swaps them.
    let align_self = match context {
        Parent::Flex { cross_reversed: true, .. } if matches!(self_raw, "start" | "end" | "self-start" | "self-end") => align_self.map(swapped),
        _ => align_self,
    };
    let aspect = style.value("aspect-ratio");

    let mut declared = Xy::new(width, height);
    match context {
        Parent::Viewport { definite } => {
            for axis in [Axis::X, Axis::Y] {
                // A percentage of an indefinite size (a max-content
                // viewport) behaves as `auto`, and as a bound as none.
                if !definite[axis] {
                    if matches!(declared[axis], Some(Size::Frac(_))) { declared[axis] = None; }
                    if matches!(params.rules.min[axis], Some(Size::Frac(_))) { params.rules.min[axis] = None; }
                    if matches!(params.rules.max[axis], Some(Size::Frac(_))) { params.rules.max[axis] = None; }
                }
                // An absolute root's `auto` width shrinks to fit the
                // viewport less its margins (CSS 2 §10.3.7).
                if definite[axis] && absolute && axis == Axis::X && declared[axis].is_none() && aspect.is_none() {
                    declared[axis] = Some(Size::FitContent);
                    if params.rules.min[axis].is_none() { params.rules.min[axis] = Some(Size::MinContent); }
                    if params.rules.max[axis].is_none() { params.rules.max[axis] = Some(Size::Fill); }
                }
                if declared[axis].is_none() {
                    // An absolute root's `auto` height is its content's.
                    let fills = definite[axis] && !(absolute && axis == Axis::Y);
                    declared[axis] = Some(if fills { Size::Fill } else { Size::FitContent });
                }
            }
            // Its direction is the viewport's: an in-flow root right to left
            // starts at the right of a viewport with a width.
            let from_right = rtl && definite.x && !absolute;
            params.item.position = Xy::new(if from_right { Pos::End } else { Pos::Start }, Pos::Start);
            params.item.anchor = Xy::new(if from_right { Anchor::End } else { Anchor::Start }, Anchor::Start);
            // It is placed freely in the viewport, by its margins too.
            params.item.free_placement = true;
            params.item.free_margins = true;
        }
        _ if absolute => {
            // A `safe` static position needs the box's overflow of its
            // static-position rectangle: not yet.
            if self_safe {
                return unsupported("align=safe on an absolute box");
            }
            params.item.free_placement = true;
            // Without insets on an axis, an absolute child of a flex
            // container sits at its static position: where it would be as
            // the container's only item (css-flexbox §4.1), by
            // `justify-content` on the main axis and its alignment on the
            // cross axis.
            let static_place = match context {
                Parent::Flex { main, align_items, justify: (justify, reverse), .. } => {
                    let along = match justify {
                        "flex-end" => Align::End,
                        "end" | "right" if !reverse => Align::End,
                        "start" | "left" if reverse => Align::End,
                        "center" | "space-around" | "space-evenly" => Align::Center,
                        _ => Align::Start,
                    };
                    let across = match align_self.unwrap_or(align_items) {
                        Align::Stretch => Align::Start,
                        other => other,
                    };
                    let mut place = Xy::new(Align::Start, Align::Start);
                    place[main] = along;
                    place[main.other()] = across;
                    Some(place)
                }
                // In a grid, it is aligned by its self-alignment in the
                // container's padding box (css-grid §10.1), as below.
                Parent::Grid { justify_items, align_items, .. } => {
                    let unstretched = |align: Align| if align == Align::Stretch { Align::Start } else { align };
                    let justify = match strip_safe(style.keyword("justify-self", "auto")).0 {
                        "auto" => justify_items,
                        "self-start" | "self-end" => return unsupported("justify-self=self-start on an absolute grid child"),
                        raw => align(raw)?.unwrap_or(justify_items),
                    };
                    Some(Xy::new(unstretched(justify), unstretched(align_self.unwrap_or(align_items))))
                }
                _ => None,
            };
            let grid_static = matches!(context, Parent::Grid { .. });
            // In a right-to-left parent the flipped frame measures from the
            // right; CSS's `left` and `right` stay physical.
            let flipped = matches!(context, Parent::Flex { rtl: true, .. } | Parent::Block { rtl: true } | Parent::Grid { rtl: true, .. });
            // An absolute box's margins always apply.
            params.item.free_margins = true;
            // Insets count from the containing block's padding box, inside
            // its border; craft places from the content box, inside the
            // padding too (the translator folds borders into padding), so
            // an inset gives back the parent's padding on its side.
            let parent_padding = match xml.parent_element() {
                Some(parent) => {
                    let parent_style = Style::new(parent);
                    let side = |name: &str| px(&parent_style, &format!("padding-{name}"));
                    Xy::new([side("left")?, side("right")?], [side("top")?, side("bottom")?])
                }
                None => Xy::new([Lu::ZERO; 2], [Lu::ZERO; 2]),
            };
            // The containing block's size on an axis, where its parent
            // gives it in pixels: its padding box.
            let padding_box = |axis: Axis| -> Option<Lu> {
                let parent = Style::new(xml.parent_element()?);
                let (name, sides) = if axis == Axis::X { ("width", ["left", "right"]) } else { ("height", ["top", "bottom"]) };
                let Some(Value::Px(size)) = parent.value(name) else { return None };
                let sum = |kind: &str| sides.iter().map(|side| px(&parent, &format!("{kind}-{side}")).unwrap_or(Lu::ZERO)).fold(Lu::ZERO, |a, b| a + b);
                // A scrollbar across the axis is inside the border, outside
                // the padding box.
                let across = if axis == Axis::X { "overflow-y" } else { "overflow-x" };
                let gutter = if parent.keyword(across, "visible") == "scroll" { parent.number("scrollbar-width", Lu::ZERO).unwrap_or(Lu::ZERO) } else { Lu::ZERO };
                Some(match parent.keyword("box-sizing", "border-box") {
                    "content-box" => size + sum("padding") - gutter,
                    _ => size - sum("border") - gutter,
                })
            };
            // Percentage sizes are of that padding box too: exact in pixels
            // where it is.
            for axis in [Axis::X, Axis::Y] {
                if let Some(room) = padding_box(axis) {
                    let resolve = |size: Size| match size { Size::Frac(f) => Size::Pixels(room.scale(f)), other => other };
                    declared[axis] = declared[axis].map(resolve);
                    params.rules.min[axis] = params.rules.min[axis].map(resolve);
                    params.rules.max[axis] = params.rules.max[axis].map(resolve);
                }
            }
            for (axis, start, end) in [(Axis::X, "left", "right"), (Axis::Y, "top", "bottom")] {
                let mirrored = flipped && axis == Axis::X;
                let [pad_start, pad_end] = parent_padding[axis];
                let auto = |v: Option<Value>| matches!(v, None | Some(Value::Auto));
                let (start_inset, end_inset) = (style.value(start), style.value(end));
                // A percentage inset is of the containing block's padding
                // box: exact in pixels where that is.
                let resolved = |name: &str, inset: Option<Value>| match (inset, padding_box(axis)) {
                    (Some(Value::Percent(_)), Some(room)) => style.percent_of(name, room).map(Value::Px),
                    (inset, _) => inset,
                };
                let (start_inset, end_inset) = (resolved(start, start_inset), resolved(end, end_inset));
                // Both insets and a size: `auto` margins take the space left
                // (CSS 2 §10.3.7, §10.6.4), both centring the box, unless it
                // overflows, where the start margin is zero; one pushes the
                // box to the other side. Otherwise they are zero.
                let autos = if axis == Axis::X { [left_auto, right_auto] } else { [top_auto, bottom_auto] };
                if let (Some(Value::Px(a)), Some(Value::Px(b)), Some(Size::Pixels(size)), true) = (start_inset, end_inset, declared[axis], autos[0] || autos[1]) {
                    let fold = |params: &mut LayoutParams, side: usize, by: Lu| -> Result<()> {
                        let m = params.item.margin[axis][side];
                        params.item.margin[axis][side] = Margin::px(m.as_px().unwrap_or(Lu::ZERO) + by).ok_or_else(|| String::from("absolute insets"))?;
                        Ok(())
                    };
                    // The physical side the box keeps to: 0 the start
                    // (left, top), 1 the end, None centred.
                    let side = match autos {
                        [true, false] => Some(1),
                        [false, true] => Some(0),
                        _ => {
                            let Some(room) = padding_box(axis) else { return unsupported("absolute auto margins") };
                            let margins = params.item.margin[axis][0].as_px().unwrap_or(Lu::ZERO) + params.item.margin[axis][1].as_px().unwrap_or(Lu::ZERO);
                            if room - a - b - margins - size < Lu::ZERO {
                                // The containing block's start: right to left, its right.
                                Some(if mirrored { 1 } else { 0 })
                            } else { None }
                        }
                    };
                    fold(&mut params, 0, a - pad_start)?;
                    fold(&mut params, 1, b - pad_end)?;
                    let (pos, anchor) = match side {
                        None => (Pos::Center, Anchor::Center),
                        Some(physical) => if (physical == 0) != mirrored { (Pos::Start, Anchor::Start) } else { (Pos::End, Anchor::End) },
                    };
                    params.item.position[axis] = pos;
                    params.item.anchor[axis] = anchor;
                    continue;
                }
                // Over-constrained (both insets and a size): the end inset
                // is ignored, the start one in a right-to-left parent's X.
                let (start_inset, end_inset) = match (start_inset, end_inset) {
                    (Some(Value::Px(_)), Some(Value::Px(_))) if declared[axis].is_some() => {
                        if mirrored { (None, end_inset) } else { (start_inset, None) }
                    }
                    pair => pair,
                };
                // An `auto` width shrinks to fit (CSS 2 §10.3.7): its
                // max-content, at most the space the insets and margins leave,
                // at least its min-content. A single inset folds into the
                // margin on its side, so the `Fill` maximum leaves it out.
                let shrinks = axis == Axis::X && declared[axis].is_none() && aspect.is_none() && !(matches!(start_inset, Some(Value::Px(_))) && matches!(end_inset, Some(Value::Px(_))));
                let fold = |params: &mut LayoutParams, side: usize, by: Lu| -> Result<()> {
                    let m = params.item.margin[axis][side];
                    params.item.margin[axis][side] = Margin::px(m.as_px().unwrap_or(Lu::ZERO) + by).ok_or_else(|| String::from("absolute insets"))?;
                    Ok(())
                };
                let (pos, anchor) = match (start_inset, end_inset) {
                    (Some(Value::Px(v)), b) if shrinks && auto(b) && params.item.margin[axis][0].as_px().is_some() => {
                        fold(&mut params, 0, v - pad_start)?;
                        if mirrored { (Pos::End, Anchor::End) } else { (Pos::Start, Anchor::Start) }
                    }
                    (a, Some(Value::Px(v))) if shrinks && auto(a) && params.item.margin[axis][1].as_px().is_some() => {
                        fold(&mut params, 1, v - pad_end)?;
                        if mirrored { (Pos::Start, Anchor::Start) } else { (Pos::End, Anchor::End) }
                    }
                    // In a grid: within the padding box, whose start is the
                    // content box's less the padding on that side.
                    (a, b) if auto(a) && auto(b) && grid_static => {
                        let (logical_start, logical_end) = if mirrored { (pad_end, pad_start) } else { (pad_start, pad_end) };
                        match static_place.map(|p| p[axis]) {
                            Some(Align::Center) if pad_start == pad_end => (Pos::Center, Anchor::Center),
                            Some(Align::Center) => return unsupported("absolute grid child centred in uneven padding"),
                            Some(Align::End) => (Pos::PixelsFromEnd(-logical_end), Anchor::End),
                            _ => (Pos::Pixels(-logical_start), Anchor::Start),
                        }
                    }
                    // In block flow: below the in-flow boxes before it
                    // (`static_position`), down the column.
                    (a, b) if auto(a) && auto(b) && axis == Axis::Y && matches!(context, Parent::Block { .. }) => {
                        params.item.static_position = true;
                        (Pos::Start, Anchor::Start)
                    }
                    (a, b) if auto(a) && auto(b) => match static_place.map(|p| p[axis]) {
                        Some(Align::Center) => (Pos::Center, Anchor::Center),
                        Some(Align::End) => (Pos::End, Anchor::End),
                        _ => (Pos::Start, Anchor::Start),
                    },
                    (Some(Value::Px(v)), b) if auto(b) && mirrored => (Pos::PixelsFromEnd(v - pad_start), Anchor::End),
                    (Some(Value::Px(v)), b) if auto(b) => (Pos::Pixels(v - pad_start), Anchor::Start),
                    (a, Some(Value::Px(v))) if auto(a) && mirrored => (Pos::Pixels(v - pad_end), Anchor::Start),
                    (a, Some(Value::Px(v))) if auto(a) => (Pos::PixelsFromEnd(v - pad_end), Anchor::End),
                    // A fraction of the padding box is one of the content
                    // box only without padding.
                    (Some(Value::Percent(p)), b) if auto(b) && pad_start == Lu::ZERO && pad_end == Lu::ZERO && mirrored => (Pos::Frac(Factor::ONE - p), Anchor::End),
                    (Some(Value::Percent(p)), b) if auto(b) && pad_start == Lu::ZERO && pad_end == Lu::ZERO => (Pos::Frac(p), Anchor::Start),
                    // Both insets and no size: the box spans between them,
                    // its margins inside (each inset added to its margin).
                    (Some(Value::Px(a)), Some(Value::Px(b))) => {
                        let [m_start, m_end] = params.item.margin[axis];
                        let grow = |m: Margin, by: Lu| Margin::px(m.as_px().unwrap_or(Lu::ZERO) + by).ok_or_else(|| String::from("absolute insets"));
                        params.item.margin[axis] = [grow(m_start, a - pad_start)?, grow(m_end, b - pad_end)?];
                        declared[axis] = Some(Size::Fill);
                        (Pos::Start, Anchor::Start)
                    }
                    _ => return unsupported("absolute insets"),
                };
                params.item.position[axis] = pos;
                params.item.anchor[axis] = anchor;
                if shrinks {
                    if params.rules.min[axis].is_none() { params.rules.min[axis] = Some(Size::MinContent); }
                    if params.rules.max[axis].is_none() { params.rules.max[axis] = Some(Size::Fill); }
                }
                if declared[axis].is_none() {
                    declared[axis] = Some(Size::FitContent);
                }
            }
        }
        Parent::Flex { main, align_items, align_safe, wraps, definite_cross, definite_main, .. } => {
            let cross = main.other();
            params.item.safe[cross] = if self_raw == "auto" { align_safe } else { self_safe };
            // `self-start` and `self-end` follow the item's own direction:
            // on a horizontal cross axis, an item running the other way swaps.
            let parent_rtl = matches!(context, Parent::Flex { rtl: true, .. });
            let align_self = match align_self {
                Some(own) if cross == Axis::X && rtl != parent_rtl && matches!(self_raw, "self-start" | "self-end") => Some(swapped(own)),
                other => other,
            };
            // A flex item (css-flexbox §9.7): its Regular size is its own
            // (its main size, else its content), its basis `flex-basis` where
            // that is a length (`SizeBase::Flex`), `fill_weight` its
            // `flex-grow`, the rule's `shrink` its `flex-shrink`, and its
            // minimum CSS's automatic one (`min-width: auto`) unless it
            // scrolls.
            let own = declared[main].unwrap_or(Size::FitContent);
            declared[main] = Some(own);
            params.item.fill_weight = grow;
            // A basis that is a length stays apart from the size; any other
            // is the Regular size itself (then the size's own is not read).
            let as_size = |basis: Size, declared: &mut Xy<Option<Size>>| { declared[main] = Some(basis); Some(None) };
            let basis = match basis {
                // `width: stretch` under an automatic basis fills its line.
                None | Some(Value::Auto) if own == Size::Fill => None,
                None | Some(Value::Auto) => Some(None),
                // Along Y, a column's content height is its items' bases
                // anyway: the basis is the Regular size, which a child's
                // percentage then resolves against.
                Some(Value::Px(v)) => Some(Some(v + extra(main))),
                Some(Value::Percent(_)) => match parent_content(xml, main) {
                    Some(room) => Some(Some(style.percent_of("flex-basis", room).ok_or("flex-basis")? + extra(main))),
                    // A percentage of an indefinite container is `content`.
                    None if !definite_main => as_size(Size::FitContent, &mut declared),
                    None => as_size(size(basis, "flex-basis", extra(main))?.unwrap_or(Size::FitContent), &mut declared),
                },
                // A basis that fills its line (`stretch`): a `Fill` item.
                Some(Value::Stretch) => None,
                Some(Value::Content | Value::MaxContent) => as_size(Size::FitContent, &mut declared),
                Some(Value::MinContent) => as_size(Size::MinContent, &mut declared),
                Some(other) => return unsupported(format!("flex-basis={other:?}")),
            };
            match basis {
                Some(basis) => params.rules.rule[main].base = SizeBase::Flex { shrink, basis },
                None => {
                    declared[main] = Some(Size::Fill);
                    params.item.fill_weight = Factor::ONE;
                }
            }
            if params.rules.min[main].is_none() && !params.rules.scrolls[main] {
                params.rules.min[main] = Some(Size::Automatic);
            }
            // `auto` margins across the line align the item and keep it
            // from stretching (css-flexbox §8.1): both centre it, one
            // pushes it to the other side.
            let cross_auto = if cross == Axis::X { (left_auto, right_auto) } else { (top_auto, bottom_auto) };
            params.item.auto_margins[main] = if main == Axis::X { [left_auto, right_auto] } else { [top_auto, bottom_auto] };
            let alignment = match cross_auto {
                (true, true) => Align::Center,
                (true, false) => Align::End,
                (false, true) => Align::Start,
                (false, false) => align_self.unwrap_or(align_items),
            };
            if declared[cross].is_none() {
                // A stretched item counts its content (and margins) toward
                // the line's cross size, then fills the line less its
                // margins (css-flexbox §9.4 steps 8 and 11): its content
                // size, a `Fill` maximum it takes as its size. In a single
                // line of a container whose cross size is definite, the line
                // is that size and the stretched item is definite (§9.8):
                // a plain `Fill`, which its percentages resolve against.
                let stretch = alignment == Align::Stretch;
                if stretch && params.rules.max[cross].is_none() && (wraps || !definite_cross) {
                    declared[cross] = Some(Size::FitContent);
                    params.rules.max[cross] = Some(Size::Fill);
                    params.rules.rule[cross].base = SizeBase::Maximum;
                } else {
                    declared[cross] = Some(if stretch { Size::Fill } else { Size::FitContent });
                    // Unstretched, its width fits its content to the line
                    // (css-flexbox §9.4: fit-content against the available
                    // space), the line being the container in a single line.
                    if !stretch && cross == Axis::X && !wraps && params.rules.max[cross].is_none() && aspect.is_none() {
                        params.rules.max[cross] = Some(Size::Fill);
                        if params.rules.min[cross].is_none() { params.rules.min[cross] = Some(Size::MinContent); }
                    }
                }
            }
            let (pos, anchor) = match alignment {
                Align::Stretch | Align::Start => (Pos::Start, Anchor::Start),
                Align::Center => (Pos::Center, Anchor::Center),
                Align::End => (Pos::End, Anchor::End),
            };
            params.item.position[cross] = pos;
            params.item.anchor[cross] = anchor;
        }
        Parent::Grid { justify_items, align_items, content, explicit, rtl: parent_rtl, self_justify } => {
            let placed = |start: &str, end: &str, explicit: u16| -> Result<(u16, u16)> {
                let (start, end) = (line(style.keyword(start, "auto"), explicit)?, line(style.keyword(end, "auto"), explicit)?);
                Ok(match (start, end) {
                    (None, None) => (0, 1),
                    (Some((n, false)), None) => (n, 1),
                    (Some((n, false)), Some((m, false))) if m > n => (n, m - n),
                    (Some((n, false)), Some((k, true))) => (n, k),
                    (None, Some((k, true))) | (Some((k, true)), None) => (0, k),
                    _ => return unsupported("grid placement"),
                })
            };
            let (column, span_x) = placed("grid-column-start", "grid-column-end", explicit.x)?;
            let (row, span_y) = placed("grid-row-start", "grid-row-end", explicit.y)?;
            params.item.grid_start = Xy::new(column, row);
            params.item.grid_span = Xy::new(span_x, span_y);
            let auto_align = |start: bool, end: bool| match (start, end) {
                (true, true) => Some(Align::Center),
                (true, false) => Some(Align::End),
                (false, true) => Some(Align::Start),
                (false, false) => None,
            };
            // `self-start` and `self-end` follow the item's own direction.
            let (justify_raw, justify_safe) = strip_safe(style.keyword("justify-self", "auto"));
            let own = match justify_raw { "self-start" => Some(true), "self-end" => Some(false), "auto" => self_justify, _ => None };
            let justify = match own {
                Some(start) => if start == (rtl == parent_rtl) { Align::Start } else { Align::End },
                None => align(justify_raw)?.unwrap_or(justify_items),
            };
            // `safe` places an item larger than its area at the area's start.
            params.item.safe = Xy::new(justify_safe, self_safe);
            let justify = auto_align(left_auto, right_auto).unwrap_or(justify);
            let alignment = auto_align(top_auto, bottom_auto).unwrap_or(align_self.unwrap_or(align_items));
            for (axis, how) in [(Axis::X, justify), (Axis::Y, alignment)] {
                // Normal alignment stretches an item without a size, else starts it.
                let stretch = how == Align::Stretch && declared[axis].is_none() && aspect.is_none();
                // A percentage depends on the grid area: the automatic
                // minimum applies to it as to an `auto` size (css-grid §6.6).
                if matches!(declared[axis], Some(Size::Frac(_))) && content[axis] && params.rules.min[axis].is_none() {
                    params.rules.min[axis] = Some(Size::Automatic);
                }
                if declared[axis].is_none() {
                    // The item counts its content toward its tracks (and,
                    // where they read it, with CSS's automatic minimum, at
                    // least its min-content) and still stretches across its cell.
                    if content[axis] && params.rules.min[axis].is_none() { params.rules.min[axis] = Some(Size::Automatic); }
                    if stretch {
                        declared[axis] = Some(Size::FitContent);
                        params.rules.max[axis] = Some(Size::Fill);
                        params.rules.rule[axis].base = SizeBase::Maximum;
                    } else if axis == Axis::X && params.rules.max[axis].is_none() {
                        // Unstretched, its width fits its content to its area.
                        params.rules.max[axis] = Some(Size::Fill);
                    }
                }
                if declared[axis].is_none() {
                    declared[axis] = Some(if stretch { Size::Fill } else { Size::FitContent });
                }
                let (pos, anchor) = match how {
                    Align::Stretch | Align::Start => (Pos::Start, Anchor::Start),
                    Align::Center => (Pos::Center, Anchor::Center),
                    Align::End => (Pos::End, Anchor::End),
                };
                params.item.position[axis] = pos;
                params.item.anchor[axis] = anchor;
            }
        }
        Parent::Block { .. } => {
            // An auto width fills the containing block (less its margins).
            if declared[Axis::X].is_none() {
                declared[Axis::X] = Some(if absolute { Size::FitContent } else { Size::Fill });
            }
            if declared[Axis::Y].is_none() {
                declared[Axis::Y] = Some(Size::FitContent);
            }
        }
    }
    if let Some(aspect) = aspect {
        let Value::Number(ratio) = aspect else { return unsupported("aspect-ratio") };
        let free = [Axis::X, Axis::Y].into_iter().find(|&axis| matches!(declared[axis], Some(Size::FitContent)));
        let derived = match free {
            Some(axis) if !matches!(declared[axis.other()], Some(Size::FitContent)) => axis,
            // Neither axis given: the inline size comes from the content
            // and the block size from it through the ratio (css-sizing-4
            // §5.1).
            Some(_) => Axis::Y,
            _ => return unsupported("aspect-ratio without a definite axis"),
        };
        declared[derived] = Some(Size::AspectRatio(ratio));
        // Against unintentional overflow, the derived axis's automatic
        // minimum is its min-content (css-sizing-4 §5.2), unless it
        // scrolls; a flex item has flexbox's own minimum, and Chrome gives
        // an absolute box none.
        let flex_item = matches!(context, Parent::Flex { .. });
        if !flex_item && !absolute && !params.rules.scrolls[derived] && params.rules.min[derived].is_none() && style.value(if derived == Axis::X { "min-width" } else { "min-height" }).is_none() {
            params.rules.min[derived] = Some(Size::MinContent);
        }
        // When the other axis's size is not the author's (`auto`: content
        // or stretched), the derived axis's definite bounds transfer to it
        // through the ratio (css-sizing-4 §5.2).
        let other = derived.other();
        let authored = !matches!(style.value(if other == Axis::X { "width" } else { "height" }), None | Some(Value::Auto));
        if !authored {
            // The ratio is width over height.
            let across = |v: Lu| if derived == Axis::Y { v.scale(ratio) } else { v.unscale(ratio) };
            if let Some(Size::Pixels(v)) = params.rules.max[derived] {
                let t = across(v);
                params.rules.max[other] = match params.rules.max[other] {
                    Some(Size::Pixels(m)) if m < t => Some(Size::Pixels(m)),
                    None | Some(Size::Pixels(_)) => Some(Size::Pixels(t)),
                    keep => keep,
                };
            }
            if let Some(Size::Pixels(v)) = params.rules.min[derived] {
                let t = across(v);
                params.rules.min[other] = match params.rules.min[other] {
                    Some(Size::Pixels(m)) if m > t => Some(Size::Pixels(m)),
                    None | Some(Size::Pixels(_)) | Some(Size::Automatic) => Some(Size::Pixels(t)),
                    keep => keep,
                };
            }
        }
    }
    // A percentage width is cyclic while its parent is sized by its content,
    // and a grid item's percentages while the tracks are: it counts as
    // `auto` (its content) toward that size, then resolves against the
    // space it gives (css-sizing-3 §5.2.1c): a `Frac` maximum the node
    // takes as its size (`SizeBase::Maximum`). Where the parent is definite
    // nothing reads its content, and the Final is the same.
    for axis in [Axis::X, Axis::Y] {
        if (axis == Axis::X || grid_item) && !positioned
            && let Some(Size::Frac(fraction)) = declared[axis]
            && params.rules.max[axis].is_none()
            && matches!(params.rules.rule[axis].base, SizeBase::Regular)
        {
            declared[axis] = Some(Size::FitContent);
            params.rules.max[axis] = Some(Size::Frac(fraction));
            params.rules.rule[axis].base = SizeBase::Maximum;
        }
    }
    params.rules.size = Xy::new(declared.x.unwrap_or(Size::FitContent), declared.y.unwrap_or(Size::FitContent));
    // A box is never smaller than its padding and borders: the content box
    // clamps at zero (css-sizing-3 §3.3, `box-sizing`), whatever the size,
    // maximum or minimum asks. A scrollbar gutter gives way instead.
    for axis in [Axis::X, Axis::Y] {
        let edges = params.rules.padding[axis][0] + params.rules.padding[axis][1] - gutter[axis];
        if edges <= Lu::ZERO { continue; }
        let floor = |size: Size| match size { Size::Pixels(v) if v < edges => Size::Pixels(edges), other => other };
        params.rules.size[axis] = floor(params.rules.size[axis]);
        params.rules.max[axis] = params.rules.max[axis].map(floor);
        // A content-sized box already holds its edges.
        let sized_by_content = matches!(params.rules.size[axis], Size::FitContent | Size::MinContent)
            && !matches!(params.rules.rule[axis].base, SizeBase::Flex { .. });
        params.rules.min[axis] = match params.rules.min[axis] {
            None if sized_by_content => None,
            None => Some(Size::Pixels(edges)),
            Some(min) => Some(floor(min)),
        };
    }

    let measured = match text { Some(text) => Some(text_of(&style, text)?), None => None };
    let unread = style.unread();
    if !unread.is_empty() {
        return unsupported(unread.join(" "));
    }

    let params_of_node = params;
    let node: NodeId = match text {
        Some(_) => (*tree.add_node_with_context(parent, params, measured.unwrap_or_else(|| AhemText::new(""))).map_err(|e| e.to_string())?).clone(),
        None => (*tree.add_node(parent, params).map_err(|e| e.to_string())?).clone(),
    };
    if own_flex_main.is_none() && display == "block" {
        flow.container(&node);
        if flow_root { flow.own_context(&node); }
    }
    flow.auto_margins(&node, if absolute { [false, false] } else { [left_auto, right_auto] });
    let child_context = match (own_flex_main, display) {
        (Some(main), _) => Parent::Flex {
            main,
            align_items: own_align,
            align_safe: own_align_safe,
            rtl,
            wraps: matches!(params_of_node.layout.arrangement, ChildrenLayout::Sequence { lines: Some(_), .. }),
            cross_reversed,
            definite_cross: matches!(params_of_node.rules.size[main.other()], Size::Pixels(_) | Size::Fill),
            definite_main: matches!(params_of_node.rules.size[main], Size::Pixels(_) | Size::Fill),
            justify: own_justify_content,
        },
        (None, "block") => Parent::Block { rtl },
        (None, "grid") => {
            // Where tracks read their items, an item measures its min-content
            // (CSS's automatic minimum, applied as the tracks' sizing says).
            let reads = |track: &Track| !matches!((track.min, track.max),
                (TrackMin::Px(_), TrackMax::Fr(_)) | (TrackMin::Px(_), TrackMax::Px(_)));
            let template_reads = |tracks: Option<GridTracks>| tracks.is_some_and(|t| t.tracks().iter().any(reads));
            let columns = match params_of_node.layout.arrangement {
                ChildrenLayout::Grid { columns: MainAxisCellSize::Tracks(t), .. } => Some(t),
                _ => None,
            };
            let rows = template_reads(params_of_node.layout.grid_rows) || params_of_node.layout.implicit_tracks.y.is_some_and(|t| reads(&t));
            let explicit = Xy::new(columns.map_or(0, |t| t.len() as u16), params_of_node.layout.grid_rows.map_or(0, |t| t.len() as u16));
            Parent::Grid { justify_items: own_justify, align_items: own_align, rtl, content: Xy::new(template_reads(columns), rows), explicit, self_justify: own_self_justify }
        }
        _ => Parent::Block { rtl },
    };
    let mut children = Vec::new();
    for child in xml.children().filter(|child| child.is_element()) {
        children.push(build(tree, flow, &node, child, child_context)?);
    }
    Ok(Built { node, children })
}
