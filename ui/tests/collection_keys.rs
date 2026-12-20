//! The collection core's keys (`rx::collection`, docs/design/COLLECTIONS.md
//! §8 Phase 3): `ListDelegate` and `LinearDelegate` moves, typeahead, and
//! `on_key` as React Aria's `useSelectableCollection` takes keys, pure
//! (no component). The listbox built on them is driven in the gallery's
//! cases (`gallery/tests/cases/inputs.rs`, `mod listbox`).

use craft_ui::a11y::Orientation;
use craft_ui::events::{Key, Modifiers};
use craft_ui::rx::collection::{
    Behavior, Delegate, DisabledBehavior, Escape, Extents, KeyOptions, KeyState, Keyed, LinearDelegate, ListDelegate, Mode, Outline, Outcome, Paging,
    Picked, SelectionLogic, Typeahead,
};
use std::collections::BTreeSet;

/// An outline of sections, each `n` items long, keyed `(section, row)`.
fn sections(sizes: &[usize]) -> Outline<(usize, usize), usize, usize> {
    let mut o = Outline::new();
    for (g, &n) in sizes.iter().enumerate() {
        for r in 0..n { o.insert((g, r), g, r); }
    }
    o
}

/// One section of `names`, keyed by place.
fn names(names: &[&str]) -> Outline<usize, usize, usize> {
    let mut o = Outline::new();
    for i in 0..names.len() { o.insert(i, 0, i); }
    o
}

const NONE: Modifiers = Modifiers { shift: false, control: false, alt: false, platform: false };
const SHIFT: Modifiers = Modifiers { shift: true, control: false, alt: false, platform: false };
const CTRL: Modifiers = Modifiers { shift: false, control: true, alt: false, platform: false };
const ALT: Modifiers = Modifiers { shift: false, control: false, alt: true, platform: false };
const CMD: Modifiers = Modifiers { shift: false, control: false, alt: false, platform: true };

/// A collection under test: its items, which are disabled, its selection
/// state and options; `press` runs `on_key` and keeps the focus it moves
/// to.
struct Keys<'a, K: Ord + Clone> {
    delegate: &'a dyn Delegate<K>,
    order: &'a Outline<K, usize, usize>,
    off: &'a dyn Fn(&K) -> bool,
    acts: bool,
    focused: Option<K>,
    logic: SelectionLogic<K>,
    picked: Picked<K>,
    typeahead: Typeahead<K>,
    now: f64,
    options: KeyOptions,
}

impl<'a, K: Ord + Clone> Keys<'a, K> {
    fn new(delegate: &'a dyn Delegate<K>, order: &'a Outline<K, usize, usize>, off: &'a dyn Fn(&K) -> bool, logic: SelectionLogic<K>) -> Self {
        let mut options = KeyOptions::for_logic(&logic);
        options.mac = false;
        Keys { delegate, order, off, acts: false, focused: None, logic, picked: Picked::none(), typeahead: Typeahead::new(), now: 0.0, options }
    }
    fn press_with(&mut self, key: Key, m: Modifiers) -> Outcome<K> {
        let off = self.off;
        let order = self.order;
        let selectable = move |k: &K| order.contains(k) && !off(k);
        let acts = self.acts;
        let actionable = move |k: &K| acts && !off(k);
        let c = Keyed { delegate: self.delegate, order: self.order, selectable: &selectable, actionable: &actionable };
        let mut state = KeyState { focused: self.focused.clone(), logic: &mut self.logic, selected: &mut self.picked, typeahead: &mut self.typeahead, now: self.now };
        let out = keys_on(key, m, &c, &mut state, &self.options);
        if let Some(k) = &out.focus { self.focused = Some(k.clone()); }
        out
    }
    fn press(&mut self, key: Key) -> Outcome<K> { self.press_with(key, NONE) }
    fn selected(&self) -> BTreeSet<K> { self.picked.keys().cloned().unwrap_or_default() }
}

fn keys_on<K: Ord + Clone>(key: Key, m: Modifiers, c: &Keyed<'_, K>, state: &mut KeyState<'_, K>, options: &KeyOptions) -> Outcome<K> {
    craft_ui::rx::collection::on_key(key, m, c, state, options)
}

