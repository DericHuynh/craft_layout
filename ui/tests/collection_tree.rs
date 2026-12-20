//! The collection core for trees and tables (`rx::collection`,
//! docs/design/COLLECTIONS.md §8 Phase 5): a `TreeOutline` against a naive
//! flatten through random opening and closing, its splices replayed; a
//! `TreeDelegate`'s Left, Right and `*` as the APG's tree view has them;
//! a `GridDelegate` as React Aria's grid and table move focus; and the
//! keys over a grid selecting rows from cells.

use craft_ui::events::{Key, Modifiers};
use craft_ui::rx::collection::{self, Behavior, Delegate, DisabledBehavior, FocusMode, GridDelegate, GridKey, GridOrder, KeyOptions, KeyState, Keyed, Mode, OrderOf, Paging, Picked, SelectionLogic, TreeDelegate, TreeMove, TreeOutline, Typeahead};
use craft_ui::rx::Splice;
use std::collections::{BTreeMap, BTreeSet};

/// A xorshift: the same sequence from the same seed.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n }
}

/// A random tree of `n` items, depth first, each with its parent: item
/// `i`'s parent is an earlier item or none.
fn random_tree(rng: &mut Rng, n: u32) -> Vec<(u32, Option<u32>)> {
    // Built as children lists, then walked depth first.
    let mut children: BTreeMap<Option<u32>, Vec<u32>> = BTreeMap::new();
    for i in 0..n {
        let parent = if i == 0 || rng.below(4) == 0 { None } else { Some(rng.below(u64::from(i)) as u32) };
        children.entry(parent).or_default().push(i);
    }
    let mut out = Vec::new();
    fn walk(at: Option<u32>, children: &BTreeMap<Option<u32>, Vec<u32>>, out: &mut Vec<(u32, Option<u32>)>) {
        for &c in children.get(&at).map(Vec::as_slice).unwrap_or(&[]) {
            out.push((c, at));
            walk(Some(c), children, out);
        }
    }
    walk(None, &children, &mut out);
    out
}

/// What shows of `nodes` with `open` open, from scratch.
fn naive(nodes: &[(u32, Option<u32>)], open: &BTreeSet<u32>) -> Vec<u32> {
    let parent: BTreeMap<u32, Option<u32>> = nodes.iter().cloned().collect();
    nodes.iter().filter(|(k, _)| {
        let mut at = parent[k];
        while let Some(p) = at {
            if !open.contains(&p) { return false; }
            at = parent[&p];
        }
        true
    }).map(|(k, _)| *k).collect()
}

fn replay(rows: &mut Vec<u32>, ops: &[Splice<u32>]) {
    for op in ops {
        match op {
            Splice::In(i, k) => rows.insert(*i, *k),
            Splice::Out(i) => { rows.remove(*i); }
            #[allow(unreachable_patterns)]
            _ => panic!("a tree only splices rows in and out"),
        }
    }
}

/// Random opening and closing (and now and then a new tree): what shows
/// is always the naive flatten, places agree with it, and the splices
/// since any stamp replay the rows then into the rows now.
#[test]
fn a_tree_outline_shows_what_a_naive_flatten_does() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    for _round in 0..20 {
        let nodes = random_tree(&mut rng, 60);
        let mut t = TreeOutline::new();
        t.rebuild(nodes.iter().cloned());
        let mut open = BTreeSet::new();
        let mut seen: Vec<(u64, Vec<u32>)> = vec![(t.stamp(), t.keys())];
        for _ in 0..200 {
            let k = rng.below(60) as u32;
            match rng.below(5) {
                0 | 1 => { open.insert(k); t.expand(&k); }
                2 | 3 => { open.remove(&k); t.collapse(&k); }
                _ => {
                    // A new set of open folders at once.
                    for _ in 0..5 { let k = rng.below(60) as u32; if !open.insert(k) { open.remove(&k); } }
                    t.set_expanded(&open);
                }
            }
            let want = naive(&nodes, &open);
            assert_eq!(t.keys(), want);
            assert_eq!(t.len(), want.len());
            for (i, k) in want.iter().enumerate() {
                assert_eq!(t.place(k), Some(i));
                assert_eq!(t.key_at(i), Some(k));
            }
            // Replayed from a stamp seen before, the splices give now.
            let (stamp, rows) = &seen[rng.below(seen.len() as u64) as usize];
            if let Some(ops) = t.splices(*stamp) {
                let mut rows = rows.clone();
                replay(&mut rows, &ops);
                assert_eq!(rows, want, "replayed from {stamp}");
            }
            seen.push((t.stamp(), want));
        }
    }
}

/// Built again, a tree keeps its open folders, and a reader behind reads
/// the rows whole.
#[test]
fn a_rebuild_keeps_the_open_folders_and_drops_the_log() {
    let mut t = TreeOutline::new();
    t.rebuild([(1u32, None), (2, Some(1)), (3, None)]);
    let before = t.stamp();
    t.expand(&1);
    assert_eq!(t.keys(), [1, 2, 3]);
    t.rebuild([(1u32, None), (2, Some(1)), (4, Some(1)), (3, None)]);
    assert_eq!(t.keys(), [1, 2, 4, 3], "1 is still open");
    assert_eq!(t.splices(before), None);
    assert_eq!(t.splices(t.stamp()), Some(vec![]));
}

