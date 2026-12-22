use super::{HasParts, PartStyles, Binding, Bound, Ctx, IntoBinding, IntoView, Ui, View, div};
use crate::style::{StyleRefinement, Styled};
use crate::a11y::Role;
use crate::components::Size;
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::vec::Vec;

/// A group's dimensions, off its control size (the theme's
/// [`ControlScale`](crate::theme::ControlScale)): a handle's grip (across
/// the line it draws) two of a control's gaps, an arrow key's step one
/// control's height, and a panel's default minimum three.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Metrics {
    /// How wide a handle's grip is, across the line it draws.
    pub grip: f32,
    /// How far an arrow key moves a handle.
    pub step: f32,
    /// The least a panel with no range of its own takes.
    pub floor: f32,
}

impl Metrics {
    /// The metrics at `size`.
    pub(crate) fn at(size: Size) -> Self {
        let control = size.metrics();
        Metrics { grip: control.gap * 2.0, step: control.height, floor: control.height * 3.0 }
    }
}

/// Shared appearance and target sizes for split panels, docks and sidebars.
/// The line always reserves one pixel. A thicker rule is painted over its
/// neighbors, so interaction never changes their layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizeHandle {
    thickness: f32,
    hover_thickness: f32,
    drag_thickness: f32,
    hit_width: f32,
    touch_target: f32,
}

impl crate::theme::ThemeExtension for ResizeHandle {
    fn derive(_: &crate::theme::Theme) -> Self {
        Self { thickness: 1.0, hover_thickness: 2.0, drag_thickness: 3.0, hit_width: 16.0, touch_target: 24.0 }
    }
}

impl super::ThemedComponent for ResizeHandle {
    type Style = Self;
}

impl ResizeHandle {
    /// Resting rule in logical pixels.
    pub fn thickness(mut self, px: f32) -> Self { self.thickness = px.clamp(1.0, 12.0); self }
    /// Rule under a pointer.
    pub fn hover_thickness(mut self, px: f32) -> Self { self.hover_thickness = px.clamp(1.0, 12.0); self }
    /// Rule while dragging or using the keyboard.
    pub fn drag_thickness(mut self, px: f32) -> Self { self.drag_thickness = px.clamp(1.0, 12.0); self }
    /// Width of the interaction strip along the entire separator.
    pub fn hit_width(mut self, px: f32) -> Self { self.hit_width = px.max(16.0); self }
    /// Minimum side length of the target around the central grip.
    pub fn touch_target(mut self, px: f32) -> Self { self.touch_target = px.max(24.0); self }
}

/// Parts that can be styled without changing the split's sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizablePart {
    /// The mark at the center of each separator.
    Grip,
    /// The one-pixel line between adjacent panes.
    Rule,
}

impl HasParts for Resizable<'_> {
    type Part = ResizablePart;
    fn parts_mut(&mut self) -> &mut PartStyles<Self::Part> { &mut self.parts }
}

/// Style the split handles of both standalone panels and nested docks.
pub trait SplitParts: HasParts<Part = ResizablePart> {
    /// Style the central handle without having to create a separator.
    fn style_grip(self, edit: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.part(ResizablePart::Grip, edit)
    }
    /// Style the dividing rule independently of the central grip.
    fn style_rule(self, edit: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.part(ResizablePart::Rule, edit)
    }
}

impl<T: HasParts<Part = ResizablePart>> SplitParts for T {}

/// Drag deltas are absolute from the press. Keys are relative to the
/// current position, except Home and End which request the two limits.
pub(super) enum Resize {
    Start,
    Drag(f32),
    Cancel,
    End,
    Key(f32),
}