fn no(_: &(usize, usize)) -> bool { false }

/// GPUI's `test_prev_next` (sections of 2, 4 and 3 rows), against the
/// delegate and wrapping arrows: Down and Up go through sections and
/// round the ends.
#[test]
fn prev_next_go_through_sections_and_around() {
    let o = sections(&[2, 4, 3]);
    let d = ListDelegate::new(&o);
    assert_eq!(d.below(&(0, 1)), Some((1, 0)));
    assert_eq!(d.below(&(1, 3)), Some((2, 0)));
    assert_eq!(d.below(&(2, 2)), None, "no wrap in the delegate");
    assert_eq!(d.above(&(1, 0)), Some((0, 1)));
    assert_eq!(d.above(&(0, 0)), None);
    let mut keys = Keys::new(&d, &o, &no, SelectionLogic::new(Mode::None));
    keys.options.wrap = true;
    let walk: Vec<_> = (0..10).map(|_| { keys.press(Key::Down); keys.focused.unwrap() }).collect();
    assert_eq!(walk, [(0, 0), (0, 1), (1, 0), (1, 1), (1, 2), (1, 3), (2, 0), (2, 1), (2, 2), (0, 0)]);
    keys.press(Key::Up);
    assert_eq!(keys.focused, Some((2, 2)), "back round to the last");
    keys.press(Key::Up);
    assert_eq!(keys.focused, Some((2, 1)));
}

/// GPUI's `test_prev_next_with_empty_sections` (2, 0, 3, 0 and 1 rows),
/// with disabled items passed over.
#[test]
fn prev_next_skip_empty_sections_and_disabled_items() {
    let o = sections(&[2, 0, 3, 0, 1]);
    let d = ListDelegate::new(&o);
    assert_eq!(d.below(&(0, 1)), Some((2, 0)));
    assert_eq!(d.below(&(2, 2)), Some((4, 0)));
    assert_eq!(d.above(&(4, 0)), Some((2, 2)));
    assert_eq!(d.above(&(2, 0)), Some((0, 1)));
    let off = |k: &(usize, usize)| *k == (2, 0) || *k == (2, 1);
    let d = ListDelegate::new(&o).disabled(&off, DisabledBehavior::All);
    assert_eq!(d.below(&(0, 1)), Some((2, 2)), "disabled items are passed");
    assert_eq!(d.above(&(2, 2)), Some((0, 1)));
    let empty = sections(&[0, 0]);
    assert_eq!(ListDelegate::new(&empty).first(), None, "no item");
    let all_off = |_: &(usize, usize)| true;
    assert_eq!(ListDelegate::new(&o).disabled(&all_off, DisabledBehavior::All).last(), None, "no usable item");
}

/// Disabled behavior `Selection`: the arrows land on a disabled item, and
/// Space does not select it.
#[test]
fn disabled_items_can_be_focused_but_not_selected_under_selection_behavior() {
    let o = sections(&[3]);
    let off = |k: &(usize, usize)| *k == (0, 1);
    let d = ListDelegate::new(&o).disabled(&off, DisabledBehavior::Selection);
    let mut logic = SelectionLogic::new(Mode::Multiple);
    logic.disabled_behavior = DisabledBehavior::Selection;
    let mut keys = Keys::new(&d, &o, &off, logic);
    keys.press(Key::Down);
    keys.press(Key::Down);
    assert_eq!(keys.focused, Some((0, 1)), "onto the disabled item");
    let out = keys.press(Key::Space);
    assert!(keys.selected().is_empty(), "never selected");
    assert!(!out.handled, "Space is not the list's for it");
    keys.press(Key::Down);
    keys.press(Key::Space);
    assert_eq!(keys.selected(), BTreeSet::from([(0, 2)]));
}

/// A delegate whose items `heights` tall stand one under the other in a
/// viewport `viewport` tall.
struct Rows { heights: Vec<f32>, viewport: f32 }
impl Extents<usize> for Rows {
    fn extent(&self, k: &usize) -> Option<(f32, f32)> { Some((self.heights[..*k].iter().sum(), *self.heights.get(*k)?)) }
    fn viewport(&self) -> f32 { self.viewport }
    fn content(&self) -> f32 { self.heights.iter().sum() }
}

