//! What the rows of one template hold once (FAMILIES_UI.md §4.1, stage R):
//! a site's base style, its condition styles and the style its rule
//! computes are the same in row after row, so each is kept once and every
//! row's element of that site shares it, as an element's resolved style
//! is (`graph::scene::Resolved`). A row then costs its key's own values
//! (its words, its cells) and the rules that read them, not a copy of
//! the template's styles.
//!
//! Shared by value: the values lately made are kept, most recent first,
//! and a new one equal to a kept one is that one. A list builds its rows
//! one after another, so a row's sites find the previous row's values
//! near the front.

use crate::alloc_prelude::*;
use crate::style::StyleRefinement;
use alloc::rc::Rc;
use core::cell::RefCell;

/// Values kept to share, at most: more than a row's styled sites.
const KEPT: usize = 48;

crate::local::ui_local! {
    static STYLES: RefCell<Vec<Rc<StyleRefinement>>> = RefCell::new(Vec::new());
    static CONDITIONS: RefCell<Vec<Rc<[StyleRefinement]>>> = RefCell::new(Vec::new());
    /// No conditions: one list for every site without any.
    static NONE: Rc<[StyleRefinement]> = Rc::from(Vec::new());
}

/// The one of `kept` equal to `value`, moved to the front; else `value`,
/// made shared and put in front.
fn share<T: ?Sized + PartialEq, V>(kept: &mut Vec<Rc<T>>, value: V, same: impl Fn(&T, &V) -> bool, make: impl FnOnce(V) -> Rc<T>) -> Rc<T> {
    if let Some(i) = kept.iter().position(|t| same(t, &value)) {
        let found = kept[i].clone();
        if i > 0 { kept[..=i].rotate_right(1); }
        return found;
    }
    let made = make(value);
    if kept.len() == KEPT { kept.pop(); }
    kept.insert(0, made.clone());
    made
}

/// `style`, shared with an equal one a site lately made.
pub(crate) fn style(style: StyleRefinement) -> Rc<StyleRefinement> {
    STYLES.with(|kept| share(&mut kept.borrow_mut(), style, |a, b| a == b, Rc::new))
}

/// A site's condition styles, shared with an equal list lately made.
pub(crate) fn conditions(conditions: Vec<StyleRefinement>) -> Rc<[StyleRefinement]> {
    if conditions.is_empty() { return NONE.with(Rc::clone); }
    CONDITIONS.with(|kept| share(&mut kept.borrow_mut(), conditions, |a, b| *a == **b, Rc::from))
}
