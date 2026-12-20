//! Inheritance (`docs/history/STYLING.md` §5b): how anything a subtree can configure
//! (layout rules, themes, recipes, messages, icons) finds its starting value.
//! The same algebra everywhere: `Inherit<R>` is a terminal (`Terminal::Root`,
//! what the root holds, or a `Value`) or a lookup up the tree (`Lookup`) that
//! falls back to a terminal, so resolving always ends.
//!
//! Layout rules resolve over the element tree (`Graph::layout_rules`); the
//! design parts resolve over the view's scopes: each provider is a `Node`
//! that knows, when it is installed, its resolved value and the nearest
//! offering node and design scope above it, so a read takes the nearest
//! provider and nothing walks.
#[allow(unused_imports)]
use crate::alloc_prelude::*;

/// Rules that do not depend on where an element is: what was injected at
/// the root, or a value. Built-in and empty rules are values like any other
/// (`LayoutDefaults::CRAFT`, `LayoutDefaults::NONE`; `Theme::wireframe()`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Terminal<R> {
    /// What the root holds: for layout, craft's built-in rules unless the app
    /// injects others (`env::set(env::Layout, ..)`).
    Root,
    /// These rules.
    Value(R),
}

/// Which node up the tree an element inherits its rules from. Lookups match
/// elements and layout scopes (`env::provide(env::Layout, ..)`), never the window: reaching the top,
/// the `Inherit` fallback applies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lookup {
    /// The direct parent element, if it offers its rules (scopes are not
    /// parents).
    Parent,
    /// The nearest node that offers its rules: an element that offers them,
    /// or a layout scope (`env::provide(env::Layout, ..)`) (scopes always do). At a scope's edge the
    /// scope is nearest, so entering a scope replaces what was passed down.
    Offering,
    /// The nearest enclosing layout scope (`env::provide(env::Layout, ..)`), past every element edit.
    Scope,
}

/// How an element gets its starting rules: absolute, or a lookup up the
/// tree that falls back to an absolute source when it finds nothing. A
/// fallback is always a `Terminal`, so resolving always ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Inherit<R> {
    /// These rules, wherever the element is.
    From(Terminal<R>),
    /// The rules of the nearest node the lookup matches, else the terminal.
    Nearest(Lookup, Terminal<R>),
}

impl<R> Inherit<R> {
    /// The default: cascade from the nearest node that offers its rules
    /// (as CSS inherited properties do), the root's outside everything.
    pub const DEFAULT: Inherit<R> = Inherit::Nearest(Lookup::Offering, Terminal::Root);
}

impl<R> Default for Inherit<R> {
    fn default() -> Self { Self::DEFAULT }
}

/// A provider in the scope tree: its resolved value, and what the
/// providers below it find when they look up.
#[derive(Clone)]
pub(crate) struct Node<R: Clone> {
    /// What reads at or below it get.
    pub(crate) resolved: R,
    /// The mode the providers below use unless they set their own: modes
    /// pass down, as for layout.
    pub(crate) mode: Inherit<R>,
    /// Whether it offers its value to `Lookup::Parent` and `Lookup::Offering`.
    pub(crate) offers: bool,
    /// The nearest offering value at or above it.
    pub(crate) offering: Option<R>,
    /// The nearest design scope's value at or above it.
    pub(crate) scope: Option<R>,
}

impl<R: Clone> Node<R> {
    /// The provider installed under `above`: its mode (`None`: the one above
    /// it, else `Inherit::DEFAULT`) gives `own` its base and so its value
    /// (`own(base)`); it offers it unless `offers` is `Some(false)`, and is a
    /// design scope (what `Lookup::Scope` finds) or not.
    pub(crate) fn under(above: Option<&Node<R>>, mode: Option<Inherit<R>>, root: R, offers: Option<bool>, scope: bool, own: impl FnOnce(R) -> R) -> Node<R> {
        let mode = mode.or_else(|| above.map(|above| above.mode.clone())).unwrap_or(Inherit::DEFAULT);
        let offers = offers.unwrap_or(true);
        let terminal = |t: Terminal<R>, root: R| match t {
            Terminal::Root => root,
            Terminal::Value(value) => value,
        };
        let base = match mode.clone() {
            Inherit::From(t) => terminal(t, root),
            Inherit::Nearest(Lookup::Parent, or) => match above {
                Some(parent) if parent.offers => parent.resolved.clone(),
                _ => terminal(or, root),
            },
            Inherit::Nearest(Lookup::Offering, or) => match above.and_then(|above| above.offering.clone()) {
                Some(value) => value,
                None => terminal(or, root),
            },
            Inherit::Nearest(Lookup::Scope, or) => match above.and_then(|above| above.scope.clone()) {
                Some(value) => value,
                None => terminal(or, root),
            },
        };
        let resolved = own(base);
        let offering = if offers { Some(resolved.clone()) } else { above.and_then(|above| above.offering.clone()) };
        let scope_value = if scope { Some(resolved.clone()) } else { above.and_then(|above| above.scope.clone()) };
        Node { resolved, mode, offers, offering, scope: scope_value }
    }
}
