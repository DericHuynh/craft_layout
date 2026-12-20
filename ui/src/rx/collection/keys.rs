//! What a key does in a collection: React Aria's
//! `useSelectableCollection.onKeyDown`
//! (react-aria/src/selection/useSelectableCollection.ts), its typeahead
//! (`useTypeSelect`) and an item's Space and Enter (`useSelectableItem`),
//! as one pure function, [`on_key`].
//!
//! The arrows move focus through a [`Delegate`] (Shift extends the
//! selection; the platform's key for picking apart, Ctrl or Option on a
//! Mac, moves without selecting), Home and End go to the ends (Ctrl or
//! Cmd with Shift extends), Page Up and Down a page, Ctrl or Cmd+A selects
//! all, Escape clears, Space selects the focused item and Enter acts on
//! it, and letters type a search. When focus moving selects (React Aria's
//! `selectOnFocus`, by default when presses replace the selection), the
//! focused item is selected alone as it moves.
//!
//! A modifier a key does not take leaves the key alone, as React Aria's
//! shortcut table does: Cmd+Down on a Mac is the platform's, not the
//! list's.

use super::delegate::{Delegate, LinearDelegate};
use super::selection::{Behavior, Mode, OrderOf, Picked, Pointer, Press, SelectionLogic};
use super::typeahead::Typeahead;
use crate::events::{Key, Modifiers};

/// What Escape does (React Aria's `escapeKeyBehavior`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Escape {
    /// Clears the selection, when it may be emptied and is not empty;
    /// otherwise Escape is left to what is around (a dialog closes).
    #[default]
    Clear,
    /// Nothing: Escape is left to what is around.
    Keep,
}

/// How a collection takes keys: React Aria's `useSelectableCollection`
/// options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyOptions {
    /// Past either end, the arrows go round to the other (React Aria's
    /// `shouldFocusWrap`).
    pub wrap: bool,
    /// What Escape does.
    pub escape: Escape,
    /// Focus moving selects the item focused, alone (React Aria's
    /// `selectOnFocus`): by default, when presses replace the selection.
    pub select_on_focus: bool,
    /// Ctrl or Cmd+A does not select all (React Aria's
    /// `disallowSelectAll`).
    pub no_select_all: bool,
    /// Typing letters searches (React Aria's `disallowTypeAhead`, the
    /// other way round).
    pub typeahead: bool,
    /// The keys come from a text field that keeps focus (virtual focus
    /// from a search field): Home, End, Left, Right, Space, Ctrl+A and
    /// letters are the field's.
    pub from_field: bool,
    /// Right to left: wrapping Left goes round to the first item.
    pub rtl: bool,
    /// The platform is a Mac: Cmd is the primary modifier and Option picks
    /// items apart; elsewhere Ctrl is both.
    pub mac: bool,
}

impl KeyOptions {
    /// React Aria's defaults for `logic`: no wrap, Escape clears, focus
    /// selects when presses replace, typeahead on; the platform's
    /// modifiers (`platform::primary_is_command`).
    pub fn for_logic<K>(logic: &SelectionLogic<K>) -> Self {
        KeyOptions {
            wrap: false,
            escape: Escape::Clear,
            select_on_focus: logic.behavior == Behavior::Replace,
            no_select_all: false,
            typeahead: true,
            from_field: false,
            rtl: false,
            mac: crate::platform::primary_is_command(),
        }
    }
}

impl KeyOptions {
    /// For a few stops that select nothing of their own ([`on_stop_key`]):
    /// round past the ends with `wrap`, letters searching with
    /// `typeahead`, Left and Right swapped with `rtl`.
    pub fn stops(wrap: bool, typeahead: bool, rtl: bool) -> Self {
        KeyOptions { wrap, escape: Escape::Keep, select_on_focus: false, no_select_all: true, typeahead, from_field: false, rtl, mac: crate::platform::primary_is_command() }
    }
}

