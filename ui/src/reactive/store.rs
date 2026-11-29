//! Stores with Solid 2.0's draft-first setters.
//!
//! A store holds one value that is edited in place through a draft:
//! `todos.update(|draft| draft.push(todo))`. Edits queue in order and apply
//! to the value itself at the next flush — no copy of the state is made —
//! and [`Store::select`] derives a memo from part of the state, so a reader
//! re-runs only when the part it selected changes.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::{Cx, Equals, Kind, Memo, Node, NodeId, Scope, State, rt};
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::RefCell;

type Edit<'a, T> = Box<dyn FnOnce(&mut T) + 'a>;

/// A store, made with [`Scope::store`] and handed out as `&'a Store<'a, T>`.
///
/// Take it in a function as `&'a Store<'_, T>`: the store's own lifetime
/// stays separate from the borrow, so a child scope can pass it on. (The
/// two cannot be merged: queued edits must outlive the store itself, not
/// only the borrow, so the store is invariant in its lifetime.)
pub struct Store<'a, T> {
    id: NodeId,
    value: RefCell<T>,
    edits: RefCell<Vec<Edit<'a, T>>>,
}

impl<'a, 'p> Scope<'a, 'p> {
    /// A store with the given initial state.
    pub fn store<T: 'a>(self, initial: T) -> &'a Store<'a, T> {
        let id = rt(|rt| rt.create(Kind::Signal, State::Clean, Some(self.id), None));
        self.make_node(id, Store { id, value: RefCell::new(initial), edits: RefCell::new(Vec::new()) })
    }
}

impl<'a, T> Store<'a, T> {
    /// Read the state, subscribing the current computation to every change.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        rt(|rt| rt.read(self.id));
        self.with_untracked(f)
    }

    /// Read the state without subscribing.
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let _reading = super::Reading::new();
        f(&self.value.borrow())
    }

    /// Edit the state in place. Edits apply in order at the next flush, each
    /// to the result of the one before.
    pub fn update(&self, f: impl FnOnce(&mut T) + 'a) {
        let first = {
            let mut edits = self.edits.borrow_mut();
            edits.push(Box::new(f));
            edits.len() == 1
        };
        rt(|rt| rt.queue_write(self.id, first));
    }

    /// Replace the state.
    pub fn set(&self, value: T)
    where
        T: 'a,
    {
        self.update(move |state| *state = value);
    }

    /// A memo of part of the state, in `cx`: readers re-run only when it
    /// changes.
    pub fn select<'b, R: PartialEq + 'b>(&'b self, cx: Cx<'b>, f: impl Fn(&T) -> R + 'b) -> &'b Memo<R> {
        cx.memo_with(move |_: Option<&R>| self.with(&f), Equals::partial_eq())
    }
}

impl<T: Clone> Store<'_, T> {
    /// A copy of the state. Tracked, like any read.
    pub fn get(&self) -> T {
        self.with(T::clone)
    }

    /// A plain copy that does not subscribe.
    pub fn snapshot(&self) -> T {
        self.with_untracked(T::clone)
    }
}

impl<T> Node for Store<'_, T> {
    fn commit(&self) -> bool {
        let edits = core::mem::take(&mut *self.edits.borrow_mut());
        if edits.is_empty() {
            return false;
        }
        match self.value.try_borrow_mut() {
            Ok(mut value) => {
                for edit in edits {
                    edit(&mut value);
                }
                true
            }
            // Unreachable: a flush waits for open reads.
            Err(_) => {
                *self.edits.borrow_mut() = edits;
                false
            }
        }
    }
}
