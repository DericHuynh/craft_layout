//! A rule that panics has the value it had: nothing of it is lost, whatever
//! kind of cell it is. (Sinks, folds of maps, effects and async cells let go
//! of the value without dropping it, one a panic.)
use craft_planes::*;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;

thread_local! {
    /// The values there are, and how many ticks until one panics.
    static LIVE: Cell<i64> = const { Cell::new(0) };
    static FUSE: Cell<i64> = const { Cell::new(-1) };
}

/// A value counted while there is one.
#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
struct V(i64);
impl V { fn new(v: i64) -> V { LIVE.set(LIVE.get() + 1); V(v) } }
impl Clone for V { fn clone(&self) -> V { V::new(self.0) } }
impl Drop for V { fn drop(&mut self) { LIVE.set(LIVE.get() - 1) } }

fn tick() {
    let n = FUSE.get();
    if n < 0 { return; }
    FUSE.set(n - 1);
    if n == 0 { resume_unwind(Box::new(())) }
}
fn add(a: &V, b: &V) -> V { tick(); V::new(a.0 + b.0) }

type Read = Box<dyn Fn(&mut Cx)>;

/// Cells that `build` makes, their rules panicking at each point in turn:
/// no value outlives the context.
fn none_left(name: &str, build: impl Fn(&mut Cx, Input<i64>, Keyed<u32, i64>) -> Read) {
    for at in 0..12 {
        root(|cx| {
            let (x, c) = (cx.input(1i64), cx.keyed::<u32, i64>());
            for k in 0..4 { cx.insert(c, k, k as i64); }
            let read = build(cx, x, c);
            let pull = |cx: &mut Cx| { let _ = catch_unwind(AssertUnwindSafe(|| { cx.flush(); read(cx) })); };
            pull(cx);
            for r in 0..6 {
                cx.set(x, r + 5);
                cx.insert(c, r as u32 % 5, r * 3);
                FUSE.set(at);
                pull(cx);
                FUSE.set(-1);
                pull(cx);
            }
        });
        assert_eq!(LIVE.replace(0), 0, "{name}, panicking at tick {at}");
    }
}

#[test]
fn no_kind_of_cell_loses_its_value() {
    none_left("a derived cell", |cx, x, _| { let d = cx.derive(move |cx| { let v = V::new(cx[x]); tick(); v }); Box::new(move |cx| { let _ = &cx[d]; }) });
    none_left("an effect", |cx, x, _| { cx.effect(move |cx| { let v = V::new(cx[x]); tick(); v }, |_, _| tick()); Box::new(|_| {}) });
    none_left("a family", |cx, x, _| { let d = cx.family(move |cx, k: &u32| { let v = V::new(cx[x] + *k as i64); tick(); v }); Box::new(move |cx| for k in 0..3 { let _ = cx.at(d, &k); }) });
    none_left("a map", |cx, x, c| { let d = cx.map(c, move |cx, _: &u32, v: &i64| { let v = V::new(cx[x] + v); tick(); v }); Box::new(move |cx| { cx.map_iter(d).count(); }) });
    none_left("a projection", |cx, x, c| { let d = cx.project(move |cx, out: &mut Draft<'_, u32, V>| out.reconcile(cx.iter(c).map(|(k, v)| { tick(); (*k, V::new(cx[x] + v)) }))); Box::new(move |cx| { cx.iter(d).count(); }) });
    none_left("a fold", |cx, x, c| { let d = c.incremental_iter().map(move |cx, _, v| { tick(); V::new(v + cx[x]) }).reduce(cx, add); Box::new(move |cx| { let _ = &cx[d]; }) });
    none_left("a max", |cx, x, c| { let d = c.incremental_iter().map(move |cx, _, v| { tick(); V::new(v + cx[x]) }).max(cx); Box::new(move |cx| { let _ = &cx[d]; }) });
    none_left("an order", |cx, x, c| { let d = c.incremental_iter().map(move |cx, _, v| { tick(); V::new(v + cx[x]) }).sort_by_key(|_, _, v| v.0).collect(cx); Box::new(move |cx| { let _ = &cx[d]; }) });
    none_left("a chain collected", |cx, x, c| { let d = c.incremental_iter().map(move |cx, _, v| { tick(); V::new(v + cx[x]) }).collect(cx); Box::new(move |cx| { cx.iter(d).count(); }) });
    none_left("groups", |cx, x, c| { let d = c.incremental_iter().map(move |cx, _, v| { tick(); V::new(v + cx[x]) }).group_by(|_, k, _| k % 2).reduce(cx, add); Box::new(move |cx| { cx.iter(d).count(); }) });
    none_left("a map's fold", |cx, x, c| { let m = cx.map(c, move |cx, _: &u32, v: &i64| { let v = V::new(cx[x] + v); tick(); v }); let d = m.incremental_iter().reduce(cx, add); Box::new(move |cx| { let _ = &cx[d]; }) });
    none_left("an async cell", |cx, x, _| { let d = cx.derive(move |cx| { let v = V::new(cx[x]); tick(); async move { tick(); v } }); Box::new(move |cx| { cx.try_read(|cx| { let _ = &cx[d]; }); }) });
}

/// An effect that failed is not told again what it was told before.
#[test]
fn a_failed_effect_hears_of_changes_alone() {
    root(|cx| {
        let (x, bad) = (cx.input(1), cx.input(false));
        let told = Rc::new(RefCell::new(vec![]));
        let t = told.clone();
        cx.effect(move |cx| { if cx[bad] { resume_unwind(Box::new(())) } cx[x] }, move |_, v| t.borrow_mut().push(v));
        cx.flush();
        cx.set(bad, true);
        assert!(catch_unwind(AssertUnwindSafe(|| cx.flush())).is_err());
        cx.set(bad, false);
        cx.flush();
        assert_eq!(*told.borrow(), [1]);
        cx.set(x, 2);
        cx.flush();
        assert_eq!(*told.borrow(), [1, 2]);
    });
}