/// The collection a key acts on: where focus may go, the items in order
/// (for a Shift extend and select-all), and what each item allows.
pub struct Keyed<'a, K> {
    /// Where focus goes.
    pub delegate: &'a dyn Delegate<K>,
    /// The items, in order.
    pub order: &'a dyn OrderOf<K>,
    /// Whether an item can be selected: there, and not disabled.
    pub selectable: &'a dyn Fn(&K) -> bool,
    /// Whether an item has an action and is not out of reach (React Aria's
    /// `allowsActions`): Enter runs it.
    pub actionable: &'a dyn Fn(&K) -> bool,
}

/// What a collection keeps between keys: the focused item, the selection
/// and its logic (anchor, current), and the typeahead's search.
pub struct KeyState<'s, K> {
    /// The item focused, if any.
    pub focused: Option<K>,
    /// The selection rules and the anchor and current key of an extend.
    pub logic: &'s mut SelectionLogic<K>,
    /// The selected keys.
    pub selected: &'s mut Picked<K>,
    /// The search being typed.
    pub typeahead: &'s mut Typeahead<K>,
    /// The time now, in milliseconds (the UI clock): when a search ends.
    pub now: f64,
}

/// What a key did ([`on_key`]); the selection changed in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome<K> {
    /// The key was the collection's: stop it going further.
    pub handled: bool,
    /// Focus moves to this item.
    pub focus: Option<K>,
    /// Run this item's action.
    pub action: Option<K>,
}

impl<K> Outcome<K> {
    fn ignored() -> Self { Outcome { handled: false, focus: None, action: None } }
    fn handled() -> Self { Outcome { handled: true, focus: None, action: None } }
}

/// The modifiers as React Aria reads them on this platform.
#[derive(Clone, Copy)]
struct Mods {
    shift: bool,
    /// Ctrl, or Cmd on a Mac (`isCtrlKeyPressed`).
    primary: bool,
    /// Ctrl, or Option on a Mac (`isNonContiguousSelectionModifier`).
    apart: bool,
    /// Held besides Shift and the key for picking apart: the arrows'
    /// shortcuts take none of them.
    other: bool,
}

impl Mods {
    fn of(m: Modifiers, mac: bool) -> Self {
        if mac {
            Mods { shift: m.shift, primary: m.platform, apart: m.alt, other: m.platform || m.control }
        } else {
            Mods { shift: m.shift, primary: m.control, apart: m.control, other: m.alt || m.platform }
        }
    }
}

/// Whether no modifier is held.
fn bare(m: Modifiers) -> bool { !m.shift && !m.control && !m.alt && !m.platform }

