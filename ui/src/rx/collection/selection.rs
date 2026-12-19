//! Which items of a collection are selected, and how a press, a Shift
//! extend, select-all and clear change that: React Aria's
//! `SelectionManager` (react-stately/src/selection/SelectionManager.ts),
//! ported rule for rule, with no storage of its own.
//!
//! The selected keys are a [`Picked`], which the caller keeps (in a cell,
//! for a component); [`SelectionLogic`] holds the mode, the behavior and
//! the anchor and current keys a Shift extend runs between, and each of
//! its methods takes the selection to change. Which keys can be selected
//! is the caller's answer (`can`): an item that is there and not
//! disabled. Where keys stand is an [`OrderOf`] (an `Outline`, a slice),
//! read only by the methods that walk a run of keys.
//!
//! Where it differs from React Aria, it says so at the method.

use alloc::collections::BTreeSet;
use alloc::vec::Vec;

/// How many items can be selected (React Aria's `selectionMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// None: the items are actions or links alone.
    #[default]
    None,
    /// One at a time.
    Single,
    /// Any number.
    Multiple,
}

/// What a plain press does in a multiple selection (React Aria's
/// `selectionBehavior`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Behavior {
    /// A press adds the item or takes it out: a list of checkboxes.
    #[default]
    Toggle,
    /// A press selects the item alone; Ctrl (Cmd on a Mac) adds or takes
    /// out, Shift extends: a file manager.
    Replace,
}

/// What a disabled item may still do (React Aria's `disabledBehavior`).
/// Either way it is never selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisabledBehavior {
    /// Nothing: it is not focused, nor acted on.
    #[default]
    All,
    /// All but being selected: it can be focused and acted on.
    Selection,
}

/// What a press came from (React Aria's `pointerType`). A pen counts as
/// a mouse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pointer {
    /// A mouse or a pen.
    #[default]
    Mouse,
    /// A finger, which has no modifier keys to hold.
    Touch,
    /// A key (Space, Enter).
    Keyboard,
    /// A screen reader's activation (VoiceOver), which has no modifier
    /// keys to hold.
    Virtual,
}

/// A press on an item, as [`SelectionLogic::press`] reads it: what it came
/// from and the modifier keys held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Press {
    /// What the press came from.
    pub by: Pointer,
    /// Shift was held: extend the selection to the item.
    pub shift: bool,
    /// The platform's key for picking items apart was held: Ctrl, or Cmd
    /// on a Mac.
    pub toggle: bool,
}

impl Press {
    /// A press from `by` with no modifier held.
    pub fn by(by: Pointer) -> Self { Press { by, shift: false, toggle: false } }
}

/// The selected keys: some, or every item that can be selected. `All`
/// stays `All` as items come and go, and costs nothing however many there
/// are (React Aria's `'all'`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked<K> {
    /// These keys.
    Keys(BTreeSet<K>),
    /// Every key that can be selected, those to come included.
    All,
}

impl<K> Default for Picked<K> {
    fn default() -> Self { Picked::Keys(BTreeSet::new()) }
}

/// A selection's rows ask it per key through [`Ui::members`](crate::rx::Ui::members):
/// a change runs again only the rows whose answer flips. Under `All` every
/// row answers yes; whether a disabled one may be selected is the row's
/// own question ([`Picked::has`] with its `can`).
impl<K: Ord + Clone> craft_planes::MemberSet<K> for Picked<K> {
    fn has(&self, key: &K) -> bool {
        match self { Picked::Keys(keys) => keys.contains(key), Picked::All => true }
    }
    fn listed<'s>(&'s self) -> Option<(usize, impl Iterator<Item = &'s K>)> where K: 's {
        match self { Picked::Keys(keys) => Some((keys.len(), keys.iter())), Picked::All => None }
    }
}

impl<K: Ord> Picked<K> {
    /// No key selected.
    pub fn none() -> Self { Self::default() }

    /// Whether `key` is selected; under `All`, whether it can be.
    pub fn has(&self, key: &K, can: impl Fn(&K) -> bool) -> bool {
        match self {
            Picked::Keys(keys) => keys.contains(key),
            Picked::All => can(key),
        }
    }

    /// Whether nothing is selected. `All` never is, even over no items.
    pub fn is_empty(&self) -> bool { matches!(self, Picked::Keys(keys) if keys.is_empty()) }

