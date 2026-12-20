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
use super::{Ctx, Text, Ui};
use crate::keymap::Action;
use crate::name::NameId;
use core::cell::RefCell;

/// An action that names itself: a button, a command or a menu item made
/// from it ([`Button::of`](super::components::Button::of),
/// [`Command::of`](super::components::Command::of)) takes these words.
pub trait NamedAction: Action {
    /// The words it is shown by, as a button's label or a command's name.
    fn label(&self) -> Text;
}

crate::local::window_local! {
    /// The rules actions are available by, each from a scope that lives.
    static AVAILABLE: RefCell<Vec<(NameId, super::Derived<'static, bool>)>> = RefCell::new(Vec::new());
}

impl<'b> Ui<'b> {
    /// While this scope lives, `action` is available only while `rule`
    /// holds (a Save while there are changes): a key does not run it,
    /// and buttons, commands and menu items made from it are disabled.
    /// Several rules for one action must all hold.
    pub fn enable(&mut self, action: impl Action, rule: impl Fn(&Ctx<'b>) -> bool + 'b) {
        let name = crate::name::intern(&action);
        let cell: super::Derived<'static, bool> = unsafe { super::erase(self.derive(rule)) };
        AVAILABLE.with(|a| a.borrow_mut().push((name, cell)));
        crate::rx::env::changed(crate::rx::env::Env::App);
        // Out of the list as the scope ends, before its cell is freed.
        self.on_cleanup(move |_| {
            AVAILABLE.with(|a| a.borrow_mut().retain(|(_, c)| *c != cell));
            crate::rx::env::changed(crate::rx::env::Env::App);
        });
    }
}

/// Whether the action named `name` is available: every rule given for it
/// holds (none given: it is). In a rule, follows them.
pub(crate) fn enabled(cx: &Ctx<'_>, name: NameId) -> bool {
    crate::rx::env::track(cx, crate::rx::env::Env::App);
    let cells: Vec<_> = AVAILABLE.with(|a| a.borrow().iter().filter(|(n, _)| *n == name).map(|(_, c)| *c).collect());
    // SAFETY: a cell is in the list only while its scope lives (`enable`).
    cells.iter().all(|cell| cx[cell.within()])
}

/// [`enabled`], from outside a rule (a key press).
pub(crate) fn enabled_now(name: NameId) -> bool {
    super::root::with_root(|cx| enabled(cx, name)).unwrap_or(true)
}