/// Page Down over rows of mixed heights (measured rows among estimated
/// ones) lands where React Aria's walk by rect does: on the first row
/// starting at or past the focused row's top, less its height, plus a
/// viewport; Page Up the same way back.
#[test]
fn page_down_with_mixed_heights_lands_a_viewport_on() {
    // Rows 0..20: estimated at 20, but rows 2 and 3 measured at 50.
    let mut heights = vec![20.0; 20];
    heights[2] = 50.0;
    heights[3] = 50.0;
    let rows = Rows { heights: heights.clone(), viewport: 100.0 };
    let tops: Vec<f32> = (0..20).map(|i| heights[..i].iter().sum()).collect();
    let mut o = Outline::new();
    for i in 0..20usize { o.insert(i, 0usize, i); }
    let d = ListDelegate::new(&o).paging(Paging::Extents(&rows));
    // From row 0 (top 0, 20 tall): the edge is 80; rows 0..4 start at 0,
    // 20, 40, 90: the first at or past 80 is row 3.
    let expect = |from: usize| { let edge = tops[from] - heights[from] + 100.0; (from..20).find(|&i| tops[i] >= edge).unwrap() };
    assert_eq!(d.page_below(&0), Some(expect(0)));
    assert_eq!(d.page_below(&0), Some(3));
    assert_eq!(d.page_below(&3), Some(expect(3)));
    assert_eq!(d.page_below(&18), Some(19), "past the end: the last");
    // Up from row 10 (top 260): the edge is 180; the first row back at
    // or before it is row 6 (top 180).
    assert_eq!(d.page_above(&10), Some(6));
    assert_eq!(d.page_above(&1), Some(0));
    // Content no taller than the viewport pages to the ends.
    let short = Rows { heights: vec![20.0; 3], viewport: 100.0 };
    let mut o3 = Outline::new();
    for i in 0..3usize { o3.insert(i, 0usize, i); }
    let d3 = ListDelegate::new(&o3).paging(Paging::Extents(&short));
    assert_eq!(d3.page_below(&0), Some(2));
    // By rows.
    let dr = ListDelegate::new(&o).paging(Paging::Rows(5));
    assert_eq!(dr.page_below(&2), Some(7));
    assert_eq!(dr.page_above(&2), Some(0));
}

/// RA `useTypeSelect`: "b","b" cycles through the B items; "bl" within a
/// second jumps to Blueberry; after a second "l" starts again; a Space in
/// a search is part of it and selects nothing.
#[test]
fn typeahead_cycles_extends_and_restarts() {
    let items = ["Apple", "Banana", "Blueberry", "Cherry", "Lemon", "Lime", "Blue Ice"];
    let o = names(&items);
    let text = |i: &usize| String::from(items[*i]);
    let d = ListDelegate::new(&o).text(&text);
    let mut t: Typeahead<usize> = Typeahead::new();
    let mut at = None;
    let mut ty = |t: &mut Typeahead<usize>, c: char, now: f64, at: &mut Option<usize>| { let (k, _) = t.type_char(c, now, at.as_ref(), &d); if k.is_some() { *at = k; } };
    ty(&mut t, 'b', 0.0, &mut at);
    assert_eq!(at, Some(1), "Banana");
    ty(&mut t, 'b', 100.0, &mut at);
    assert_eq!(at, Some(2), "the same letter again: Blueberry");
    ty(&mut t, 'b', 200.0, &mut at);
    assert_eq!(at, Some(6), "Blue Ice");
    ty(&mut t, 'b', 300.0, &mut at);
    assert_eq!(at, Some(1), "round to Banana");
    // "bl" within a second.
    let mut t = Typeahead::new();
    let mut at = Some(0);
    ty(&mut t, 'b', 0.0, &mut at);
    ty(&mut t, 'l', 500.0, &mut at);
    assert_eq!(at, Some(2), "Blueberry");
    // A pause: "l" starts a new search.
    ty(&mut t, 'l', 1600.0, &mut at);
    assert_eq!(at, Some(4), "Lemon, after Blueberry");
    // A Space mid-search continues it.
    let mut t = Typeahead::new();
    let mut at = None;
    ty(&mut t, 'b', 0.0, &mut at);
    ty(&mut t, 'l', 10.0, &mut at);
    ty(&mut t, 'u', 20.0, &mut at);
    ty(&mut t, 'e', 30.0, &mut at);
    let (found, handled) = t.type_char(' ', 40.0, at.as_ref(), &d);
    assert!(handled, "a Space in a search is the search's");
    assert_eq!(found, Some(6), "\"blue \" finds Blue Ice");
    // A Space with no search going is not typeahead's.
    let mut t: Typeahead<usize> = Typeahead::new();
    assert_eq!(t.type_char(' ', 0.0, None, &d), (None, false));
    // Folded: case and accents do not count.
    let accented = ["Éclair", "eclipse"];
    let o = names(&accented);
    let text = |i: &usize| String::from(accented[*i]);
    let d = ListDelegate::new(&o).text(&text);
    assert_eq!(Typeahead::new().type_char('e', 0.0, None, &d).0, Some(0));
}