/// `key` (with `modifiers`) pressed in collection `c`, whose state is
/// `state`, taking keys as `options` say: React Aria's
/// `useSelectableCollection` key handler with its typeahead, and the
/// focused item's Space and Enter. The selection in `state` changes in
/// place; the outcome says whether the key was taken, where focus goes and
/// which item's action runs.
pub fn on_key<K: Ord + Clone>(key: Key, modifiers: Modifiers, c: &Keyed<'_, K>, state: &mut KeyState<'_, K>, options: &KeyOptions) -> Outcome<K> {
    let m = Mods::of(modifiers, options.mac);
    let field = options.from_field;
    // A Space while a search is going continues it (React Aria takes it
    // first, in the capture phase).
    if key == Key::Space && options.typeahead && !field && bare(modifiers) && state.typeahead.is_active(state.now) {
        return typed(' ', c, state);
    }
    match key {
        Key::Down | Key::Up if !m.other && c.delegate.upright() => {
            let down = key == Key::Down;
            let next = match &state.focused {
                Some(k) => if down { c.delegate.below(k) } else { c.delegate.above(k) },
                None => if down { c.delegate.first() } else { c.delegate.last() },
            };
            let next = next.or_else(|| if !options.wrap { None } else if down { c.delegate.first() } else { c.delegate.last() });
            navigate(next, m, c, state, options)
        }
        Key::Left | Key::Right if !m.other && !field && c.delegate.sideways() => {
            let right = key == Key::Right;
            let next = match &state.focused {
                Some(k) => if right { c.delegate.right(k) } else { c.delegate.left(k) },
                None => c.delegate.first(),
            };
            // Round to the end the arrow moves away from.
            let to_first = right != options.rtl;
            let next = next.or_else(|| if !options.wrap { None } else if to_first { c.delegate.first() } else { c.delegate.last() });
            navigate(next, m, c, state, options)
        }
        Key::Home | Key::End if !field && (!m.other || (options.mac && modifiers.platform && !modifiers.control && !modifiers.alt)) => {
            if state.focused.is_none() && m.shift { return Outcome::ignored(); }
            let to = if key == Key::Home { c.delegate.home(state.focused.as_ref(), m.primary) } else { c.delegate.end(state.focused.as_ref(), m.primary) };
            if let Some(k) = &to {
                let s = selects_as(c, k);
                if m.primary && m.shift && state.logic.mode == Mode::Multiple {
                    state.logic.extend(state.selected, &s, c.order, c.selectable);
                } else if options.select_on_focus {
                    state.logic.replace(state.selected, &s, c.selectable);
                }
            }
            Outcome { handled: true, focus: to, action: None }
        }
        Key::PageDown | Key::PageUp if !m.other => {
            let Some(from) = &state.focused else { return Outcome::ignored() };
            let next = if key == Key::PageDown { c.delegate.page_below(from) } else { c.delegate.page_above(from) };
            navigate(next, m, c, state, options)
        }
        // Mod+A alone.
        Key::Char('a' | 'A') if !field && m.primary && !m.shift && !modifiers.alt && !(modifiers.control && modifiers.platform) => {
            if state.logic.mode != Mode::Multiple || options.no_select_all { return Outcome::ignored(); }
            state.logic.select_all(state.selected, c.order, c.selectable);
            Outcome::handled()
        }
        Key::Escape if bare(modifiers) => {
            if options.escape == Escape::Clear && !state.logic.disallow_empty && !state.selected.is_empty() {
                state.logic.clear(state.selected);
                return Outcome::handled();
            }
            Outcome::ignored()
        }
        Key::Enter | Key::Space if !(key == Key::Space && field) && !m.other => {
            let Some(k) = state.focused.clone() else { return Outcome::ignored() };
            press_key(k, key == Key::Enter, m, c, state)
        }
        Key::Char(ch) if options.typeahead && !field && !modifiers.control && !modifiers.alt && !modifiers.platform => typed(ch, c, state),
        _ => Outcome::ignored(),
    }
}

/// Focus to `next`, if there is one: with Shift in a multiple selection,
/// extending to it; else, when focus selects and the key for picking
/// apart is not held, selecting it alone (React Aria's `navigateToKey`).
fn navigate<K: Ord + Clone>(next: Option<K>, m: Mods, c: &Keyed<'_, K>, state: &mut KeyState<'_, K>, options: &KeyOptions) -> Outcome<K> {
    let Some(k) = next else { return Outcome::ignored() };
    let s = selects_as(c, &k);
    if m.shift && state.logic.mode == Mode::Multiple {
        state.logic.extend(state.selected, &s, c.order, c.selectable);
    } else if options.select_on_focus && !m.apart {
        state.logic.replace(state.selected, &s, c.selectable);
    }
    Outcome { handled: true, focus: Some(k), action: None }
}

/// The key the selection holds for focus on `k`: a grid's cell, its row.
fn selects_as<K: Clone>(c: &Keyed<'_, K>, k: &K) -> K { c.delegate.selects_as(k).unwrap_or_else(|| k.clone()) }

/// A letter (or a Space continuing a search) typed: focus to what the
/// search finds.
fn typed<K: Ord + Clone>(ch: char, c: &Keyed<'_, K>, state: &mut KeyState<'_, K>) -> Outcome<K> {
    let (found, handled) = state.typeahead.type_char(ch, state.now, state.focused.as_ref(), c.delegate);
    Outcome { handled, focus: found, action: None }
}

/// What a press on item `k` does (React Aria's `useSelectableItem`):
/// whether it selects, and whether it has an action, first or beside
/// selecting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemPress {
    /// The item can be selected.
    pub selects: bool,
    /// It has an action and is not out of reach.
    pub acts: bool,
    /// Its action is what a press does (`hasPrimaryAction`): it can not be
    /// selected, or presses toggle and nothing is selected.
    pub primary: bool,
    /// Its action comes beside selecting (`hasSecondaryAction`): presses
    /// replace, so Enter and a double click act, a click selects.
    pub secondary: bool,
}

