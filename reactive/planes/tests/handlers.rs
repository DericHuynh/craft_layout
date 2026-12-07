//! Scopes from outside their build: `enter`, handlers (`handler`, `call`,
//! `has_handler`), `is_live`, and disposing one effect. Ported from
//! craft_reactive's `scopes.rs` and `lifecycle.rs`. (Values are held by
//! derived cells here: a disposed input keeps its value until its slot is
//! reused.)

use craft_planes::{root, Effect, Scope};
use std::cell::Cell;
use std::rc::Rc;

/// Counts drops.
struct Tracked(u32, Rc<Cell<u32>>);
impl PartialEq for Tracked { fn eq(&self, o: &Self) -> bool { self.0 == o.0 } }
impl Drop for Tracked { fn drop(&mut self) { self.1.set(self.1.get() + 1) } }

/// An effect re-enters its scope to make cells the scope owns: they go
/// with it.
#[test]
fn an_effect_re_enters_its_scope() {
    let freed = Rc::new(Cell::new(0));
    root(|cx| {
        let click = cx.input(0u32);
        let seen = cx.input(0u32);
        let (child, ()) = cx.scope(|cx| {
            let this = cx.this().unwrap();
            let freed = freed.clone();
            cx.effect(move |cx| cx[click], move |cx, n| if n > 0 {
                let freed = freed.clone();
                let made = cx.enter(this, |cx| { let v = cx.derive(move |_| Tracked(n, freed.clone())); cx[v].0 });
                cx[seen] = made.unwrap_or(0);
            });
        });
        cx.flush();
        cx.transaction(|cx| cx[click] = 1);
        cx.transaction(|cx| cx[click] = 2);
        assert_eq!(cx[seen], 2);
        assert!(cx.is_live(child));
        cx.dispose(child);
        assert!(!cx.is_live(child));
        assert_eq!(freed.get(), 2, "both values went with the scope");
        assert_eq!(cx.enter(child, |_| ()), None, "an ended scope is not entered");
    });
}

/// A host keeps a plain id and calls it; the handler runs in its scope;
/// once the scope ends the id does nothing.
#[test]
fn a_handler_runs_in_its_scope_and_a_stale_id_does_nothing() {
    let freed = Rc::new(Cell::new(0));
    root(|cx| {
        let total = cx.input(0i32);
        let made = freed.clone();
        let (child, click) = cx.scope(|cx| {
            cx.handler(move |cx, by: &i32| {
                cx[total] += *by;
                // What it makes belongs to its scope: freed with it.
                let m = made.clone();
                let d = cx.derive(move |_| Tracked(0, m.clone()));
                let _ = &cx[d];
            })
        });
        assert!(cx.call(click, &5));
        assert!(cx.call(click, &2));
        assert_eq!(cx[total], 7);
        assert!(cx.has_handler(click));
        assert_eq!(freed.get(), 0);
        cx.dispose(child);
        assert_eq!(freed.get(), 2, "what the handler made went with the scope");
        assert!(!cx.has_handler(click));
        assert!(!cx.call(click, &100), "stale: does nothing");
        assert_eq!(cx[total], 7);
    });
}

/// A handler that ends its own scope keeps running on valid memory; the
/// scope's cells go once it returns, and the id is stale after.
#[test]
fn a_handler_may_dispose_its_own_scope() {
    let freed = Rc::new(Cell::new(0));
    root(|cx| {
        let slot = cx.input(None::<Scope>);
        let seen = cx.input(0u32);
        let f = freed.clone();
        let (child, close) = cx.scope(|cx| {
            let mine = cx.derive(move |_| Tracked(41, f.clone()));
            cx.handler(move |cx, (): &()| {
                let me = cx[slot].expect("set");
                cx.dispose(me);
                // Still valid: freed when the outermost transaction ends.
                cx[seen] = 1;
                let _ = mine;
            })
        });
        cx.transaction(|cx| cx[slot] = Some(child));
        assert!(cx.call(close, &()));
        assert_eq!(cx[seen], 1);
        assert!(!cx.call(close, &()));
        assert!(!cx.is_live(child));
        assert_eq!(freed.get(), 0, "its cell never computed: nothing to drop");
    });
}