/// Through `on_key`: a Space during a search does not select; letters
/// with Ctrl are not typed.
#[test]
fn space_mid_search_does_not_select() {
    let items = ["San Diego", "San Francisco", "Seattle"];
    let o = names(&items);
    let text = |i: &usize| String::from(items[*i]);
    let d = ListDelegate::new(&o).text(&text);
    let no = |_: &usize| false;
    let mut keys = Keys::new(&d, &o, &no, SelectionLogic::new(Mode::Single));
    for c in "san".chars() { keys.press(Key::Char(c)); }
    keys.press(Key::Space);
    keys.press(Key::Char('f'));
    assert_eq!(keys.focused, Some(1), "San Francisco");
    assert!(keys.selected().is_empty(), "the Space was the search's");
    keys.now = 2000.0;
    keys.press(Key::Space);
    assert_eq!(keys.selected(), BTreeSet::from([1]), "after the search ends, Space selects");
    assert!(!keys.press_with(Key::Char('s'), CTRL).handled, "Ctrl+S is not typed");
}

/// Ctrl+A selects all as `All` in a multiple selection, nothing in a
/// single one; Escape clears unless told to keep it, or the selection may
/// not be emptied.
#[test]
fn select_all_and_escape() {
    let o = sections(&[4]);
    let d = ListDelegate::new(&o);
    let mut keys = Keys::new(&d, &o, &no, SelectionLogic::new(Mode::Multiple));
    assert!(keys.press_with(Key::Char('a'), CTRL).handled);
    assert_eq!(keys.picked, Picked::All);
    assert!(keys.press(Key::Escape).handled);
    assert!(keys.picked.is_empty());
    assert!(!keys.press(Key::Escape).handled, "nothing to clear: Escape goes on (a dialog closes)");
    keys.press_with(Key::Char('a'), CTRL);
    keys.options.escape = Escape::Keep;
    assert!(!keys.press(Key::Escape).handled);
    assert_eq!(keys.picked, Picked::All, "kept");
    keys.options.escape = Escape::Clear;
    keys.logic.disallow_empty = true;
    keys.press(Key::Escape);
    assert_eq!(keys.picked, Picked::All, "may not be emptied");

    let mut single = Keys::new(&d, &o, &no, SelectionLogic::new(Mode::Single));
    assert!(!single.press_with(Key::Char('a'), CTRL).handled);
    assert!(single.picked.is_empty());
    // On a Mac, Cmd is the primary modifier.
    let mut mac = Keys::new(&d, &o, &no, SelectionLogic::new(Mode::Multiple));
    mac.options.mac = true;
    mac.press_with(Key::Char('a'), CTRL);
    assert!(mac.picked.is_empty(), "Ctrl+A is not select-all on a Mac");
    mac.press_with(Key::Char('a'), CMD);
    assert_eq!(mac.picked, Picked::All);
}

