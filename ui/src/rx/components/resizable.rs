use super::{Binding, Bound, Ctx, IntoBinding, IntoView, Ui, View, div};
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
/// a step, Home and End as far as it goes.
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
    vertical: bool,
    panels: Vec<ResizablePanel<'b>>,
    sizes: Option<Binding<'b, Vec<f32>>>,
    on_resize: Option<Box<dyn Fn(&mut Ui<'b>, &[f32]) + 'b>>,
    size: Option<Size>,
    name: Option<crate::rx::Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> Styled for Resizable<'b> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Resizable<'b> {
    /// Panels side by side.
    pub fn horizontal() -> Self { Resizable { vertical: false, panels: Vec::new(), sizes: None, on_resize: None, size: None, name: None, id: None, style: StyleRefinement::default() } }
    /// Panels stacked.
    pub fn vertical() -> Self { Resizable { vertical: true, ..Resizable::horizontal() } }
    /// Adds a panel at the end.
    pub fn panel(mut self, panel: ResizablePanel<'b>) -> Self { self.panels.push(panel); self }
    /// The panels' sizes in pixels, kept where the app says: it reads them,
    /// and sets them to resize the panels (fitted to the group, each
    /// within its range).
    pub fn sizes(mut self, sizes: impl IntoBinding<'b, Vec<f32>>) -> Self { self.sizes = Some(sizes.into_binding()); self }
    /// Runs `f` with the sizes when a drag or a key has resized the panels:
    /// once per drag, at its end.
    pub fn on_resize(mut self, f: impl Fn(&mut Ui<'b>, &[f32]) + 'b) -> Self { self.on_resize = Some(Box::new(f)); self }
}

impl<'b> From<Resizable<'b>> for View<'b> {
    fn from(mut group: Resizable<'b>) -> View<'b> {
        let style = core::mem::take(&mut group.style);
        super::restyle(crate::rx::view(move |cx| {
            let Resizable { vertical, panels, sizes, on_resize, size, name, id, style: _ } = group;
            let metrics = Metrics::at(crate::env::control_size(cx, size).unwrap_or(Size::Medium));
            let (grip_width, step) = (metrics.grip, metrics.step);
            // A panel with no range of its own takes at least the floor.
            let rules: &'b [Rule] = cx.alloc(panels.iter().map(|p| if p.ranged { p.rule } else { Rule { min: metrics.floor, ..p.rule } }).collect::<Vec<_>>());
            let sizes: Bound<'b, Vec<f32>> = cx.place(sizes.unwrap_or_else(|| Binding::own(Vec::new())));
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
                // The handle: a line, and a wider grip over it.
                let line = div().bg(colors.border);
                let line = if vertical { line.h(crate::style::px(1.0)).w_full() } else { line.w(crate::style::px(1.0)).h_full() };
                let grip = div().role(Role::Separator).focusable()
                    .aria_label(name.clone().unwrap_or_else(|| crate::rx::Text::from(crate::strings::KitMessage::ResizeHandle)))
                    // The way its line runs: down between panels side by
                    // side, across between stacked ones.
                    .aria_orientation(if vertical { crate::a11y::Orientation::Horizontal } else { crate::a11y::Orientation::Vertical })
                    .aria_value_step(step)
                    .aria_value(move |cx| {
                        let s = &cx[sizes];
                        let total: f32 = s.iter().sum();
                        s.get(i).map(|&a| [a, 0.0, total.max(1.0)])
                    })
                    .cursor(if vertical { crate::style::Cursor::RowResize } else { crate::style::Cursor::ColResize })
                    .when(crate::a11y::State::Hover, move |s| s.bg(colors.ring.opacity(0.3)))
                    .when(crate::a11y::State::Focus, move |s| s.bg(colors.ring.opacity(0.5)))
                    .on(crate::rx::Drag, move |cx, event| {
                        use crate::events::DragPhase;
                        match event.phase {
                            DragPhase::Start => cx[from] = cx[sizes].clone(),
                            DragPhase::Move => {
                                let delta = if vertical { event.delta.1 } else { event.delta.0 };
                                let next = drag(&cx[from], rules, i, delta);
                                if next != cx[sizes] { cx[sizes] = next; }
                            }
                            // A press let go where it began resized nothing.
                            _ => if let Some(f) = on_resize { let now = cx[sizes].clone(); if now != cx[from] { f(cx, &now); } },
                        }
                    })
                    .on(crate::rx::KeyDown, move |cx, event| {
                        use crate::events::Key;
                        let (back, ahead) = if vertical { (Key::Up, Key::Down) } else { (Key::Left, Key::Right) };
                        let delta = if event.key == back { -step } else if event.key == ahead { step }
                            else if event.key == Key::Home { f32::NEG_INFINITY } else if event.key == Key::End { f32::INFINITY } else { return };
                        let now = cx[sizes].clone();
                        let next = drag(&now, rules, i, delta);
                        if next != now {
                            cx[sizes] = next.clone();
                            if let Some(f) = on_resize { f(cx, &next); }
                        }
                        event.stop_propagation();
                    });
                let grip = if vertical {
                    grip.w_full().h(crate::style::px(grip_width)).place(crate::rx::At::overlay(move |at| at.left(crate::style::px(0.0)).top(crate::style::px(-grip_width / 2.0))))
                } else {
                    grip.h_full().w(crate::style::px(grip_width)).place(crate::rx::At::overlay(move |at| at.top(crate::style::px(0.0)).left(crate::style::px(-grip_width / 2.0))))
                };
                root = root.child(line.child(grip).flex_shrink_0());
            }
            root.id = id;
            root
        }), style)
    }
}

impl<'b> IntoView<'b> for Resizable<'b> { fn into_view(self) -> View<'b> { self.into() } }

controls! {
    { ['b] Resizable<'b> => id: id; label: name; size: size }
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
