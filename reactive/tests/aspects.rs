//! Models and aspects, and panics in rules.

use craft_reactive::{Model, root};
use std::cell::Cell;

#[derive(PartialEq, Clone, Debug, Model)]
pub struct App { pub title: String, pub count: u32, pub tags: Vec<String> }

fn app() -> App { App { title: "Tasks".into(), count: 0, tags: vec![] } }

#[test]
fn a_field_reader_reruns_only_for_its_field() {
    let title_runs = Cell::new(0);
    let whole_runs = Cell::new(0);
    root(|cx| {
        let app = cx.model(app());
        let title = cx.derive(|cx| { title_runs.set(title_runs.get() + 1); cx[app.title].len() });
        let whole = cx.derive(|cx| { whole_runs.set(whole_runs.get() + 1); cx[app].count });
        cx[app.count] += 1;
        cx[app.tags].push("x".into());
        assert_eq!((cx[title], cx[whole]), (5, 1));
        assert_eq!((title_runs.get(), whole_runs.get()), (1, 2), "count and tags do not touch the title reader");
        cx[app.title].push('!');
        assert_eq!(cx[title], 6);
        cx[app].count = 9;            // through the whole value: every aspect
        assert_eq!(cx[title], 6);
        assert_eq!(title_runs.get(), 3);
        cx.set(app.count, 9);        // equal: nothing
        assert_eq!(cx[whole], 9);
        assert_eq!(whole_runs.get(), 3, "the title write and the whole-value write, read once");
    });
}

#[test]
fn effects_watch_a_field() {
    let delivered = Cell::new(0);
    root(|cx| {
        let app = cx.model(app());
        cx.effect(|cx| cx[app.title].len(), |_, _| delivered.set(delivered.get() + 1));
        cx.transaction(|cx| cx[app.count] = 3);
        assert_eq!(delivered.get(), 1, "only at creation");
        cx.transaction(|cx| cx[app.title].clear());
        assert_eq!(delivered.get(), 2);
    });
}

