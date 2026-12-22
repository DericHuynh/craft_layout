//! Moving focus by program and by the keys that jump: between the page's
//! landmarks (F6, Shift+F6, Alt+F6 to the main one, as React Aria's
//! landmark manager), and inside a focus group as React Aria's focus
//! manager does (next, previous, first, last; wrapping, Tab stops only,
//! a filter).
//!
//! A landmark ([`Role::is_landmark`](crate::a11y::Role::is_landmark)) that
//! focus moves to gets it back on the element last focused in it, while
//! that is still there and takes focus; else the landmark itself takes
//! focus (not a Tab stop, and not by the pointer), and Tab goes on from it
//! into its content. Landmarks hidden behind an open modal are skipped.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::graph::{self, El, Graph};
use crate::view::ElementRef;

/// The interaction in use when a focus scope closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Modality {
    /// A key press, such as Tab or an arrow key.
    Keyboard,
    /// A mouse press or touch.
    Pointer,
    /// Focus or activation from the host or assistive technology.
    /// Also the initial state before any interaction.
    #[default]
    Virtual,
}

/// The focus a closing scope would return to and the current interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestoreContext {
    /// Where [`Restore::Default`] would send focus, if a target is available.
    pub default_target: Option<crate::view::ElementRef>,
    /// The interaction in use when the scope closes.
    pub modality: Modality,
}

/// The focus destination chosen by a scope's restoration callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restore {
    /// Follow the scope's normal restoration behavior.
    Default,
    /// Use this focusable node if it is still available, otherwise use the default.
    Target(crate::view::ElementRef),
    /// Leave focus outside the closed scope without choosing a destination.
    Skip,
}

pub(crate) type RestoreCallback = alloc::rc::Rc<dyn Fn(RestoreContext) -> Restore>;

pub(crate) struct Return {
    pub(crate) target: Option<El>,
    pub(crate) visible: bool,
    pub(crate) fallback_scope: Option<El>,
    pub(crate) callback: Option<RestoreCallback>,
}

impl Return {
    pub(crate) fn to(target: El, visible: bool) -> Self {
        Self { target: Some(target), visible, fallback_scope: None, callback: None }
    }

    pub(crate) fn apply(self) {
        let Some(callback) = self.callback else {
            crate::events::focus_with(self.target, self.visible);
            return;
        };
        let Some((default, modality)) = graph::with(|g| {
            if g.focus.focused.is_some_and(|el| g.focus_exposed(el)) { return None; }
            let default = self.target.filter(|&el| g.can_restore_focus_to(el)).or_else(|| {
                let scope = self.fallback_scope.filter(|&el| g.focus_exposed(el))?;
                g.first_focusable(scope).filter(|&el| g.can_restore_focus_to(el))
            });
            Some((default, g.focus.modality))
        }).flatten() else { return };
        let choice = callback(RestoreContext { default_target: default.map(crate::view::ElementRef), modality });
        let target = match choice {
            Restore::Default => default,
            Restore::Target(crate::view::ElementRef(el)) => {
                graph::with(|g| g.can_restore_focus_to(el)).unwrap_or(false).then_some(el).or(default)
            }
            Restore::Skip => None,
        };
        crate::events::focus_with(target, modality != Modality::Pointer && target.is_some());
    }
}

/// Moves focus to the next landmark (`forward`) or the previous one, from
/// the one focus is in (or from where focus is, outside any), wrapping
/// at the ends: what F6 and Shift+F6 do, for an app's own command.
/// Whether there was one to move to.
pub fn landmark(forward: bool) -> bool {
    step_landmark(None, forward)
}

/// Moves between landmarks inside `scope` in reading order, wrapping
/// at its ends. Focus outside the scope starts at the first or last one.
pub fn landmark_within(scope: ElementRef, forward: bool) -> bool {
    step_landmark(Some(scope.0), forward)
}

fn step_landmark(scope: Option<El>, forward: bool) -> bool {
    let to = graph::with(|graph| {
        let landmarks = scoped_landmarks(graph, scope);
        if landmarks.is_empty() { return None; }
        let focused = graph.focus.focused.filter(|&el| scope.is_none_or(|scope| graph.scope_contains(scope, el)));
        let path = focused.map(|el| graph.path(el)).unwrap_or_default();
        // The innermost landmark focus is in.
        let here = path.iter().find_map(|el| landmarks.iter().position(|l| l == el));
        let n = landmarks.len();
        let i = match here {
            Some(i) => if forward { (i + 1) % n } else { (i + n - 1) % n },
            None => {
                // Outside every landmark: the first after focus (the last
                // before it), in reading order; with nothing focused, the
                // first (the last).
                let order = focused.map(|f| graph.exposed_in_order(graph.top_modal().unwrap_or(graph.body), |el, _| el == f || landmarks.contains(&el))).unwrap_or_default();
                let at = order.iter().position(|&el| Some(el) == focused);
                match at {
                    Some(at) => {
                        let after = order[at + 1..].iter().filter(|el| landmarks.contains(el)).count();
                        let before = n - after;
                        if forward { before % n } else { (before + n - 1) % n }
                    }
                    None => if forward { 0 } else { n - 1 },
                }
            }
        };
        Some(entry(graph, landmarks[i]))
    }).flatten();
    focus_landmark(to)
}

