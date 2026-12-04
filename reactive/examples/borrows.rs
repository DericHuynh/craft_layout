//! craft_reactive's borrow rules, all in one place: what `cx[..]` lends,
//! what can be held at once, and what the compiler rejects.
//!
//! Run: `cargo run --example borrows` (from `reactive/`). Every allowed
//! case below runs and checks itself; every rejected case is shown in a
//! comment with the error rustc gives for it (each was compiled to get it).
//!
//! The one rule behind all of them: `cx[h]` is Rust's `Index`/`IndexMut`
//! on the context. Reading borrows `cx` shared (`&cx`); writing borrows it
//! mutably (`&mut cx`). So any number of reads can be held together, a
//! write excludes everything else, and the borrow checker enforces it at
//! compile time. Nothing is checked at run time.
//!
//! The borrow errors (E0499, E0502, E0596, E0521) are rustc's own and name
//! the context (`*cx`), not the index: a library cannot reword them. The
//! errors craft_reactive can word are its trait bounds': an index that is
//! not a handle, and a write to one that is read-only.
//! `cargo craft check` (`reactive/check/`) adds a note to each of the
//! borrow errors below saying what to write instead.
//!
//! | Wanted | How |
//! |---|---|
//! | read several cells at once | `&cx[a]` and `&cx[b]` together |
//! | write one cell | `cx[a] = ..`, `cx[a] += ..`, `&mut cx[a]` |
//! | write two cells | one after the other, or a transaction |
//! | write two fields of one model at once | `cx.write_fields(model, |mut f| ..)` |
//! | write a model whole | `&mut cx[model]` (all its fields' readers run) |
//! | write from a rule | not possible: a rule gets `&Cx`; use an effect or handler |
//! | keep a handle past its root or scope | not possible: handles borrow their scope |

use craft_reactive::{model, root};

model! {
    /// A model: each field is a handle of its own. The third name makes
    /// `write_fields` available for it.
    #[derive(Clone, PartialEq, Debug)]
    pub struct Settings: SettingsCells, SettingsFields { pub enabled: bool, pub volume: f32, pub name: String }
}