/// Replace behavior: focus moving selects; Shift extends; the key for
/// picking apart (Ctrl, Option on a Mac) moves without selecting; Ctrl or
/// Cmd+Shift+End extends to the end; modifiers a key does not take leave
/// it alone.
#[test]
fn replace_selection_follows_focus_and_modifiers_steer_it() {
    let o = sections(&[3]);
    let d = ListDelegate::new(&o);
    let mut logic = SelectionLogic::new(Mode::Multiple);
    logic.behavior = Behavior::Replace;
    let mut keys = Keys::new(&d, &o, &no, logic.clone());
    keys.press(Key::Down);
    keys.press(Key::Down);
    assert_eq!(keys.selected(), BTreeSet::from([(0, 1)]), "selection follows focus");
    keys.press_with(Key::Down, CTRL);
    assert_eq!((keys.focused, keys.selected()), (Some((0, 2)), BTreeSet::from([(0, 1)])), "Ctrl moves alone");
    keys.press_with(Key::Up, SHIFT);
    assert_eq!(keys.selected(), BTreeSet::from([(0, 1)]));
    keys.press(Key::End);
    assert_eq!(keys.selected(), BTreeSet::from([(0, 2)]), "End replaces");
    assert!(!keys.press_with(Key::Down, ALT).handled, "Alt+Down is not the list's on Windows");
    assert!(!keys.press_with(Key::Down, CMD).handled);

    let mut mac = Keys::new(&d, &o, &no, logic);
    mac.options.mac = true;
    mac.press(Key::Down);
    mac.press_with(Key::Down, ALT);
    assert_eq!((mac.focused, mac.selected()), (Some((0, 1)), BTreeSet::from([(0, 0)])), "Option moves alone on a Mac");
    assert!(!mac.press_with(Key::Down, CMD).handled, "Cmd+Down is the platform's");
    assert!(!mac.press_with(Key::Home, CTRL).handled, "Ctrl+Home is not the list's on a Mac");

    // Toggle behavior, from a selected first item: Ctrl+Shift+End extends.
    let mut keys = Keys::new(&d, &o, &no, SelectionLogic::new(Mode::Multiple));
    keys.picked = [(0, 0)].into_iter().collect();
    keys.focused = Some((0, 0));
    keys.press_with(Key::End, Modifiers { shift: true, control: true, ..NONE });
    assert_eq!((keys.focused, keys.selected()), (Some((0, 2)), BTreeSet::from([(0, 0), (0, 2)])));
    keys.press_with(Key::Home, Modifiers { shift: true, control: true, ..NONE });
    assert_eq!(keys.selected(), BTreeSet::from([(0, 0), (0, 1), (0, 2)]));
}

/// Space selects, Enter acts: with an action and toggle behavior, Enter
/// acts while nothing is selected; with replace, Enter acts and Space
/// selects.
#[test]
fn space_selects_and_enter_acts() {
    let o = sections(&[3]);
    let d = ListDelegate::new(&o);
    let mut keys = Keys::new(&d, &o, &no, SelectionLogic::new(Mode::Single));
    keys.press(Key::Down);
    keys.press(Key::Enter);
    assert_eq!(keys.selected(), BTreeSet::from([(0, 0)]), "with no action, Enter selects");
    keys.acts = true;
    keys.picked = Picked::none();
    assert_eq!(keys.press(Key::Enter).action, Some((0, 0)), "nothing selected: Enter acts");
    keys.press(Key::Space);
    assert_eq!(keys.selected(), BTreeSet::from([(0, 0)]));
    let mut logic = SelectionLogic::new(Mode::Multiple);
    logic.behavior = Behavior::Replace;
    let mut keys = Keys::new(&d, &o, &no, logic);
    keys.acts = true;
    keys.press(Key::Down);
    let out = keys.press(Key::Enter);
    assert_eq!(out.action, Some((0, 0)));
    let mut none = Keys::new(&d, &o, &no, SelectionLogic::new(Mode::None));
    none.press(Key::Down);
    assert!(!none.press(Key::Enter).handled, "no action, no selection: Enter goes on");
}