/// A single separator for panel groups, docks and standalone navigation.
/// Its parent is a one-pixel rule. The center affords a larger touch target
/// without widening the entire strip over neighboring scrollbars and buttons.
pub(super) fn resize_grip<'b>(
    cx: &mut Ui<'b>,
    metrics: Metrics,
    vertical: bool,
    reverse: bool,
    name: crate::rx::Text,
    mark_style: Option<&StyleRefinement>,
    resize: impl Fn(&mut Ui<'b>, Resize) + 'b,
) -> crate::rx::Element<'b> {
    use crate::components::IconName;
    use crate::events::{DragPhase, Key};
    use crate::rx::{self, At};
    use crate::style::{Cursor, Sides, px};

    let colors = crate::theme::colors();
    let rtl = super::rtl_reader();
    let signed = move |delta: f32| if reverse ^ (!vertical && rtl()) { -delta } else { delta };
    let resize = &*cx.alloc(resize);
    let theme = cx.derive(|cx| crate::env::get(cx, crate::env::Theme).extension::<ResizeHandle>());
    let hover = cx.input(false);
    let focus = cx.input(false);
    let dragging = cx.input(false);
    let hot = move |cx: &Ctx<'b>| cx[hover] || cx[focus] || cx[dragging];
    let axis = move |across: f32, along: f32| {
        let (w, h) = if vertical { (along, across) } else { (across, along) };
        div().w(px(w)).h(px(h)).flex_shrink_0().items_center().justify_center()
    };
    let mut mark = axis(12.0, 26.0).rounded_md().border_1()
        .bg(colors.background).border_color(Sides::ALL, colors.border)
        .text_color(colors.muted_foreground)
        .style_with(move |cx, s| {
            let s = if hot(cx) { s.border_color(Sides::ALL, colors.primary).text_color(colors.primary) } else { s };
            if cx[dragging] { s.shadow_md().outline(1.0, colors.primary) } else { s }
        })
        .child(rx::icon(IconName::GripVertical).size_4().flex_shrink_0()
            .visual_rotate(if vertical { 90.0 } else { 0.0 }));
    if let Some(style) = mark_style { mark.take_app_style(style); }
    // Equal insets keep the rule centered in either direction, without
    // switching the whole frame into transformed coordinates on hover.
    let guide = div().pointer_events_none().bg(colors.primary)
        .place(At::overlay_with(move |cx, at| {
            let settings = cx[theme];
            let thickness = if cx[dragging] || cx[focus] { settings.drag_thickness }
                else if cx[hover] { settings.hover_thickness }
                else { settings.thickness };
            let inset = px((metrics.grip - thickness) / 2.0);
            if vertical {
                at.left(px(0.0)).right(px(0.0)).top(inset).bottom(inset)
            } else {
                at.top(px(0.0)).bottom(px(0.0)).left(inset).right(inset)
            }
        }))
        .style_with(move |cx, s| {
            if hot(cx) { s }
            else if cx[theme].thickness > 1.0 { s.bg(colors.muted_foreground) }
            else { s.hidden() }
        });
    let grip = div().role(Role::Separator).focusable().aria_label(name)
        .aria_orientation(if vertical { crate::a11y::Orientation::Horizontal } else { crate::a11y::Orientation::Vertical })
        .aria_value_step(metrics.step)
        .cursor(if vertical { Cursor::RowResize } else { Cursor::ColResize })
        .items_center().justify_center()
        .style_with(move |cx, s| s.hit_slop(((cx[theme].hit_width - metrics.grip) / 2.0).max(0.0)))
        .child(guide)
        .child(axis(24.0, 40.0).style_with(move |cx, s| {
            let target = cx[theme].touch_target;
            if vertical { s.h(px(target)).w(px(target.max(40.0))) }
            else { s.w(px(target)).h(px(target.max(40.0))) }
        }).child(mark))
        .on(rx::Hover, move |cx, &on| cx[hover] = on)
        .on(rx::Focus, move |cx, &on| cx[focus] = on)
        .state(crate::a11y::State::Dragging, move |cx| cx[dragging])
        .on(rx::DragCancel, move |cx, _| {
            if cx[dragging] {
                cx[dragging] = false;
                resize(cx, Resize::Cancel);
            }
        })
        .on(rx::Drag, move |cx, event| match event.phase {
            DragPhase::Start => {
                cx[dragging] = true;
                resize(cx, Resize::Start);
            }
            DragPhase::Move => resize(cx, Resize::Drag(signed(if vertical { event.delta.1 } else { event.delta.0 }))),
            DragPhase::End => {
                cx[dragging] = false;
                resize(cx, Resize::End);
            }
        })
        .on(rx::KeyDown, move |cx, event| {
            let (back, ahead) = if vertical { (Key::Up, Key::Down) } else { (Key::Left, Key::Right) };
            let step = if event.modifiers.shift { 1.0 } else { metrics.step };
            let delta = if event.is(back) { signed(-step) } else if event.is(ahead) { signed(step) }
                else if event.is(Key::Home) { f32::NEG_INFINITY } else if event.is(Key::End) { f32::INFINITY } else { return };
            resize(cx, Resize::Key(delta));
            event.stop_propagation();
        });
    let offset = px(-metrics.grip / 2.0);
    if vertical {
        grip.w_full().h(px(metrics.grip)).place(At::overlay(move |at| at.left(px(0.0)).top(offset)))
    } else {
        grip.h_full().w(px(metrics.grip)).place(At::overlay(move |at| at.top(px(0.0)).left(offset)))
    }
}