/// A freed slot is reused by a later handler; the old id stays stale and
/// does not run the new one.
#[test]
fn a_reused_slot_does_not_answer_an_old_id() {
    root(|cx| {
        let log = cx.input(Vec::<&'static str>::new());
        let (first, old) = cx.scope(|cx| cx.handler(move |cx, (): &()| cx[log].push("old")));
        cx.dispose(first);
        let (_second, new) = cx.scope(|cx| cx.handler(move |cx, (): &()| cx[log].push("new")));
        assert!(!cx.call(old, &()));
        assert!(cx.call(new, &()));
        assert_eq!(cx[log], ["new"]);
    });
}

/// A handler calling itself (through the host) does not run again.
#[test]
fn a_handler_is_not_reentered() {
    root(|cx| {
        let n = cx.input(0u32);
        let me = cx.input(None::<craft_planes::Handler<()>>);
        let h = cx.handler(move |cx, (): &()| {
            cx[n] += 1;
            let again = cx[me].unwrap();
            assert!(!cx.call(again, &()), "already running");
        });
        cx[me] = Some(h);
        assert!(cx.call(h, &()));
        assert!(cx.call(h, &()));
        assert_eq!(cx[n], 2);
    });
}

/// A disposed effect never runs again; one may dispose itself; a stale
/// handle (its slot reused) disposes nothing.
#[test]
fn a_disposed_effect_never_runs_again() {
    let runs = Rc::new(Cell::new(0));
    root(|cx| {
        let n = cx.input(0);
        let r = runs.clone();
        let effect = cx.effect(move |cx| cx[n], move |_, _| r.set(r.get() + 1));
        cx.transaction(|cx| cx[n] += 1);
        cx.dispose(effect);
        cx.transaction(|cx| cx[n] += 1);
        cx.dispose(effect);
        assert_eq!(runs.get(), 1);
        // An effect that disposes itself on its second run.
        let me: Rc<Cell<Option<Effect>>> = Rc::new(Cell::new(None));
        let (seen, r) = (me.clone(), runs.clone());
        let once = cx.effect(move |cx| cx[n], move |cx, _| {
            r.set(r.get() + 10);
            if r.get() > 20 && let Some(me) = seen.get() { cx.dispose(me) }
        });
        me.set(Some(once));
        cx.transaction(|cx| cx[n] += 1);
        cx.transaction(|cx| cx[n] += 1);
        cx.transaction(|cx| cx[n] += 1);
        assert_eq!(runs.get(), 1 + 20, "the self-disposing effect twice");
        // Its slot reused by a new effect of the same closure types: the old
        // handle stops nothing.
        let r = runs.clone();
        let make = |cx: &mut craft_planes::Cx, r: Rc<Cell<u32>>| cx.effect(move |cx| cx[n], move |_, _| r.set(r.get() + 100));
        let first = make(cx, r.clone());
        cx.dispose(first);
        let second = make(cx, r);
        cx.dispose(first);
        cx.transaction(|cx| cx[n] += 1);
        assert_eq!(runs.get(), 21 + 100, "the new one ran: the stale handle stopped nothing");
        cx.dispose(second);
        cx.transaction(|cx| cx[n] += 1);
        assert_eq!(runs.get(), 121);
    });
}

/// An effect disposed alone, in a scope disposed later: nothing twice.
#[test]
fn an_effect_disposed_before_its_scope() {
    let runs = Rc::new(Cell::new(0));
    root(|cx| {
        let n = cx.input(0);
        let r = runs.clone();
        let (child, (e, keep)) = cx.scope(|cx| {
            let r2 = r.clone();
            (cx.effect(move |cx| cx[n], move |_, _| r.set(r.get() + 1)), cx.effect(move |cx| cx[n] * 2, move |_, _| r2.set(r2.get() + 10)))
        });
        cx.flush();
        assert_eq!(runs.get(), 11);
        cx.dispose(e);
        cx.transaction(|cx| cx[n] += 1);
        assert_eq!(runs.get(), 21);
        cx.dispose(child);
        cx.dispose(keep);
        cx.transaction(|cx| cx[n] += 1);
        assert_eq!(runs.get(), 21);
        // Slots reused by new effects of the scope's closure types run.
        for _ in 0..3 {
            let (c, ()) = cx.scope(|cx| { let r = runs.clone(); cx.effect(move |cx| cx[n], move |_, _| r.set(r.get() + 1000)); });
            cx.flush();
            cx.dispose(c);
        }
        assert_eq!(runs.get(), 3021);
    });
}
