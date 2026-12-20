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

    /// Run the default action of the nearest element from this one up
    /// that has one (`.on(Submit, ..)`): a form's submit, from its submit
    /// button.
    pub fn submit(&self) {
        crate::events::submit_at(self.0);
    }

    /// Reveal the nearest edge of this element in each enclosing scroll
    /// container without moving keyboard focus.
    pub fn scroll_into_view(&self) {
        graph::with(|g| {
            if g.bounds(self.0).is_some() { g.scroll_into_view(self.0); }
        });
    }

    /// Give the element focus.
    pub fn focus(&self) {
        crate::events::focus(Some(self.0));
    }

    /// Whether this element is visible and in the active focus scope.
    pub(crate) fn exposed_to_focus(&self) -> bool {
        graph::with(|g| g.focus_exposed(self.0) && g.containing_scope().is_none_or(|scope| g.scope_contains(scope, self.0))).unwrap_or(false)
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

    /// The focused element, when it is inside this one (not this one): a
    /// control in a grid's row.
    pub fn focused_inside(&self) -> Option<ElementRef> {
        graph::with(|graph| {
            let at = graph.focus.focused?;
            (at != self.0 && graph.contains(self.0, at)).then_some(ElementRef(at))
        }).flatten()
    }

    /// Focus the Tab stop just before this element (`forward` false), or
    /// the first after everything in it: Tab leaving a composite from a
    /// control inside it. Whether there was one.
    pub fn tab_past(&self, forward: bool) -> bool {
        let target = graph::with(|graph| {
            let (order, _) = graph.tab_order_from(None, false);
            let at = order.iter().position(|&el| el == self.0)?;
            // On round the order, as Tab wraps.
            let outside = |el: &El| !graph.contains(self.0, *el);
            if forward { order[at + 1..].iter().chain(&order[..at]).copied().find(outside) } else { order[..at].iter().rev().chain(order[at + 1..].iter().rev()).copied().find(outside) }
        }).flatten();
        if let Some(target) = target { crate::events::focus(Some(target)); }
        target.is_some()
    }

    /// Whether `other` is this element or inside it.
    pub fn contains(&self, other: ElementRef) -> bool {
        graph::with(|graph| graph.contains(self.0, other.0)).unwrap_or(false)
    }

    /// Its role, as declared (`Element::role`).
    pub fn role(&self) -> Option<crate::a11y::Role> {
        graph::with(|graph| graph.data(self.0).and_then(|data| data.extra()).and_then(|extra| extra.semantics.as_deref()).and_then(|s| s.role)).flatten()
    }

    /// Whether it takes typed text and the keys that move a caret (a text
    /// field, a combobox's field): a grid leaves such keys to it.
    pub fn edits_text(&self) -> bool {
        use crate::a11y::Role;
        matches!(self.role(), Some(Role::TextInput | Role::Combobox | Role::SpinButton))
    }

    /// The item inside it that is its composite's active descendant
    /// (`State::ActiveDescendant`): a tree's focused row, a table's
    /// focused cell, while focus stays on the composite.
    pub fn active_item(&self) -> Option<ElementRef> {
        graph::with(|graph| {
            let mut stack = alloc::vec![self.0];
            let mut found = None;
            while let Some(at) = stack.pop() {
                let Some(data) = graph.data(at) else { continue };
                if at != self.0 && data.state & graph::ACTIVE_DESCENDANT != 0 { found = Some(ElementRef(at)); }
                stack.extend(graph.children(at));
            }
            found
        }).flatten()
    }

    /// The nearest element around the focused one (or it), inside this
    /// one, whose role is `role`: the row focus is in.
    pub fn focused_in_role(&self, role: crate::a11y::Role) -> Option<ElementRef> {
        graph::with(|graph| {
            let at = graph.focus.focused?;
            graph.path(at).into_iter().take_while(|&el| el != self.0).find(|&el| {
                graph.data(el).and_then(|data| data.extra()).and_then(|extra| extra.semantics.as_deref()).and_then(|s| s.role) == Some(role)
            }).map(ElementRef)
        }).flatten()
    }

    /// Whether the element has focus. Reactive where the element keeps a
    /// state signal (the old API's); else read from the window as it is.
    pub fn is_focused(&self) -> bool {
        graph::with(|graph| graph.focus.focused == Some(self.0)).unwrap_or(false)
    }

    /// Whether the pointer is over the element. Reactive.
    pub fn is_hovered(&self) -> bool {
        graph::with(|graph| graph.data(self.0).is_some_and(|node| node.state & graph::HOVER != 0)).unwrap_or(false)
    }
}
