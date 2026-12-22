use super::{Binding, Bound, Ctx, IntoBinding, IntoView, Ui, View, div};
use crate::style::{StyleRefinement, Styled};
use crate::a11y::{Role, State};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::vec::Vec;

/// How far a drag must go, as a share of a slide, to move to the next.
const SWIPE: f32 = 0.2;

/// The slide `step` from `at` among `count`: within the ends, or around
/// them when `looping`. `None` when it would pass an end.
pub(crate) fn stepped(at: usize, step: isize, count: usize, looping: bool) -> Option<usize> {
    if count == 0 { return None; }
    let to = at as isize + step;
    if looping { Some(to.rem_euclid(count as isize) as usize) }
    else if to < 0 || to >= count as isize { None }
    else { Some(to as usize) }
}

/// The slide a drag of `delta` (along the axis) lands on from `at`, for
/// slides `extent` long: the next one past `SWIPE` of a slide, else the
/// same.
pub(crate) fn landing(at: usize, delta: f32, extent: f32, count: usize, looping: bool) -> usize {
    if extent <= 0.0 || delta.abs() < extent * SWIPE { return at; }
    // Dragging toward the start shows the next slide.
    stepped(at, if delta < 0.0 { 1 } else { -1 }, count, looping).unwrap_or(at)
}