/// Opening a folder of a thousand items among ten thousand rows splices
/// in its subtree, a row each, and nothing else; closing it takes them
/// out, a row each, where it is; places, positions and levels are read
/// from the outline without a flatten.
#[test]
fn opening_a_folder_splices_its_subtree_alone() {
    let mut nodes = Vec::new();
    // A hundred folders of a hundred items; the fiftieth has a thousand.
    for f in 0..100u32 {
        let folder = 1_000_000 + f;
        nodes.push((folder, None));
        let n = if f == 50 { 1_000 } else { 100 };
        for i in 0..n { nodes.push((f * 10_000 + i, Some(folder))); }
    }
    let mut t = TreeOutline::new();
    t.rebuild(nodes.iter().cloned());
    assert_eq!(t.len(), 100);
    let big = 1_000_050;
    let others: BTreeSet<u32> = (0..100).filter(|f| *f != 50).map(|f| 1_000_000 + f).collect();
    t.set_expanded(&others);
    assert_eq!(t.len(), 100 + 99 * 100);
    let at = t.place(&big).unwrap();
    assert_eq!(at, 50 + 50 * 100);
    let stamp = t.stamp();
    t.expand(&big);
    let ops = t.splices(stamp).expect("kept");
    assert_eq!(ops.len(), 1_000, "a row in for each item of the folder, and no more");
    assert!(ops.iter().all(|op| matches!(op, Splice::In(i, _) if *i > at && *i <= at + 1_000)));
    assert_eq!(t.place(&(50 * 10_000 + 999)), Some(at + 1_000));
    assert_eq!(t.place(&1_000_051), Some(at + 1_001));
    assert_eq!(t.position(&(50 * 10_000 + 3)), Some((4, 1_000)));
    assert_eq!(t.position(&big), Some((51, 100)));
    assert_eq!(t.level(&(50 * 10_000 + 3)), Some(2));
    let stamp = t.stamp();
    t.collapse(&big);
    let ops = t.splices(stamp).expect("kept");
    assert_eq!(ops.len(), 1_000);
    assert!(ops.iter().all(|op| matches!(op, Splice::Out(i) if *i == at + 1)));
    assert_eq!(t.len(), 100 + 99 * 100);
}

/// A folder inside a closed one may be open: it shows its children once
/// its parents do.
#[test]
fn an_open_folder_inside_a_closed_one_shows_once_its_parent_does() {
    let mut t = TreeOutline::new();
    t.rebuild([(1u32, None), (2, Some(1)), (3, Some(2)), (4, None)]);
    t.expand(&2);
    assert_eq!(t.keys(), [1, 4]);
    t.expand(&1);
    assert_eq!(t.keys(), [1, 2, 3, 4]);
    assert_eq!(t.ancestors(&3), [1, 2]);
    assert_eq!(t.position(&4), Some((2, 2)));
    t.collapse(&1);
    assert_eq!(t.keys(), [1, 4]);
    assert!(t.expanded().contains(&2), "2 stays open, hidden");
}

/// The files of the kit's tree: src/{lib.rs, ui/{view.rs}}, locked
/// (disabled)/{secret.rs}, README.
fn files() -> TreeOutline<&'static str> {
    let mut t = TreeOutline::new();
    t.rebuild([("src", None), ("lib.rs", Some("src")), ("ui", Some("src")), ("view.rs", Some("ui")), ("locked", None), ("secret.rs", Some("locked")), ("README", None)]);
    t
}

/// The APG's tree view: Right opens a closed folder, then goes into it;
/// Left closes an open folder, else goes to the parent; right to left,
/// the other way round.
#[test]
fn left_and_right_open_close_and_go_in_or_out() {
    let mut t = files();
    let off = |k: &&str| *k == "locked";
    {
        let d = TreeDelegate::new(&t).disabled(&off, DisabledBehavior::All);
        assert_eq!(d.arrow(&"src", true, false), Some(TreeMove::Expand("src")));
        assert_eq!(d.arrow(&"src", false, false), None, "a closed folder at the top: nowhere");
        assert_eq!(d.arrow(&"README", true, false), None, "an item does not open");
        assert_eq!(d.arrow(&"src", false, true), Some(TreeMove::Expand("src")), "right to left, Left opens");
    }
    t.expand(&"src");
    {
        let d = TreeDelegate::new(&t).disabled(&off, DisabledBehavior::All);
        assert_eq!(d.arrow(&"src", true, false), Some(TreeMove::Focus("lib.rs")), "into the open folder");
        assert_eq!(d.arrow(&"src", false, false), Some(TreeMove::Collapse("src")));
        assert_eq!(d.arrow(&"lib.rs", false, false), Some(TreeMove::Focus("src")), "an item goes to its parent");
        assert_eq!(d.arrow(&"ui", false, false), Some(TreeMove::Focus("src")), "a closed folder too");
        assert_eq!(d.arrow(&"lib.rs", true, true), Some(TreeMove::Focus("src")), "right to left, Right goes out");
        // Down and up what shows, past the disabled folder.
        assert_eq!(d.below(&"ui"), Some("README"));
        assert_eq!(d.above(&"README"), Some("ui"));
        assert_eq!(d.last(), Some("README"));
    }
}

/// `*` opens every closed folder beside the one focused, its own among
/// them, but not a disabled one.
#[test]
fn star_opens_the_folders_beside() {
    let t = files();
    let off = |k: &&str| *k == "locked";
    let d = TreeDelegate::new(&t).disabled(&off, DisabledBehavior::All);
    assert_eq!(d.expand_all(&"README"), ["src"]);
    let d = TreeDelegate::new(&t);
    assert_eq!(d.expand_all(&"README"), ["src", "locked"]);
}