    /// The keys selected, when it is not `All`.
    pub fn keys(&self) -> Option<&BTreeSet<K>> {
        match self {
            Picked::Keys(keys) => Some(keys),
            Picked::All => None,
        }
    }
}

impl<K: Ord> FromIterator<K> for Picked<K> {
    fn from_iter<I: IntoIterator<Item = K>>(keys: I) -> Self { Picked::Keys(keys.into_iter().collect()) }
}

/// Where the items stand, as a Shift extend and select-all read them:
/// the items alone, in the order shown (no headers or separators).
pub trait OrderOf<K> {
    /// Where `key` stands, from 0, if it is there.
    fn place(&self, key: &K) -> Option<usize>;
    /// The keys at places `a..b`.
    fn keys_at(&self, a: usize, b: usize) -> Vec<K>;
    /// How many items there are.
    fn len(&self) -> usize;
    /// The keys meant by [`Picked::All`]. A filtered collection can include
    /// hidden items here while keeping Shift selection in the visible order.
    fn keys_for_all(&self) -> Vec<K> { self.keys_at(0, self.len()) }
}

/// Items in a slice, in order: a short list that needs no index (a tab
/// bar), and tests. `place` is a walk.
impl<K: PartialEq + Clone> OrderOf<K> for [K] {
    fn place(&self, key: &K) -> Option<usize> { self.iter().position(|k| k == key) }
    fn keys_at(&self, a: usize, b: usize) -> Vec<K> {
        let b = b.min(self.len());
        self.get(a.min(b)..b).unwrap_or_default().to_vec()
    }
    fn len(&self) -> usize { <[K]>::len(self) }
}

/// The keys from `from` to `to`, both included, in order whichever comes
/// first; none when either is not there (React Aria's `getKeyRange`).
fn run<K>(order: &(impl OrderOf<K> + ?Sized), from: &K, to: &K) -> Vec<K> {
    match (order.place(from), order.place(to)) {
        (Some(a), Some(b)) => order.keys_at(a.min(b), a.max(b) + 1),
        _ => Vec::new(),
    }
}

/// Every key that can be selected, in order (React Aria's
/// `getSelectAllKeys`): what `All` comes to when a key is taken out of
/// it.
fn every<K>(order: &(impl OrderOf<K> + ?Sized), can: impl Fn(&K) -> bool) -> Vec<K> {
    let mut keys = order.keys_for_all();
    keys.retain(|k| can(k));
    keys
}

/// React Aria's `SelectionManager`, minus storage: the rules for changing
/// a [`Picked`], and the anchor and current keys of a Shift extend.
///
/// Each method takes the selection to change. A change to the same keys
/// as before is no change at all: the anchor and current key stay too, as
/// React Aria drops such a write (`useMultipleSelectionState`'s
/// `setSelectedKeys`). The order a method takes should be the whole
/// collection's, filtered-out items included, where that matters: under
/// `All` they are selected too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionLogic<K> {
    /// How many items can be selected.
    pub mode: Mode,
    /// What a plain press does in a multiple selection.
    pub behavior: Behavior,
    /// What a disabled item may still do.
    pub disabled_behavior: DisabledBehavior,
    /// The last item can not be taken out of the selection.
    pub disallow_empty: bool,
    /// Where a Shift extend runs from: the last item selected alone or
    /// added.
    pub anchor: Option<K>,
    /// Where the last Shift extend ran to.
    pub current: Option<K>,
}

impl<K> Default for SelectionLogic<K> {
    fn default() -> Self {
        SelectionLogic { mode: Mode::None, behavior: Behavior::Toggle, disabled_behavior: DisabledBehavior::All, disallow_empty: false, anchor: None, current: None }
    }
}

impl<K: Ord + Clone> SelectionLogic<K> {
    /// Selection in `mode`, the rest as React Aria's defaults: presses
    /// toggle, disabled items do nothing, the selection may be emptied.
    pub fn new(mode: Mode) -> Self { SelectionLogic { mode, ..Self::default() } }

    /// Whether a disabled item (`off`) is out of reach entirely: not
    /// focused, not acted on (React Aria's `isDisabled`).
    pub fn is_disabled(&self, off: bool) -> bool { off && self.disabled_behavior == DisabledBehavior::All }