/// Moves focus to the main landmark (`Role::Main`): Alt+F6. Whether
/// there is one.
pub fn main_landmark() -> bool {
    focus_main_landmark(None)
}

/// Moves to the first main landmark inside `scope`, if it has one.
pub fn main_landmark_within(scope: ElementRef) -> bool {
    focus_main_landmark(Some(scope.0))
}

fn scoped_landmarks(graph: &Graph<'_>, scope: Option<El>) -> alloc::vec::Vec<El> {
    let mut landmarks = graph.landmarks();
    if let Some(scope) = scope { landmarks.retain(|&el| graph.scope_contains(scope, el)); }
    landmarks
}

fn focus_main_landmark(scope: Option<El>) -> bool {
    let to = graph::with(|graph| {
        let main = scoped_landmarks(graph, scope).into_iter().find(|&el| graph.data(el).and_then(|d| d.extra()).and_then(|x| x.semantics.as_deref()).is_some_and(|s| s.role == Some(crate::a11y::Role::Main)))?;
        Some(entry(graph, main))
    }).flatten();
    focus_landmark(to)
}

/// Where focus goes in `landmark`: the element last focused in it, while
/// it is there and takes focus; else the landmark.
fn entry(graph: &Graph<'_>, landmark: El) -> El {
    graph.focus.landmark_last.iter().find(|&&(l, _)| l == landmark).map(|&(_, last)| last)
        .filter(|&last| graph.data(last).is_some_and(Graph::takes_focus) && graph.path(last).contains(&landmark))
        .unwrap_or(landmark)
}

fn focus_landmark(to: Option<El>) -> bool {
    let Some(to) = to else { return false };
    crate::events::focus(Some(to));
    crate::app::settle();
    true
}

/// How a focus manager moves ([`next`], [`previous`], [`first`], [`last`]).
#[derive(Clone, Copy, Default)]
pub struct Move<'a> {
    /// From the last element on to the first (or back), rather than stay.
    pub wrap: bool,
    /// Only to Tab stops, past elements that take focus but are left out
    /// of Tab's order.
    pub tabbable: bool,
    /// Only to elements this accepts, by their id (`Id::new(Ids::Two)`).
    pub accept: Option<&'a dyn Fn(Option<crate::name::Id>) -> bool>,
}

/// Focuses the element after the focused one in its focus group (the
/// nearest element around it made one with `Element::focus_group`, else
/// the open modal, else the window), in reading order. Whether focus
/// moved.
pub fn next(how: Move<'_>) -> bool { step(how, true, false) }

/// Focuses the element before the focused one in its focus group.
pub fn previous(how: Move<'_>) -> bool { step(how, false, false) }

/// Focuses the first element of the focus group focus is in.
pub fn first(how: Move<'_>) -> bool { step(how, true, true) }

/// Focuses the last element of the focus group focus is in.
pub fn last(how: Move<'_>) -> bool { step(how, false, true) }

fn step(how: Move<'_>, forward: bool, from_end: bool) -> bool {
    // The group, outside the graph's borrow (its handlers say).
    let path = graph::with(|graph| graph.focus.focused.map(|el| graph.path(el))).flatten().unwrap_or_default();
    let group = path.iter().copied().skip(1).find(|&el| crate::events::is_focus_group(el));
    let to = graph::with(|graph| {
        let focused = graph.focus.focused;
        let group = group.or_else(|| graph.top_modal()).unwrap_or(graph.body);
        let items = graph.exposed_in_order(group, |el, data| {
            el != group && Graph::takes_focus(data) && (!how.tabbable || !data.skip_tab) && how.accept.is_none_or(|accept| accept(data.id()))
        });
        if items.is_empty() { return None; }
        if from_end { return Some(if forward { items[0] } else { items[items.len() - 1] }); }
        // Where focus is among them: on one, or between two (an element
        // that does not count).
        let order = graph.exposed_in_order(group, |el, _| Some(el) == focused || items.contains(&el));
        let at = order.iter().position(|&el| Some(el) == focused);
        let before = at.map_or(0, |at| order[..at].len());
        let on = focused.is_some_and(|f| items.contains(&f));
        let n = items.len();
        let next = if forward {
            let i = if on { before + 1 } else { before };
            if i < n { Some(i) } else if how.wrap { Some(0) } else { None }
        } else if before > 0 { Some(before - 1) } else if how.wrap { Some(n - 1) } else { None };
        next.map(|i| items[i])
    }).flatten();
    let Some(to) = to else { return false };
    crate::events::focus(Some(to));
    crate::app::settle();
    true
}
