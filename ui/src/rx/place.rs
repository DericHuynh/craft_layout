//! Where an element goes (`ui/docs/design/REDESIGN.md` 3.4): one method, `.place(At)`.
//! In its parent's flow by default; out of the flow at insets, fixed or
//! following cells; in the overlay layer next to an element or a point,
//! or at the window's center. What draws above and what traps focus are
//! separate (`.focus_scope()`, `.modal()`, a `portal`).

use super::{Ctx, Element, Input, components::{Binding, IntoBinding}};
use crate::view::arrange::{ItemBuilder, OverlayItem};
use alloc::boxed::Box;

/// Where an element goes, for [`Element::place`].
pub struct At<'b>(Place<'b>);

enum Place<'b> {
    Overlay(crate::style::StyleRefinement),
    OverlayWith(Box<dyn Fn(&Ctx<'b>, OverlayItem<'static>) -> OverlayItem<'static> + 'b>),
    Anchored(Input<'b, Option<crate::view::ElementRef>>, crate::graph::Placement, f32),
    Point(Binding<'b, (f32, f32)>, crate::graph::Placement),
    WindowCenter,
}

impl<'b> At<'b> {
    /// Out of its parent's flow, placed by its insets against the nearest
    /// positioned box (in a portal: the window):
    /// `At::overlay(|at| at.top(px(-8.0)).right(px(-8.0)))`.
    pub fn overlay(f: impl FnOnce(OverlayItem<'static>) -> OverlayItem<'static>) -> At<'b> {
        At(Place::Overlay(f(OverlayItem::out_of_flow()).into_spec().base))
    }
    /// Out of its parent's flow, at insets that follow cells: a shape on a
    /// canvas, a pinned row, a slider's thumb
    /// (`At::overlay_with(move |cx, at| at.left(px(cx[x])).top(px(cx[y])))`).
    pub fn overlay_with(f: impl Fn(&Ctx<'b>, OverlayItem<'static>) -> OverlayItem<'static> + 'b) -> At<'b> {
        At(Place::OverlayWith(Box::new(f)))
    }
    /// In the overlay layer next to the element in `to` (a
    /// [`Ui::node_ref`](super::Ui::node_ref)), on `placement`'s side.
    pub fn anchored<'a: 'b>(to: Input<'a, Option<crate::view::ElementRef>>, placement: crate::graph::Placement) -> At<'b> {
        At(Place::Anchored(to.within(), placement, 0.0))
    }
    /// In the overlay layer at a point that follows the cell (a context
    /// menu's), on `placement`'s side of it.
    pub fn at_point(point: impl IntoBinding<'b, (f32, f32)>, placement: crate::graph::Placement) -> At<'b> {
        At(Place::Point(point.into_binding(), placement))
    }
    /// In the overlay layer at the window's center (a dialog).
    pub fn window_center() -> At<'b> { At(Place::WindowCenter) }
    /// The space between an anchored element and what it is next to.
    pub fn gap(self, gap: impl Into<crate::style::Px>) -> At<'b> {
        match self.0 {
            Place::Anchored(to, placement, _) => At(Place::Anchored(to, placement, gap.into().0)),
            other => At(other),
        }
    }
}

impl<'b> Element<'b> {
    /// Where it goes: `.place(At::overlay(|at| at.right(px(8.0))))`,
    /// `.place(At::anchored(trigger, Placement::BottomStart).gap(px(4.0)))`.
    /// Out of flow at coordinates (CSS `position: absolute`) is
    /// `.place(At::overlay_with(|cx, at| at.left(px(x)).top(px(y))))`.
    #[doc(alias = "absolute", alias = "position", alias = "fixed")]
    pub fn place(mut self, at: At<'b>) -> Self {
        match at.0 {
            Place::Overlay(style) => { self.style.refine(&style); self }
            Place::OverlayWith(f) => self.style_with(move |cx, mut s| { s.refine(&f(cx, OverlayItem::out_of_flow()).into_spec().base); s }),
            Place::Anchored(to, placement, gap) => { self.overlay_part().anchor = Some((Some(to), placement, gap)); self }
            Place::Point(point, placement) => {
                self.overlay_part().anchor = Some((None, placement, 0.0));
                self.overlay_part().anchor_point = Some(point);
                self
            }
            Place::WindowCenter => { self.overlay_part().anchor = Some((None, crate::graph::Placement::Center, 0.0)); self }
        }
    }
}
