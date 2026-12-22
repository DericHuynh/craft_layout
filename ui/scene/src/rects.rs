//! One record of the elements' rectangles (`ui/docs/design/OWNERSHIP.md`, O5): the
//! column of each slot's rectangle from its parent's corner, the runs of a
//! long list's rows that move at once, and, for a reader that follows the
//! changes (craft_ui's store and paint), each changed rectangle as it was.
//!
//! A rectangle is its *base* in the column plus its run's shift
//! ([`Rects::get`]): moving every row after one adds to a few runs' shifts
//! and writes no row. The layout writes bases through [`Rects::put`], which
//! notes what each was; a run's membership changing moves the base by the
//! shift it gained or lost ([`Rects::rebase`]), so the rectangle stands.
//!
//! Beside each published (snapped) base, the engine's own corner and size
//! as its last walk placed the slot ([`Placed`]): one record, so a rebase
//! moves both and the two never disagree on a run's shift.

use alloc::vec::Vec;
use core::cell::{Cell, Ref, RefCell, RefMut};
use craft_flat::Len;
use craft_flat::declare::{Lu, Xy, XyRect};
use craft_planes::host::runs::SlotRuns;
use craft_space::Column;

/// A run's shift: two lengths, in layout units, that add.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Shift(pub [Len; 2]);

impl core::ops::Add for Shift {
    type Output = Shift;
    fn add(self, o: Shift) -> Shift { Shift([self.0[0] + o.0[0], self.0[1] + o.0[1]]) }
}

impl core::ops::Sub for Shift {
    type Output = Shift;
    fn sub(self, o: Shift) -> Shift { Shift([self.0[0] - o.0[0], self.0[1] - o.0[1]]) }
}

impl Shift {
    /// As lengths.
    pub fn lu(self) -> (Lu, Lu) { (Lu::from_units(self.0[0]), Lu::from_units(self.0[1])) }
    fn is_zero(self) -> bool { self.0 == [0, 0] }
}

/// `rect` moved by `by`.
#[inline]
pub fn shifted(rect: XyRect, by: Shift) -> XyRect {
    if by.is_zero() { return rect; }
    let (x, y) = by.lu();
    Xy::new([rect.x[0] + x, rect.x[1] + x], [rect.y[0] + y, rect.y[1] + y])
}

/// A slot as the layout's last walk placed it, in layout units: its corner
/// from its parent's corner, less its run's shift, and its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub corner: [Len; 2],
    pub size: [Len; 2],
}

/// The rectangles of a tree's slots (see the module).
pub struct Rects {
    column: Column<Option<XyRect>>,
    /// Each slot's [`Placed`], with the build it was placed in (`era`):
    /// one of an earlier build is not placed.
    placed: Column<Option<(u32, Placed)>>,
    era: Cell<u32>,
    runs: RefCell<SlotRuns<Shift>>,
    /// Whether `befores` is kept.
    tracks: Cell<bool>,
    /// Each rectangle written since taken, as it was (its shift then
    /// added), in the order written; a slot may be listed more than once,
    /// its first entry what it was before them all.
    befores: RefCell<Vec<(u32, Option<XyRect>)>>,
}

impl Default for Rects {
    fn default() -> Self { Rects::new() }
}

impl Rects {
    pub fn new() -> Rects {
        Rects { column: Column::new(None), placed: Column::new(None), era: Cell::new(0), runs: RefCell::new(SlotRuns::default()), tracks: Cell::new(false), befores: RefCell::new(Vec::new()) }
    }

    /// From now on, each change is noted with what it was
    /// ([`Self::take_befores`]).
    pub fn track(&self) { self.tracks.set(true); }

    /// Slot `s`'s rectangle from its parent's corner (`None`: not laid
    /// out).
    #[inline]
    pub fn get(&self, s: u32) -> Option<XyRect> {
        let base = self.column.get(s)?;
        let runs = self.runs.borrow();
        if runs.is_empty() { Some(base) } else { Some(shifted(base, runs.shift_of(s))) }
    }

    /// Slot `s`'s base: its rectangle less its run's shift.
    #[inline]
    pub fn base(&self, s: u32) -> Option<XyRect> { self.column.get(s) }

    /// Slot `s`'s run's shift (zero outside runs).
    pub fn shift_of(&self, s: u32) -> Shift { self.runs.borrow().shift_of(s) }

    /// The bases' column, and its log of the slots written.
    pub fn column(&self) -> &Column<Option<XyRect>> { &self.column }

    /// The runs.
    pub fn runs(&self) -> Ref<'_, SlotRuns<Shift>> { self.runs.borrow() }

    /// What slot `s`'s run's members fold to changed (its base, or what
    /// its overflow reads): its run's stamp moves.
    pub fn touch(&self, s: u32) {
        let mut runs = self.runs.borrow_mut();
        if !runs.is_empty() { runs.touch(s); }
    }

    pub(crate) fn runs_mut(&self) -> RefMut<'_, SlotRuns<Shift>> { self.runs.borrow_mut() }

    /// Writes slot `s`'s base (`shift` its run's, as the caller holds the
    /// runs); whether it changed. Noted with what it was, if tracked.
    pub(crate) fn put(&self, s: u32, base: Option<XyRect>, shift: Shift) -> bool {
        let old = self.column.get(s);
        if old == base { return false; }
        if self.tracks.get() { self.befores.borrow_mut().push((s, old.map(|r| shifted(r, shift)))); }
        self.column.set(s, base);
        true
    }

    /// Slot `s`'s base moves by `by` (its shift moved by as much the other
    /// way): its rectangle stands.
    pub(crate) fn rebase(&self, s: u32, by: Shift) {
        if by.is_zero() { return; }
        if let Some(base) = self.column.get(s) { self.column.set(s, Some(shifted(base, by))); }
        if let Some((e, mut p)) = self.placed.get(s) {
            p.corner = [p.corner[0] + by.0[0], p.corner[1] + by.0[1]];
            self.placed.set(s, Some((e, p)));
        }
    }

    /// Slot `s` as the last walk placed it (`None`: not since it was
    /// mapped or built).
    #[inline]
    pub(crate) fn placed(&self, s: u32) -> Option<Placed> {
        self.placed.get(s).filter(|&(e, _)| e == self.era.get()).map(|(_, p)| p)
    }

    /// A walk placed slot `s`.
    #[inline]
    pub(crate) fn place(&self, s: u32, p: Placed) { self.placed.set(s, Some((self.era.get(), p))); }

    /// Slot `s` is mapped afresh: not placed.
    pub(crate) fn unplace(&self, s: u32) { self.placed.set(s, None); }

    /// A tree is built afresh: no slot is placed.
    pub(crate) fn unplace_all(&self) { self.era.set(self.era.get().wrapping_add(1)); }

    /// Lets every run go, each shift into its members' bases.
    pub(crate) fn fold_all(&self) {
        let mut runs = self.runs.borrow_mut();
        if runs.is_empty() { return; }
        let parents = runs.parents();
        for p in parents { runs.fold(p, |c, by| self.rebase(c, by)); }
    }

    /// The rectangles written since the last call, each as it was (see
    /// `befores`).
    pub fn take_befores(&self) -> Vec<(u32, Option<XyRect>)> { core::mem::take(&mut self.befores.borrow_mut()) }

    /// Bytes it holds.
    pub fn bytes(&self) -> usize { self.column.bytes() + self.placed.bytes() }
}