#[test]
fn a_rule_that_panics_keeps_its_value_and_runs_again() {
    root(|cx| {
        let n = cx.input(1);
        let checked = cx.derive(|cx| { assert!(cx[n] < 10, "too big"); cx[n] * 2 });
        let after = cx.derive(|cx| cx[checked] + 1);
        cx[n] = 50;
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx[after]));
        assert!(caught.is_err());
        cx[n] = 3;
        assert_eq!(cx[after], 7, "the graph recovered");
    });
}

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Editor { pub wrap: bool, pub size: u32, pub font: String }

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Doc { pub title: String, #[model] pub editor: Editor, pub saved: u32 }

/// Nested models: a reader of `doc.editor.wrap` runs again for writes to
/// that field and to the editor or document as a whole, and for nothing
/// else; a reader of `doc.editor` for any of the editor's fields.
#[test]
fn a_nested_field_is_tracked_alone() {
    let (wrap_runs, editor_runs, title_runs) = (Cell::new(0), Cell::new(0), Cell::new(0));
    root(|cx| {
        let doc = cx.model(Doc { title: "Notes".into(), editor: Editor { wrap: true, size: 14, font: "Inter".into() }, saved: 0 });
        let wrap = cx.derive(|cx| { wrap_runs.set(wrap_runs.get() + 1); cx[doc.editor.wrap] });
        let editor = cx.derive(|cx| { editor_runs.set(editor_runs.get() + 1); cx[doc.editor].size });
        let title = cx.derive(|cx| { title_runs.set(title_runs.get() + 1); cx[doc.title].len() });
        macro_rules! read { ($cx:expr) => { ($cx[wrap], $cx[editor], $cx[title]) } }
        let runs = || (wrap_runs.get(), editor_runs.get(), title_runs.get());
        assert_eq!(runs(), (1, 1, 1));
        cx[doc.editor.size] = 16;
        assert_eq!(read!(cx), (true, 16, 5));
        assert_eq!(runs(), (1, 2, 1), "a sibling field: the editor's reader only");
        cx[doc.saved] += 1;
        cx[doc.editor.font].push('!');
        let _ = read!(cx);
        assert_eq!(runs(), (1, 3, 1), "another top-level field passes all three by; the font reaches the editor's");
        cx[doc.editor].wrap = false;
        let _ = read!(cx);
        assert_eq!(runs(), (2, 4, 1), "the editor as a whole: its fields' readers");
        cx[doc.editor.wrap] = true;
        let _ = read!(cx);
        assert_eq!(runs(), (3, 5, 1));
        cx[doc].title = "Ideas".into();
        assert_eq!(read!(cx), (true, 16, 5));
        assert_eq!(runs(), (4, 6, 2), "the document as a whole: everything");
    });
}

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Settings { pub volume: u32, pub muted: bool }

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Player { pub enabled: bool, #[model] pub settings: Settings, pub title: String }

fn player() -> Player { Player { enabled: false, settings: Settings { volume: 5, muted: false }, title: "a".into() } }

/// Invalidation goes up a model, never sideways: a write to a field (or a
/// nested field) reaches the readers of that field, of every model around
/// it and of the whole value; a write to a sibling passes them by. A rule
/// that reads `cx[player].settings` reads the whole player (`cx[player]`
/// is the whole value; which field is used after it is not seen), so it
/// runs again for any field; reading `cx[player.settings]` is what tracks
/// the settings alone.
#[test]
fn invalidation_goes_up_a_model_not_sideways() {
    let runs: [Cell<u32>; 5] = Default::default();
    let count = |i: usize| runs[i].set(runs[i].get() + 1);
    root(|cx| {
        let p = cx.model(player());
        let whole_settings = cx.derive(|cx| { count(0); cx[p].settings.clone() });
        let settings = cx.derive(|cx| { count(1); cx[p.settings].clone() });
        let volume = cx.derive(|cx| { count(2); cx[p.settings.volume] });
        let enabled = cx.derive(|cx| { count(3); cx[p.enabled] });
        let muted = cx.derive(|cx| { count(4); cx[p.settings.muted] });
        macro_rules! read { ($cx:expr) => { ($cx[whole_settings].volume, $cx[settings].volume, $cx[volume], $cx[enabled], $cx[muted]) } }
        let runs = || runs.each_ref().map(|r| r.get());
        assert_eq!(runs(), [1, 1, 1, 1, 1]);

        // Up: a nested field reaches its model's readers and the whole's.
        cx[p.settings.volume] = 7;
        assert_eq!(read!(cx), (7, 7, 7, false, false));
        assert_eq!(runs(), [2, 2, 2, 1, 1], "volume: its readers, the settings', the whole's; not muted's or enabled's");

        // Up: the nested model written whole reaches its fields' readers
        // (down) and the whole's (up), not a sibling field's.
        cx[p.settings] = Settings { volume: 9, muted: true };
        assert_eq!(read!(cx), (9, 9, 9, false, true));
        assert_eq!(runs(), [3, 3, 3, 1, 2], "the settings whole: every settings reader and the whole's; not enabled's");

        // Sideways: a sibling of the settings passes the settings' readers by.
        cx[p.enabled] = true;
        assert_eq!(read!(cx), (9, 9, 9, true, true));
        assert_eq!(runs(), [4, 3, 3, 2, 2], "enabled: the whole's reader and its own; not `cx[p.settings]`'s");

        // Sideways inside the nested model: muted passes volume by.
        cx[p.settings.muted] = false;
        let _ = read!(cx);
        assert_eq!(runs(), [5, 4, 3, 2, 3], "muted: its own, the settings', the whole's; not volume's");

        cx[p.title].push('b');
        let _ = read!(cx);
        assert_eq!(runs(), [6, 4, 3, 2, 3], "title: the whole's reader alone");
    });
}

/// The same for effects, which is what a binding is: an effect on
/// `cx[player.settings]` delivers for a write to a settings field, and
/// not for one to `enabled`.
#[test]
fn an_effect_on_a_nested_model_delivers_for_its_fields_only() {
    let delivered = Cell::new(Vec::<u32>::new());
    root(|cx| {
        let p = cx.model(player());
        cx.effect(|cx| cx[p.settings].volume, |_, v| { let mut d = delivered.take(); d.push(v); delivered.set(d); });
        cx.transaction(|cx| cx[p.settings.volume] = 6);
        cx.transaction(|cx| cx[p.enabled] = true);
        cx.transaction(|cx| cx[p.settings] = Settings { volume: 8, muted: true });
        assert_eq!(delivered.take(), vec![5, 6, 8], "the first run, then the two settings writes; enabled passes by");
    });
}

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Note { pub title: String, pub body: String, #[model] pub style: Editor }

fn note(title: &str) -> Note { Note { title: title.into(), body: String::new(), style: Editor { wrap: true, size: 14, font: "Inter".into() } } }

/// A collection's entries as model cells: a reader of one note's title
/// runs again for that title alone, not its body, its style, or other
/// notes; a reader of the whole note for any of its fields; iterating
/// readers for anything.
#[test]
fn an_entrys_field_is_tracked_alone() {
    let (title_runs, whole_runs, size_runs, iter_runs) = (Cell::new(0), Cell::new(0), Cell::new(0), Cell::new(0));
    root(|cx| {
        let notes = cx.keyed::<u32, Note>();
        cx.insert(notes, 1, note("Groceries"));
        cx.insert(notes, 2, note("Ideas"));
        let one = cx.entry(notes, 1);
        let two = cx.entry(notes, 2);
        let title = cx.derive(|cx| { title_runs.set(title_runs.get() + 1); cx[one.title].clone() });
        let whole = cx.derive(|cx| { whole_runs.set(whole_runs.get() + 1); cx[one].body.len() });
        let size = cx.derive(|cx| { size_runs.set(size_runs.get() + 1); cx[one.style.size] });
        let count = cx.derive(|cx| { iter_runs.set(iter_runs.get() + 1); cx.iter(notes).map(|(_, n)| n.body.len()).sum::<usize>() });
        macro_rules! read { () => { (cx[title].clone(), cx[whole], cx[size], cx[count]) } }
        let runs = || (title_runs.get(), whole_runs.get(), size_runs.get(), iter_runs.get());
        let _ = read!();
        assert_eq!(runs(), (1, 1, 1, 1));
        cx[one.body].push_str("eggs");
        assert_eq!(read!(), ("Groceries".into(), 4, 14, 4));
        assert_eq!(runs(), (1, 2, 1, 2), "the body: the whole note's reader and the iteration, not the title's");
        cx[two.title].push('!');
        cx[two.body].push_str("x");
        let _ = read!();
        assert_eq!(runs(), (1, 2, 1, 3), "another note: only the iteration");
        cx[one.style.size] = 16;
        let _ = read!();
        assert_eq!(runs(), (1, 3, 2, 4), "a nested field of the entry: its reader and the whole's");
        cx[one.title] = "Shopping".into();
        assert_eq!(read!().0, "Shopping");
        assert_eq!(runs(), (2, 4, 2, 5));
        cx[one] = note("Reset");
        let _ = read!();
        assert_eq!(runs(), (3, 5, 3, 6), "the entry whole: every reader of it");
        // Removed and inserted again: the handles read the new value.
        cx.remove(notes, &1);
        cx.insert(notes, 1, note("Back"));
        assert_eq!(cx[title], "Back");
    });
}

/// An entry's cells from a `Scratch` write a field alone, as a row's own
/// cells would, and make no nodes.
#[test]
fn an_entry_asked_for_again_writes_its_field_alone() {
    let (title_runs, body_runs) = (Cell::new(0), Cell::new(0));
    root(|cx| {
        let notes = cx.keyed::<u32, Note>();
        cx.insert(notes, 1, note("Groceries"));
        let one = cx.entry(notes, 1);
        let title = cx.derive(|cx| { title_runs.set(title_runs.get() + 1); cx[one.title].clone() });
        let body = cx.derive(|cx| { body_runs.set(body_runs.get() + 1); cx[one.body].len() });
        let _ = (cx[title].clone(), cx[body]);
        let before = cx.__node_count();
        for _ in 0..3 {
            let n = cx.entry(notes, 1);
            cx[n.body].push_str("ab");
        }
        assert_eq!((cx[title].clone(), cx[body]), ("Groceries".into(), 6));
        assert_eq!((title_runs.get(), body_runs.get()), (1, 2), "the body's reader alone");
        assert_eq!(cx.__node_count(), before, "an entry's cells make no nodes");
    });
}

#[test]
fn an_entry_s_cells_are_made_once_and_asked_for_anywhere() {
    root(|cx| {
        let notes = cx.keyed::<u32, Note>();
        cx.insert(notes, 1, note("Groceries"));
        let first = cx.entry(notes, 1);
        let again = cx.entry(notes, 1);
        assert!(core::ptr::eq(first, again), "the same cells each time");
        // In a rule, where the context only reads.
        let title = cx.derive(move |cx| cx[cx.entry(notes, 1).title].clone());
        assert_eq!(cx[title], "Groceries");
        cx[first.title] = "Errands".into();
        assert_eq!(cx[title], "Errands");
        assert_eq!(cx[first].title, "Errands", "the whole entry, as a place");
    });
}

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Sound { pub enabled: bool, pub volume: f32, pub name: String, #[model] pub editor: Editor }

/// Fields written one after another: each write marks only its field's
/// readers, a field only read is not marked, a nested model's field marks
/// its range.
#[test]
fn fields_written_in_turn_are_marked_alone() {
    let (enabled_runs, volume_runs, name_runs, wrap_runs) = (Cell::new(0), Cell::new(0), Cell::new(0), Cell::new(0));
    root(|cx| {
        let s = cx.model(Sound { enabled: false, volume: 0.5, name: "a".into(), editor: Editor { wrap: true, size: 14, font: "Inter".into() } });
        let enabled = cx.derive(|cx| { enabled_runs.set(enabled_runs.get() + 1); cx[s.enabled] });
        let volume = cx.derive(|cx| { volume_runs.set(volume_runs.get() + 1); cx[s.volume] });
        let name = cx.derive(|cx| { name_runs.set(name_runs.get() + 1); cx[s.name].len() });
        let wrap = cx.derive(|cx| { wrap_runs.set(wrap_runs.get() + 1); cx[s.editor.wrap] });
        macro_rules! read { ($cx:expr) => { ($cx[enabled], $cx[volume], $cx[name], $cx[wrap]) } }
        let runs = || (enabled_runs.get(), volume_runs.get(), name_runs.get(), wrap_runs.get());
        let _ = read!(cx);
        let len = cx[s.name].len();
        cx.transaction(|cx| {
            cx[s.enabled] = true;
            cx[s.volume] += 0.25;
        });
        assert_eq!(len, 1, "a field read, not written");
        assert_eq!(read!(cx), (true, 0.75, 1, true));
        assert_eq!(runs(), (2, 2, 1, 1), "the two written fields' readers alone");
        cx[s.editor.wrap] = false;
        assert_eq!(read!(cx), (true, 0.75, 1, false));
        assert_eq!(runs(), (2, 2, 1, 2), "a nested model's field: its readers");
    });
}

/// A collection's entry: its fields written in turn, each marking only
/// its readers.
#[test]
fn an_entrys_fields_are_written_in_turn() {
    let runs = Cell::new(0);
    root(|cx| {
        let sounds = cx.keyed::<u32, Sound>();
        cx.insert(sounds, 1, Sound { enabled: false, volume: 0.1, name: "x".into(), editor: Editor { wrap: false, size: 1, font: String::new() } });
        let one = cx.entry(sounds, 1);
        let reader = cx.derive(|cx| { runs.set(runs.get() + 1); cx[one.volume] });
        assert_eq!((cx[reader], runs.get()), (0.1, 1));
        cx[one.enabled] = true;
        assert_eq!((cx[reader], runs.get()), (0.1, 1), "another field: the volume reader stays");
        cx[one.volume] = 0.2;
        assert_eq!((cx[reader], runs.get()), (0.2, 2));
    });
}
