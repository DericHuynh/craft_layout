//! Isolated, explicitly selected inputs. A snapshot holds owned values,
//! never a graph reference. Validate the complete read set before the
//! first write so a concurrent edit cannot produce a partial commit.
use super::{Receipt, Unified};
use crate::work::{Pending, PendingGuard, Stage};
use crate::{Brand, Cancellation, Cx, Id, Input, Local, Under};
use alloc::{boxed::Box, collections::BTreeMap, rc::Rc};
use core::{
    any::Any,
    cell::{Cell, Ref, RefCell},
    convert::Infallible,
    future::Future,
};

/// A competing edit, or the error returned by the transaction body.
#[derive(Debug, PartialEq, Eq)]
pub enum SnapshotError<E> {
    /// An input it read was changed meanwhile. Nothing was written.
    Conflict,
    /// The body returned this error. Nothing was written.
    Aborted(E),
}

// Type erasure applies only to the owned data, never to branded handles.
struct Value<T> {
    original: T,
    edited: Option<T>,
}

struct Entry<T, H: Brand> {
    input: Input<T, H>,
    value: RefCell<Value<T>>,
}

trait Slot<B: Brand> {
    fn value(&self) -> &dyn Any;
    fn current(&self, cx: &Cx<Local, B>) -> bool;
    fn publish(&self, cx: &mut Cx<Local, B>);
}

impl<T: PartialEq + 'static, B: Brand, H: Under<B>> Slot<B> for Entry<T, H> {
    fn value(&self) -> &dyn Any {
        &self.value
    }
    fn current(&self, cx: &Cx<Local, B>) -> bool {
        // (One that ended has changed too.)
        cx.is_alive(self.input)
            && self
                .value
                .try_borrow_mut()
                .is_ok_and(|v| cx[self.input] == v.original)
    }
    fn publish(&self, cx: &mut Cx<Local, B>) {
        let next = self.value.borrow_mut().edited.take();
        if let Some(next) = next {
            cx.set(self.input, next);
        }
    }
}

type Slots<'a, B> = BTreeMap<Id, Box<dyn Slot<B> + 'a>>;

/// Select every input that participates in validation before starting work.
pub struct Snapshot<'c, 'a, B: Brand> {
    cx: &'c mut Cx<Local, B>,
    slots: Slots<'a, B>,
}

impl<'c, B: Brand> Unified<'c, B> {
    /// Snapshot an input once. Chain `and` for additional inputs. The
    /// resulting transaction sees its own changes across any number of awaits.
    pub fn snapshot<'a, T: Clone + PartialEq + 'static, H: Under<B> + 'a>(
        self,
        input: Input<T, H>,
    ) -> Snapshot<'c, 'a, B>
    where
        B: 'a,
        Cx<Local, B>: Stage<'a, B>,
    {
        Snapshot {
            cx: self.0,
            slots: BTreeMap::new(),
        }
        .and(input)
    }
}

/// Private input values for one asynchronous transaction.
pub struct Draft<'a, B: Brand> {
    slots: Rc<Pending<Slots<'a, B>>>,
    root: u64,
}

impl<B: Brand> Draft<'_, B> {
    /// Tells work outside the transaction that it was cancelled.
    pub fn cancellation(&self) -> Cancellation {
        self.slots.cancellation()
    }

    fn value<T: 'static, H: Under<B>>(&self, input: Input<T, H>) -> &RefCell<Value<T>> {
        B::check(H::restamp(input.stamp), self.root);
        self.slots
            .value
            .get(&input.id)
            .expect("input not selected for this snapshot")
            .value()
            .downcast_ref()
            .expect("input type mismatch")
    }

    /// Drop the guard before editing this input. Other inputs can still
    /// be changed. Accessing an unselected input is a programming error.
    pub fn borrow<T: 'static, H: Under<B>>(&self, input: Input<T, H>) -> Ref<'_, T> {
        Ref::map(self.value(input).borrow(), |v| {
            v.edited.as_ref().unwrap_or(&v.original)
        })
    }

    /// `input`'s value in the draft.
    pub fn get<T: Copy + 'static, H: Under<B>>(&self, input: Input<T, H>) -> T {
        *self.borrow(input)
    }

    /// Writes `value` to the draft of `input`.
    pub fn set<T: 'static, H: Under<B>>(&self, input: Input<T, H>, value: T) {
        self.value(input).borrow_mut().edited = Some(value);
    }

    /// Applies immediately to the private copy. Only the first in-place
    /// update needs a copy of the original for later validation.
    pub fn update<T: Clone + 'static, H: Under<B>>(
        &self,
        input: Input<T, H>,
        f: impl FnOnce(&mut T),
    ) {
        let mut value = self.value(input).borrow_mut();
        let Value { original, edited } = &mut *value;
        f(edited.get_or_insert_with(|| original.clone()));
    }
}

#[doc(hidden)]
pub trait Decision {
    type Value;
    type Error;
    fn decide(self) -> Result<Self::Value, Self::Error>;
}
impl Decision for () {
    type Value = ();
    type Error = Infallible;
    fn decide(self) -> Result<(), Infallible> {
        Ok(())
    }
}
impl<T, E> Decision for Result<T, E> {
    type Value = T;
    type Error = E;
    fn decide(self) -> Self {
        self
    }
}

impl<'c, 'a, B: Brand + 'a> Snapshot<'c, 'a, B>
where
    Cx<Local, B>: Stage<'a, B>,
{
    /// Selects `input` too.
    pub fn and<T: Clone + PartialEq + 'static, H: Under<B> + 'a>(
        mut self,
        input: Input<T, H>,
    ) -> Self {
        let id = input.of(self.cx);
        self.slots.entry(id).or_insert_with(|| {
            Box::new(Entry {
                input,
                value: RefCell::new(Value {
                    original: self.cx[input].clone(),
                    edited: None,
                }),
            })
        });
        self
    }

    /// On success all inputs must still equal their original values.
    /// Cancellation discards the draft and leaves the receipt empty.
    pub fn transaction<R: Decision, F: Future<Output = R> + 'a>(
        self,
        run: impl FnOnce(Draft<'a, B>) -> F,
    ) -> Receipt<B, R::Value, SnapshotError<R::Error>>
    where
        R::Value: 'a,
        R::Error: 'a,
    {
        let (guard, slots) = PendingGuard::new(self.slots, |_| {});
        let draft = Draft {
            slots,
            root: self.cx.root_id(),
        };
        let result = Rc::new(Cell::new(None));
        let out = result.clone();
        let action = self.cx.stage_action(
            move |_| run(draft),
            move |cx, r| {
                let slots = guard.finish();
                let answer = match r.decide() {
                    Err(e) => Err(SnapshotError::Aborted(e)),
                    Ok(_) if !slots.value.values().all(|s| s.current(cx)) => {
                        Err(SnapshotError::Conflict)
                    }
                    Ok(value) => {
                        for s in slots.value.values() {
                            s.publish(cx);
                        }
                        Ok(value)
                    }
                };
                out.set(Some(answer));
            },
        );
        Receipt { action, result }
    }
}