/// Slides shown one at a time.
///
/// Slides shown one at a time, after the kit's `Carousel`: arrows at its
/// sides and a dot per slide move between them, as do the arrow keys
/// along its axis (Home and End to the ends), and dragging it, which snaps
/// to the slide nearest where it is let go. At the ends it stops, or with
/// [`Carousel::looping`] goes around. Keys it does not use (the other
/// axis's arrows) and pans across its axis pass on to what holds it.
pub struct Carousel<'b> {
    caps: crate::rx::Capabilities<'b>,
    index: Binding<'b, usize>,
    slides: Vec<View<'b>>,
    vertical: bool,
    looping: bool,
    on_change: Option<Box<dyn Fn(&mut Ui<'b>, usize) + 'b>>,
    name: Option<crate::rx::Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Carousel<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Carousel<'b> {
    /// A carousel showing the slide at `index`.
    pub fn new(index: impl IntoBinding<'b, usize>) -> Self {
        Carousel { caps: Default::default(), index: index.into_binding(), slides: Vec::new(), vertical: false, looping: false, on_change: None, name: None, id: None, style: StyleRefinement::default() }
    }
    /// Adds a slide.
    pub fn slide(mut self, view: impl IntoView<'b>) -> Self { self.slides.push(view.into_view()); self }
    /// Adds slides.
    pub fn slides(mut self, views: impl IntoIterator<Item = View<'b>>) -> Self { self.slides.extend(views); self }
    /// Slides stacked, moving up and down.
    pub fn vertical(mut self) -> Self { self.vertical = true; self }
    /// Past the last slide comes the first, and before the first the last.
    pub fn looping(mut self) -> Self { self.looping = true; self }
    /// Runs `f` with the slide the user moves to (not when the app sets
    /// the index).
    pub fn on_change(mut self, f: impl Fn(&mut Ui<'b>, usize) + 'b) -> Self { self.on_change = Some(Box::new(f)); self }
}

capabilities!(Carousel, caps => Focusable);

impl<'b> crate::rx::Component<'b> for Carousel<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Carousel { caps, index, slides, vertical, looping, on_change, name, id, style } = self;
        let root = {
            let index: Bound<'b, usize> = cx.place(index);
            let count = slides.len();
            let on_change: Option<&'b dyn Fn(&mut Ui<'b>, usize)> = match on_change { Some(f) => Some(&**cx.alloc(f)), None => None };
            let this = cx.this();
            let frame = cx.bounds_cell();
            let extent = move |cx: &Ctx<'b>| { let b = cx[frame]; if vertical { b.height } else { b.width } };
            // The drag under way: how far along the axis, while the pointer
            // is down.
            let drag = cx.input(None::<f32>);
            let dragging: &'b core::cell::Cell<bool> = cx.alloc(core::cell::Cell::new(false));
            let motion = crate::theme::theme().motion.normal;
            // Where the track is: the slide's place, eased, and with a drag
            // the pointer's place at once.
            let offset = cx.animated_with(move |cx| -(cx[index].min(count.saturating_sub(1)) as f32) * extent(cx) + cx[drag].unwrap_or(0.0),
                move || if dragging.get() || crate::motion::reduced_motion() { 0.0 } else { motion });
            // The user moved to `to`: set it and say so.
            let go = move |cx: &mut Ctx<'b>, to: usize| {
                if cx[index] == to { return; }
                cx[index] = to;
                if let Some(f) = on_change { crate::rx::enter(cx, this, move |cx| f(cx, to)); }
            };
            let step = move |cx: &mut Ctx<'b>, by: isize| if let Some(to) = stepped(cx[index], by, count, looping) { go(cx, to) };
            let colors = crate::theme::colors();
            // The track fills the frame across its axis, so its slides do.
            let mut track = if vertical { crate::rx::column().w_full() } else { crate::rx::row().h_full() };
            track = track.style_with(move |cx, s| if vertical { s.translate_y(cx[offset]) } else { s.translate_x(cx[offset]) });
            for (i, slide) in slides.into_iter().enumerate() {
                let item = div().role(Role::Group).aria_label(crate::rx::Text::from(crate::strings::KitMessage::SlideOf(i + 1, count)))
                    .style_with(move |cx, s| { let e = extent(cx).max(0.0); if vertical { s.h(crate::style::px(e)).w_full() } else { s.w(crate::style::px(e)).h_full() } })
                    .child(slide);
                track = track.child(item.flex_shrink_0());
            }
            let gesture_target = cx.node_ref();
            let viewport = div().size_full().overflow_hidden().pages().bounds(frame).node_ref(gesture_target)
                .touch_drag_axis(if vertical { crate::a11y::Orientation::Vertical } else { crate::a11y::Orientation::Horizontal })
                .on(crate::rx::Drag, move |cx, event| {
                    use crate::events::DragPhase;
                    let along = if vertical { event.delta.1 } else { event.delta.0 };
                    match event.phase {
                        DragPhase::Start => {
                            dragging.set(!crate::events::pressed_by_touch());
                            cx[drag] = dragging.get().then_some(0.0);
                        }
                        DragPhase::Move if dragging.get() || cx[gesture_target].is_some_and(|el| crate::events::touch_axis_drag_started(el.0)) => {
                            dragging.set(true);
                            cx[drag] = Some(along);
                        }
                        DragPhase::End if dragging.replace(false) => {
                            let to = landing(cx[index], along, extent(cx), count, looping);
                            // The snap eases from where the drag left the track.
                            cx[drag] = None;
                            go(cx, to);
                        }
                        _ => {}
                    }
                })
                .on(crate::rx::DragCancel, move |cx, _| {
                    dragging.set(false);
                    cx[drag] = None;
                })
                .child(track);
            let arrow = move |forward: bool| {
                let (icon, label) = match (vertical, forward) {
                    (false, false) => (crate::components::IconName::ChevronLeft, crate::strings::KitMessage::Previous),
                    (false, true) => (crate::components::IconName::ChevronRight, crate::strings::KitMessage::Next),
                    (true, false) => (crate::components::IconName::ChevronUp, crate::strings::KitMessage::Previous),
                    (true, true) => (crate::components::IconName::ChevronDown, crate::strings::KitMessage::Next),
                };
                let usable = move |cx: &Ctx<'b>| stepped(cx[index], if forward { 1 } else { -1 }, count, looping).is_some();
                let button = div().size_8().rounded_full().flex_row().items_center().justify_center().bg(colors.background)
                    .border_1().border_color(crate::style::Sides::ALL, colors.border)
                    .role(Role::Button).aria_label(label).tab_stop(|_| false).focusable().cursor_pointer()
                    .state(State::Disabled, move |cx| !usable(cx))
                    .style_with(move |cx, s| if usable(cx) { s } else { s.opacity(0.4) })
                    .when(State::Hover, move |s| s.bg(colors.accent))
                    .on(crate::rx::Click, move |cx, _| step(cx, if forward { 1 } else { -1 }))
                    .child(crate::rx::icon(icon));
                let edge = crate::style::px(8.0);
                match (vertical, forward) {
                    (false, false) => button.place(crate::rx::At::overlay(move |at| at.left(edge).top(crate::style::relative(0.5)).translate_center_y())),
                    (false, true) => button.place(crate::rx::At::overlay(move |at| at.right(edge).top(crate::style::relative(0.5)).translate_center_y())),
                    (true, false) => button.place(crate::rx::At::overlay(move |at| at.top(edge).left(crate::style::relative(0.5)).translate_center_x())),
                    (true, true) => button.place(crate::rx::At::overlay(move |at| at.bottom(edge).left(crate::style::relative(0.5)).translate_center_x())),
                }
            };
            // A dot per slide.
            let mut dots = crate::rx::row().gap_1p5().justify_center();
            for i in 0..count {
                dots = dots.child(div().size_2().rounded_full().role(Role::Button).aria_label(crate::rx::Text::from(crate::strings::KitMessage::SlideOf(i + 1, count)))
                    .tab_stop(|_| false).focusable().cursor_pointer()
                    .state(State::Selected, move |cx| cx[index] == i)
                    .style_with(move |cx, s| s.bg(if cx[index] == i { colors.primary } else { colors.muted }))
                    .on(crate::rx::Click, move |cx, _| go(cx, i)));
            }
            let stage = div().w_full().min_h_0().child(viewport).child(arrow(false)).child(arrow(true));
            let mut root = crate::rx::column().size_full().gap_2().role(Role::Region).focusable()
                .aria_label(name.unwrap_or_else(|| crate::rx::Text::from(crate::strings::KitMessage::Carousel)))
                .on(crate::rx::KeyDown, move |cx, event| {
                    use crate::events::Key;
                    let (back, ahead) = if vertical { (Key::Up, Key::Down) } else { (Key::Left, Key::Right) };
                    if event.key == back { step(cx, -1); }
                    else if event.key == ahead { step(cx, 1); }
                    else if event.key == Key::Home { go(cx, 0); }
                    else if event.key == Key::End && count > 0 { go(cx, count - 1); }
                    // Anything else (the other axis's arrows) passes on.
                    else { return; }
                    event.stop_propagation();
                })
                .child(stage.flex_1())
                .child(dots);
            root = caps.apply(root);
            root.id = id;
            root
        };
        super::restyle(root.into(), style)
    }
}


