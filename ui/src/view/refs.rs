//! Handles to mounted elements.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::graph::{self, El};
use crate::paint::Bounds;

/// A mounted element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElementRef(pub(crate) El);

impl ElementRef {
    /// Where the element is drawn. Reactive: it updates after each layout.
    pub fn bounds(&self) -> Bounds {
        graph::with(|graph| graph.bounds(self.0)).flatten().unwrap_or_default()
    }

    /// Where the point `(x, y)` of the element's own frame (its box's
    /// top-left at the origin, before transforms) shows in the window:
    /// through its transforms and the scrolls and rotations around it, as
    /// it is painted and hit. `None` before it is laid out. Not reactive:
    /// it reads the current layout.
    pub fn to_window(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        graph::with(|graph| graph.window_map(self.0)).flatten().map(|m| m.apply(x, y))
    }

    /// The point of the element's own frame that shows at window point
    /// `(x, y)`: `to_window`'s inverse, for dragging or resizing a rotated
    /// element by the pointer.
    pub fn from_window(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        graph::with(|graph| graph.window_map(self.0)).flatten().map(|m| m.inverse().apply(x, y))
    }

    /// Give the element focus.
    pub fn focus(&self) {
        crate::events::focus(Some(self.0));
    }

    /// Focus the first focusable element in it (itself, if it takes
    /// focus): a row whose control should take focus.
    pub fn focus_within(&self) {
        let target = graph::with(|graph| graph.entry_focus(self.0)).flatten();
        if let Some(target) = target { crate::events::focus(Some(target)); }
    }

    /// Move focus from the focused element inside this one to the next
    /// (or previous) focusable element in it, in reading order, wrapping
    /// at the ends: roving focus, as a toolbar's arrow keys move it.
    /// Whether focus moved.
    pub fn focus_step(&self, forward: bool) -> bool {
        let target = graph::with(|graph| graph.roving_next(self.0, forward)).flatten();
        if let Some(target) = target { crate::events::focus(Some(target)); }
        target.is_some()
    }

    /// The elements inside it that take focus (or would, but for being
    /// disabled), in reading order, each with whether it takes focus now;
    /// and which of them focus is in: a toolbar's stops, as its arrow keys
    /// move among them.
    pub fn focus_stops(&self) -> (Vec<(ElementRef, bool)>, Option<usize>) {
        graph::with(|graph| {
            let (items, here) = graph.roving_items(self.0);
            (items.into_iter().map(|(el, usable)| (ElementRef(el), usable)).collect(), here)
        }).unwrap_or_default()
    }

    /// Whether the element has focus. Reactive where the element keeps a
    /// state signal (the old API's); else read from the window as it is.
    pub fn is_focused(&self) -> bool {
        graph::with(|graph| graph.focus.focused == Some(self.0)).unwrap_or(false)
    }

    /// Whether the pointer is over the element. Reactive.
    pub fn is_hovered(&self) -> bool {
        graph::with(|graph| graph.state_word(self.0)).is_some_and(|state| state & u64::from(graph::HOVER) != 0)
    }
}