/// A panel's sizing: its start, its range, whether it keeps its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rule {
    pub size: Option<f32>,
    pub min: f32,
    pub max: f32,
    pub fixed: bool,
}

impl Rule {
    fn clamp(&self, size: f32) -> f32 { size.max(self.min).min(self.max) }
}

/// `rules` with their minimums fitted into `total`: as they are when they
/// fit, else each scaled by the same factor, so the panels split what
/// there is in proportion to their minimums (200 and 100 in 150: 100 and
/// 50) rather than one keeping its minimum and the group overflowing.
fn floors(rules: &[Rule], total: f32) -> Vec<Rule> {
    let wanted: f32 = rules.iter().map(|r| r.min).sum();
    let total = total.max(0.0);
    if wanted <= total { return rules.to_vec(); }
    let scale = total / wanted;
    rules.iter().map(|r| Rule { min: r.min * scale, ..*r }).collect()
}

/// Sizes for panels following `rules` that fill `total`: the panels' own
/// sizes where they are (`sizes`, else their starting sizes), and the
/// difference shared by the panels that are not fixed, in proportion to
/// their sizes (equally while they have none), each within its range.
pub(crate) fn fit(sizes: &[f32], rules: &[Rule], total: f32) -> Vec<f32> {
    let n = rules.len();
    if n == 0 { return Vec::new(); }
    let rules = &floors(rules, total)[..];
    // Sizes the app sets are held to the ranges as a drag's are.
    let mut out: Vec<f32> = if sizes.len() == n { sizes.iter().zip(rules).map(|(&s, r)| r.clamp(s)).collect() } else {
        // First fit: panels with a size take it; the others share the rest.
        let given: f32 = rules.iter().filter_map(|r| r.size).sum();
        let open = rules.iter().filter(|r| r.size.is_none()).count();
        let share = if open > 0 { ((total - given) / open as f32).max(0.0) } else { 0.0 };
        rules.iter().map(|r| r.clamp(r.size.unwrap_or(share))).collect()
    };
    // Share what is left over (or missing) among the flexible panels,
    // again while a range stops some of them.
    for _ in 0..n {
        let diff = total - out.iter().sum::<f32>();
        if diff.abs() < 0.01 { break; }
        let flexible: Vec<usize> = (0..n).filter(|&i| !rules[i].fixed && if diff > 0.0 { out[i] < rules[i].max } else { out[i] > rules[i].min }).collect();
        if flexible.is_empty() { break; }
        let weight: f32 = flexible.iter().map(|&i| out[i]).sum();
        for &i in &flexible {
            let part = if weight > 0.0 { out[i] / weight } else { 1.0 / flexible.len() as f32 };
            out[i] = rules[i].clamp(out[i] + diff * part);
        }
    }
    out
}

/// The sizes after moving the edge after panel `edge` by `delta` from
/// `start`: the panels on either side trade the pixels, each within its
/// range (their minimums fitted into what the two hold, as [`fit`] fits
/// the group's).
pub(crate) fn drag(start: &[f32], rules: &[Rule], edge: usize, delta: f32) -> Vec<f32> {
    let mut out = start.to_vec();
    let (a, b) = (edge, edge + 1);
    if b >= out.len() { return out; }
    let pair = start[a] + start[b];
    let [first, second] = floors(&[rules[a], rules[b]], pair)[..] else { return out };
    // How far it can go: the left panel within its range, and the right.
    let lo = first.min.max(pair - second.max);
    let hi = first.max.min(pair - second.min);
    let size = (start[a] + delta).max(lo).min(hi.max(lo));
    out[a] = size;
    out[b] = pair - size;
    out
}

/// A panel of a [`Resizable`].
pub struct ResizablePanel<'b> {
    content: View<'b>,
    rule: Rule,
    /// Whether it has a range of its own (else its minimum is the group's
    /// floor).
    ranged: bool,
}

