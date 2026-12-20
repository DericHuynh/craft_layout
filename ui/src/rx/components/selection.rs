//! Shared storage and behavior for collections with selectable keys.
use super::{Binding, Change, Ctx, IntoBinding, SelectionValue, Ui};
use crate::rx::collection::{Behavior, DisabledBehavior, Mode, Picked, SelectionLogic};
use alloc::{boxed::Box, vec::Vec};

/// A collection's selection policy, optional backing value and listener.
pub struct SelectionBinding<'b, K: 'static> {
    pub(super) value: Option<PlaceSelection<'b, K>>,
    pub(super) change: SelectionChange<'b, K>,
    pub(super) logic: SelectionLogic<K>,
}

impl<'b, K: Ord + Clone + 'static> SelectionBinding<'b, K> {
    /// Use the given mode until a model supplies its own.
    pub fn new(mode: Mode) -> Self {
        Self {
            value: None,
            change: None,
            logic: SelectionLogic::new(mode),
        }
    }

    /// A tree or table normally selects its focused row. When a separate
    /// selection is configured, only that model receives the listener.
    pub(super) fn cursor(&mut self, model: Binding<'b, Option<K>>) -> Binding<'b, Option<K>> {
        if self.coupled() {
            observe_selection(model, self.change.take())
        } else {
            model
        }
    }

    pub(super) fn coupled(&self) -> bool {
        self.value.is_none() && self.logic.mode != Mode::None
    }
}

/// Selection behavior common to lists, grids, trees and tables.
pub trait SelectionControl<'b>: Sized {
    /// The key of an item in the collection.
    type Key: Ord + Clone + 'static;

    /// Where the control stores selection configuration.
    fn selection_slot(&mut self) -> &mut SelectionBinding<'b, Self::Key>;

    /// Select one or many keys, as determined by the value type.
    fn selection<S: SelectionValue<Self::Key>>(mut self, value: impl IntoBinding<'b, S>) -> Self {
        let slot = self.selection_slot();
        slot.logic.mode = S::MODE;
        slot.value = Some(place_selection(value.into_binding()));
        self
    }

    /// How a press changes a multiple selection.
    fn behavior(mut self, behavior: Behavior) -> Self {
        self.selection_slot().logic.behavior = behavior;
        self
    }

    /// Whether a disabled item can receive focus.
    fn disabled_behavior(mut self, behavior: DisabledBehavior) -> Self {
        self.selection_slot().logic.disabled_behavior = behavior;
        self
    }

    /// Keep at least one item selected after a selection is made.
    fn disallow_empty(mut self) -> Self {
        self.selection_slot().logic.disallow_empty = true;
        self
    }
}

impl<'b, C: SelectionControl<'b>> super::ReportsChanges<'b> for C {
    type Change = Picked<C::Key>;

    fn change_slot(&mut self) -> &mut Option<Change<'b, Self::Change>> {
        &mut self.selection_slot().change
    }
}

pub(super) type ReadSelection<'b, K> = &'b dyn Fn(&Ctx<'b>) -> Picked<K>;
pub(super) type WriteSelection<'b, K> = &'b dyn Fn(&mut Ui<'b>, &Picked<K>);
pub(super) type SelectionChange<'b, K> = Option<Change<'b, Picked<K>>>;
pub(super) type PlaceSelection<'b, K> = Box<
    dyn FnOnce(
            &mut Ui<'b>,
            SelectionChange<'b, K>,
            &'b dyn Fn(&Ctx<'b>) -> Vec<K>,
        ) -> (ReadSelection<'b, K>, WriteSelection<'b, K>)
        + 'b,
>;

// Observe the actual storage, including cursor-driven selections. A focus
// move on a separately bound collection must never fire a selection event.
pub(super) fn observe_selection<'b, K: 'static, S: SelectionValue<K>>(
    value: Binding<'b, S>,
    change: SelectionChange<'b, K>,
) -> Binding<'b, S> {
    value.reporting(change, |f, cx, v| f(cx, &v.picked()))
}

/// Connects a collection's selection to the app's value in the collection's
/// own scope. `all` supplies the order and selectable keys for that widget.
fn place_selection<'b, K: 'static, S: SelectionValue<K>>(
    value: Binding<'b, S>,
) -> PlaceSelection<'b, K> {
    Box::new(move |cx, change, all| {
        let place = cx.place(observe_selection(value, change));
        let read: ReadSelection<'b, K> = cx.alloc(move |cx: &Ctx<'b>| cx[place].picked());
        let write: WriteSelection<'b, K> = cx.alloc(move |cx: &mut Ui<'b>, picked: &Picked<K>| {
            let value = S::from_picked(picked, &|| all(cx));
            if cx[place] != value {
                cx[place] = value;
            }
        });
        (read, write)
    })
}