controls! {
    { Carousel => value(usize): index; id: id; label: name }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GPUI's `non_looping_navigation_stops_at_both_boundaries` and
    /// `looping_boundaries_emit_one_event_and_advance_motion_revision`.
    #[test]
    fn steps_stop_at_the_ends_unless_looping() {
        assert_eq!(stepped(0, -1, 3, false), None);
        assert_eq!(stepped(2, 1, 3, false), None);
        assert_eq!(stepped(1, 1, 3, false), Some(2));
        assert_eq!(stepped(2, 1, 3, true), Some(0));
        assert_eq!(stepped(0, -1, 3, true), Some(2));
        assert_eq!(stepped(0, 1, 0, true), None);
    }

    /// GPUI's `finishing_a_drag_keeps_the_offset_as_the_snap_animation_origin`:
    /// a short drag snaps back, a long one moves on.
    #[test]
    fn a_drag_lands_on_the_next_slide_past_a_fifth_of_one() {
        assert_eq!(landing(1, -30.0, 300.0, 3, false), 1);
        assert_eq!(landing(1, -80.0, 300.0, 3, false), 2);
        assert_eq!(landing(1, 80.0, 300.0, 3, false), 0);
        assert_eq!(landing(2, -80.0, 300.0, 3, false), 2, "no slide past the last");
        assert_eq!(landing(2, -80.0, 300.0, 3, true), 0);
    }
}
