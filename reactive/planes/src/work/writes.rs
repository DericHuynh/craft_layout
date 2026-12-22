//! The first two writes share the journal allocation. Larger batches spill
//! to a vector. Each operation owns its captures until commit or discard.
use alloc::{boxed::Box, vec::Vec};
use core::{
    marker::PhantomData,
    mem::{ManuallyDrop, MaybeUninit, align_of, size_of},
};

pub(super) struct Writes<'a, C> {
    first: [Option<Write<'a, C>>; 2],
    rest: Vec<Write<'a, C>>,
}

impl<'a, C> Writes<'a, C> {
    pub(super) fn new() -> Self {
        Self {
            first: [None, None],
            rest: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, f: impl FnOnce(&mut C) + 'a) {
        let op = Write::new(f);
        if let Some(slot) = self.first.iter_mut().find(|s| s.is_none()) {
            *slot = Some(op);
        } else {
            self.rest.push(op);
        }
    }

    pub(super) fn apply(self, cx: &mut C) {
        for op in self.first.into_iter().flatten().chain(self.rest) {
            op.apply(cx);
        }
    }
}

// Room for an input handle and a scalar. Keep the bytes untyped, including
// padding, so moving a write never reads uninitialised bytes as integers.
type Storage = MaybeUninit<[usize; 3]>;

struct Write<'a, C> {
    storage: Storage,
    consume: unsafe fn(&mut Storage, Option<&mut C>),
    _owns: PhantomData<Box<dyn FnOnce(&mut C) + 'a>>,
}

impl<'a, C> Write<'a, C> {
    fn new<F: FnOnce(&mut C) + 'a>(f: F) -> Self {
        if size_of::<F>() <= size_of::<Storage>() && align_of::<F>() <= align_of::<Storage>() {
            Self::store(f)
        } else {
            Self::store(Box::new(f))
        }
    }

    fn store<F: FnOnce(&mut C) + 'a>(f: F) -> Self {
        assert!(size_of::<F>() <= size_of::<Storage>());
        assert!(align_of::<F>() <= align_of::<Storage>());
        unsafe fn consume<C, F: FnOnce(&mut C)>(storage: &mut Storage, cx: Option<&mut C>) {
            // SAFETY: store installs this function only alongside a live F.
            // The caller gives us exclusive ownership exactly once.
            let f = unsafe { storage.as_ptr().cast::<F>().read() };
            if let Some(cx) = cx {
                f(cx);
            }
        }
        let mut storage = Storage::uninit();
        // SAFETY: size and alignment are checked above. The type-erased
        // owner retains F's lifetime bound and cannot be sent or shared.
        unsafe { storage.as_mut_ptr().cast::<F>().write(f) };
        Self {
            storage,
            consume: consume::<C, F>,
            _owns: PhantomData,
        }
    }

    fn apply(self, cx: &mut C) {
        // SAFETY: disarm Drop before transferring the capture, including
        // when the callback panics. Unapplied writes still drop normally.
        let mut this = ManuallyDrop::new(self);
        unsafe { (this.consume)(&mut this.storage, Some(cx)) }
    }
}

impl<C> Drop for Write<'_, C> {
    fn drop(&mut self) {
        // SAFETY: only an unapplied write reaches Drop.
        unsafe { (self.consume)(&mut self.storage, None) }
    }
}