fn main() {
    root(|cx| {
        let x = cx.input(1u32);
        let y = cx.input(2u32);
        let text = cx.input(String::from("hello"));
        let settings = cx.model(Settings { enabled: false, volume: 0.5, name: "out".into() });

        // --- Reading: shared borrows, as many as you like -------------------

        // Allowed: two reads held at once. `cx[h]` here is `&cx`.
        let a = &cx[x];
        let b = &cx[y];
        assert_eq!(a + b, 3);

        // Allowed: reads of fields and of the whole model together.
        let (on, whole) = (&cx[settings.enabled], &cx[settings]);
        assert_eq!(*on, whole.enabled);

        // --- Writing: one mutable borrow at a time --------------------------

        // Allowed: writes one after another; each ends before the next.
        cx[x] = 10;
        cx[y] += 5;
        assert_eq!((cx[x], cx[y]), (10, 7));

        // Allowed: a held `&mut`, used, then dropped before the next borrow.
        let s = &mut cx[text];
        s.push_str(", world");
        s.make_ascii_uppercase();
        assert_eq!(cx[text], "HELLO, WORLD");

        // Allowed: any Rust operation through the `&mut`: take, swap, retain.
        let old = core::mem::take(&mut cx[text]);
        assert_eq!((old.as_str(), cx[text].as_str()), ("HELLO, WORLD", ""));

        // Allowed: read into a value first, then write another cell with it.
        let n = cx[x];
        cx[y] = n * 2;
        assert_eq!(cx[y], 20);

        // Rejected: two cells mutably at once. Both borrow all of `cx`:
        //     let a = &mut cx[x];
        //     let b = &mut cx[y];
        //     *a += *b;
        // error[E0499]: cannot borrow `*cx` as mutable more than once at a time

        // Rejected: holding a read while writing anything.
        //     let a = &cx[x];
        //     cx[y] = 3;
        //     let _ = *a;
        // error[E0502]: cannot borrow `*cx` as mutable because it is also borrowed as immutable

        // Rejected: holding a write while reading anything.
        //     let a = &mut cx[x];
        //     let b = &cx[y];
        //     *a = *b;
        // error[E0502]: cannot borrow `*cx` as immutable because it is also borrowed as mutable

        // A borrow ends at its last use (Rust's non-lexical lifetimes), so
        // this is allowed: `a` is no longer used when `b` is taken.
        let a = &mut cx[x];
        *a += 1;
        let b = &mut cx[y];
        *b += 1;
        assert_eq!((cx[x], cx[y]), (11, 21));

        // --- Several writes as one change -----------------------------------

        // Allowed: a transaction. Each write still borrows in turn; readers
        // and effects see all of them together, once, at the end.
        cx.transaction(|cx| {
            cx[x] = 0;
            cx[y] = 0;
        });
        assert_eq!((cx[x], cx[y]), (0, 0));

        // --- Models: fields, the whole, and fields together -----------------

        // Allowed: one field, through its handle: only that field's readers
        // run again.
        cx[settings.volume] += 0.25;

        // Rejected: two fields with `cx[..]`, though they are disjoint: each
        // index borrows all of `cx`, so the compiler cannot see they differ.
        //     let a = &mut cx[settings.enabled];
        //     let b = &mut cx[settings.volume];
        //     *a = *b > 0.0;
        // error[E0499]: cannot borrow `*cx` as mutable more than once at a time

        // Allowed: two fields at once with `write_fields`. Each field is a
        // `FieldMut`; the compiler checks they are different fields, as for
        // any struct's. Only the fields written through are marked.
        cx.write_fields(settings, |mut f| {
            let a = &mut *f.enabled;
            let b = &mut *f.volume;
            *a = true;
            *b += 0.25;
            // Reading a field marks nothing.
            assert_eq!(f.name.as_str(), "out");
        });
        assert_eq!((cx[settings.enabled], cx[settings.volume]), (true, 1.0));

        // Rejected: the same field twice inside `write_fields`.
        //     cx.write_fields(settings, |mut s| {
        //         let a = &mut *s.volume;
        //         let b = &mut *s.volume;
        //         *a += *b;
        //     });
        // error[E0499]: cannot borrow `s.volume` as mutable more than once at a time

        // Rejected: `cx` inside `write_fields`: it is lent to the call.
        //     cx.write_fields(settings, |mut s| { *s.volume = cx[y] as f32; });
        // error[E0502]: cannot borrow `*cx` as mutable because it is also borrowed as immutable
        // Read what you need first:
        let level = cx[y] as f32;
        cx.write_fields(settings, |mut s| { *s.volume = level; });

        // Allowed: the whole model in one borrow, its fields side by side.
        // Every reader of any field runs again.
        let whole = &mut cx[settings];
        whole.enabled = false;
        whole.volume = whole.volume.max(0.5);
        assert!(!cx[settings.enabled]);

        // --- Rules, effects and handlers -------------------------------------

        // A rule (`derive`) gets `&Cx`: it can read, never write. Reads in it
        // are tracked: it runs again when they change.
        let doubled = cx.derive(move |cx| cx[x] * 2);
        cx[x] = 4;
        assert_eq!(cx[doubled], 8);

        // Rejected: writing in a rule.
        //     cx.derive(move |cx| { cx[x] += 1; 0u32 });
        // error[E0596]: cannot borrow `*cx` as mutable, as it is behind a `&` reference

        // Allowed: an effect computes from `&Cx`, then applies with `&mut Cx`,
        // after the change settles: that is where writes in response go.
        cx.effect(move |cx| cx[x], move |cx, now| cx[y] = now + 100);
        cx[x] = 5;
        cx.transaction(|_| {});
        assert_eq!(cx[y], 105);

        // Rejected: writing a derived value through the index. Rustc's own
        // message, which no library can change:
        //     cx[doubled] = 3;
        // error[E0594]: cannot assign to data in an index of `Cx<'_, '_>`
        // The same through a method says why, in craft_reactive's words:
        //     cx.set(doubled, 3);
        // error[E0277]: `Derived<'_, u32>` is read-only, so it cannot be written
        //   note: a derived value is computed by its rule: write the inputs it
        //   reads, or make it with `cx.writable` to allow overrides

        // Rejected: an index that is not a handle.
        //     let n = 5u32;
        //     let _ = cx[&n];
        // error[E0277]: `u32` is not a reactive handle (as `cx[..]`'s index, it must be one)

        // Allowed: a read outside tracking, in a rule, with `untracked`.
        let peek = cx.derive(move |cx| *cx.untracked(y));
        assert_eq!(cx[peek], 105);

        // --- Handles and lifetimes ------------------------------------------

        // A handle borrows its root (or scope): it is `Copy`, closures
        // capture it freely, and it cannot outlive what made it.

        // Rejected: keeping a handle after its root ends.
        //     let mut kept = None;
        //     root(|cx| { kept = Some(cx.input(1u32)); });
        // error[E0521]: borrowed data escapes outside of closure

        // Rejected: keeping a scope's handle after its scope.
        //     let mut kept = None;
        //     let (child, _) = cx.scope(|s| { kept = Some(s.input(5u32)); });
        //     cx.dispose_scope(child);
        // error[E0521]: borrowed data escapes outside of closure

        // Allowed: a scope's handles used inside it, its cells freed with it.
        let (child, total) = cx.scope(|s| {
            let local = s.input(7u32);
            let sum = s.derive(move |cx| cx[local] + cx[x]);
            s[local] += 1;
            s[sum]
        });
        assert_eq!(total, 13);
        cx.dispose_scope(child);
    });
    println!("borrows: every allowed case ran; every rejected case is a compile error (see comments)");
}