impl ItemPress {
    /// What a press on `key` does under `logic`, with `selected`.
    pub fn of<K: Ord + Clone>(key: &K, logic: &SelectionLogic<K>, selected: &Picked<K>, selectable: &dyn Fn(&K) -> bool, actionable: &dyn Fn(&K) -> bool) -> Self {
        let selects = logic.mode != Mode::None && selectable(key);
        let acts = actionable(key);
        let primary = acts && match logic.behavior {
            Behavior::Replace => !selects,
            Behavior::Toggle => !selects || selected.is_empty(),
        };
        let secondary = acts && selects && logic.behavior == Behavior::Replace;
        ItemPress { selects, acts, primary, secondary }
    }
}

/// Space or Enter on focused item `k`: the item is selected when it can
/// be and Enter has no action to run instead (an item with an action is
/// selected by Space); Enter runs the action when there is one.
fn press_key<K: Ord + Clone>(k: K, enter: bool, m: Mods, c: &Keyed<'_, K>, state: &mut KeyState<'_, K>) -> Outcome<K> {
    let s = selects_as(c, &k);
    let p = ItemPress::of(&s, state.logic, state.selected, c.selectable, c.actionable);
    let select = p.selects && (!p.acts || !enter);
    if select {
        let press = Press { by: Pointer::Keyboard, shift: m.shift, toggle: m.apart };
        state.logic.press(state.selected, &s, press, c.order, c.selectable);
    }
    if enter && (p.primary || p.secondary) {
        return Outcome { handled: true, focus: None, action: Some(k) };
    }
    if select { Outcome::handled() } else { Outcome::ignored() }
}

/// `key` (with `modifiers`) pressed among a few stops that select nothing
/// of their own: a tab bar's tabs, a radio group's radios, a menu's
/// items, a toolbar's controls ([`LinearDelegate`]). The arrows, Home and
/// End move focus as [`on_key`] moves it (round past the ends with
/// `options.wrap`), and letters search the stops' text when
/// `options.typeahead` (a Space while a search is going is part of it);
/// Enter, Space and Escape are otherwise left to the stop and what is
/// around it. `focused` is the stop focused now, if any.
pub fn on_stop_key(key: Key, modifiers: Modifiers, delegate: &LinearDelegate<'_>, focused: Option<usize>, typeahead: &mut Typeahead<usize>, now: f64, options: &KeyOptions) -> Outcome<usize> {
    let order = Places(delegate.len());
    let none = |_: &usize| false;
    let keyed = Keyed { delegate, order: &order, selectable: &none, actionable: &none };
    let mut logic = SelectionLogic::new(Mode::None);
    let mut picked = Picked::none();
    let mut state = KeyState { focused, logic: &mut logic, selected: &mut picked, typeahead, now };
    let options = KeyOptions { select_on_focus: false, escape: Escape::Keep, no_select_all: true, from_field: false, ..*options };
    on_key(key, modifiers, &keyed, &mut state, &options)
}

/// Stops `0..n` in order, as a selection walks them.
struct Places(usize);

impl OrderOf<usize> for Places {
    fn place(&self, key: &usize) -> Option<usize> { (*key < self.0).then_some(*key) }
    fn keys_at(&self, a: usize, b: usize) -> alloc::vec::Vec<usize> { (a.min(self.0)..b.min(self.0)).collect() }
    fn len(&self) -> usize { self.0 }
}
