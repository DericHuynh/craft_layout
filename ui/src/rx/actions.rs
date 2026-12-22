//! When an action is available, and what it is called: one declaration
//! that every way in follows (a key, a button, a menu item, a palette
//! command).
//!
//! ```ignore
//! impl NamedAction for Act {
//!     fn label(&self) -> Text { match self { Act::NewIssue => Msg::NewIssue.into(), .. } }
//! }
//! cx.enable(Act::Save, move |cx| cx[dirty]);
//! Button::of(Act::Save)                 // "Save", disabled while clean
//! Command::of(Act::Save)                // the same, with its key shown
//! ```

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::{Ctx, HandlerId, Text, Ui, access::Decision};
use crate::keymap::Action;
use crate::name::NameId;
use core::cell::RefCell;
use alloc::collections::BTreeMap;

/// An action that names itself: a button, a command or a menu item made
/// from it ([`Button::of`](super::components::Button::of),
/// [`Command::of`](super::components::Command::of)) takes these words.
pub trait NamedAction: Action {
    /// The words it is shown by, as a button's label or a command's name.
    fn label(&self) -> Text;
    /// Optional decoration shared by buttons, menus and commands.
    fn icon(&self) -> Option<crate::components::IconName> { None }
}

#[derive(Default)]
struct Availability {
    rules: Vec<super::Derived<'static, bool>>,
    target: Target,
}

/// A queued command is bound to the live registration that requested it.
/// A retired registration must never fall through to an ordinary handler.
#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum Target {
    #[default]
    Ordinary,
    Authorized(HandlerId<()>),
    Retired,
}

crate::local::window_local! {
    static AVAILABLE: RefCell<BTreeMap<NameId, Availability>> = RefCell::new(BTreeMap::new());
}

/// A window action being declared in the current scope.
pub struct ActionBuilder<'a, 'b, A> {
    cx: &'a mut Ui<'b>,
    action: A,
}

/// A permission rule ready to be registered together with its handler.
#[must_use = "call run to register the action and its requirement"]
pub struct Authorized<'a, 'b, A, F> {
    builder: ActionBuilder<'a, 'b, A>,
    decide: F,
}

impl<'a, 'b, A: Action> ActionBuilder<'a, 'b, A> {
    /// Require a current allow for every invocation, including keyboard and
    /// programmatic dispatch. Ordinary `cx.enable` rules still apply.
    pub fn requires<D: Into<Decision>, F: Fn(&Ctx<'b>) -> D + 'b>(self, decide: F) -> Authorized<'a, 'b, A, F> {
        Authorized { builder: self, decide }
    }
}

impl<'b, A: Action, D: Into<Decision>, F: Fn(&Ctx<'b>) -> D + 'b> Authorized<'_, 'b, A, F> {
    /// Install the handler and return the original action for buttons,
    /// menus, commands and shortcuts. Once registered, this action stays
    /// disabled after disposal until another scope registers it.
    ///
    /// # Panics
    /// Panics if this window already has a live owner for the same action.
    pub fn run(self, run: impl Fn(&mut Ui<'b>) + 'b) -> A {
        let ActionBuilder { cx, action } = self.builder;
        let name = crate::keymap::action_name(&action);
        assert!(!matches!(target(name), Target::Authorized(_)), "duplicate authorized action {action:?}");
        let decide = self.decide;
        cx.enable(action.clone(), move |cx| decide(cx).into().allows());
        let id = cx.handler(move |cx, _: &()| {
            if enabled(cx, name) { run(cx); }
        });
        AVAILABLE.with(|map| map.borrow_mut().entry(name).or_default().target = Target::Authorized(id));
        cx.on_cleanup(move |_| {
            AVAILABLE.with(|map| map.borrow_mut().entry(name).or_default().target = Target::Retired);
        });
        action
    }
}

/// Declare a scope-owned authorized action. Give independently actionable
/// resources distinct names, e.g. `Publish(document_id)`. The service
/// receiving the request must still authorize it independently.
pub fn action<'a, 'b, A: Action>(cx: &'a mut Ui<'b>, action: A) -> ActionBuilder<'a, 'b, A> {
    ActionBuilder { cx, action }
}

impl<'b> Ui<'b> {
    /// While this scope lives, `action` is available only while `rule`
    /// holds. Several rules for one action must all hold.
    pub fn enable(&mut self, action: impl Action, rule: impl Fn(&Ctx<'b>) -> bool + 'b) {
        let name = crate::name::intern(&action);
        // SAFETY: the cleanup removes the handle before this scope frees its cells.
        let cell: super::Derived<'static, bool> = unsafe { super::erase(self.derive(rule)) };
        AVAILABLE.with(|map| map.borrow_mut().entry(name).or_default().rules.push(cell));
        super::env::changed(super::env::Env::App);
        self.on_cleanup(move |_| {
            AVAILABLE.with(|map| {
                let mut map = map.borrow_mut();
                if let Some(entry) = map.get_mut(&name) {
                    entry.rules.retain(|c| *c != cell);
                    if entry.rules.is_empty() && entry.target == Target::Ordinary {
                        map.remove(&name);
                    } else if entry.rules.is_empty() {
                        entry.rules = Vec::new();
                    }
                }
            });
            super::env::changed(super::env::Env::App);
        });
    }
}

pub(crate) fn target(name: NameId) -> Target {
    AVAILABLE.with(|map| map.borrow().get(&name).map_or(Target::Ordinary, |entry| entry.target))
}

pub(super) fn clear() {
    AVAILABLE.with(|map| map.borrow_mut().clear());
}

/// Look up only this action's rules. A decision change invalidates the
/// consumers of its derived cell, without rechecking unrelated actions.
pub(crate) fn enabled(cx: &Ctx<'_>, name: NameId) -> bool {
    super::env::track(cx, super::env::Env::App);
    AVAILABLE.with(|map| map.borrow().get(&name).is_none_or(|entry| {
        entry.target != Target::Retired && entry.rules.iter().all(|cell| cx[cell.within()])
    }))
}

/// A declared action never falls through to a plain element handler.
/// Recheck inside the handler as well, in case its execution was deferred.
pub(crate) fn authorized_handler(name: NameId) -> Option<impl FnOnce() -> bool> {
    let target = target(name);
    if target == Target::Ordinary { return None; }
    Some(move || {
        if let Target::Authorized(id) = target && enabled_now(name) {
            super::element::call(id, &());
            return true;
        }
        false
    })
}

pub(crate) fn enabled_now(name: NameId) -> bool {
    super::root::with_root(|cx| enabled(cx, name))
        .unwrap_or_else(|| AVAILABLE.with(|map| !map.borrow().contains_key(&name)))
}
