//! The collection core (`rx::collection`, docs/design/COLLECTIONS.md §8
//! Phase 1): an `Outline` against a naive flatten of its items through
//! random changes, its splices replayed, its headers and empty slot; and
//! `SelectionLogic` against React Aria's `SelectionManager`, case by case.

use craft_ui::prelude::*;
use craft_ui::rx::collection::{Behavior, Mode, OrderOf, Outline, Picked, Pointer, Press, SelectionLogic, Slot};
use craft_ui::rx::components::Button;
use craft_ui::rx::Splice;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// A xorshift: the same sequence from the same seed.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n }
    fn one_in(&mut self, n: u64) -> bool { self.below(n) == 0 }
}

/// The slots an outline should show, flattened from scratch: each group
/// with an item, its separator (not the first), header and items by rank
/// then key; the empty slot when no items and none loading; the loader.
fn flatten(items: &BTreeMap<u32, (u8, u16)>, headers: bool, separators: bool, empty: bool, loading: bool) -> Vec<Slot<u32, u8>> {
    let mut groups: BTreeMap<u8, Vec<(u16, u32)>> = BTreeMap::new();
    for (&k, &(g, r)) in items { groups.entry(g).or_default().push((r, k)); }
    let mut out = Vec::new();
    for (i, (g, mut keys)) in groups.into_iter().enumerate() {
        keys.sort();
        if separators && i > 0 { out.push(Slot::Separator(g)); }
        if headers { out.push(Slot::Header(g)); }
        out.extend(keys.into_iter().map(|(_, k)| Slot::Item(k)));
    }
    if empty && items.is_empty() && !loading { out.push(Slot::Empty); }
    if loading { out.push(Slot::Loader); }
    out
}

fn items_of(slots: &[Slot<u32, u8>]) -> Vec<u32> {
    slots.iter().filter_map(|s| if let Slot::Item(k) = s { Some(*k) } else { None }).collect()
}

/// `ops` replayed on `slots`.
fn replay<T: Clone>(slots: &mut Vec<T>, ops: Vec<Splice<T>>) {
    for op in ops {
        match op {
            Splice::Out(i) => { slots.remove(i); }
            Splice::In(i, s) => slots.insert(i, s),
        }
    }
}

/// Every place, row, next and previous item of `outline` against
/// `slots`.
fn check_places(outline: &Outline<u32, u8, u16>, slots: &[Slot<u32, u8>]) {
    let keys = items_of(slots);
    assert_eq!(outline.len(), keys.len());
    for (i, k) in keys.iter().enumerate() {
        assert_eq!(outline.place(k), Some(i));
        assert_eq!(outline.key_at(i), Some(k));
        assert_eq!(outline.next(k), keys.get(i + 1));
        assert_eq!(outline.prev(k), i.checked_sub(1).map(|j| &keys[j]));
    }
    for (row, s) in slots.iter().enumerate() {
        match s {
            Slot::Item(k) => assert_eq!(outline.slot_place(k), Some(row)),
            Slot::Header(g) => assert_eq!(outline.header_place(g), Some(row)),
            _ => {}
        }
        assert_eq!(outline.slot_at(row).as_ref(), Some(s));
    }
    assert_eq!(outline.first(), keys.first());
    assert_eq!(outline.last(), keys.last());
}

#[derive(Clone, Copy, Debug)]
struct Entry { group: u8, rank: u16, hidden: bool, disabled: bool }

