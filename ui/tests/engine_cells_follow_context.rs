//! Every kind of cell a component makes follows the values provided where it
//! was made, whoever reads it first and whenever it runs again.
use craft_ui::env::{self, EnvKey};
use craft_ui::prelude::*;
use craft_ui::rx::show;
use craft_ui::tasks::sleep;
use std::{cell::{Cell, RefCell}, panic::{AssertUnwindSafe, catch_unwind}, rc::Rc};

struct Density;
impl EnvKey for Density {
    type Value = u32;
    fn default() -> u32 { 1 }
}

/// Makes cells under a provided 3, shown by a rule outside it, before and
/// after `change`.
fn shown(make: impl for<'b> Fn(&mut Ui<'b>, Input<'b, u32>) -> Box<dyn Fn(&Ctx<'b>) -> u32 + 'b> + 'static) -> [Vec<String>; 2] { shown_after(0.0, make) }

/// The same, `ms` after the change.
fn shown_after(ms: f64, make: impl for<'b> Fn(&mut Ui<'b>, Input<'b, u32>) -> Box<dyn Fn(&Ctx<'b>) -> u32 + 'b> + 'static) -> [Vec<String>; 2] {
    let change = HostCell::new(0u32);
    let given = change.clone();
    let mut app = Harness::rx(300.0, 200.0, move |cx| {
        let n = cx.input(0u32);
        cx.effect(move |cx| given.get(cx), move |cx, v| cx[n] = v);
        let read = &*cx.alloc(RefCell::new(None));
        let ready = cx.input(false);
        column()
            .child(env::provide(Density, 3, move |cx| {
                *read.borrow_mut() = Some(make(cx, n));
                cx[ready] = true;
                text(|_| Text::data("inner"))
            }))
            .child(text(move |cx| Text::data(if cx[ready] { read.borrow().as_ref().unwrap()(cx).to_string() } else { "none".into() })))
            .into()
    });
    let before = app.texts();
    change.set(10);
    app.advance(ms);
    let _ = app.frame();
    [before.iter().map(|t| t.to_string()).collect(), app.texts().iter().map(|t| t.to_string()).collect()]
}

fn density(cx: &Ctx<'_>) -> u32 { env::get(cx, Density) }

#[test]
fn a_derived_cell() { assert_eq!(shown(|cx, n| { let d = cx.derive(move |cx| cx[n] + density(cx)); Box::new(move |cx| cx[d]) }), [["inner", "3"], ["inner", "13"]]) }
#[test]
fn a_writable_cell() { assert_eq!(shown(|cx, n| { let d = cx.writable(move |cx| cx[n] + density(cx)); Box::new(move |cx| cx[d]) }), [["inner", "3"], ["inner", "13"]]) }
#[test]
fn a_cell_made_in_place() { assert_eq!(shown(|cx, n| { let d = cx.derive_in_place(0, move |cx, out| { *out = cx[n] + density(cx); true }); Box::new(move |cx| cx[d]) }), [["inner", "3"], ["inner", "13"]]) }
#[test]
fn a_family() { assert_eq!(shown(|cx, n| { let d = cx.family(move |cx, _: &u32| cx[n] + density(cx)); Box::new(move |cx| *cx.at(d, &0)) }), [["inner", "3"], ["inner", "13"]]) }
#[test]
fn a_recursive_family() { assert_eq!(shown(|cx, n| { let d = cx.recursive_family(move |cx, _, _: &u32| cx[n] + density(cx)); Box::new(move |cx| *cx.at(d, &0)) }), [["inner", "3"], ["inner", "13"]]) }
#[test]
fn a_projection() { assert_eq!(shown(|cx, n| { let d = cx.project(move |cx, out| { out.insert(0u32, cx[n] + density(cx)); }); Box::new(move |cx| cx.get(d, &0).copied().unwrap_or(0)) }), [["inner", "3"], ["inner", "13"]]) }
#[test]
fn what_an_effect_told_of_a_change_reads() {
    assert_eq!(shown(|cx, n| {
        let d = cx.input(0u32);
        cx.on_change(n, move |cx| { let v = cx[n] + density(cx); cx[d] = v; });
        Box::new(move |cx| cx[d])
    }), [["inner", "0"], ["inner", "13"]])
}

/// A rule that reads an answer not here yet unwinds: what is provided
/// where it is read stays as it was.
#[test]
fn a_rule_that_waits_puts_back_its_readers_context() {
    let mut app = Harness::rx(300.0, 200.0, move |cx| {
        let slow = &*cx.alloc(Cell::new(None));
        let ready = cx.input(false);
        let seen = &*cx.alloc(Cell::new(0));
        let reader = cx.derive(move |cx| if cx[ready] { let v: u32 = cx[slow.get().unwrap()]; seen.set(density(cx)); v } else { 9 });
        let after = cx.derive(move |cx| (cx[reader], seen.get(), density(cx)));
        column()
            .child(env::provide(Density, 3, move |cx| {
                let answer = cx.derive(|_| async { sleep(1.0).await; 5u32 });
                slow.set(Some(cx.loading(move |cx| cx[answer], |_| 0)));
                cx[ready] = true;
                text(|_| Text::data("inner"))
            }))
            .child(text(move |cx| Text::data(format!("{:?}", cx[after]))))
            .into()
    });
    assert_eq!(app.texts()[1], "(0, 1, 1)");
    app.advance(50.0);
    assert_eq!(app.texts()[1], "(5, 1, 1)");
}

/// What the next window on the thread is built with, after a panic in
/// `part` has ended one: as at first.
fn after_a_panic(part: impl for<'b> Fn(&mut Ui<'b>) -> View<'b> + Clone + 'static) {
    let ended = catch_unwind(AssertUnwindSafe(|| drop(Harness::rx(100.0, 100.0, move |_| env::provide(Density, 3, part.clone())))));
    assert!(ended.is_err());
    let next = Harness::rx(100.0, 100.0, |cx| { let d = density(cx); text(move |_| Text::data(d.to_string())).into() });
    assert_eq!(next.texts(), ["1"]);
}

