//! Models (`#[derive(Model)]`): fields tracked alone, nested models,
//! `cx.fields`. Ported from craft_reactive's `tests/aspects.rs` (its
//! entry and writable-model tests wait for those features). In a fresh
//! context, as there, rules borrow from around the call.

use craft_planes::{Model, fresh as root};
use std::cell::Cell;

#[derive(PartialEq, Clone, Debug, Model)]
pub struct App { pub title: String, pub count: u32, pub tags: Vec<String> }

fn app() -> App { App { title: "Tasks".into(), count: 0, tags: vec![] } }

#[test]
fn a_field_reader_reruns_only_for_its_field() {
    let title_runs = &Cell::new(0);
    let whole_runs = &Cell::new(0);
    root(|cx| {
        let app = cx.model(app());
        let title = cx.derive(move |cx| { title_runs.set(title_runs.get() + 1); cx[app.title].len() });
        let whole = cx.derive(move |cx| { whole_runs.set(whole_runs.get() + 1); cx[app].count });
        // Derived cells run when first read (craft_reactive's at creation).
        let _ = (cx[title], cx[whole]);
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
    let delivered = &Cell::new(0);
    root(|cx| {
        let app = cx.model(app());
        cx.effect(move |cx| cx[app.title].len(), move |_, _| delivered.set(delivered.get() + 1));
        cx.flush();
        cx.transaction(|cx| cx[app.count] = 3);
        assert_eq!(delivered.get(), 1, "only at creation");
        cx.transaction(|cx| cx[app.title].clear());
        assert_eq!(delivered.get(), 2);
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
    let (wrap_runs, editor_runs, title_runs) = (&Cell::new(0), &Cell::new(0), &Cell::new(0));
    root(|cx| {
        let doc = cx.model(Doc { title: "Notes".into(), editor: Editor { wrap: true, size: 14, font: "Inter".into() }, saved: 0 });
        let wrap = cx.derive(move |cx| { wrap_runs.set(wrap_runs.get() + 1); cx[doc.editor.wrap] });
        let editor = cx.derive(move |cx| { editor_runs.set(editor_runs.get() + 1); cx[doc.editor].size });
        let title = cx.derive(move |cx| { title_runs.set(title_runs.get() + 1); cx[doc.title].len() });
        macro_rules! read { ($cx:expr) => { ($cx[wrap], $cx[editor], $cx[title]) } }
        let runs = || (wrap_runs.get(), editor_runs.get(), title_runs.get());
        let _ = read!(cx);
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
    let runs: &[Cell<u32>; 5] = &Default::default();
    let count = |i: usize| runs[i].set(runs[i].get() + 1);
    root(|cx| {
        let p = cx.model(player());
        let whole_settings = cx.derive(move |cx| { count(0); cx[p].settings.clone() });
        let settings = cx.derive(move |cx| { count(1); cx[p.settings].clone() });
        let volume = cx.derive(move |cx| { count(2); cx[p.settings.volume] });
        let enabled = cx.derive(move |cx| { count(3); cx[p.enabled] });
        let muted = cx.derive(move |cx| { count(4); cx[p.settings.muted] });
        macro_rules! read { ($cx:expr) => { ($cx[whole_settings].volume, $cx[settings].volume, $cx[volume], $cx[enabled], $cx[muted]) } }
        let runs = || runs.each_ref().map(|r| r.get());
        let _ = read!(cx);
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
    let delivered = &Cell::new(Vec::<u32>::new());
    root(|cx| {
        let p = cx.model(player());
        cx.effect(move |cx| cx[p.settings].volume, move |_, v| { let mut d = delivered.take(); d.push(v); delivered.set(d); });
        cx.flush();
        cx.transaction(|cx| cx[p.settings.volume] = 6);
        cx.transaction(|cx| cx[p.enabled] = true);
        cx.transaction(|cx| cx[p.settings] = Settings { volume: 8, muted: true });
        assert_eq!(delivered.take(), vec![5, 6, 8], "the first run, then the two settings writes; enabled passes by");
    });
}

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Sound { pub enabled: bool, pub volume: f32, pub name: String, #[model] pub editor: Editor }

/// Fields written one after another: each write marks only its field's
/// readers, a field only read is not marked, a nested model's field marks
/// its range.
#[test]
fn fields_written_in_turn_are_marked_alone() {
    let (enabled_runs, volume_runs, name_runs, wrap_runs) = (&Cell::new(0), &Cell::new(0), &Cell::new(0), &Cell::new(0));
    root(|cx| {
        let s = cx.model(Sound { enabled: false, volume: 0.5, name: "a".into(), editor: Editor { wrap: true, size: 14, font: "Inter".into() } });
        let enabled = cx.derive(move |cx| { enabled_runs.set(enabled_runs.get() + 1); cx[s.enabled] });
        let volume = cx.derive(move |cx| { volume_runs.set(volume_runs.get() + 1); cx[s.volume] });
        let name = cx.derive(move |cx| { name_runs.set(name_runs.get() + 1); cx[s.name].len() });
        let wrap = cx.derive(move |cx| { wrap_runs.set(wrap_runs.get() + 1); cx[s.editor.wrap] });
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

/// `cx.fields`: several fields borrowed mutably at once, destructured as
/// the model. Only the fields written through are marked, a field only
/// read is not, and a nested model's field marks its own leaf alone.
#[test]
fn fields_lent_together_mark_only_what_is_written() {
    let (enabled_runs, volume_runs, name_runs, wrap_runs, whole_runs) = (&Cell::new(0), &Cell::new(0), &Cell::new(0), &Cell::new(0), &Cell::new(0));
    root(|cx| {
        let s = cx.model(Sound { enabled: false, volume: 0.5, name: "a".into(), editor: Editor { wrap: true, size: 14, font: "Inter".into() } });
        let enabled = cx.derive(move |cx| { enabled_runs.set(enabled_runs.get() + 1); cx[s.enabled] });
        let volume = cx.derive(move |cx| { volume_runs.set(volume_runs.get() + 1); cx[s.volume] });
        let name = cx.derive(move |cx| { name_runs.set(name_runs.get() + 1); cx[s.name].len() });
        let wrap = cx.derive(move |cx| { wrap_runs.set(wrap_runs.get() + 1); cx[s.editor.wrap] });
        let whole = cx.derive(move |cx| { whole_runs.set(whole_runs.get() + 1); cx[s].editor.size });
        macro_rules! read { ($cx:expr) => { ($cx[enabled], $cx[volume], $cx[name], $cx[wrap], $cx[whole]) } }
        let runs = || (enabled_runs.get(), volume_runs.get(), name_runs.get(), wrap_runs.get(), whole_runs.get());
        let _ = read!(cx);
        {
            let SoundMut { mut enabled, mut volume, name, .. } = cx.fields(s);
            *enabled = true;
            *volume += name.len() as f32 * 0.25;
            fn halve(v: &mut f32) { *v /= 2.0; }
            halve(&mut volume);
        }
        assert_eq!(read!(cx), (true, 0.375, 1, true, 14));
        assert_eq!(runs(), (2, 2, 1, 1, 2), "the two written fields' readers and the whole's; the name only read");
        {
            let SoundMut { editor: EditorMut { mut wrap, .. }, .. } = cx.fields(s);
            *wrap = false;
        }
        assert_eq!(read!(cx), (true, 0.375, 1, false, 14));
        assert_eq!(runs(), (2, 2, 1, 2, 3), "a nested model's field: its reader and the whole's");
        { let SoundMut { volume, .. } = cx.fields(s); let _ = *volume; }
        let _ = read!(cx);
        assert_eq!(runs(), (2, 2, 1, 2, 3), "nothing written: nothing marked");
    });
}

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Wide { pub f0: u32, pub f1: u32, pub f2: u32, pub f3: u32, pub f4: u32, pub f5: u32, pub f6: u32, pub f7: u32, pub f8: u32, pub f9: u32, pub f10: u32, pub f11: u32, pub f12: u32, pub f13: u32, pub f14: u32, pub f15: u32, pub f16: u32, pub f17: u32, pub f18: u32, pub f19: u32, pub f20: u32, pub f21: u32, pub f22: u32, pub f23: u32, pub f24: u32, pub f25: u32, pub f26: u32, pub f27: u32, pub f28: u32, pub f29: u32, pub f30: u32, pub f31: u32, pub f32: u32, pub f33: u32, pub f34: u32, pub f35: u32, pub f36: u32, pub f37: u32, pub f38: u32, pub f39: u32, pub f40: u32, pub f41: u32, pub f42: u32, pub f43: u32, pub f44: u32, pub f45: u32, pub f46: u32, pub f47: u32, pub f48: u32, pub f49: u32, pub f50: u32, pub f51: u32, pub f52: u32, pub f53: u32, pub f54: u32, pub f55: u32, pub f56: u32, pub f57: u32, pub f58: u32, pub f59: u32, pub f60: u32, pub f61: u32, pub f62: u32, pub f63: u32, pub f64: u32, pub f65: u32, pub f66: u32, pub f67: u32, pub f68: u32, pub f69: u32 }

/// Leaf ranges are exact past 64 fields: a write to one late field runs its
/// readers only, not every late field's.
#[test]
fn a_wide_models_late_fields_are_tracked_alone() {
    let (a_runs, b_runs) = (&Cell::new(0), &Cell::new(0));
    root(|cx| {
        let w = cx.model(Wide { f0: 0, f1: 0, f2: 0, f3: 0, f4: 0, f5: 0, f6: 0, f7: 0, f8: 0, f9: 0, f10: 0, f11: 0, f12: 0, f13: 0, f14: 0, f15: 0, f16: 0, f17: 0, f18: 0, f19: 0, f20: 0, f21: 0, f22: 0, f23: 0, f24: 0, f25: 0, f26: 0, f27: 0, f28: 0, f29: 0, f30: 0, f31: 0, f32: 0, f33: 0, f34: 0, f35: 0, f36: 0, f37: 0, f38: 0, f39: 0, f40: 0, f41: 0, f42: 0, f43: 0, f44: 0, f45: 0, f46: 0, f47: 0, f48: 0, f49: 0, f50: 0, f51: 0, f52: 0, f53: 0, f54: 0, f55: 0, f56: 0, f57: 0, f58: 0, f59: 0, f60: 0, f61: 0, f62: 0, f63: 0, f64: 0, f65: 0, f66: 0, f67: 0, f68: 0, f69: 0 });
        let a = cx.derive(move |cx| { a_runs.set(a_runs.get() + 1); cx[w.f66] });
        let b = cx.derive(move |cx| { b_runs.set(b_runs.get() + 1); cx[w.f69] });
        let _ = (cx[a], cx[b]);
        cx[w.f69] = 3;
        { let WideMut { mut f68, .. } = cx.fields(w); *f68 = 1; }
        assert_eq!((cx[a], cx[b]), (0, 3));
        assert_eq!((a_runs.get(), b_runs.get()), (1, 2), "f69 and f68 pass f66's reader by");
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
    let (title_runs, whole_runs, size_runs, iter_runs) = (&Cell::new(0), &Cell::new(0), &Cell::new(0), &Cell::new(0));
    root(|cx| {
        let notes = cx.keyed::<u32, Note>();
        cx.insert(notes, 1, note("Groceries"));
        cx.insert(notes, 2, note("Ideas"));
        let one = cx.entry(notes, &1);
        let two = cx.entry(notes, &2);
        let title = cx.derive(move |cx| { title_runs.set(title_runs.get() + 1); cx[one.title].clone() });
        let whole = cx.derive(move |cx| { whole_runs.set(whole_runs.get() + 1); cx[one].body.len() });
        let size = cx.derive(move |cx| { size_runs.set(size_runs.get() + 1); cx[one.style.size] });
        let count = cx.derive(move |cx| { iter_runs.set(iter_runs.get() + 1); cx.iter(notes).map(|(_, n)| n.body.len()).sum::<usize>() });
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
    let (title_runs, body_runs) = (&Cell::new(0), &Cell::new(0));
    root(|cx| {
        let notes = cx.keyed::<u32, Note>();
        cx.insert(notes, 1, note("Groceries"));
        let one = cx.entry(notes, &1);
        let title = cx.derive(move |cx| { title_runs.set(title_runs.get() + 1); cx[one.title].clone() });
        let body = cx.derive(move |cx| { body_runs.set(body_runs.get() + 1); cx[one.body].len() });
        let _ = (cx[title].clone(), cx[body]);
        for _ in 0..3 {
            let n = cx.entry(notes, &1);
            cx[n.body].push_str("ab");
        }
        assert_eq!((cx[title].clone(), cx[body]), ("Groceries".into(), 6));
        assert_eq!((title_runs.get(), body_runs.get()), (1, 2), "the body's reader alone");
    });
}

#[test]
fn an_entry_s_cells_are_made_once_and_asked_for_anywhere() {
    root(|cx| {
        let notes = cx.keyed::<u32, Note>();
        cx.insert(notes, 1, note("Groceries"));
        let first = cx.entry(notes, &1);
        let again = cx.entry(notes, &1);
        assert!(first.__whole.raw_eq(again.__whole), "the same cells each time");
        // In a rule, where the context only reads.
        let title = cx.derive(move |cx| cx[cx.entry(notes, &1).title].clone());
        assert_eq!(cx[title], "Groceries");
        cx[first.title] = "Errands".into();
        assert_eq!(cx[title], "Errands");
        assert_eq!(cx[first].title, "Errands", "the whole entry, as a place");
    });
}

/// A collection's entry: its fields written in turn, each marking only
/// its readers.
#[test]
fn an_entrys_fields_are_written_in_turn() {
    let runs = &Cell::new(0);
    root(|cx| {
        let sounds = cx.keyed::<u32, Sound>();
        cx.insert(sounds, 1, Sound { enabled: false, volume: 0.1, name: "x".into(), editor: Editor { wrap: false, size: 1, font: String::new() } });
        let one = cx.entry(sounds, &1);
        let reader = cx.derive(move |cx| { runs.set(runs.get() + 1); cx[one.volume] });
        assert_eq!((cx[reader], runs.get()), (0.1, 1));
        cx[one.enabled] = true;
        assert_eq!((cx[reader], runs.get()), (0.1, 1), "another field: the volume reader stays");
        cx[one.volume] = 0.2;
        assert_eq!((cx[reader], runs.get()), (0.2, 2));
    });
}

/// A collection's entry: its fields lent together; a written field marks
/// the entry's readers of it, and the collection's iteration and folds.
#[test]
fn an_entrys_fields_are_lent_together() {
    let (volume_runs, enabled_runs) = (&Cell::new(0), &Cell::new(0));
    root(|cx| {
        let sounds = cx.keyed::<u32, Sound>();
        let sound = |volume: f32| Sound { enabled: false, volume, name: "x".into(), editor: Editor { wrap: false, size: 1, font: String::new() } };
        cx.insert(sounds, 1, sound(0.1));
        cx.insert(sounds, 2, sound(0.3));
        let one = cx.entry(sounds, &1);
        let volume = cx.derive(move |cx| { volume_runs.set(volume_runs.get() + 1); cx[one.volume] });
        let enabled = cx.derive(move |cx| { enabled_runs.set(enabled_runs.get() + 1); cx[one.enabled] });
        let loudest = cx.derive(move |cx| cx.iter(sounds).map(|(_, s)| (s.volume * 10.0) as u32).max());
        let size = sounds.iter().map(|_: &craft_planes::Cx<craft_planes::Local, _>, _, s: &Sound| s.editor.size).sum(cx);
        assert_eq!((cx[volume], cx[enabled], cx[loudest], cx[size]), (0.1, false, Some(3), 2));
        {
            let SoundMut { mut volume, editor: EditorMut { mut size, .. }, .. } = cx.fields(one);
            *volume = 0.9;
            *size += 4;
        }
        assert_eq!((cx[volume], cx[enabled], cx[loudest], cx[size]), (0.9, false, Some(9), 6));
        assert_eq!((volume_runs.get(), enabled_runs.get()), (2, 1), "the volume's reader; not the enabled field's");
    });
}

/// A writable derive is brought up to date before its fields are lent,
/// so the write holds over what changed before it.
#[test]
fn a_writable_models_fields_are_lent_after_a_refresh() {
    root(|cx| {
        let level = cx.input(2u32);
        let editor = cx.writable(move |cx| Editor { wrap: true, size: cx[level], font: "Inter".into() });
        cx[level] = 5;
        {
            let EditorMut { mut size, .. } = cx.fields(editor);
            assert_eq!(*size, 5, "the derive ran before its fields were lent");
            *size += 1;
        }
        assert_eq!(cx[editor].size, 6);
    });
}

/// `field_of`: an input holding a model, as model cells. A field's write
/// reaches that field's readers and the input's own; a write to the input
/// reaches every field's.
#[test]
fn field_of_an_input() {
    let (title_runs, count_runs, whole_runs) = (&Cell::new(0), &Cell::new(0), &Cell::new(0));
    root(|cx| {
        let cell = cx.input(app());
        let a = cx.field_of(cell);
        let again = cx.field_of(cell);
        assert!(a.title.raw_eq(again.title), "made once");
        let title = cx.derive(move |cx| { title_runs.set(title_runs.get() + 1); cx[a.title].len() });
        let count = cx.derive(move |cx| { count_runs.set(count_runs.get() + 1); cx[a.count] });
        let whole = cx.derive(move |cx| { whole_runs.set(whole_runs.get() + 1); cx[cell].tags.len() });
        let _ = (cx[title], cx[count], cx[whole]);
        cx[a.count] += 1;
        assert_eq!((cx[title], cx[count], cx[whole]), (5, 1, 0));
        assert_eq!((title_runs.get(), count_runs.get(), whole_runs.get()), (1, 2, 2), "count: its reader and the input's, not the title's");
        cx[cell].title.push('!');
        assert_eq!((cx[title], cx[count]), (6, 1));
        assert_eq!((title_runs.get(), count_runs.get()), (2, 3), "the input written: every field's readers");
    });
}