/// 100k random changes: items in and out, regrouped, reranked, filtered
/// out and back, disabled; now and then a whole group filtered out, the
/// loader shown, the outline rebuilt. After each, the outline of shown
/// items (headers, separators, empty slot) and the outline of enabled
/// ones equal a naive flatten; a reader replaying splices from any
/// recorded stamp gets the slots now; and a selection changed at random
/// over it never gains a key that can not be selected.
#[test]
fn an_outline_follows_a_naive_flatten() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut model: BTreeMap<u32, Entry> = BTreeMap::new();
    let mut shown: Outline<u32, u8, u16> = Outline::new().with_headers().with_separators().with_empty();
    let mut enabled: Outline<u32, u8, u16> = Outline::new();
    let mut loading = false;
    // A reader following every change, and stamps recorded with the slots
    // then, to replay from later.
    let mut reader = (shown.stamp(), shown.slots_at(0, shown.slot_len()));
    let mut recorded: Vec<(u64, Vec<Slot<u32, u8>>)> = Vec::new();
    let (mut replays, mut whole, mut back) = (0usize, 0usize, 0usize);
    let mut logic = SelectionLogic::new(Mode::Multiple);
    logic.behavior = Behavior::Replace;
    let mut sel = Picked::none();
    let (mut presses, mut gained) = (0usize, 0usize);

    let place = |model: &BTreeMap<u32, Entry>, shown: &mut Outline<u32, u8, u16>, enabled: &mut Outline<u32, u8, u16>, k: u32| {
        let e = model.get(&k);
        shown.set(k, e.filter(|e| !e.hidden).map(|e| (e.group, e.rank)));
        enabled.set(k, e.filter(|e| !e.hidden && !e.disabled).map(|e| (e.group, e.rank)));
    };

    for step in 0..100_000u32 {
        let k = rng.below(300) as u32;
        match rng.below(100) {
            0..=34 => { model.insert(k, Entry { group: rng.below(8) as u8, rank: rng.below(40) as u16, hidden: rng.one_in(5), disabled: rng.one_in(6) }); }
            35..=54 => { model.remove(&k); }
            55..=64 => if let Some(e) = model.get_mut(&k) { e.group = rng.below(8) as u8; },
            65..=74 => if let Some(e) = model.get_mut(&k) { e.rank = rng.below(40) as u16; },
            75..=84 => if let Some(e) = model.get_mut(&k) { e.hidden = !e.hidden; },
            85..=94 => if let Some(e) = model.get_mut(&k) { e.disabled = !e.disabled; },
            95 => {
                // A filter that leaves a group with nothing shown.
                let g = rng.below(8) as u8;
                let keys: Vec<u32> = model.iter().filter(|(_, e)| e.group == g).map(|(k, _)| *k).collect();
                for k in keys { model.get_mut(&k).unwrap().hidden = true; place(&model, &mut shown, &mut enabled, k); }
            }
            96 | 97 => { loading = !loading; shown.set_loading(loading); }
            98 if rng.one_in(10) => {
                // Built whole: readers behind read it whole too.
                shown.rebuild(model.iter().filter(|(_, e)| !e.hidden).map(|(k, e)| (*k, (e.group, e.rank))));
                assert_eq!(shown.splices(shown.stamp() - 1), None);
            }
            _ => {
                // Every item gone: the empty slot.
                if rng.one_in(50) { for k in model.keys().copied().collect::<Vec<_>>() { model.remove(&k); place(&model, &mut shown, &mut enabled, k); } }
            }
        }
        place(&model, &mut shown, &mut enabled, k);

        let visible: BTreeMap<u32, (u8, u16)> = model.iter().filter(|(_, e)| !e.hidden).map(|(k, e)| (*k, (e.group, e.rank))).collect();
        let usable: BTreeMap<u32, (u8, u16)> = model.iter().filter(|(_, e)| !e.hidden && !e.disabled).map(|(k, e)| (*k, (e.group, e.rank))).collect();
        let want = flatten(&visible, true, true, true, loading);
        assert_eq!(shown.slots_at(0, shown.slot_len()), want, "step {step}");
        assert_eq!(enabled.slots_at(0, enabled.slot_len()), flatten(&usable, false, false, false, false), "step {step}");
        assert_eq!(shown.keys_at(0, shown.len()), items_of(&want));
        assert_eq!(shown.groups().copied().collect::<Vec<_>>(), visible.values().map(|(g, _)| *g).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>());
        if step % 97 == 0 { check_places(&shown, &want); check_places(&enabled, &enabled.slots_at(0, enabled.slot_len())); }
        if let Some(i) = shown.place(&k) {
            assert_eq!(shown.key_at(i), Some(&k));
            assert_eq!(shown.slots_at(shown.slot_place(&k).unwrap(), shown.slot_place(&k).unwrap() + 1), vec![Slot::Item(k)]);
        }

        // The reader catches up by splices, or whole.
        match shown.splices(reader.0) {
            Some(ops) => { replays += ops.len(); replay(&mut reader.1, ops); }
            None => { whole += 1; reader.1 = shown.slots_at(0, shown.slot_len()); }
        }
        reader.0 = shown.stamp();
        assert_eq!(reader.1, want, "step {step}");
        // From a stamp recorded a while back: the splices since, when kept,
        // replayed on the slots then, give the slots now.
        if !recorded.is_empty() {
            let (at, then) = &recorded[rng.below(recorded.len() as u64) as usize];
            if let Some(ops) = shown.splices(*at) { back += 1; let mut slots = then.clone(); replay(&mut slots, ops); assert_eq!(slots, want, "from stamp {at}"); }
        }
        recorded.push((shown.stamp(), want.clone()));
        if recorded.len() > 40 { recorded.remove(0); }

        // A press, an extend, select-all or clear over the shown items.
        let can = |k: &u32| model.get(k).is_some_and(|e| !e.hidden && !e.disabled);
        if !shown.is_empty() {
            let key = *shown.key_at(rng.below(shown.len() as u64) as usize).unwrap();
            let before = sel.clone();
            match rng.below(20) {
                0..=6 => logic.press(&mut sel, &key, Press { by: Pointer::Mouse, shift: rng.one_in(2), toggle: rng.one_in(3) }, &shown, can),
                7..=9 => logic.select(&mut sel, &key, if rng.one_in(2) { Pointer::Touch } else { Pointer::Keyboard }, &shown, can),
                10..=14 => logic.extend(&mut sel, &key, &shown, can),
                15 => logic.toggle(&mut sel, &key, &shown, can),
                16 => logic.select_all(&mut sel, &shown, can),
                17 => logic.clear(&mut sel),
                _ => logic.toggle_all(&mut sel, &shown, can),
            }
            presses += 1;
            if let (Picked::Keys(before), Picked::Keys(after)) = (&before, &sel) {
                for k in after.difference(before) { gained += 1; assert!(can(k), "step {step}: {k} selected, not selectable"); }
            }
        }
    }
    assert!(replays > 50_000 && whole > 0 && back > 50_000, "replayed {replays} splices, read whole {whole} times, {back} from a recorded stamp");
    assert!(presses > 50_000 && gained > 10_000, "{presses} presses, {gained} keys selected");
}