#[test]
fn a_rule_that_panics_leaves_no_context() {
    after_a_panic(|cx| {
        cx.effect(|cx| if density(cx) == 3 { panic!("a rule's") } else { 0u8 }, |_, _| ());
        text(|_| Text::data("x")).into()
    });
}
#[test]
fn a_component_that_panics_leaves_no_context() { after_a_panic(|_| panic!("a component's")) }

// What the engine's own methods make, through `Ui`'s `Deref`, and what
// runs long after it was made.
#[test]
fn a_catchs_fallback() { assert_eq!(shown(|cx, n| { let d = cx.catch(move |cx| Err::<u32, u32>(cx[n]), |cx, e| *e + density(cx)); Box::new(move |cx| cx[d]) }), [["inner", "3"], ["inner", "13"]]) }
#[test]
fn a_loadings_fallback() { assert_eq!(shown(|cx, n| { let d = cx.when_ready(move |_| None, move |cx| cx[n] + density(cx)); Box::new(move |cx| cx[d]) }), [["inner", "3"], ["inner", "13"]]) }
#[test]
fn a_chains_stages() {
    assert_eq!(shown(|cx, n| {
        let k = cx.keyed::<u32, u32>();
        cx.insert(k, 0, 0);
        let d = k.incremental_iter().filter(|cx, _, _| density(cx) == 3).map(move |cx, _, v| *v + cx[n] + density(cx)).sum(cx);
        Box::new(move |cx| cx[d])
    }), [["inner", "3"], ["inner", "13"]]);
}
#[test]
fn a_chains_collection() {
    assert_eq!(shown(|cx, n| {
        let k = cx.keyed::<u32, u32>();
        cx.insert(k, 0, 0);
        let d = k.incremental_iter().filter_map(move |cx, _, v| Some(*v + cx[n] + density(cx))).collect(cx);
        Box::new(move |cx| cx.get(d, &0).copied().unwrap_or(0))
    }), [["inner", "3"], ["inner", "13"]]);
}
#[test]
fn an_optimistic_cell() { assert_eq!(shown(|cx, n| { let d = cx.optimistic(move |cx| cx[n] + density(cx)); Box::new(move |cx| cx[d]) }), [["inner", "3"], ["inner", "13"]]) }

/// A write staged by a mutation, applied when its future has finished.
#[test]
fn a_staged_write() {
    assert_eq!(shown_after(50.0, |cx, n| {
        let d = cx.input(0u32);
        cx.on_change(n, move |cx| {
            cx.atomic(move |mut tx| async move {
                sleep(1.0).await;
                tx.write(move |cx: &mut Ctx<'_>| { let v = cx[n] + density(cx); cx[d] = v; });
                Ok::<(), ()>(())
            }, |_, _| ());
        });
        Box::new(move |cx| cx[d])
    }), [["inner", "0"], ["inner", "13"]]);
}

/// What a future's body reads, before and after its first wait.
fn future_reads(start: impl for<'b> Fn(&mut Ui<'b>, Rc<RefCell<Vec<bool>>>) + 'static) -> Vec<bool> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let given = seen.clone();
    let mut app = Harness::rx(300.0, 200.0, move |_| env::provide(env::Theme, Theme::dark().into(), move |cx: &mut Ui| {
        start(cx, given.clone());
        text(|_| Text::data("x"))
    }));
    app.advance(50.0);
    let _ = app.frame();
    seen.take()
}
async fn reads(seen: Rc<RefCell<Vec<bool>>>) -> u32 {
    seen.borrow_mut().push(theme().dark);
    sleep(1.0).await;
    seen.borrow_mut().push(theme().dark);
    0
}
#[test]
fn a_tasks_future() { assert_eq!(future_reads(|cx, seen| cx.task(reads(seen), |_, _| ())), [true, true]) }
#[test]
fn an_actions_future() { assert_eq!(future_reads(|cx, seen| cx.action(move |_| reads(seen), |_, _| ())), [true, true]) }
#[test]
fn an_async_cells_future() { assert_eq!(future_reads(|cx, seen| { let d = cx.derive(move |_| reads(seen.clone())); let shown = cx.loading(move |cx| cx[d], |_| 0); cx.effect(move |cx| cx[shown], |_, _| ()); }), [true, true]) }
#[test]
fn a_resources_future() { assert_eq!(future_reads(|cx, seen| { cx.resource(|_| 0u32, move |_| reads(seen.clone())); }), [true, true]) }

/// A part's cleanup, when a rule outside what it was given ends it.
#[test]
fn a_cleanup() {
    let on = HostCell::new(true);
    let (given, seen) = (on.clone(), Rc::new(Cell::new(0)));
    let read = seen.clone();
    let mut app = Harness::rx(300.0, 200.0, move |_| {
        column().child(show(move |cx| given.get(cx)).then(move |_| {
            let read = read.clone();
            env::provide(Density, 3, move |cx: &mut Ui| { cx.on_cleanup(move |cx| read.set(density(cx))); text(|_| Text::data("x")) })
        })).into()
    });
    on.set(false);
    let _ = app.frame();
    assert_eq!(seen.get(), 3);
}
