use super::{Ctx, IntoView, View, div};
use crate::style::{StyleRefinement, Styled};
#[allow(unused_imports)]
use crate::alloc_prelude::*;

/// A thumb's resting thickness, and under the pointer.
const THIN: f32 = 6.0;
const THICK: f32 = 8.0;
/// The shortest a thumb gets.
const MIN_THUMB: f32 = 20.0;
/// The gap between a thumb and the area's edge.
const INSET: f32 = 2.0;
/// How long a scrollbar stays after the content stops scrolling (ms).
const LINGER: f64 = 1000.0;

/// When scrollbars show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollbarShow {
    /// While the content scrolls (and a moment after), and while the
    /// pointer is over the area.
    #[default]
    Scrolling,
    /// Always, while the content overflows.
    Always,
}

/// A thumb along a track: its length and where it is, from the viewport,
/// how far the content scrolls past it (`extent`) and the offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Thumb {
    pub length: f32,
    /// How far the thumb moves along the track.
    pub travel: f32,
    pub extent: f32,
}

impl Thumb {
    /// The thumb for a `track` long track over a `viewport` showing
    /// `viewport + extent` of content. `None` when nothing overflows.
    pub fn new(track: f32, viewport: f32, extent: f32) -> Option<Thumb> {
        if extent <= 0.0 || track <= 0.0 || viewport <= 0.0 { return None; }
        let length = (track * viewport / (viewport + extent)).max(MIN_THUMB.min(track)).min(track);
        Some(Thumb { length, travel: track - length, extent })
    }
    /// Where the thumb starts along the track at `offset`.
    pub fn at(&self, offset: f32) -> f32 {
        if self.extent <= 0.0 { 0.0 } else { self.travel * (offset / self.extent).clamp(0.0, 1.0) }
    }
    /// The offset after dragging the thumb `delta` along the track from
    /// where it was at `from`. A thumb that fills the track does not move
    /// the content.
    pub fn drag(&self, from: f32, delta: f32) -> f32 {
        if self.travel <= 0.0 { return from; }
        (from + delta * self.extent / self.travel).clamp(0.0, self.extent)
    }
}

/// Content that scrolls, with scrollbars.
///
/// A scroll container with scrollbars, after the kit's `Scrollbar`: a thumb
/// along each axis that scrolls, as long as the content is to its
/// viewport. Dragging a thumb scrolls the content with it; a press on the
/// track beside the thumb pages toward the press. Content that fits has no
/// scrollbar.
///
/// How it shows ([`ScrollbarShow`]): always, or (by default) while the
/// content scrolls and a moment after, and while the pointer is over the
/// area. A thumb widens under the pointer.
pub struct ScrollArea<'b> {
    caps: crate::rx::Capabilities<'b>,
    content: View<'b>,
    axes: (bool, bool),
    show: ScrollbarShow,
    offset: super::Binding<'b, (f32, f32)>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for ScrollArea<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> ScrollArea<'b> {
    /// `content`, scrolling up and down.
    pub fn new(content: impl IntoView<'b>) -> Self { ScrollArea { caps: Default::default(), content: content.into_view(), axes: (false, true), show: ScrollbarShow::Scrolling, offset: super::Binding::own((0., 0.)), id: None, style: StyleRefinement::default() } }
    /// Scrolling sideways instead.
    pub fn horizontal(mut self) -> Self { self.axes = (true, false); self }
    /// Scrolling both ways.
    pub fn both(mut self) -> Self { self.axes = (true, true); self }
    /// When its scrollbars show.
    pub fn show(mut self, show: ScrollbarShow) -> Self { self.show = show; self }
    /// Its offset, kept where the app says: the app reads it and sets it to
    /// scroll.
    pub fn offset(self, cell: impl super::IntoBinding<'b, (f32, f32)>) -> Self { super::Changes::with_value(self, cell) }
}

capabilities!(ScrollArea, caps => Focusable, Scrollable);

impl<'b> crate::rx::Component<'b> for ScrollArea<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let ScrollArea { caps, content, axes, show, offset, id, style } = self;
        let root = {
            let offset = cx.place(offset);
            let range = cx.scroll_range_cell();
            let bounds = cx.bounds_cell();
            let hovered = cx.input(false);
            // Scrolled lately: from a scroll until a moment after the last
            // (each scroll restarts the wait; the first offset is no scroll).
            let recent = cx.input(false);
            let scrolls = cx.input(0u64);
            cx.effect(move |cx| cx[offset], move |cx, _| {
                cx[scrolls] += 1;
                let this = cx[scrolls];
                if this == 1 { return; }
                cx[recent] = true;
                cx.task(crate::tasks::sleep(LINGER), move |cx, ()| if cx[scrolls] == this { cx[recent] = false });
            });
            let visible = move |cx: &Ctx<'b>| show == ScrollbarShow::Always || cx[hovered] || cx[recent];
            let mut viewport = div().size_full().scroll_offset(offset).scroll_range(range).bounds(bounds).child(content);
            viewport.scrolling_part().scroll = Some(axes);
            let viewport = caps.apply_viewport(viewport);
            let mut root = div().size_full().overflow_hidden().on(crate::rx::Hover, move |cx, &on| cx[hovered] = on).child(viewport);
            for vertical in [true, false] {
                if (vertical && !axes.1) || (!vertical && !axes.0) { continue; }
                root = root.child(bar(vertical, offset, range, bounds, visible));
            }
            root.id = id;
            root
        };
        super::restyle(root.into(), style)
    }
}