/// Horizontal: Right moves on and Left back (the other way right to
/// left); a vertical list leaves Left and Right alone.
#[test]
fn horizontal_and_right_to_left() {
    let o = sections(&[3]);
    let d = ListDelegate::new(&o).orientation(Orientation::Horizontal);
    let mut keys = Keys::new(&d, &o, &no, SelectionLogic::new(Mode::None));
    keys.press(Key::Right);
    keys.press(Key::Right);
    assert_eq!(keys.focused, Some((0, 1)));
    keys.press(Key::Left);
    assert_eq!(keys.focused, Some((0, 0)));
    let rtl = ListDelegate::new(&o).orientation(Orientation::Horizontal).rtl(true);
    assert_eq!(rtl.left(&(0, 0)), Some((0, 1)));
    assert_eq!(rtl.right(&(0, 1)), Some((0, 0)));
    let v = ListDelegate::new(&o);
    let mut keys = Keys::new(&v, &o, &no, SelectionLogic::new(Mode::None));
    keys.press(Key::Down);
    assert!(!keys.press(Key::Right).handled);
}

/// A few stops with no collection: a tab bar's.
#[test]
fn a_linear_delegate_skips_unusable_stops() {
    let usable = [true, false, true, true];
    let names = ["One", "Two", "Three", "Four"];
    let text = |i: usize| String::from(names[i]);
    let d = LinearDelegate::new(&usable).orientation(Orientation::Horizontal).text(&text);
    assert_eq!(d.right(&0), Some(2));
    assert_eq!(d.left(&2), Some(0));
    assert_eq!(d.right(&3), None);
    assert_eq!((d.first(), d.last()), (Some(0), Some(3)));
    assert_eq!(d.for_search("f", Some(&0)), Some(3));
    assert_eq!(d.for_search("t", None), Some(2), "Two is not usable");
    assert_eq!(LinearDelegate::new(&usable).rtl(true).orientation(Orientation::Horizontal).left(&0), Some(2));
}

/// A tab bar's or a toolbar's stops (`on_stop_key`, Phase 4): only the
/// arrows along the axis move (`along_only`), round past the ends or not,
/// the Page keys do nothing, right to left swaps Left and Right, and
/// typing finds a stop when asked to.
#[test]
fn stops_move_along_their_axis_alone() {
    use craft_ui::rx::collection::on_stop_key;
    let usable = [true, false, true, true];
    let names = ["One", "Two", "Three", "Four"];
    let text = |i: usize| String::from(names[i]);
    let mut search = Typeahead::new();
    let mut go = |d: &LinearDelegate<'_>, key: Key, at: usize, options: &KeyOptions| on_stop_key(key, NONE, d, Some(at), &mut search, 0.0, options).focus;

    let row = LinearDelegate::new(&usable).orientation(Orientation::Horizontal).along_only();
    assert!(row.sideways() && !row.upright());
    let wrap = KeyOptions::stops(true, false, false);
    assert_eq!(go(&row, Key::Right, 0, &wrap), Some(2), "Right passes the unusable stop");
    assert_eq!(go(&row, Key::Right, 3, &wrap), Some(0), "and goes round past the end");
    assert_eq!(go(&row, Key::Down, 0, &wrap), None, "Down does not move a row");
    assert_eq!(go(&row, Key::PageDown, 0, &wrap), None, "nor Page Down");
    assert_eq!(go(&row, Key::End, 0, &wrap), Some(3));
    let stop = KeyOptions::stops(false, false, false);
    assert_eq!(go(&row, Key::Right, 3, &stop), None, "without wrapping the end holds");

    let rtl = LinearDelegate::new(&usable).orientation(Orientation::Horizontal).rtl(true).along_only();
    assert_eq!(go(&rtl, Key::Left, 0, &KeyOptions::stops(true, false, true)), Some(2), "right to left, Left moves on");

    let column = LinearDelegate::new(&usable).along_only();
    assert!(column.upright() && !column.sideways());
    assert_eq!(go(&column, Key::Down, 0, &wrap), Some(2));
    assert_eq!(go(&column, Key::Right, 0, &wrap), None, "Right does not move a column");

    let both = LinearDelegate::new(&usable).orientation(Orientation::Horizontal);
    assert!(both.sideways() && both.upright(), "a radio group's arrows move both ways");
    assert_eq!(go(&both, Key::Down, 0, &wrap), Some(2));

    let named = LinearDelegate::new(&usable).along_only().text(&text);
    let typing = KeyOptions::stops(true, true, false);
    assert_eq!(go(&named, Key::Char('f'), 0, &typing), Some(3), "typing finds a stop");
    assert_eq!(go(&named, Key::Char('o'), 0, &wrap), None, "unless typeahead is off");
}