/// A group's header comes with its first item and goes with its last; a
/// group whose items a filter takes out goes whole, header and separator;
/// the empty slot is there exactly while there are no items (and none
/// loading); the loader slot trails.
#[test]
fn headers_and_the_empty_slot_follow_the_items() {
    let mut o: Outline<&str, u8, u8> = Outline::new().with_headers().with_separators().with_empty();
    assert_eq!(o.slots_at(0, 9), vec![Slot::Empty]);
    o.insert("lime", 1, 0);
    assert_eq!(o.slots_at(0, 9), vec![Slot::Header(1), Slot::Item("lime")]);
    o.insert("lemon", 1, 1);
    o.insert("apple", 0, 0);
    // The new first group: the old first gets a separator.
    assert_eq!(o.slots_at(0, 9), vec![Slot::Header(0), Slot::Item("apple"), Slot::Separator(1), Slot::Header(1), Slot::Item("lime"), Slot::Item("lemon")]);
    assert_eq!((o.place(&"lime"), o.slot_place(&"lime")), (Some(1), Some(4)));
    assert_eq!(o.next(&"apple"), Some(&"lime"));
    assert_eq!(o.prev(&"lime"), Some(&"apple"));
    // A filter takes out group 0's one item: the group goes whole, and
    // group 1 loses its separator, being first now.
    o.remove(&"apple");
    assert_eq!(o.slots_at(0, 9), vec![Slot::Header(1), Slot::Item("lime"), Slot::Item("lemon")]);
    assert_eq!(o.header_place(&0), None);
    // Moving the last item of a group within it keeps the header.
    let stamp = o.stamp();
    o.set("lemon", Some((1, 0)));
    o.set("lime", Some((1, 2)));
    assert_eq!(o.slots_at(0, 9), vec![Slot::Header(1), Slot::Item("lemon"), Slot::Item("lime")]);
    assert!(!o.splices(stamp).unwrap().iter().any(|op| matches!(op, Splice::In(_, Slot::Header(_)))));
    // Regrouping the last item of a group moves the header along.
    o.remove(&"lemon");
    o.set("lime", Some((2, 0)));
    assert_eq!(o.slots_at(0, 9), vec![Slot::Header(2), Slot::Item("lime")]);
    // No items: the empty slot; loading: the loader instead.
    o.remove(&"lime");
    assert_eq!(o.slots_at(0, 9), vec![Slot::Empty]);
    o.set_loading(true);
    assert_eq!(o.slots_at(0, 9), vec![Slot::Loader]);
    o.insert("pear", 3, 0);
    assert_eq!(o.slots_at(0, 9), vec![Slot::Header(3), Slot::Item("pear"), Slot::Loader]);
    o.set_loading(false);
    assert_eq!(o.slots_at(0, 9), vec![Slot::Header(3), Slot::Item("pear")]);
    assert_eq!(o.group_len(&3), 1);
}