impl<'b> ResizablePanel<'b> {
    /// A panel showing `content`, sharing the space the sized panels leave.
    /// Unless given a [`range`](Self::range), it takes at least three
    /// control heights (96 pixels at the medium size), so a drag leaves a
    /// panel worth looking at.
    pub fn new(content: impl IntoView<'b>) -> Self { ResizablePanel { content: content.into_view(), rule: Rule { size: None, min: 0.0, max: f32::INFINITY, fixed: false }, ranged: false } }
    /// Its starting size, in pixels (else it shares what the others leave);
    /// a negative size is 0.
    pub fn size(mut self, size: crate::style::Px) -> Self { self.rule.size = Some(size.0.max(0.0)); self }
    /// The sizes it may take; a negative bound is 0 (`range(0.0,
    /// f32::INFINITY)` lets a drag close it).
    pub fn range(mut self, min: f32, max: f32) -> Self { self.rule.min = min.max(0.0); self.rule.max = max.max(self.rule.min); self.ranged = true; self }
    /// It keeps its size when the group changes size (a sidebar).
    pub fn fixed(mut self) -> Self { self.rule.fixed = true; self }
}

/// A horizontal or vertical split uses [`Resizable`]'s existing layout,
/// sizing, keyboard and pointer behavior. A panel may be a styled view or
/// an explicit [`ResizablePanel`].
///
/// ```
/// use craft_ui::prelude::*;
/// use craft_ui::rx::components::Split;
/// let app = Harness::rx(900., 500., |cx| {
///     let sizes = cx.input(Vec::<f32>::new());
///     Split::horizontal()
///         .sizes(sizes)
///         .panel(column().width(272.).constrain(240.0..=400.0))
///         .panel(column().fill_remaining())
///         .panel(column().width(320.))
///         .into()
/// });
/// ```
pub type Split<'b> = Resizable<'b>;

/// Anything that can form a pane. A plain view's pixel size on the
/// split axis supplies its preferred size and its limits constrain the
/// divider. The content continues to fill its pane as the divider moves.
/// Wrap content in [`ResizablePanel::new`] to keep an independent size
/// inside the pane.
pub trait IntoPanel<'b> {
    /// Move the sizing information into the split's model.
    fn into_panel(self, vertical: bool) -> ResizablePanel<'b>;
}

impl<'b> IntoPanel<'b> for ResizablePanel<'b> {
    fn into_panel(self, _: bool) -> ResizablePanel<'b> { self }
}

impl<'b, V: IntoView<'b> + Styled> IntoPanel<'b> for V {
    fn into_panel(mut self, vertical: bool) -> ResizablePanel<'b> {
        use crate::style::Length;
        let style = self.style_mut();
        let (size, min, max) = if vertical {
            (&mut style.height, &mut style.min_h, &mut style.max_h)
        } else {
            (&mut style.width, &mut style.min_w, &mut style.max_w)
        };
        // A basis takes precedence over an explicit length as in a sequence.
        let basis = style.rare.as_mut().and_then(|r| r.basis.take());
        let fixed = style.rare.as_ref().is_some_and(|r| r.shrink == Some(false));
        let start = match basis.or(*size) {
            Some(Length::Px(n)) => Some(n.max(0.0)),
            _ => None,
        };
        // The wrapper owns the main-axis bounds from here on. An explicit
        // panel bypasses this conversion and retains the inner styling.
        *size = Some(Length::Fill);
        let take = |bound: &mut Option<Option<Length>>| match *bound {
            Some(Some(Length::Px(n) | Length::MainPx(n))) => {
                *bound = None;
                Some(n)
            }
            _ => None,
        };
        let (min, max) = (take(min), take(max));
        // A split wraps each pane in a column. Its main axis can differ
        // from the split's. Do not apply the split bounds a second time.
        for bound in [&mut style.min_h, &mut style.max_h, &mut style.min_w, &mut style.max_w] {
            if matches!(bound, Some(Some(Length::MainPx(_)))) { *bound = None; }
        }
        let cross = if vertical { &mut style.width } else { &mut style.height };
        cross.get_or_insert(Length::Fill);
        let mut panel = ResizablePanel::new(self);
        panel.rule.size = start;
        panel.rule.fixed = fixed;
        if min.is_some() || max.is_some() {
            panel = panel.range(min.unwrap_or(0.0), max.unwrap_or(f32::INFINITY));
        }
        panel
    }
}

