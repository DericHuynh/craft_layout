//! Click-toggled overlays, after GPUI-Kit's `popover`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::identified_component;
use crate::name::{IdSpec, Part};
use super::common::styled_component;
use crate::graph::Placement;
use crate::events::current_press;
use crate::reactive::{Scope, Signal};
use crate::style::{StyleRefinement, Styled};
use crate::view::{InteractiveElement, IntoView, ParentElement, View, portal, scoped, presence};
use crate::motion::Motion;
use alloc::boxed::Box;
use core::cell::Cell;

identified_component!(Popover<'_> => id);

/// Open and close state shared by an overlay and its trigger, made with
/// `cx.overlay_state()`. A press that closes the overlay from outside does
/// not reopen it when it ends on the trigger.
pub struct OverlayState<'a> {
    pub open: &'a Signal<bool>,
    /// The pointer press that closed it, if one did.
    dismissed_by: Cell<Option<u64>>,
}

impl<'a, 'p> Scope<'a, 'p> {
    /// Open and close state for an overlay.
    pub fn overlay_state(self) -> &'a OverlayState<'a> {
        let open = self.signal(false);
        self.alloc(OverlayState { open, dismissed_by: Cell::new(None) })
    }
}

impl OverlayState<'_> {
    /// Open or close from the trigger.
    pub fn toggle(&self) {
        // The press that just closed it from outside, ending on the trigger.
        if self.dismissed_by.get().is_some() && self.dismissed_by.get() == current_press() {
            return;
        }
        self.open.set_with(|open| !open);
    }

    /// Close from an outside press or Escape.
    pub fn dismiss(&self) {
        self.dismissed_by.set(current_press());
        self.open.set(false);
    }

    pub fn is_open(&self) -> bool {
        self.open.get()
    }
}

type Content<'a> = Box<dyn for<'b> Fn(Scope<'b, 'a>, &'b OverlayState<'b>) -> View<'b> + 'a>;

/// A trigger that toggles content anchored next to it, as GPUI-Kit's
/// `Popover`. The content closes on an outside press or Escape.
pub struct Popover<'a> {
    id: Option<IdSpec>,
    trigger: Option<View<'a>>,
    content: Option<Content<'a>>,
    placement: Placement,
    state: Option<&'a OverlayState<'a>>,
    style: StyleRefinement,
}

styled_component!(Popover<'_>);

impl<'a> Popover<'a> {
    pub fn new() -> Self {
        Self { id: None, trigger: None, content: None, placement: Placement::BottomStart, state: None, style: StyleRefinement::default() }
    }

    pub fn trigger(mut self, trigger: impl IntoView<'a>) -> Self {
        self.trigger = Some(trigger.into_view());
        self
    }

    /// The content, built in its own scope while open; it receives the
    /// state to close itself.
    pub fn content(mut self, content: impl for<'b> Fn(Scope<'b, 'a>, &'b OverlayState<'b>) -> View<'b> + 'a) -> Self {
        self.content = Some(Box::new(content));
        self
    }

    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Share open state with other code, to open it programmatically.
    pub fn state(mut self, state: &'a OverlayState<'a>) -> Self {
        self.state = Some(state);
        self
    }
}

impl<'a> IntoView<'a> for Popover<'a> {
    fn into_view(self) -> View<'a> {
        let Popover { id, trigger, content, placement, state, style } = self;
        scoped(move |cx| {
            let state: &OverlayState<'_> = match state {
                Some(state) => state,
                None => cx.overlay_state(),
            };
            let anchor = cx.node_ref();
            // The content's id, formatted once and borrowed by every opening.
            let (content, style) = (cx.alloc(content), cx.alloc(style));
            column()
                .id_spec(id)
                .node_ref(anchor)
                .on_click(move |_| state.toggle())
                .when_some_view(trigger)
                .child(presence(
                    move || state.is_open(),
                    Motion::Fast,
                    move |inner, shown| {
                        let inner = inner.nest(cx);
                        portal(
                            column()
                                .part(Part::Content)
                                // In and out with a fade; inert while leaving.
                                .inert(move || shown.leaving())
                                .reactive(move |s| s.opacity(shown.progress()))
                                .look(&crate::recipe::ambient_look::<crate::looks::Surface>(&crate::looks::SurfaceKind::Popover))
                                .p_3()
                                .anchored(anchor, placement, 4.0)
                                .on_dismiss(move || state.dismiss())
                                .refine_style(style)
                                .child(match content {
                                    Some(content) => content(inner, state),
                                    None => View::empty(),
                                }),
                        )
                        .into_view()
                    },
                ))
                .into_view()
        })
    }
}

trait WhenSomeView<'a> {
    fn when_some_view(self, view: Option<View<'a>>) -> Self;
}

impl<'a> WhenSomeView<'a> for crate::view::Div<'a> {
    fn when_some_view(self, view: Option<View<'a>>) -> Self {
        match view {
            Some(view) => self.child(view),
            None => self,
        }
    }
}