/// Typing finds an item among those that show, from the one focused on.
#[test]
fn typing_finds_what_shows() {
    let mut t = files();
    t.expand(&"src");
    let text = |k: &&str| k.to_string();
    let d = TreeDelegate::new(&t).text(&text);
    assert_eq!(d.for_search("u", None), Some("ui"));
    assert_eq!(d.for_search("v", None), None, "view.rs is inside a closed folder");
    assert_eq!(d.for_search("l", Some(&"lib.rs")), Some("locked"));
}

/// Shift+Down in a tree of many selected extends over the items that
/// show, from the anchor; Space toggles; Ctrl+A selects all.
#[test]
fn the_keys_select_over_what_shows() {
    let mut t = files();
    t.expand(&"src");
    let d = TreeDelegate::new(&t);
    let all = |_: &&str| true;
    let none = |_: &&str| false;
    let keyed = Keyed { delegate: &d, order: &t, selectable: &all, actionable: &none };
    let mut logic = SelectionLogic::new(Mode::Multiple);
    let mut picked = Picked::none();
    let mut search = Typeahead::new();
    let options = KeyOptions { mac: false, ..KeyOptions::for_logic(&logic) };
    let mut press = |key: Key, shift: bool, focused: &'static str, logic: &mut SelectionLogic<&'static str>, picked: &mut Picked<&'static str>| {
        let mut state = KeyState { focused: Some(focused), logic, selected: picked, typeahead: &mut search, now: 0.0 };
        collection::on_key(key, Modifiers { shift, ..Modifiers::default() }, &keyed, &mut state, &options)
    };
    press(Key::Space, false, "lib.rs", &mut logic, &mut picked);
    assert_eq!(picked, Picked::Keys(BTreeSet::from(["lib.rs"])));
    let out = press(Key::Down, true, "lib.rs", &mut logic, &mut picked);
    assert_eq!(out.focus, Some("ui"));
    press(Key::Down, true, "ui", &mut logic, &mut picked);
    assert_eq!(picked, Picked::Keys(BTreeSet::from(["lib.rs", "ui", "locked"])), "view.rs does not show: the run passes it");
}

/// Rows of a grid: keys 0..n, an outline with no folders.
fn rows(n: u32) -> TreeOutline<u32> {
    let mut t = TreeOutline::new();
    t.rebuild((0..n).map(|k| (k, None)));
    t
}

/// React Aria's `GridKeyboardDelegate` in row focus: Up and Down between
/// rows, Right into the first cell and along, back to the row past the
/// end; right to left the other way; a cell keeps its column up and down.
#[test]
fn a_grid_moves_between_rows_and_cells() {
    let r = rows(4);
    let d = GridDelegate::new(&r, 3);
    assert_eq!(d.first(), Some(GridKey::Row(0)));
    assert_eq!(d.below(&GridKey::Row(0)), Some(GridKey::Row(1)));
    assert_eq!(d.above(&GridKey::Row(0)), None, "no headers take focus");
    assert_eq!(d.right(&GridKey::Row(1)), Some(GridKey::Cell(1, 0)));
    assert_eq!(d.left(&GridKey::Row(1)), Some(GridKey::Cell(1, 2)), "Left from a row: its last cell");
    assert_eq!(d.right(&GridKey::Cell(1, 2)), Some(GridKey::Row(1)), "past the end, back to the row");
    assert_eq!(d.below(&GridKey::Cell(1, 2)), Some(GridKey::Cell(2, 2)), "the same column");
    let rtl = GridDelegate::new(&r, 3).rtl(true);
    assert_eq!(rtl.right(&GridKey::Row(1)), Some(GridKey::Cell(1, 2)));
    assert_eq!(rtl.left(&GridKey::Cell(1, 1)), Some(GridKey::Cell(1, 2)));
}

/// In cell focus the row is never focused: past a row's end focus stays,
/// and Home goes to the first cell.
#[test]
fn in_cell_focus_cells_alone_take_focus() {
    let r = rows(4);
    let d = GridDelegate::new(&r, 3).mode(FocusMode::Cell);
    assert_eq!(d.first(), Some(GridKey::Cell(0, 0)));
    assert_eq!(d.right(&GridKey::Cell(1, 2)), Some(GridKey::Cell(1, 2)));
    assert_eq!(d.home(Some(&GridKey::Cell(2, 2)), false), Some(GridKey::Cell(2, 0)), "Home: the row's first cell");
    assert_eq!(d.end(Some(&GridKey::Cell(2, 0)), true), Some(GridKey::Cell(3, 2)), "Ctrl+End: the last row's last cell");
    assert_eq!(d.for_search("", None), None, "no text: nothing found");
}

/// Up from the first row reaches the headers when they take focus, and
/// Down from a header its column's cell in the first row; the headers go
/// round Left and Right.
#[test]
fn up_from_the_first_row_reaches_the_headers() {
    let r = rows(3);
    let d = GridDelegate::new(&r, 3).headers(true);
    assert_eq!(d.above(&GridKey::Cell(0, 1)), Some(GridKey::Column(1)));
    assert_eq!(d.above(&GridKey::Row(0)), Some(GridKey::Column(0)));
    assert_eq!(d.below(&GridKey::Column(2)), Some(GridKey::Cell(0, 2)));
    assert_eq!(d.right(&GridKey::Column(2)), Some(GridKey::Column(0)));
    assert_eq!(d.left(&GridKey::Column(0)), Some(GridKey::Column(2)));
}