/// Panels with handles between them.
///
/// Panels side by side (or stacked) with handles between them, after the
/// kit's `Resizable`: dragging a handle moves the edge between the two
/// panels beside it, each kept within its range, the others left alone.
/// When the group changes size, fixed panels keep theirs and the others
/// share the change; when the panels' minimums do not fit, they split the
/// group in proportion to them. A handle is a separator that takes focus,
/// named by the group's label ([`Labeled::label`](super::Labeled::label),
/// else a generic name) and announcing which way it runs: arrows move it
/// a step, Shift + arrow one pixel, Home and End as far as it goes.
///
/// Its dimensions come off its control size ([`Sizes::with_size`](super::Sizes::with_size),
/// else its subtree's [`ControlSize`](crate::env::ControlSize), else
/// medium): a handle's grip is two of a control's gaps (12 pixels at
/// medium), an arrow moves it one control's height (32), and a panel with
/// no range of its own takes at least three heights (96).
///
/// The sizes are a cell of pixels per panel, the group's own or kept where
/// the app says ([`Resizable::sizes`]).
pub struct Resizable<'b> {
    parts: PartStyles<ResizablePart>,
    metadata: crate::rx::Metadata,
    vertical: bool,
    panels: Vec<ResizablePanel<'b>>,
    sizes: Binding<'b, Vec<f32>>,
    on_resize: Option<Box<dyn Fn(&mut Ui<'b>, &[f32]) + 'b>>,
    size: Option<Size>,
    name: Option<crate::rx::Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Resizable<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Resizable<'b> {
    /// Panels side by side.
    pub fn horizontal() -> Self { Resizable { parts: Default::default(), metadata: Default::default(), vertical: false, panels: Vec::new(), sizes: Binding::own(Vec::new()), on_resize: None, size: None, name: None, id: None, style: StyleRefinement::default() } }
    /// Panels stacked.
    pub fn vertical() -> Self { Resizable { vertical: true, ..Resizable::horizontal() } }
    /// Adds a panel at the end.
    pub fn panel(mut self, panel: impl IntoPanel<'b>) -> Self { self.panels.push(panel.into_panel(self.vertical)); self }
    /// The panels' sizes in pixels, kept where the app says: it reads them,
    /// and sets them to resize the panels (fitted to the group, each
    /// within its range).
    pub fn sizes(mut self, sizes: impl IntoBinding<'b, Vec<f32>>) -> Self { self.sizes = sizes.into_binding(); self }
    /// Runs `f` with the sizes when a drag or a key has resized the panels:
    /// once per drag, at its end.
    pub fn on_resize(mut self, f: impl Fn(&mut Ui<'b>, &[f32]) + 'b) -> Self { self.on_resize = Some(Box::new(f)); self }
}

accessible!(Resizable, metadata);

impl<'b> crate::rx::Component<'b> for Resizable<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Resizable { parts, metadata, vertical, panels, sizes, on_resize, size, name, id, style } = self;
        let root = {
            let metrics = Metrics::at(crate::env::control_size(cx, size).unwrap_or(Size::Medium));
            // A panel with no range of its own takes at least the floor.
            let rules: &'b [Rule] = cx.alloc(panels.iter().map(|p| if p.ranged { p.rule } else { Rule { min: metrics.floor, ..p.rule } }).collect::<Vec<_>>());
            let sizes: Bound<'b, Vec<f32>> = cx.place(sizes);
            let on_resize: Option<&'b dyn Fn(&mut Ui<'b>, &[f32])> = match on_resize { Some(f) => Some(&**cx.alloc(f)), None => None };
            let bounds = cx.bounds_cell();
            let along = move |b: crate::paint::Bounds| if vertical { b.height } else { b.width };
            // The panels fill the group: on its first layout, when it
            // changes size, and when the app sets sizes that do not.
            // What the panels share: the group, less each handle's line.
            let lines = rules.len().saturating_sub(1) as f32;
            cx.effect(move |cx| (along(cx[bounds]) - lines, cx[sizes].clone()), move |cx, (total, now)| {
                if total <= 0.0 { return; }
                let fitted = fit(&now, rules, total);
                if fitted != now { cx[sizes] = fitted; }
            });
            // The sizes a drag started from.
            let from = cx.input(Vec::<f32>::new());
            let colors = crate::theme::colors();
            let mut root = if vertical { crate::rx::column() } else { crate::rx::row() };
            root = root.w_full().h_full().bounds(bounds);
            let count = panels.len();
            for (i, panel) in panels.into_iter().enumerate() {
                let size = move |cx: &Ctx<'b>| cx[sizes].get(i).copied();
                let el = div().overflow_hidden()
                    .style_with(move |cx, s| match size(cx) {
                        Some(px) if vertical => s.h(crate::style::px(px)).w_full(),
                        Some(px) => s.w(crate::style::px(px)).h_full(),
                        None => s,
                    })
                    .child(panel.content);
                root = root.child(el.flex_shrink_0());
                if i + 1 == count { break; }
                // A draggable divider needs to stand out on muted panes,
                // where the decorative border token can match the surface.
                let mut line = div().bg(colors.muted_foreground);
                if let Some(style) = parts.get(ResizablePart::Rule) { line.take_app_style(style); }
                let line = if vertical { line.h(crate::style::px(1.0)).w_full() } else { line.w(crate::style::px(1.0)).h_full() };
                let label = name.clone().unwrap_or_else(|| crate::strings::KitMessage::ResizeHandle.into());
                let grip = resize_grip(cx, metrics, vertical, false, label, parts.get(ResizablePart::Grip), move |cx, action| {
                    match action {
                        Resize::Start => cx[from] = cx[sizes].clone(),
                        Resize::Drag(delta) => {
                            let next = drag(&cx[from], rules, i, delta);
                            if next != cx[sizes] { cx[sizes] = next; }
                        }
                        Resize::Cancel => cx[sizes] = cx[from].clone(),
                        Resize::End => {
                            if let Some(f) = on_resize && cx[sizes] != cx[from] {
                                let now = cx[sizes].clone();
                                f(cx, &now);
                            }
                        }
                        Resize::Key(delta) => {
                            let next = drag(&cx[sizes], rules, i, delta);
                            if next != cx[sizes] {
                                cx[sizes] = next.clone();
                                if let Some(f) = on_resize { f(cx, &next); }
                            }
                        }
                    }
                }).aria_value(move |cx| {
                    let s = &cx[sizes];
                    let total: f32 = s.iter().sum();
                    s.get(i).map(|&a| [a, 0.0, total.max(1.0)])
                });
                root = root.child(line.z_order(1).child(grip).flex_shrink_0());
            }
            root.id = id;
            metadata.apply(root)
        };
        super::restyle(root.into(), style)
    }
}


