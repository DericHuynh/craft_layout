//! Hover overlays, after GPUI-Kit's `tooltip` and `hover_card`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use crate::graph::{self, Placement};
use crate::reactive::{Scope, sleep, untrack};
use crate::style::{StyleRefinement, Styled};
use crate::view::{Div, ElementRef, InteractiveElement, IntoView, ParentElement, Text, View, portal, show, text};
use alloc::boxed::Box;

/// The delay before a tooltip shows, in milliseconds.
/// The wait before a tooltip shows, in milliseconds: the theme's
/// `Motion::TooltipDelay` (500 by default).
pub fn tooltip_delay() -> f64 {
    crate::motion::Motion::TooltipDelay.ms()
}

/// A tooltip bubble, as GPUI-Kit's `Tooltip`.
pub struct Tooltip<'a> {
    text: Text<'a>,
    key_binding: Option<crate::keymap::Shortcut>,
    style: StyleRefinement,
}

styled_component!(Tooltip<'_>);

impl<'a> Tooltip<'a> {
    pub fn new(text: impl Into<Text<'a>>) -> Self {
        Self { text: text.into(), key_binding: None, style: StyleRefinement::default() }
    }

    /// A shortcut shown after the text.
    pub fn key_binding(mut self, shortcut: crate::keymap::Shortcut) -> Self {
        self.key_binding = Some(shortcut);
        self
    }
}

impl<'a> IntoView<'a> for Tooltip<'a> {
    fn into_view(self) -> View<'a> {
        let mut bubble = row().items_center().gap_2().look(&crate::recipe::ambient_look::<crate::looks::Surface>(&crate::looks::SurfaceKind::Tooltip)).px_2().py_1().text_xs().child(text(self.text).whitespace_no_wrap());
        if let Some(keys) = self.key_binding {
            bubble = bubble.child(super::kbd::Kbd::new(keys));
        }
        bubble.refine_style(&self.style).into_view()
    }
}

/// An overlay over the element it is a child of, shown `tooltip_delay()`
/// after the pointer enters that element and hidden when it leaves. It
/// follows the element's hover state, so it adds nothing to the element.
fn hover_overlay<'a>(content: impl for<'b> Fn(Scope<'b, 'a>, &'b crate::view::NodeRef) -> View<'b> + 'a) -> View<'a> {
    crate::view::View::mount_with(move |cursor| {
        let owner = cursor.parent;
        let cx = cursor.scope;
        let anchor = cx.node_ref();
        anchor.set(Some(ElementRef(owner)));
        let state = graph::with(|graph| graph.state_signal(owner)).flatten();
        let hovered = cx.memo(move || state.and_then(|state| state.get()).is_some_and(|bits| bits & u64::from(graph::HOVER) != 0));
        let open = cx.signal(false);
        cx.effect(
            move || hovered.get(),
            move |&on, _| {
                if on {
                    cx.spawn(async move {
                        sleep(untrack(tooltip_delay)).await;
                        if untrack(|| hovered.get()) {
                            open.set(true);
                        }
                    });
                } else {
                    open.set(false);
                }
            },
        );
        let content = cx.alloc(content);
        let view = show(move || open.get(), move |inner| content(inner.reparent(), anchor)).into_view();
        let elements = crate::view::mount_item(view, cx, cursor.parent, cursor.before, cursor.item);
        cursor.out.extend(elements);
    })
}

/// `root` with a tooltip that appears above it after the hover delay.
pub(crate) fn with_tooltip<'a>(root: Div<'a>, tip: Text<'a>) -> Div<'a> {
    root.child(hover_overlay(move |_, anchor| portal(column().pointer_events_none().anchored(anchor, Placement::Top, 6.0).child(Tooltip::new(tip.clone()))).into_view()))
}

/// `.tooltip(text)` on elements.
pub trait TooltipExt<'a> {
    fn tooltip(self, text: impl Into<Text<'a>>) -> Self;
}

impl<'a> TooltipExt<'a> for Div<'a> {
    fn tooltip(self, text: impl Into<Text<'a>>) -> Self {
        with_tooltip(self, text.into())
    }
}

/// A card that appears below its trigger on hover, as GPUI-Kit's
/// `HoverCard`.
pub struct HoverCard<'a> {
    trigger: View<'a>,
    content: Box<dyn for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a>,
    placement: Placement,
    style: StyleRefinement,
}

styled_component!(HoverCard<'_>);

impl<'a> HoverCard<'a> {
    pub fn new(trigger: impl IntoView<'a>, content: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Self {
        Self { trigger: trigger.into_view(), content: Box::new(content), placement: Placement::BottomStart, style: StyleRefinement::default() }
    }

    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }
}

impl<'a> IntoView<'a> for HoverCard<'a> {
    fn into_view(self) -> View<'a> {
        let HoverCard { trigger, content, placement, style } = self;
        column()
            .child(trigger)
            .child(hover_overlay(move |inner, anchor| {
                portal(column().look(&crate::recipe::ambient_look::<crate::looks::Surface>(&crate::looks::SurfaceKind::HoverCard)).p_4().w_64().anchored(anchor, placement, 6.0).refine_style(&style).child(content(inner))).into_view()
            }))
            .into_view()
    }
}