/// Disabled rows are passed over; paging keeps the column.
#[test]
fn disabled_rows_are_passed_over_and_pages_keep_the_column() {
    let r = rows(10);
    let off = |k: &u32| *k == 1 || *k == 9;
    let d = GridDelegate::new(&r, 2).disabled(&off, DisabledBehavior::All).paging(Paging::Rows(3));
    assert_eq!(d.below(&GridKey::Row(0)), Some(GridKey::Row(2)));
    assert_eq!(d.last(), Some(GridKey::Row(8)));
    assert_eq!(d.page_below(&GridKey::Cell(2, 1)), Some(GridKey::Cell(5, 1)));
    assert_eq!(d.page_above(&GridKey::Cell(2, 1)), Some(GridKey::Cell(0, 1)));
    let d = GridDelegate::new(&r, 2).disabled(&off, DisabledBehavior::Selection);
    assert_eq!(d.below(&GridKey::Row(0)), Some(GridKey::Row(1)), "focused, not selected");
}

/// Typing finds a row by its text, from the row focused on; in cell
/// focus, its first cell.
#[test]
fn typing_finds_a_row() {
    let r = rows(4);
    let names = ["Apple", "Banana", "Blueberry", "Cherry"];
    let text = |k: &u32| names[*k as usize].to_string();
    let d = GridDelegate::new(&r, 2).text(&text);
    assert_eq!(d.for_search("b", None), Some(GridKey::Row(1)));
    assert_eq!(d.for_search("b", Some(&GridKey::Cell(1, 1))), Some(GridKey::Cell(2, 1)));
    assert_eq!(d.for_search("b", Some(&GridKey::Cell(2, 1))), Some(GridKey::Cell(1, 1)));
    let d = GridDelegate::new(&r, 2).text(&text).mode(FocusMode::Cell);
    assert_eq!(d.for_search("ch", None), Some(GridKey::Cell(3, 0)));
}

#[test]
fn focusing_a_grid_cell_restores_its_last_focused_child() {
    use craft_ui::prelude::*;
    use craft_ui::rx::{self, components::{Button, Table}};
    let mut app = craft_ui::app::Harness::rx(440.0, 220.0, |cx| {
        let entries = cx.keyed::<u32, ()>();
        cx.insert(entries, 1, ());
        rx::div().h(px(160.0)).child(Table::new(entries).label(Text::untranslated("Item controls"))
            .focus_mode(FocusMode::Cell)
            .column(|column| column.view(Text::untranslated("Actions"), |_, _| {
                rx::row().child(Button::new(Text::untranslated("First action")))
                    .child(Button::new(Text::untranslated("Second action"))).into()
            }).width(px(350.0)))).into()
    });
    app.press(Key::Tab);
    assert!(app.is_focused("@First action"));
    app.press(Key::Right);
    assert!(app.is_focused("@Second action"));
    app.focus(craft_ui::a11y::Role::Cell.labeled("First action Second action"));
    assert!(app.is_focused("@Second action"));
}