/// An outline following live groups (`cx.group_by` over a filter) and a
/// live sort, through random edits: equal to a flatten of the entries,
/// with headers going as a filter empties their group.
#[test]
fn an_outline_follows_groups_and_a_selection() {
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Ids { More }
    impl Names<kind::Id> for Ids {}
    #[derive(Clone, PartialEq, Debug)]
    struct It { rank: u16, kind: u8, hidden: bool }
    let checks = Rc::new(Cell::new(0usize));
    let seen = checks.clone();
    let mut app = Harness::rx(400.0, 400.0, move |cx| {
        let items = cx.keyed::<u32, It>();
        for k in 0..40u32 { cx.insert(items, k, It { rank: ((k * 7) % 13) as u16, kind: (k % 4) as u8, hidden: false }); }
        let open = cx.filter(items, |_, i| !i.hidden);
        let groups = cx.group_by(open, |_, i| i.kind);
        let sorted = cx.sort_by(open, |_, i| i.rank);
        let grouped: &RefCell<Outline<u32, u8, ()>> = cx.alloc_owned(RefCell::new(Outline::new().with_headers().with_empty()));
        let ranked: &RefCell<Outline<u32, (), (u16, ())>> = cx.alloc_owned(RefCell::new(Outline::new()));
        let seen = seen.clone();
        cx.effect(move |cx| {
            grouped.borrow_mut().follow(cx, groups);
            ranked.borrow_mut().follow_selection(cx, sorted);
            (grouped.borrow().stamp(), ranked.borrow().stamp())
        }, move |cx, _| {
            let shown: BTreeMap<u32, (u8, u16)> = cx.iter(items).filter(|(_, i)| !i.hidden).map(|(k, i)| (*k, (i.kind, 0))).collect();
            let grouped = grouped.borrow();
            let want = flatten(&shown, true, false, true, false);
            assert_eq!(grouped.slots_at(0, grouped.slot_len()), want);
            let mut by_rank: Vec<(u16, u32)> = cx.iter(items).filter(|(_, i)| !i.hidden).map(|(k, i)| (i.rank, *k)).collect();
            by_rank.sort();
            let ranked = ranked.borrow();
            assert_eq!(ranked.keys_at(0, ranked.len()), by_rank.iter().map(|(_, k)| *k).collect::<Vec<_>>());
            seen.set(seen.get() + 1);
        });
        let step = cx.input(0u64);
        column().child(Button::new(Text::untranslated("Step")).id(Ids::More).on_click(move |cx| {
            cx[step] += 1;
            let mut rng = Rng(cx[step].wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let n = if rng.one_in(5) { 30 } else { 1 + rng.below(3) };
            for _ in 0..n {
                let k = rng.below(60) as u32;
                match rng.below(4) {
                    0 => { cx.remove(items, &k); }
                    1 => if let Some(i) = cx.get(items, &k).cloned() { cx.insert(items, k, It { hidden: !i.hidden, ..i }); },
                    _ => { cx.insert(items, k, It { rank: rng.below(13) as u16, kind: rng.below(4) as u8, hidden: rng.one_in(4) }); }
                }
            }
        })).into()
    });
    for _ in 0..200 { app.click(Ids::More); }
    assert!(checks.get() > 150, "checked {} times", checks.get());
}

// Selection: React Aria's SelectionManager, case by case, over items 0..10.

const ORDER: [u32; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
fn order() -> &'static [u32] { &ORDER }
fn any(_: &u32) -> bool { true }
fn keys(k: &[u32]) -> Picked<u32> { k.iter().copied().collect() }
fn logic(mode: Mode, behavior: Behavior) -> SelectionLogic<u32> { SelectionLogic { behavior, ..SelectionLogic::new(mode) } }
const MOUSE: Press = Press { by: Pointer::Mouse, shift: false, toggle: false };
const CTRL: Press = Press { by: Pointer::Mouse, shift: false, toggle: true };
const SHIFT: Press = Press { by: Pointer::Mouse, shift: true, toggle: false };

#[test]
fn single_selection_replaces_and_toggles_off() {
    let mut l = logic(Mode::Single, Behavior::Replace);
    let mut sel = Picked::none();
    l.select(&mut sel, &3, Pointer::Mouse, order(), any);
    assert_eq!(sel, keys(&[3]));
    l.select(&mut sel, &5, Pointer::Mouse, order(), any);
    assert_eq!(sel, keys(&[5]));
    // Pressed again: off.
    l.select(&mut sel, &5, Pointer::Mouse, order(), any);
    assert_eq!(sel, keys(&[]));
    // Unless it may not be emptied.
    l.disallow_empty = true;
    l.select(&mut sel, &5, Pointer::Mouse, order(), any);
    l.select(&mut sel, &5, Pointer::Mouse, order(), any);
    assert_eq!(sel, keys(&[5]));
    l.clear(&mut sel);
    assert_eq!(sel, keys(&[5]));
    // Shift and Ctrl change nothing with one selection; extend replaces.
    l.press(&mut sel, &7, SHIFT, order(), any);
    assert_eq!(sel, keys(&[7]));
    l.extend(&mut sel, &2, order(), any);
    assert_eq!(sel, keys(&[2]));
    // Set keys keeps the first.
    l.set_keys(&mut sel, [4, 6]);
    assert_eq!(sel, keys(&[4]));
    // Select-all does nothing with one selection.
    l.select_all(&mut sel, order(), any);
    assert_eq!(sel, keys(&[4]));
}

#[test]
fn multiple_replace_by_pointer_and_modifier() {
    let mut l = logic(Mode::Multiple, Behavior::Replace);
    let mut sel = Picked::none();
    // A click replaces.
    l.press(&mut sel, &1, MOUSE, order(), any);
    l.press(&mut sel, &2, MOUSE, order(), any);
    assert_eq!(sel, keys(&[2]));
    // Ctrl-click toggles, in and out.
    l.press(&mut sel, &4, CTRL, order(), any);
    assert_eq!(sel, keys(&[2, 4]));
    l.press(&mut sel, &2, CTRL, order(), any);
    assert_eq!(sel, keys(&[4]));
    // A touch, or a screen reader's press, toggles: they hold no keys.
    l.select(&mut sel, &6, Pointer::Touch, order(), any);
    assert_eq!(sel, keys(&[4, 6]));
    l.select(&mut sel, &8, Pointer::Virtual, order(), any);
    assert_eq!(sel, keys(&[4, 6, 8]));
    l.select(&mut sel, &6, Pointer::Touch, order(), any);
    assert_eq!(sel, keys(&[4, 8]));
    // A key press replaces, with Ctrl toggles.
    l.press(&mut sel, &3, Press { by: Pointer::Keyboard, shift: false, toggle: true }, order(), any);
    assert_eq!(sel, keys(&[3, 4, 8]));
    l.select(&mut sel, &9, Pointer::Keyboard, order(), any);
    assert_eq!(sel, keys(&[9]));
    // Toggle behavior: a plain click toggles.
    l.behavior = Behavior::Toggle;
    l.press(&mut sel, &1, MOUSE, order(), any);
    assert_eq!(sel, keys(&[1, 9]));
    l.press(&mut sel, &9, MOUSE, order(), any);
    assert_eq!(sel, keys(&[1]));
}

#[test]
fn shift_extend_keeps_outside_items_and_shrinks_toward_the_anchor() {
    let mut l = logic(Mode::Multiple, Behavior::Replace);
    let mut sel = Picked::none();
    l.press(&mut sel, &0, MOUSE, order(), any);
    l.press(&mut sel, &5, CTRL, order(), any);
    assert_eq!((l.anchor, l.current), (Some(5), Some(5)));
    l.press(&mut sel, &8, SHIFT, order(), any);
    assert_eq!(sel, keys(&[0, 5, 6, 7, 8]));
    // Back toward the anchor: the run shrinks, 0 stays.
    l.extend(&mut sel, &6, order(), any);
    assert_eq!(sel, keys(&[0, 5, 6]));
    // Past the anchor: the run turns over.
    l.extend(&mut sel, &3, order(), any);
    assert_eq!(sel, keys(&[0, 3, 4, 5]));
    assert_eq!((l.anchor, l.current), (Some(5), Some(3)));
    // With no anchor, the key is one.
    let mut l = logic(Mode::Multiple, Behavior::Replace);
    let mut sel = Picked::none();
    l.extend(&mut sel, &4, order(), any);
    assert_eq!(sel, keys(&[4]));
    // Keys inside the old run go with it (as in a file manager).
    let mut sel = keys(&[0, 3]);
    l.anchor = Some(1);
    l.current = Some(1);
    l.extend(&mut sel, &4, order(), any);
    assert_eq!(sel, keys(&[0, 1, 2, 3, 4]));
    l.extend(&mut sel, &0, order(), any);
    assert_eq!(sel, keys(&[0, 1]));
}

#[test]
fn select_all_and_disabled_keys() {
    let off = |k: &u32| *k != 3 && *k != 6;
    let mut l = logic(Mode::Multiple, Behavior::Replace);
    let mut sel = Picked::none();
    // Select-all is `All`, which has exactly the keys that can be
    // selected.
    l.select_all(&mut sel, order(), off);
    assert_eq!(sel, Picked::All);
    for k in ORDER { assert_eq!(sel.has(&k, off), off(&k)); assert_eq!(l.is_selected(&sel, &k, off), off(&k)); }
    assert!(l.is_select_all(&sel, order(), off));
    // Extending from `All` selects the one key, and anchors there.
    l.extend(&mut sel, &4, order(), off);
    assert_eq!(sel, keys(&[4]));
    assert_eq!(l.anchor, Some(4));
    // An extend over disabled keys leaves them out.
    l.extend(&mut sel, &8, order(), off);
    assert_eq!(sel, keys(&[4, 5, 7, 8]));
    l.extend(&mut sel, &1, order(), off);
    assert_eq!(sel, keys(&[1, 2, 4]));
    // A disabled key: not toggled in, and a click on it empties.
    l.toggle(&mut sel, &3, order(), off);
    assert_eq!(sel, keys(&[1, 2, 4]));
    l.press(&mut sel, &6, MOUSE, order(), off);
    assert_eq!(sel, keys(&[]));
    // A key taken out of `All` leaves every other key that can be selected.
    l.select_all(&mut sel, order(), off);
    l.toggle(&mut sel, &2, order(), off);
    assert_eq!(sel, keys(&[0, 1, 4, 5, 7, 8, 9]));
    // Every key that can be selected is select-all; select-all again
    // keeps the keys (React Aria: no change).
    l.toggle(&mut sel, &2, order(), off);
    assert!(l.is_select_all(&sel, order(), off));
    l.select_all(&mut sel, order(), off);
    assert_eq!(sel, keys(&[0, 1, 2, 4, 5, 7, 8, 9]));
    // Toggle-all: clear when all, all otherwise.
    l.toggle_all(&mut sel, order(), off);
    assert_eq!(sel, keys(&[]));
    l.toggle_all(&mut sel, order(), off);
    assert_eq!(sel, Picked::All);
    // Extending from `All` to a disabled key selects nothing.
    l.extend(&mut sel, &3, order(), off);
    assert_eq!(sel, keys(&[]));
    // Disabled behavior: whether a disabled item can be focused.
    assert!(l.is_disabled(true) && !l.is_disabled(false));
    l.disabled_behavior = craft_ui::rx::collection::DisabledBehavior::Selection;
    assert!(!l.is_disabled(true));
}

#[test]
fn disallow_empty_keeps_the_last_item() {
    let mut l = SelectionLogic { disallow_empty: true, ..logic(Mode::Multiple, Behavior::Toggle) };
    let mut sel = Picked::none();
    l.press(&mut sel, &2, MOUSE, order(), any);
    l.press(&mut sel, &2, MOUSE, order(), any);
    assert_eq!(sel, keys(&[2]));
    l.clear(&mut sel);
    assert_eq!(sel, keys(&[2]));
    l.press(&mut sel, &3, MOUSE, order(), any);
    l.press(&mut sel, &2, MOUSE, order(), any);
    assert_eq!(sel, keys(&[3]));
    // `All` taken down to nothing stays `All`.
    let only = |k: &u32| *k == 7;
    let mut sel = Picked::All;
    l.toggle(&mut sel, &7, order(), only);
    assert_eq!(sel, Picked::All);
}

#[test]
fn no_selection_mode_selects_nothing() {
    let mut l = logic(Mode::None, Behavior::Replace);
    let mut sel = Picked::none();
    for press in [MOUSE, CTRL, SHIFT] { l.press(&mut sel, &1, press, order(), any); }
    l.extend(&mut sel, &4, order(), any);
    l.select_all(&mut sel, order(), any);
    assert_eq!(sel, keys(&[]));
    assert!(!l.is_selected(&Picked::All, &1, any));
}

/// A write of the keys already selected changes nothing, the anchor
/// included (React Aria drops it).
#[test]
fn the_same_keys_keep_the_anchor() {
    let mut l = logic(Mode::Multiple, Behavior::Replace);
    let mut sel = keys(&[4]);
    l.anchor = Some(2);
    l.current = Some(4);
    l.replace(&mut sel, &4, any);
    assert_eq!((l.anchor, l.current), (Some(2), Some(4)));
    l.replace(&mut sel, &5, any);
    assert_eq!((l.anchor, l.current), (Some(5), Some(5)));
}

/// Extending from `a` to `b` and then to `c` selects what extending from
/// `a` to `c` does, from the same selection, when that selection has no
/// key in the run from `a` to `b` but `a` (a key there is taken out with
/// the run: `shift_extend_keeps_outside_items..`). Over an outline, with
/// disabled keys.
#[test]
fn extending_twice_is_extending_once() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut outline: Outline<u32, u8, u16> = Outline::new().with_headers();
    for k in 0..60u32 { outline.insert(k, (k % 5) as u8, (k * 7 % 11) as u16); }
    let off: BTreeSet<u32> = (0..60).filter(|k| k % 9 == 4).collect();
    let can = |k: &u32| !off.contains(k);
    let mut runs = 0;
    for _ in 0..5_000 {
        let at = |rng: &mut Rng| *outline.key_at(rng.below(60) as usize).unwrap();
        let (a, b, c) = (at(&mut rng), at(&mut rng), at(&mut rng));
        let (pa, pb) = (outline.place(&a).unwrap(), outline.place(&b).unwrap());
        let inner: BTreeSet<u32> = outline.keys_at(pa.min(pb), pa.max(pb) + 1).into_iter().collect();
        let base: BTreeSet<u32> = (0..12).map(|_| at(&mut rng)).filter(|k| !inner.contains(k)).collect();
        let mut l = logic(Mode::Multiple, Behavior::Replace);
        let mut sel = Picked::none();
        // `a` pressed with Ctrl: the anchor, with the rest of the base.
        l.set_keys(&mut sel, base.iter().copied());
        l.press(&mut sel, &a, CTRL, &outline, can);
        if !can(&a) { continue; }
        let (mut twice, mut l2) = (sel.clone(), l.clone());
        l2.extend(&mut twice, &b, &outline, can);
        l2.extend(&mut twice, &c, &outline, can);
        let mut once = sel.clone();
        l.extend(&mut once, &c, &outline, can);
        assert_eq!(twice, once, "{a} → {b} → {c}");
        assert_eq!(l2.anchor, Some(a));
        runs += 1;
    }
    assert!(runs > 3_000);
    // The order a selection reads is the outline's items alone.
    assert_eq!(OrderOf::len(&outline), 60);
}

/// A selection's rows ask it per key (`Ui::members`): selecting one more
/// item runs that row again and no other; select-all runs every row whose
/// answer flips, and an equal write runs none.
#[test]
fn a_selections_rows_rerun_only_where_their_answer_flips() {
    use core::cell::Cell;
    use craft_ui::prelude::*;
    use craft_ui::rx::{self, collection::Picked};
    use std::rc::Rc;
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Ids { Seven, All }
    impl Names<kind::Id> for Ids {}
    let runs: Rc<Vec<Cell<u32>>> = Rc::new((0..50).map(|_| Cell::new(0)).collect());
    let r = runs.clone();
    let mut app = Harness::rx(400.0, 4000.0, move |cx| {
        let chosen = cx.input(Picked::<u32>::none());
        let sel = cx.members(move |cx| cx[chosen].clone());
        let mut column = rx::column()
            .child(rx::div().id(Ids::Seven).size_8().on(rx::Click, move |cx, _| cx[chosen] = Picked::Keys([7u32].into_iter().collect())))
            .child(rx::div().id(Ids::All).size_8().on(rx::Click, move |cx, _| cx[chosen] = Picked::All));
        for k in 0..50u32 {
            let r = r.clone();
            column = column.child(rx::text(move |cx| { r[k as usize].set(r[k as usize].get() + 1); Text::data(String::from(if sel.is(cx, &k) { "on" } else { "off" })) }));
        }
        column.into()
    });
    let counts = |runs: &Vec<Cell<u32>>| runs.iter().map(Cell::get).collect::<Vec<_>>();
    let before = counts(&runs);
    app.click(Ids::Seven);
    let after = counts(&runs);
    assert_eq!((0..50).filter(|&i| after[i] != before[i]).collect::<Vec<_>>(), [7], "only the row selected");
    app.click(Ids::All);
    let all = counts(&runs);
    assert_eq!((0..50).filter(|&i| all[i] != after[i]).count(), 49, "every row but the one already on");
    app.click(Ids::All);
    assert_eq!(counts(&runs), all, "an equal write runs none");
}
