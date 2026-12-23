//! Fails under Miri (`cargo +nightly miri test --features std --test ..`):
//! the fields `Cx::fields` lends are `&mut`s to parts of an entry, and
//! marking one, or reading a cell of the same entry, makes a reference to
//! the whole entry: the `&mut`s (and `&`s read before) are no longer valid
//! when used next.
use craft_planes::{Model, root};

#[derive(PartialEq, Clone, Debug, Default, Model)]
pub struct Note { pub title: String, pub tags: Vec<u32> }

/// Two fields lent, a sum over the collection told of each.
#[test]
fn two_fields_written_at_once() {
    root(|cx| {
        let notes = cx.keyed::<u32, Note>();
        cx.insert(notes, 1, Note::default());
        let tags = notes.incremental_iter().map(|_, _, n| n.tags.len() as i64).sum(cx);
        assert_eq!(cx[tags], 0);
        let note = cx.cells_of(notes, &1);
        let mut lent = cx.fields(note);
        let title: &mut String = &mut lent.title;
        lent.tags.push(7);
        title.push('a');
        assert_eq!((cx[tags], cx[note.title].as_str()), (1, "a"));
    });
}

/// Two fields read at once, both still borrowed.
#[test]
fn two_fields_read_at_once() {
    root(|cx| {
        let notes = cx.keyed::<u32, Note>();
        cx.insert(notes, 1, Note { title: "a".into(), tags: vec![1] });
        let note = cx.cells_of(notes, &1);
        let (title, tags) = (&cx[note.title], &cx[note.tags]);
        assert_eq!((title.as_str(), tags.len()), ("a", 1));
    });
}

/// A writable cell's value written through a pointer made from a `&`.
#[test]
fn a_writable_cells_fields_written() {
    root(|cx| {
        let draft = cx.writable(|_| Note::default());
        cx.fields(draft).title.push('a');
        assert_eq!(cx[draft].title, "a");
    });
}
