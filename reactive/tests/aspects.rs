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