/// One scrollbar: its track along the area's end edge, and its thumb.
#[crate::view]
fn bar<'b>(vertical: bool, offset: super::Bound<'b, (f32, f32)>, range: crate::rx::Derived<'b, (f32, f32)>, bounds: crate::rx::Derived<'b, crate::paint::Bounds>, visible: impl Fn(&Ctx<'b>) -> bool + Copy + 'b) {
    crate::rx::view(move |cx| {
        let colors = crate::theme::colors();
        let pick = move |pair: (f32, f32)| if vertical { pair.1 } else { pair.0 };
        let thumb = move |cx: &Ctx<'b>| {
            let b = cx[bounds];
            let viewport = if vertical { b.height } else { b.width };
            Thumb::new(viewport - 2.0 * INSET, viewport, pick(cx[range]))
        };
        let thumb_hovered = cx.input(false);
        let dragging = cx.input(None::<f32>);
        let set = move |cx: &mut Ctx<'b>, to: f32| {
            let now = cx[offset];
            let next = if vertical { (now.0, to) } else { (to, now.1) };
            if next != now { cx[offset] = next; }
        };
        let shown = move |cx: &Ctx<'b>| thumb(cx).is_some() && (visible(cx) || cx[dragging].is_some());
        // The track: presses beside the thumb page toward them.
        let track = div()
            .style_with(move |cx, s| {
                let s = if shown(cx) { s } else { s.invisible() };
                if vertical { s.w(crate::style::px(THICK + 2.0 * INSET)).h_full() } else { s.h(crate::style::px(THICK + 2.0 * INSET)).w_full() }
            })
            .on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, event| {
                if !shown(cx) { return; }
                let Some(t) = thumb(cx) else { return };
                let b = cx[bounds];
                let at = if vertical { event.position.1 - b.y } else { event.position.0 - b.x } - INSET;
                let start = t.at(pick(cx[offset]));
                let page = if vertical { b.height } else { b.width };
                let now = pick(cx[offset]);
                if at < start { set(cx, (now - page).max(0.0)); } else if at > start + t.length { set(cx, (now + page).min(t.extent)); }
                event.stop_propagation();
            });
        let grip = div().rounded_full()
            .on(crate::rx::DragCancel, move |cx, _| cx[dragging] = None)
            .on(crate::rx::Hover, move |cx, &on| cx[thumb_hovered] = on)
            .on(crate::rx::Drag, move |cx, event| {
                use crate::events::DragPhase;
                let Some(t) = thumb(cx) else { return };
                match event.phase {
                    DragPhase::Start => cx[dragging] = Some(pick(cx[offset])),
                    DragPhase::Move => if let Some(from) = cx[dragging] { set(cx, t.drag(from, if vertical { event.delta.1 } else { event.delta.0 })); },
                    _ => cx[dragging] = None,
                }
            })
            .style_with(move |cx, s| {
                let Some(t) = thumb(cx) else { return s.invisible() };
                let thick = if cx[thumb_hovered] || cx[dragging].is_some() { THICK } else { THIN };
                let s = s.bg(if cx[thumb_hovered] || cx[dragging].is_some() { colors.scrollbar_thumb_hover } else { colors.scrollbar_thumb });
                let s = if cx[dragging].is_some() { s.outline(1.0, colors.ring).shadow_sm() } else { s };
                if vertical { s.w(crate::style::px(thick)).h(crate::style::px(t.length)) } else { s.h(crate::style::px(thick)).w(crate::style::px(t.length)) }
            })
            // Along the track at the offset, against the area's edge.
            .place(crate::rx::At::overlay_with(move |cx, at| {
                let along = INSET + thumb(cx).map_or(0.0, |t| t.at(pick(cx[offset])));
                if vertical { at.top(crate::style::px(along)).right(crate::style::px(INSET)) } else { at.left(crate::style::px(along)).bottom(crate::style::px(INSET)) }
            }));
        let track = track.child(grip);
        let placed = if vertical {
            track.place(crate::rx::At::overlay(|at| at.top(crate::style::px(0.0)).right(crate::style::px(0.0))))
        } else {
            track.place(crate::rx::At::overlay(|at| at.left(crate::style::px(0.0)).bottom(crate::style::px(0.0))))
        };
        placed
    })
}


controls! {
    { ScrollArea => value((f32, f32)): offset; id: id }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GPUI's `thumb_geometry_maps_content_viewport_to_padded_track`.
    #[test]
    fn the_thumb_is_the_viewport_s_share_of_the_track() {
        let t = Thumb::new(96.0, 80.0, 80.0).unwrap();
        assert_eq!(t.length, 48.0);
        assert_eq!(t.travel, 48.0);
        assert_eq!(t.extent, 80.0);
        assert_eq!(t.drag(0.0, 48.0), 80.0, "dragged its whole travel: the end");
        assert_eq!(t.at(40.0), 24.0);
        let barely = Thumb::new(96.0, 80.0, 5.0).unwrap();
        assert!(barely.travel > 0.0);
        assert_eq!(barely.drag(0.0, barely.travel), 5.0);
    }

    /// `full_track_thumb_does_not_reset_the_scroll_offset` and
    /// `no_overflow_has_no_interactive_track`.
    #[test]
    fn a_thumb_with_no_travel_leaves_the_offset_and_no_overflow_has_none() {
        let full = Thumb { length: 40.0, travel: 0.0, extent: 460.0 };
        assert_eq!(full.drag(100.0, 8.0), 100.0);
        assert_eq!(Thumb::new(96.0, 100.0, 0.0), None);
    }

    #[test]
    fn a_thumb_keeps_a_length_to_grab() {
        let t = Thumb::new(100.0, 100.0, 100_000.0).unwrap();
        assert_eq!(t.length, MIN_THUMB);
    }
}
