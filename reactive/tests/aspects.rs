//! Models and aspects, and panics in rules.

use craft_reactive::{model, root};
use std::cell::Cell;

model! {
    #[derive(PartialEq, Clone, Debug)]
    pub struct App: AppCells { pub title: String, pub count: u32, pub tags: Vec<String> }
}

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

model! {
    #[derive(PartialEq, Clone, Debug)]
    pub struct Editor: EditorCells { pub wrap: bool, pub size: u32, pub font: String }
}

model! {
    #[derive(PartialEq, Clone, Debug)]
    pub struct Doc: DocCells { pub title: String, #[model] pub editor: Editor, pub saved: u32 }
}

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

model! {
    #[derive(PartialEq, Clone, Debug)]
    pub struct Note: NoteCells { pub title: String, pub body: String, #[model] pub style: Editor }
}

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

model! {
    #[derive(PartialEq, Clone, Debug)]
    pub struct Sound: SoundCells, SoundFields { pub enabled: bool, pub volume: f32, pub name: String, #[model] pub editor: Editor }
}

/// Several fields borrowed mutably at once, checked by the compiler as a
/// struct's fields are: only the fields written through are marked, a
/// field only read is not, a nested model's field marks its range.
#[test]
fn fields_are_written_together_and_marked_alone() {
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
        let len = cx.write_fields(s, |mut f| {
            let a = &mut *f.enabled;
            let b = &mut *f.volume;
            *a = true;
            *b += 0.25;
            f.name.len()
        });
        assert_eq!(len, 1, "a field read, not written");
        assert_eq!(read!(cx), (true, 0.75, 1, true));
        assert_eq!(runs(), (2, 2, 1, 1), "the two written fields' readers alone");
        cx.write_fields(s, |mut f| { f.editor.wrap = false; });
        assert_eq!(read!(cx), (true, 0.75, 1, false));
        assert_eq!(runs(), (2, 2, 1, 2), "a nested model's field: its readers");
        cx.write_fields(s, |f| { let _ = *f.volume; });
        let _ = read!(cx);
        assert_eq!(runs(), (2, 2, 1, 2), "nothing written: nothing marked");
    });
}

/// A collection's entry, and a panic: the entry's fields are written
/// together; a panic marks nothing, and what was written stays.
#[test]
fn an_entrys_fields_are_written_together_and_a_panic_marks_nothing() {
    let runs = Cell::new(0);
    root(|cx| {
        let sounds = cx.keyed::<u32, Sound>();
        cx.insert(sounds, 1, Sound { enabled: false, volume: 0.1, name: "x".into(), editor: Editor { wrap: false, size: 1, font: String::new() } });
        let one = cx.entry(sounds, 1);
        let reader = cx.derive(|cx| { runs.set(runs.get() + 1); cx[one.volume] });
        assert_eq!((cx[reader], runs.get()), (0.1, 1));
        cx.write_fields(one, |mut f| { *f.volume = 0.2; *f.enabled = true; });
        assert_eq!((cx[reader], runs.get()), (0.2, 2));
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.write_fields(one, |mut f| { *f.volume = 0.3; panic!("midway"); })));
        assert!(caught.is_err());
        assert_eq!(cx.get(sounds, &1).map(|s| s.volume), Some(0.3), "the write stays");
        assert_eq!((cx[reader], runs.get()), (0.2, 2), "but is not marked, as a panicking handler's");
    });
}