    /// Whether `key` is selected (never, with no selection mode).
    pub fn is_selected(&self, sel: &Picked<K>, key: &K, can: impl Fn(&K) -> bool) -> bool {
        self.mode != Mode::None && sel.has(key, can)
    }

    /// Whether every item that can be selected is: `All`, or a set of keys
    /// holding each of them (a walk over the order). An empty selection
    /// never is.
    pub fn is_select_all(&self, sel: &Picked<K>, order: &(impl OrderOf<K> + ?Sized), can: impl Fn(&K) -> bool) -> bool {
        match sel {
            Picked::All => true,
            Picked::Keys(keys) if keys.is_empty() => false,
            Picked::Keys(keys) => every(order, can).iter().all(|k| keys.contains(k)),
        }
    }

    /// The selection to be `to`, the anchor and current key with it,
    /// unless `to` is the selection already.
    fn write(&mut self, sel: &mut Picked<K>, to: Picked<K>, anchor: Option<K>, current: Option<K>) {
        if *sel == to { return; }
        *sel = to;
        self.anchor = anchor;
        self.current = current;
    }

    /// A press on `key` (React Aria's `select`): with one selection, it
    /// takes `key` out if selected and the selection may be emptied, and
    /// selects it alone otherwise. With many, it toggles `key` when the
    /// behavior is `Toggle` or the press came from touch or a screen
    /// reader (which have no modifier keys to add with), and selects it
    /// alone otherwise.
    pub fn select(&mut self, sel: &mut Picked<K>, key: &K, by: Pointer, order: &(impl OrderOf<K> + ?Sized), can: impl Fn(&K) -> bool) {
        match self.mode {
            Mode::None => {}
            Mode::Single => {
                if self.is_selected(sel, key, &can) && !self.disallow_empty {
                    self.toggle(sel, key, order, can);
                } else {
                    self.replace(sel, key, can);
                }
            }
            Mode::Multiple if self.behavior == Behavior::Toggle || matches!(by, Pointer::Touch | Pointer::Virtual) => self.toggle(sel, key, order, can),
            Mode::Multiple => self.replace(sel, key, can),
        }
    }

    /// A press on an item with its modifier keys (React Aria's
    /// `useSelectableItem` `onSelect`, links aside): Ctrl on a key press
    /// toggles; otherwise as [`select`](Self::select), except that in a
    /// multiple selection Shift extends to the item and Ctrl toggles it.
    pub fn press(&mut self, sel: &mut Picked<K>, key: &K, press: Press, order: &(impl OrderOf<K> + ?Sized), can: impl Fn(&K) -> bool) {
        if press.by == Pointer::Keyboard && press.toggle {
            return self.toggle(sel, key, order, can);
        }
        match self.mode {
            Mode::Multiple if press.shift => self.extend(sel, key, order, can),
            Mode::Multiple if press.toggle => self.toggle(sel, key, order, can),
            _ => self.select(sel, key, press.by, order, can),
        }
    }

    /// Adds `key` if it can be selected, and makes it the anchor; or takes
    /// it out, unless it is the last and the selection may not be emptied
    /// (React Aria's `toggleSelection`). Taking a key out of `All` leaves
    /// every other key that can be selected (a walk over the order). With
    /// one selection, a key not selected is selected alone.
    pub fn toggle(&mut self, sel: &mut Picked<K>, key: &K, order: &(impl OrderOf<K> + ?Sized), can: impl Fn(&K) -> bool) {
        match self.mode {
            Mode::None => return,
            Mode::Single if !self.is_selected(sel, key, &can) => return self.replace(sel, key, can),
            _ => {}
        }
        let (mut keys, mut anchor, mut current) = match sel {
            Picked::All => (every(order, &can).into_iter().collect::<BTreeSet<_>>(), None, None),
            Picked::Keys(keys) if keys.contains(key) && self.disallow_empty && keys.len() == 1 => return,
            // In place: an unchanged anchor, and no copy of a large set.
            Picked::Keys(keys) => {
                if keys.remove(key) {
                    // React Aria keeps the anchor and current key here.
                } else if can(key) {
                    keys.insert(key.clone());
                    self.anchor = Some(key.clone());
                    self.current = Some(key.clone());
                }
                return;
            }
        };
        if !keys.remove(key) && can(key) {
            keys.insert(key.clone());
            anchor = Some(key.clone());
            current = Some(key.clone());
        }
        if self.disallow_empty && keys.is_empty() { return; }
        self.write(sel, Picked::Keys(keys), anchor, current);
    }