controls! {
    { Resizable => reports([f32]): on_resize; id: id; label: name; size: size }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> Rule { Rule { size: None, min: 0.0, max: f32::INFINITY, fixed: false } }

    /// GPUI's `group_measures_panels_and_programmatic_resize_uses_drag_rules`
    /// and `dragging_the_handle_resizes_and_emits_once`: two panels of 400,
    /// the edge moved to 220.
    #[test]
    fn a_drag_trades_pixels_between_the_two_panels() {
        let rules = [rule().size_of(200.0), rule()];
        let sizes = fit(&[], &rules, 400.0);
        assert_eq!(sizes, [200.0, 200.0]);
        assert_eq!(drag(&sizes, &rules, 0, 20.0), [220.0, 180.0]);
        // Within the ranges.
        let ranged = [rule().range_of(100.0, 250.0), rule().range_of(120.0, f32::INFINITY)];
        assert_eq!(drag(&sizes, &ranged, 0, 200.0), [250.0, 150.0], "the first's maximum");
        assert_eq!(drag(&sizes, &ranged, 0, -500.0), [100.0, 300.0], "the first's minimum");
        let ranged = [rule(), rule().range_of(120.0, f32::INFINITY)];
        assert_eq!(drag(&sizes, &ranged, 0, 500.0), [280.0, 120.0], "the second's minimum");
    }

    /// `fixed_panel_keeps_its_size_across_a_container_resize` and
    /// `mixed_sizing_is_stable_between_resize_and_followup_frame`.
    #[test]
    fn a_fixed_panel_keeps_its_size_when_the_group_resizes() {
        let rules = [Rule { fixed: true, ..rule().size_of(150.0) }, rule(), rule()];
        let sizes = fit(&[], &rules, 450.0);
        assert_eq!(sizes, [150.0, 150.0, 150.0]);
        let wider = fit(&sizes, &rules, 650.0);
        assert_eq!(wider, [150.0, 250.0, 250.0]);
        assert_eq!(fit(&wider, &rules, 650.0), wider, "stable once fitted");
        // The flexible panels share in proportion to their sizes.
        let uneven = fit(&[150.0, 100.0, 200.0], &rules, 750.0);
        assert_eq!(uneven, [150.0, 200.0, 400.0]);
    }

    #[test]
    fn a_range_stops_a_panel_and_the_others_take_the_rest() {
        let rules = [rule().range_of(0.0, 200.0), rule()];
        let sizes = fit(&[150.0, 150.0], &rules, 500.0);
        assert_eq!(sizes, [200.0, 300.0]);
    }

    impl Rule {
        fn size_of(self, size: f32) -> Self { Rule { size: Some(size), ..self } }
        fn range_of(self, min: f32, max: f32) -> Self { Rule { min, max, ..self } }
    }
}
