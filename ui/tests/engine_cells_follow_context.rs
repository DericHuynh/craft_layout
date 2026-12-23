//! Every kind of cell a component makes follows the values provided where it
//! was made, whoever reads it first and whenever it runs again.
use craft_ui::env::{self, EnvKey};
use craft_ui::prelude::*;
use craft_ui::tasks::sleep;
use std::{cell::Cell, panic::{AssertUnwindSafe, catch_unwind}};

struct Density;
impl EnvKey for Density {
    type Value = u32;
    fn default() -> u32 { 1 }
}

/// Makes cells under a provided 3, shown by a rule outside it, before and
/// after `change`.
fn shown(make: impl for<'b> Fn(&mut Ui<'b>, Input<'b, u32>) -> Box<dyn Fn(&Ctx<'b>) -> u32 + 'b> + 'static) -> [Vec<String>; 2] {
    let change = HostCell::new(0u32);
    let given = change.clone();
    let mut app = Harness::rx(300.0, 200.0, move |cx| {
        let n = cx.input(0u32);
        cx.effect(move |cx| given.get(cx), move |cx, v| cx[n] = v);
        let read = &*cx.alloc(core::cell::RefCell::new(None));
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