    /// Selects `key` alone, and makes it the anchor; or nothing, when it
    /// can not be selected (React Aria's `replaceSelection`).
    pub fn replace(&mut self, sel: &mut Picked<K>, key: &K, can: impl Fn(&K) -> bool) {
        if self.mode == Mode::None { return; }
        if can(key) {
            self.write(sel, Picked::Keys(BTreeSet::from([key.clone()])), Some(key.clone()), Some(key.clone()));
        } else {
            self.write(sel, Picked::none(), None, None);
        }
    }

    /// Selects `keys` (the first alone, with one selection), with no
    /// anchor (React Aria's `setSelectedKeys`: it does not ask which can
    /// be selected).
    pub fn set_keys(&mut self, sel: &mut Picked<K>, keys: impl IntoIterator<Item = K>) {
        let keys: BTreeSet<K> = match self.mode {
            Mode::None => return,
            Mode::Single => keys.into_iter().take(1).collect(),
            Mode::Multiple => keys.into_iter().collect(),
        };
        self.write(sel, Picked::Keys(keys), None, None);
    }

    /// Extends the selection from the anchor to `to` (React Aria's
    /// `extendSelection`, a Shift press or Shift+arrow): takes out the run
    /// from the anchor to the current key and adds the run from the
    /// anchor to `to`, those that can be selected. Keys selected outside
    /// the old run stay, so a selection in pieces survives an extend, and
    /// one back toward the anchor shrinks the run. With no anchor, `to` is
    /// one. From `All`, it selects `to` alone. With one selection, it
    /// selects `to` alone.
    ///
    /// Unlike React Aria, extending from `All` to a key that can not be
    /// selected selects nothing, not that key.
    pub fn extend(&mut self, sel: &mut Picked<K>, to: &K, order: &(impl OrderOf<K> + ?Sized), can: impl Fn(&K) -> bool) {
        match self.mode {
            Mode::None => return,
            Mode::Single => return self.replace(sel, to, can),
            Mode::Multiple => {}
        }
        let Picked::Keys(keys) = sel else {
            let keys = if can(to) { BTreeSet::from([to.clone()]) } else { BTreeSet::new() };
            return self.write(sel, Picked::Keys(keys), Some(to.clone()), Some(to.clone()));
        };
        let anchor = self.anchor.clone().unwrap_or_else(|| to.clone());
        // In place, as `write` would: the anchor and current key change
        // only if the keys do. A key taken out and put back is no change.
        let mut gone = BTreeSet::new();
        for k in run(order, &anchor, self.current.as_ref().unwrap_or(to)) {
            if keys.remove(&k) { gone.insert(k); }
        }
        let mut added = false;
        for k in run(order, to, &anchor) {
            if !can(&k) { continue; }
            if gone.remove(&k) { keys.insert(k); } else { added |= keys.insert(k); }
        }
        if added || !gone.is_empty() {
            self.anchor = Some(anchor);
            self.current = Some(to.clone());
        }
    }

    /// Selects every item that can be, as `All`: with many selections,
    /// unless every one is already (React Aria's `selectAll`).
    pub fn select_all(&mut self, sel: &mut Picked<K>, order: &(impl OrderOf<K> + ?Sized), can: impl Fn(&K) -> bool) {
        if self.mode == Mode::Multiple && !self.is_select_all(sel, order, can) {
            self.write(sel, Picked::All, None, None);
        }
    }

    /// Selects nothing, unless the selection may not be emptied (React
    /// Aria's `clearSelection`).
    pub fn clear(&mut self, sel: &mut Picked<K>) {
        if !self.disallow_empty && !sel.is_empty() {
            self.write(sel, Picked::none(), None, None);
        }
    }

    /// Clears a selection of every item, and selects every item otherwise
    /// (React Aria's `toggleSelectAll`: a table's header checkbox).
    pub fn toggle_all(&mut self, sel: &mut Picked<K>, order: &(impl OrderOf<K> + ?Sized), can: impl Fn(&K) -> bool) {
        if self.is_select_all(sel, order, &can) {
            self.clear(sel);
        } else {
            self.select_all(sel, order, can);
        }
    }
}
