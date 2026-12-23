//! Fresh brands: a lifetime of their own per context.

use craft_planes::{Cx, Derived, Fresh, Input, Local};

#[test]
fn handles_are_bare_ids_and_contexts_many() {
    assert_eq!(std::mem::size_of::<Input<u64, Fresh<'static, 'static, 'static>>>(), 8);
    assert_eq!(std::mem::size_of::<Derived<u64, Fresh<'static, 'static, 'static>>>(), 8);
    for n in 0..100u64 {
        craft_planes::fresh(|cx| {
            let x = cx.input(n);
            let d = cx.derive(move |cx| cx[x] * 2);
            cx[x] += 1;
            assert_eq!(cx[d], 2 * (n + 1));
        });
    }
}

/// Rules, effects and cleanups may borrow what outlives the `fresh` call.
#[test]
fn rules_borrow_from_outside() {
    let table = vec![10u64, 20, 30];
    let log = std::cell::RefCell::new(Vec::new());
    let (table, seen) = (&table, &log);
    craft_planes::fresh(|cx| {
        let i = cx.input(0usize);
        let v = cx.derive(move |cx| table[cx[i]]);
        cx.effect(move |cx| cx[v], move |_, v| seen.borrow_mut().push(v));
        cx.flush();
        cx.transaction(|cx| cx[i] = 2);
        let (s, ()) = cx.scope(|cx| cx.on_cleanup(move |_| seen.borrow_mut().push(0)));
        cx.dispose(s);
    });
    assert_eq!(*log.borrow(), [10, 30, 0]);
}

#[test]
#[should_panic(expected = "made by `fresh` alone")]
fn a_fresh_context_is_made_by_fresh_alone() {
    let _ = Cx::<Local, Fresh<'static, 'static, 'static>>::new();
}

/// A shared fresh context settles on threads (scoped: its handles stay in).
#[test]
fn a_shared_fresh_context_settles() {
    let factor = &3u64;
    craft_planes::fresh_shared(|cx| {
        let x = cx.input(1u64);
        let ds: Vec<_> = (0..2_000u64).map(|i| cx.derive(move |cx| cx[x] * i * factor)).collect();
        cx.__settle_with(4, 0);
        cx[x] = 2;
        cx.__settle_with(4, 0);
        for (i, &d) in ds.iter().enumerate() { assert_eq!(cx[d], 2 * i as u64 * factor); }
    });
}

/// Scopes of a fresh context: a parent's handles in a child and a
/// grandchild, disposal, and show/hide from an effect.
#[test]
fn fresh_scopes() {
    let seen = std::cell::RefCell::new(Vec::new());
    let seen = &seen;
    craft_planes::fresh(|cx| {
        let a = cx.input(1u64);
        let (outer, ()) = cx.scope(|cx| {
            let b = cx.input(10u64);
            let ab = cx.derive(move |cx| cx[a] + cx[b]);
            cx.scope(|cx| {
                let c = cx.input(100u64);
                let abc = cx.derive(move |cx| cx[ab] + cx[c]);
                cx.effect(move |cx| cx[abc], move |_, v| seen.borrow_mut().push(v));
            });
        });
        cx.flush();
        cx.transaction(|cx| cx[a] = 2);
        cx.dispose(outer);
        cx.transaction(|cx| cx[a] = 3);
        // Show and hide from an effect of a scope.
        let shown = cx.input(true);
        let (_, ()) = cx.scope(|cx| {
            let this = cx.this().unwrap();
            let child = std::cell::Cell::new(None);
            cx.effect(move |cx| cx[shown], move |cx, on| {
                if let Some(c) = child.take() { cx.dispose(c); }
                if on {
                    let (c, ()) = cx.scope_in(this, |cx| {
                        let label = cx.derive(move |cx| cx[a] * 1000);
                        cx.effect(move |cx| cx[label], move |_, v| seen.borrow_mut().push(v));
                    });
                    child.set(Some(c));
                }
            });
        });
        cx.flush();
        cx.transaction(|cx| cx[shown] = false);
        cx.transaction(|cx| cx[a] = 4);
        cx.transaction(|cx| cx[shown] = true);
    });
    assert_eq!(*seen.borrow(), [111, 112, 3000, 4000]);
}

/// `alloc`: a value the scope owns, shared by its rules by reference,
/// dropped once when the scope ends (at the root, with the context).
#[test]
fn alloc_lives_with_its_scope() {
    use std::{cell::Cell, rc::Rc};
    struct Counted(u64, Rc<Cell<u32>>);
    impl Drop for Counted { fn drop(&mut self) { self.1.set(self.1.get() + 1) } }
    let dropped = Rc::new(Cell::new(0));
    craft_planes::fresh(|cx| {
        let x = cx.input(2u64);
        let (child, v) = cx.scope(|cx| {
            let shared = cx.alloc_owned(Counted(10, dropped.clone()));
            let a = cx.derive(move |cx| cx[x] * shared.0);
            let b = cx.derive(move |cx| cx[x] + shared.0);
            (cx[a], cx[b])
        });
        assert_eq!(v, (20, 12));
        assert_eq!(dropped.get(), 0);
        cx.dispose(child);
        assert_eq!(dropped.get(), 1, "dropped with its scope");
        let _root = cx.alloc_owned(Counted(1, dropped.clone()));
    });
    assert_eq!(dropped.get(), 2, "the root's with the context");
}

/// A parent's handle typed as a child scope's (`within`), for code of that
/// scope that names its own brand.
#[test]
fn a_parent_handle_is_typed_within_a_child() {
    use craft_planes::{Cx, Fresh, Input, Local};
    fn double<'r, 'c, 'p>(cx: &Cx<Local, Fresh<'r, 'c, 'p>>, h: Input<u64, Fresh<'r, 'c, 'p>>) -> u64 { cx[h] * 2 }
    craft_planes::fresh(|cx| {
        let x = cx.input(4u64);
        let (_, v) = cx.scope(|cx| double(cx, x.within()));
        assert_eq!(v, 8);
    });
}

/// A handler's id kept beyond its scope (`unscoped`): called while the
/// scope lives it runs; after, it does nothing.
#[test]
fn an_unscoped_handler_is_stale_after_its_scope() {
    craft_planes::fresh(|cx| {
        let n = cx.input(0u64);
        let (s, h) = cx.scope(|cx| cx.handler(move |cx, e: &u64| cx[n] += *e).unscoped());
        assert!(cx.call(h, &2));
        assert_eq!(cx[n], 2);
        cx.dispose(s);
        assert!(!cx.call(h, &5));
        assert_eq!(cx[n], 2);
    });
}

/// A fresh context's effect applied while a child scope builds (its
/// transaction ends there): what the apply makes is the context's, so its
/// handle, typed by the effect's scope, outlives the child.
#[test]
fn an_effect_applied_in_a_child_build_makes_cells_of_the_context() {
    use std::cell::Cell;
    craft_planes::fresh(|cx| {
        let x = cx.input(1u64);
        let made = cx.alloc(Cell::new(None));
        cx.effect(move |cx| cx[x], move |cx, v| if v == 2 { made.set(Some(cx.input(v * 10))) });
        cx.flush();
        let (child, ()) = cx.scope(|cx| cx.transaction(|cx| cx.set(x, 2)));
        cx.dispose(child);
        cx.flush();
        // A slot freed with the child would be reused by the next input.
        let _other = cx.input(99u64);
        let h = made.get().expect("the apply ran");
        assert_eq!(cx[h], 20);
    });
}

#[test]
fn state_structs_narrow_without_reallocating_cells() {
    #[derive(Clone, Copy)]
    struct State<'r, 's, 'p> {
        a: Input<u64, Fresh<'r, 's, 'p>, ()>,
        b: Derived<u64, Fresh<'r, 's, 'p>, ()>,
    }
    fn narrow<'r, 'p: 's, 's: 'c, 'c>(state: State<'r, 's, 'p>) -> State<'r, 'c, 's> {
        state
    }
    assert_eq!(std::mem::size_of::<Input<u64>>(), 16);
    craft_planes::fresh(|cx| {
        let a = cx.input(3u64);
        let b = cx.derive(move |cx| cx[a] * 2);
        let state = State { a, b };
        let (child, ()) = cx.scope(|cx| {
            let State { a, b } = narrow(state);
            cx[a] += 1;
            assert_eq!(cx[b], 8);
        });
        cx.dispose(child);
        assert_eq!(cx[b], 8);
    });
}