#[test]
fn the_loading_row_spans_the_table_without_a_data_row_position() {
    use craft_ui::a11y::{self, Retained, Role};
    use craft_ui::prelude::*;
    use craft_ui::rx::{self, components::Table};
    let app = Harness::rx(440.0, 250.0, |cx| {
        let stock = cx.keyed::<u32, (&'static str, u32)>();
        cx.insert(stock, 1, ("Pear", 6));
        let table = Table::new(stock).label(Text::untranslated("Stock"))
            .row_label(|_, item| Text::data(item.0))
            .column(|c| c.text(Text::untranslated("Fruit"), |_, item| Text::data(item.0)))
            .column(|c| c.text(Text::untranslated("Count"), |_, item| Text::data(item.1.to_string())))
            .loading(|_| true);
        rx::div().h(px(200.0)).child(table).into()
    });
    let tree = app.accessibility();
    let fruit = tree.iter().find(|n| n.role == Role::Row && n.name == "Pear").unwrap();
    assert_eq!(fruit.structure.row_index, Some(2));
    let loader = tree.iter().find(|n| n.role == Role::Row && n.name == "Loading more…").unwrap();
    assert_eq!(loader.structure.row_index, None);
    assert_eq!(loader.selected, None);
    let cell = tree.iter().find(|n| n.role == Role::RowHeader && n.parent == Some(loader.id)).unwrap();
    assert_eq!(cell.structure.col_span, Some(2));
    assert!(a11y::to_json(&tree).contains("\"colSpan\":2"));
    let update = a11y::to_accesskit(&Retained::new().update(tree.clone()), 1.0, true);
    let accesskit_cell = &update.nodes.iter().find(|(id, _)| id.0 == cell.id).unwrap().1;
    assert_eq!(accesskit_cell.column_span(), Some(2));
    let accesskit_loader = &update.nodes.iter().find(|(id, _)| id.0 == loader.id).unwrap().1;
    assert_eq!(accesskit_loader.row_index(), None);
}

#[test]
fn closing_a_dialog_returns_focus_to_its_own_trigger_in_a_table_cell() {
    use craft_ui::prelude::*;
    use craft_ui::rx::{self, components::{Button, Checkbox, Dialog, Table}};
    let mut app = Harness::rx(480.0, 400.0, |cx| {
        let files = cx.keyed::<u32, &'static str>();
        cx.insert(files, 1, "Games");
        let selected = cx.input(Vec::<u32>::new());
        let table = Table::new(files).label(Text::untranslated("Files")).selection(selected)
            .column(|c| c.text(Text::untranslated("Name"), |_, file| Text::data(*file)).width(px(80.0)).row_header())
            .column(|c| c.view(Text::untranslated("Actions"), |cx, _| {
                let actions = [("Open first", "First permission"), ("Open second", "Second permission"), ("Open third", "Third permission")];
                let mut buttons = rx::row().gap_1();
                for (button, title) in actions {
                    let open = cx.input(false);
                    buttons = buttons.child(Button::new(Text::untranslated(button)).on_click(move |cx| cx[open] = true))
                        .child(Dialog::new(open).title(Text::untranslated(title)).not_closable().keyboard(true)
                            .content(|cx| {
                                let agreed = cx.input(false);
                                Checkbox::new(agreed).label(Text::untranslated("Agree")).into()
                            }));
                }
                buttons.into()
            }).width(px(380.0)));
        rx::column().gap_2().child(Button::new(Text::untranslated("Before files")))
            .child(rx::div().h(px(120.0)).child(table))
            .child(Button::new(Text::untranslated("After files"))).into()
    });
    app.click("@Open second");
    app.advance(500.0);
    let tree = app.accessibility();
    let second = tree.iter().find(|n| n.role == craft_ui::a11y::Role::Dialog && n.name == "Second permission").unwrap();
    let focused = tree.iter().find(|n| n.focused).unwrap();
    let ancestors = core::iter::successors(Some(focused), |node| tree.iter().find(|p| Some(p.id) == node.parent));
    assert!(ancestors.into_iter().any(|node| node.id == second.id));
    app.press(Key::Escape).advance(500.0);
    assert!(!app.exists("@Second permission"));
    assert!(app.is_focused("@Open second"));
}

fn table_in_replace_mode() -> craft_ui::app::Harness {
    use craft_ui::prelude::*;
    use craft_ui::rx::{self, components::Table};
    Harness::rx(420.0, 250.0, |cx| {
        let fruit = cx.keyed::<u32, &'static str>();
        for (key, label) in [(1, "Apple"), (2, "Pear"), (3, "Plum")] {
            cx.insert(fruit, key, label);
        }
        let picked = cx.input(Vec::<u32>::new());
        let table = Table::new(fruit).label(Text::untranslated("Fruit"))
            .selection(picked).behavior(Behavior::Replace).mac_keys(false)
            .row_label(|_, label| Text::data(*label))
            .column(|c| c.text(Text::untranslated("Name"), |_, label| Text::data(*label)));
        rx::div().h(px(200.0)).child(table).into()
    })
}

fn selected_table_rows(app: &craft_ui::app::Harness) -> Vec<String> {
    use craft_ui::a11y::Role;
    app.accessibility().into_iter()
        .filter(|node| node.role == Role::Row && node.selected == Some(true))
        .map(|node| node.name)
        .collect()
}

#[test]
fn table_checkboxes_extend_selection_by_pointer_and_keyboard() {
    use craft_ui::input::{Host, Input};
    use craft_ui::prelude::*;
    use craft_ui::rx::{self, components::Table};
    let mut app = Harness::rx(420.0, 300.0, |cx| {
        let fruit = cx.keyed::<u32, &'static str>();
        for (key, label) in [(1, "Apple"), (2, "Pear"), (3, "Plum"), (4, "Quince")] {
            cx.insert(fruit, key, label);
        }
        let picked = cx.input(Vec::<u32>::new());
        let table = Table::new(fruit).label(Text::untranslated("Fruit")).checked(picked)
            .row_label(|_, label| Text::data(*label))
            .column(|c| c.text(Text::untranslated("Name"), |_, label| Text::data(*label)));
        rx::div().h(px(240.0)).child(table).into()
    });
    let check = |label| Role::Checkbox.labeled(label);
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    app.click(check("Apple"));
    assert_eq!(selected_table_rows(&app), ["Apple"]);

    app.send(Input::ShiftClick(check("Plum").into())).unwrap();
    assert_eq!(selected_table_rows(&app), ["Apple", "Pear", "Plum"]);

    app.focus(check("Pear")).press_with(Key::Space, shift);
    assert_eq!(selected_table_rows(&app), ["Apple", "Pear"]);

    app.click(check("Quince"));
    assert_eq!(selected_table_rows(&app), ["Apple", "Pear", "Quince"]);
}

#[test]
fn replace_tables_select_rows_without_rendering_checkboxes() {
    use craft_ui::a11y::Role;
    let mut app = table_in_replace_mode();
    let tree = app.accessibility();
    assert!(!tree.iter().any(|node| node.role == Role::Checkbox));
    assert_eq!(tree.iter().filter(|node| node.role == Role::Row && node.selected == Some(false)).count(), 3);
    app.click("@Apple");
    assert_eq!(selected_table_rows(&app), ["Apple"]);
}

#[test]
fn modified_mouse_and_keyboard_presses_toggle_in_a_replace_table() {
    let mut mouse = table_in_replace_mode();
    let control = Modifiers { control: true, ..Modifiers::default() };
    mouse.click_with("@Plum", control);
    assert_eq!(selected_table_rows(&mouse), ["Plum"]);
    mouse.click_with("@Pear", control);
    assert_eq!(selected_table_rows(&mouse), ["Pear", "Plum"]);
    mouse.click_with("@Pear", control);
    assert_eq!(selected_table_rows(&mouse), ["Plum"]);

    let mut keyboard = table_in_replace_mode();
    keyboard.press(Key::Tab);
    assert_eq!(selected_table_rows(&keyboard), ["Apple"]);
    keyboard.press_with(Key::Down, control).press_with(Key::Down, control).press_with(Key::Space, control);
    assert_eq!(selected_table_rows(&keyboard), ["Apple", "Plum"]);
    keyboard.press_with(Key::Up, control).press_with(Key::Space, control);
    assert_eq!(selected_table_rows(&keyboard), ["Apple", "Pear", "Plum"]);
    keyboard.press_with(Key::Space, control);
    assert_eq!(selected_table_rows(&keyboard), ["Apple", "Plum"]);
}

#[test]
fn replace_tables_replace_on_mouse_and_keyboard_but_touch_toggles() {
    use craft_ui::input::{Host, Input};
    let mut mouse = table_in_replace_mode();
    mouse.click("@Plum");
    assert_eq!(selected_table_rows(&mouse), ["Plum"]);
    mouse.click("@Pear");
    assert_eq!(selected_table_rows(&mouse), ["Pear"]);
    mouse.click("@Pear");
    assert_eq!(selected_table_rows(&mouse), ["Pear"]);

    let mut keyboard = table_in_replace_mode();
    keyboard.press(Key::Tab);
    keyboard.press(Key::Down).press(Key::Down).press(Key::Space);
    assert_eq!(selected_table_rows(&keyboard), ["Plum"]);
    keyboard.press(Key::Up).press(Key::Space);
    assert_eq!(selected_table_rows(&keyboard), ["Pear"]);
    keyboard.press(Key::Space);
    assert_eq!(selected_table_rows(&keyboard), ["Pear"]);

    let mut touch = table_in_replace_mode();
    touch.send(Input::Tap("@Plum".into())).unwrap();
    assert_eq!(selected_table_rows(&touch), ["Plum"]);
    touch.send(Input::Tap("@Pear".into())).unwrap();
    assert_eq!(selected_table_rows(&touch), ["Pear", "Plum"]);
    touch.send(Input::Tap("@Pear".into())).unwrap();
    assert_eq!(selected_table_rows(&touch), ["Plum"]);
}

#[test]
fn clicking_a_tag_groups_inner_cell_does_not_select_the_table_row() {
    use craft_ui::a11y::Role;
    use craft_ui::prelude::*;
    use craft_ui::rx::{self, components::{Table, TagGroup}};
    let mut app = Harness::rx(480.0, 240.0, |cx| {
        let files = cx.keyed::<u32, &'static str>();
        cx.insert(files, 1, "Games");
        let picked = cx.input(Vec::<u32>::new());
        let table = Table::new(files).label(Text::untranslated("Files")).selection(picked).tab_keys()
            .row_label(|_, name| Text::data(*name))
            .column(|c| c.text(Text::untranslated("Name"), |_, name| Text::data(*name)).width(px(120.0)))
            .column(|c| c.view(Text::untranslated("Tags"), |_, _| {
                TagGroup::new(|_| vec!["Adventure", "Puzzle"]).label(Text::untranslated("Games tags")).into()
            }).width(px(300.0)));
        rx::div().h(px(200.0)).child(table).into()
    });
    let target = Role::GridCell.labeled("Adventure");
    assert!(app.exists(target));
    app.click(target);
    assert!(app.accessibility().iter().any(|n| n.role == Role::Row && n.name == "Adventure" && n.focused));
    assert!(app.accessibility().iter().any(|n| n.role == Role::Row && n.name == "Games" && n.selected == Some(false)));
}

#[derive(Clone, Copy)]
enum LinkSelection { None, ToggleSingle, ToggleMultiple, ReplaceSingle, ReplaceMultiple }

fn table_with_row_links(mode: LinkSelection) -> craft_ui::app::Harness {
    use craft_ui::prelude::*;
    use craft_ui::rx::{self, components::Table};
    use craft_ui::url::Url;
    Harness::rx(440.0, 250.0, move |cx| {
        let files = cx.keyed::<u32, &'static str>();
        cx.insert(files, 1, "Project files");
        cx.insert(files, 2, "Reference files");
        let table = Table::new(files).label(Text::untranslated("Files"))
            .row_label(|_, name| Text::data(*name)).mac_keys(false)
            .row_href(|key| match key {
                1 => Some(Url::from_static("https://example.com/project")),
                2 => Some(Url::from_static("https://example.com/reference")),
                _ => None,
            })
            .column(|c| c.text(Text::untranslated("Name"), |_, label| Text::data(*label)).width(px(260.0)).row_header());
        let table = match mode {
            LinkSelection::None => table.actions_only(),
            LinkSelection::ToggleSingle => table.checked_one(cx.input(None::<u32>)),
            LinkSelection::ToggleMultiple => table.checked(cx.input(Vec::<u32>::new())),
            LinkSelection::ReplaceSingle => table.selection(cx.input(None::<u32>)).behavior(Behavior::Replace),
            LinkSelection::ReplaceMultiple => table.selection(cx.input(Vec::<u32>::new())).behavior(Behavior::Replace),
        };
        let panel = rx::div().h(px(200.0)).child(table);
        panel.into()
    })
}

#[test]
fn table_links_with_selection_disabled_open_by_click_and_enter() {
    use craft_ui::a11y::Role;
    use craft_ui::platform::take_open_requests;
    for keyboard in [false, true] {
        let mut app = table_with_row_links(LinkSelection::None);
        let rows: Vec<_> = app.accessibility().into_iter().filter(|n| n.role == Role::Row && n.href.is_some()).collect();
        assert_eq!(rows.iter().map(|n| n.href.as_deref()).collect::<Vec<_>>(), [Some("https://example.com/project"), Some("https://example.com/reference")]);
        assert!(rows.iter().all(|row| row.selected.is_none()));
        if keyboard { app.press(Key::Tab).press(Key::Enter); }
        else { app.click(Role::Row.labeled("Project files")); }
        assert_eq!(take_open_requests(), ["https://example.com/project"]);
        assert!(selected_table_rows(&app).is_empty());
    }
}

#[test]
fn toggle_tables_distinguish_opening_a_row_link_from_selecting_it() {
    use craft_ui::a11y::Role;
    use craft_ui::platform::take_open_requests;
    for (mode, both) in [(LinkSelection::ToggleSingle, false), (LinkSelection::ToggleMultiple, true)] {
        for keyboard in [false, true] {
            let mut app = table_with_row_links(mode);
            if keyboard { app.press(Key::Tab).press(Key::Enter); }
            else { app.click(Role::Row.labeled("Project files")); }
            assert_eq!(take_open_requests(), ["https://example.com/project"]);
            assert!(selected_table_rows(&app).is_empty());
            app.click(Role::Checkbox.labeled("Project files"));
            assert_eq!(selected_table_rows(&app), ["Project files"]);
            if keyboard { app.focus(Role::Table.labeled("Files")).press(Key::Down).press(Key::Space); }
            else { app.click(Role::Row.labeled("Reference files")); }
            assert!(take_open_requests().is_empty());
            let picked = selected_table_rows(&app);
            if both { assert_eq!(picked, ["Project files", "Reference files"]); }
            else { assert_eq!(picked, ["Reference files"]); }
        }
    }
}

#[test]
fn replace_tables_select_on_click_or_space_and_open_row_links_on_double_click_or_enter() {
    use craft_ui::a11y::Role;
    use craft_ui::platform::take_open_requests;
    for mode in [LinkSelection::ReplaceSingle, LinkSelection::ReplaceMultiple] {
        let row = Role::Row.labeled("Reference files");
        for keyboard in [false, true] {
            let mut app = table_with_row_links(mode);
            if keyboard {
                app.press(Key::Tab);
                app.press_with(Key::Down, Modifiers { control: true, ..Modifiers::default() }).press(Key::Space);
            }
            else { app.click(row); }
            assert!(take_open_requests().is_empty());
            assert_eq!(selected_table_rows(&app), ["Reference files"]);
            if keyboard { app.press(Key::Enter); }
            else { app.advance(600.0).click(row).click(row); }
            assert_eq!(take_open_requests(), ["https://example.com/reference"]);
        }
    }
}

/// Over a grid, the keys select rows from cells: Space in a cell selects
/// its row, Shift+Down from a cell extends over rows, Ctrl+Shift+End
/// extends to the last row, and Ctrl+A selects all.
#[test]
fn keys_in_a_grid_select_rows_from_cells() {
    let r = rows(5);
    let d = GridDelegate::new(&r, 3);
    let order = GridOrder(&r);
    let rows_only = |g: &GridKey<u32>| matches!(g, GridKey::Row(_));
    let none = |_: &GridKey<u32>| false;
    let keyed = Keyed { delegate: &d, order: &order, selectable: &rows_only, actionable: &none };
    let mut logic = SelectionLogic::new(Mode::Multiple);
    logic.behavior = Behavior::Toggle;
    let mut picked: Picked<GridKey<u32>> = Picked::none();
    let mut search = Typeahead::new();
    let options = KeyOptions { mac: false, ..KeyOptions::for_logic(&logic) };
    let mut key = |k: Key, m: Modifiers, at: GridKey<u32>, logic: &mut SelectionLogic<GridKey<u32>>, picked: &mut Picked<GridKey<u32>>| {
        let mut state = KeyState { focused: Some(at), logic, selected: picked, typeahead: &mut search, now: 0.0 };
        collection::on_key(k, m, &keyed, &mut state, &options)
    };
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    key(Key::Space, Modifiers::default(), GridKey::Cell(1, 2), &mut logic, &mut picked);
    assert_eq!(picked, Picked::Keys(BTreeSet::from([GridKey::Row(1)])));
    let out = key(Key::Down, shift, GridKey::Cell(1, 2), &mut logic, &mut picked);
    assert_eq!(out.focus, Some(GridKey::Cell(2, 2)));
    assert_eq!(picked, Picked::Keys(BTreeSet::from([GridKey::Row(1), GridKey::Row(2)])));
    let out = key(Key::End, Modifiers { shift: true, control: true, ..Modifiers::default() }, GridKey::Cell(2, 2), &mut logic, &mut picked);
    assert_eq!(out.focus, Some(GridKey::Cell(4, 2)), "Ctrl+End from a cell: the last row's last cell");
    assert_eq!(picked.keys().map(|k| k.len()), Some(4), "rows 1 to 4");
    assert_eq!(order.keys_at(0, 2), [GridKey::Row(0), GridKey::Row(1)]);
    key(Key::Char('a'), Modifiers { control: true, ..Modifiers::default() }, GridKey::Row(0), &mut logic, &mut picked);
    assert_eq!(picked, Picked::All);
}

/// A table's rows read whether they are selected or focused through the
/// core's `Members` and `Which`: a new selection reruns the rows whose
/// answer flips and no others, focus moving the two rows it leaves and
/// reaches, an equal write none.
#[test]
fn a_tables_rows_rerun_only_where_their_answer_flips() {
    use craft_ui::prelude::*;
    use craft_ui::rx::{self, components::Table};
    use std::cell::Cell;
    use std::rc::Rc;
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Ids { Seven, All, Focus }
    impl Names<kind::Id> for Ids {}
    let picks: Rc<Vec<Cell<u32>>> = Rc::new((0..50).map(|_| Cell::new(0)).collect());
    let focus: Rc<Vec<Cell<u32>>> = Rc::new((0..50).map(|_| Cell::new(0)).collect());
    let (p, f) = (picks.clone(), focus.clone());
    let mut app = Harness::rx(400.0, 4000.0, move |cx| {
        let chosen = cx.input(Picked::<u32>::none());
        let cursor = cx.input(Some(3u32));
        let data = cx.keyed::<u32, u32>();
        for k in 0..50u32 { cx.insert(data, k, k); }
        let (p, f) = (p.clone(), f.clone());
        let table = Table::new(data).selection(chosen).selected(cursor)
            .column(move |c| {
                let (p, f) = (p.clone(), f.clone());
                c.view_with_row(Text::untranslated("Row"), move |_, _, row| {
                    let (p, f, k) = (p.clone(), f.clone(), *row.key() as usize);
                    let r2 = row;
                    rx::row()
                        .child(rx::text(move |cx| { p[k].set(p[k].get() + 1); Text::data(String::from(if row.is_selected(cx) { "on" } else { "off" })) }))
                        .child(rx::text(move |cx| { f[k].set(f[k].get() + 1); Text::data(String::from(if r2.is_focused(cx) { "here" } else { "" })) }))
                        .into()
                })
            });
        rx::column()
            .child(rx::div().id(Ids::Seven).size_8().on(rx::Click, move |cx, _| cx[chosen] = Picked::Keys([7u32].into_iter().collect())))
            .child(rx::div().id(Ids::All).size_8().on(rx::Click, move |cx, _| cx[chosen] = Picked::All))
            .child(rx::div().id(Ids::Focus).size_8().on(rx::Click, move |cx, _| cx[cursor] = Some(4)))
            .child(rx::div().h(px(3500.0)).child(table))
            .into()
    });
    let counts = |runs: &Vec<Cell<u32>>| runs.iter().map(Cell::get).collect::<Vec<_>>();
    let flipped = |a: &[u32], b: &[u32]| (0..50).filter(|&i| a[i] != b[i]).collect::<Vec<_>>();
    assert!(counts(&picks).iter().all(|n| *n > 0), "every row shows");
    let before = counts(&picks);
    app.click(Ids::Seven);
    let after = counts(&picks);
    assert_eq!(flipped(&before, &after), [7], "only the row selected");
    app.click(Ids::All);
    let all = counts(&picks);
    assert_eq!(flipped(&after, &all).len(), 49, "every row but the one already on");
    app.click(Ids::All);
    assert_eq!(counts(&picks), all, "an equal write runs none");
    let before = counts(&focus);
    app.click(Ids::Focus);
    assert_eq!(flipped(&before, &counts(&focus)), [3, 4], "the row focus left and the one it reached");
    assert_eq!(counts(&picks), all, "focus moving reruns no selection");
}

/// A table keeps its source's order: a row added, removed or edited is a
/// splice of that row, the other rows staying built.
#[test]
fn a_table_follows_its_source_row_by_row() {
    use craft_ui::prelude::*;
    use craft_ui::rx::{self, components::Table};
    use std::cell::Cell;
    use std::rc::Rc;
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Ids { Add, Drop, Edit }
    impl Names<kind::Id> for Ids {}
    let built = Rc::new(Cell::new(0u32));
    let b = built.clone();
    let mut app = Harness::rx(400.0, 4000.0, move |cx| {
        let data = cx.keyed::<u32, u32>();
        for k in 0..30u32 { cx.insert(data, k, k); }
        let b = b.clone();
        let table = Table::new(data).column(move |c| {
            let b = b.clone();
            c.view(Text::untranslated("Row"), move |_, entry| { b.set(b.get() + 1); rx::text(move |cx| Text::data(cx[entry].to_string())).into() })
        });
        rx::column()
            .child(rx::div().id(Ids::Add).size_8().on(rx::Click, move |cx, _| cx.insert(data, 100, 100)))
            .child(rx::div().id(Ids::Drop).size_8().on(rx::Click, move |cx, _| { cx.remove(data, &5); }))
            .child(rx::div().id(Ids::Edit).size_8().on(rx::Click, move |cx, _| { cx.insert(data, 7, 70); }))
            .child(rx::div().h(px(3500.0)).child(table))
            .into()
    });
    let rows = |app: &Harness| app.accessibility().into_iter().filter(|n| n.role == Role::Row).count();
    assert_eq!(rows(&app), 31, "the heading's row and thirty");
    let start = built.get();
    app.click(Ids::Add);
    assert_eq!((rows(&app), built.get() - start), (32, 1), "one row built");
    app.click(Ids::Drop);
    assert_eq!((rows(&app), built.get() - start), (31, 1), "none built");
    app.click(Ids::Edit);
    assert_eq!(built.get() - start, 1, "an edit follows in place");
    assert!(app.accessibility().into_iter().any(|n| n.name == "70"));
}
