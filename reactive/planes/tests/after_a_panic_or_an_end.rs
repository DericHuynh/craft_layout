//! What a panic, a scope's end or another context leaves behind.
use craft_planes::*;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

#[derive(PartialEq, Clone, Debug, Model)]
pub struct Note { pub title: u32, pub done: bool }

#[test]
fn depend_on_a_field_of_an_ended_model() {
    root(|cx| {
        let (s, old) = cx.scope(|cx| cx.model(Note { title: 1, done: false }));
        cx.dispose(s);
        let new = cx.model(Note { title: 2, done: false });
        let runs = Rc::new(Cell::new(0));
        let r = runs.clone();
        let d = cx.derive(move |cx| { cx.depend_on(old.title); r.set(r.get() + 1); 0 });
        let refused = catch_unwind(AssertUnwindSafe(|| cx[d])).is_err();
        cx[new.title] = 3;
        let _ = catch_unwind(AssertUnwindSafe(|| cx[d]));
        assert!(refused, "accepted; and ran {} times for another model's field", runs.get());
    });
}

#[test]
fn depend_on_a_field_of_another_context() {
    let mut a = <Cx>::new();
    for i in 0..100u32 { let _ = a.model(Note { title: i, done: false }); }
    let f = a.model(Note { title: 1, done: false });
    root(|cx| {
        let x = cx.input(1u8);
        let d = cx.derive(move |cx| { cx.depend_on(f.title); cx[x] });
        assert!(catch_unwind(AssertUnwindSafe(|| cx[d])).is_err());
    });
}

#[test]
fn a_watcher_not_yet_run_stays_off_the_next_cell() {
    root(|cx| {
        let (s, a) = cx.scope(|cx| cx.input(1u64));
        let told = Rc::new(Cell::new(0));
        let n = told.clone();
        cx.on_change(a, move |_| n.set(n.get() + 1));
        cx.dispose(s);
        let b = cx.input(10u64);
        cx.flush();
        cx[b] = 11;
        cx.flush();
        assert_eq!(told.get(), 0);
    });
}

#[test]
fn an_entrys_watcher_not_yet_run() {
    root(|cx| {
        let c = cx.keyed::<u32, u32>();
        cx.insert(c, 1, 1);
        let told = Rc::new(Cell::new(0));
        let n = told.clone();
        let x = cx.cell_of(c, &1).unwrap();
        cx.on_change(x, move |_| n.set(n.get() + 1));
        cx.remove(c, &1);
        cx.insert(c, 2, 2);
        cx.flush();
        cx.insert(c, 2, 3);
        cx.flush();
        assert_eq!(told.get(), 0);
    });
}

#[test]
fn changes_a_panicked_run_saw_and_the_next_did_not_ask_for() {
    root(|cx| {
        let c = cx.keyed::<u32, u32>();
        let mode = cx.input(0);
        let p = cx.project(move |cx, out: &mut Draft<u32, u32>| {
            let m = cx[mode];
            if m == 2 { return; } // paused
            match out.changed(cx, c) {
                None => { let all: Vec<_> = cx.iter(c).map(|(k, v)| (*k, *v)).collect(); out.reconcile(all) }
                Some(ks) => { if m == 1 { panic!("mid") } for k in ks { match cx.get(c, &k) { Some(v) => out.insert(k, *v), None => out.remove(&k) } } }
            }
        });
        cx.insert(c, 1, 1);
        assert_eq!(cx.len(p), 1);
        cx.insert(c, 2, 2);
        cx[mode] = 1;
        assert!(catch_unwind(AssertUnwindSafe(|| cx.len(p))).is_err());
        cx[mode] = 2;
        assert_eq!(cx.len(p), 1);
        cx[mode] = 0;
        assert_eq!(cx.len(p), 2, "key 2 lost");
    });
}

#[cfg(feature = "std")]
#[test]
fn a_context_whose_cleanup_panics_still_ends() {
    struct D(Rc<Cell<u32>>);
    impl Drop for D { fn drop(&mut self) { self.0.set(self.0.get() + 1) } }
    let mut cx = <Cx>::new();
    let ran = Rc::new(RefCell::new(vec![]));
    let dropped = Rc::new(Cell::new(0));
    let w = cx.writer();
    let r = ran.clone();
    cx.on_cleanup(move |_| r.borrow_mut().push("root"));
    let r = ran.clone();
    cx.scope(|cx| cx.on_cleanup(move |_| r.borrow_mut().push("first")));
    cx.scope(|cx| cx.on_cleanup(move |_| panic!("cleanup")));
    cx.input(D(dropped.clone()));
    assert!(catch_unwind(AssertUnwindSafe(move || drop(cx))).is_err());
    let sent = std::sync::Arc::new(());
    let s = sent.clone();
    w.send(move |_| drop(s));
    println!("ran {:?} dropped {} edits kept {}", ran.borrow(), dropped.get(), std::sync::Arc::strong_count(&sent) - 1);
    assert_eq!((*ran.borrow()).clone(), ["first", "root"]);
    assert_eq!(dropped.get(), 1);
    assert_eq!(std::sync::Arc::strong_count(&sent), 1);
}

#[test]
fn a_handler_that_panicked_runs_again() {
    root(|cx| {
        let n = cx.input(0);
        let h = cx.handler(move |cx, bad: &bool| { if *bad { panic!("once") } cx[n] += 1; });
        assert!(catch_unwind(AssertUnwindSafe(|| cx.call(h, &true))).is_err());
        assert!(cx.has_handler(h));
        assert!(cx.call(h, &false), "the handler is gone though `has_handler` says it can be called");
        assert_eq!(cx[n], 1);
    });
}

#[test]
fn an_app_whose_handler_panicked() {
    let mut app = App::new(|cx| { let n = cx.input(0); Box::new(move |cx: &mut Cx, bad: bool| { if bad { panic!("once") } cx[n] += 1; }) });
    assert!(catch_unwind(AssertUnwindSafe(|| app.send(true))).is_err());
    app.send(false);
}

#[test]
fn a_which_whose_source_panics() {
    root(|cx| {
        let sel = cx.input(1);
        let which = cx.which(move |cx| { assert!(cx[sel] < 5); cx[sel] });
        let other = cx.input(1);
        let double = cx.derive(move |cx| cx[other] * 2);
        let told = Rc::new(Cell::new(0));
        let t = told.clone();
        cx.effect(move |cx| cx[double], move |_, v| t.set(v));
        let row = cx.derive(move |cx| which.is(cx, &1));
        assert!(cx[row]);
        cx.flush();
        cx[sel] = 9;
        cx[other] = 2;
        let unrelated = catch_unwind(AssertUnwindSafe(|| cx[double]));
        let _ = catch_unwind(AssertUnwindSafe(|| cx.flush()));
        let told = told.get();
        let row_err = catch_unwind(AssertUnwindSafe(|| cx[row])).is_err();
        cx[sel] = 1;
        assert!(cx[row]);
        assert!(row_err);
        assert!(unrelated.is_ok(), "a read of a cell that does not read the choice panicked");
        assert_eq!(told, 4, "an effect that does not read the choice was not delivered");
    });
}

#[test]
fn a_which_whose_source_read_an_ended_scope() {
    root(|cx| {
        let on = cx.input(true);
        let (s, inner) = cx.scope(|cx| cx.input(1));
        let _which = cx.which(move |cx| if cx[on] { cx[inner] } else { 0 });
        let other = cx.input(1);
        let double = cx.derive(move |cx| cx[other] * 2);
        cx.dispose(s);
        cx[on] = true;
        assert_eq!(cx[double], 2);
        cx[on] = false;
    });
}

#[test]
fn a_scope_whose_build_panics() {
    root(|cx| {
        let x = cx.input(0u32);
        let runs = Rc::new(Cell::new(0));
        let r = runs.clone();
        let _ = catch_unwind(AssertUnwindSafe(|| cx.scope(|cx| { cx.effect(move |cx| cx[x], move |_, _| r.set(r.get() + 1)); panic!("build") }).1));
        cx.flush();
        runs.set(0);
        cx[x] = 1;
        cx.flush();
        assert_eq!(runs.get(), 0, "an effect of a scope nobody can end");
    });
}

#[cfg(feature = "oracle")]
#[test]
fn a_writable_whose_fields_were_written_passes_the_audit() {
    root(|cx| {
        let x = cx.input(1);
        let w = cx.writable(move |cx| Note { title: cx[x], done: false });
        *cx.fields(w).title = 5;
        assert_eq!(cx[w].title, 5);
        let bad = cx.__audit();
        assert!(bad.is_empty(), "{bad:?}");
    });
}

#[test]
fn a_which_over_an_unanswered_cell() {
    root(|cx| {
        let on = cx.input(false);
        let f = cx.derive(move |_| async move { std::future::pending::<u32>().await });
        let w = cx.which(move |cx| if cx[on] { cx[f] } else { 0 });
        let other = cx.input(1);
        let dbl = cx.derive(move |cx| cx[other] * 2);
        let row = cx.derive(move |cx| w.is(cx, &0));
        assert!(cx[row]);
        cx[on] = true;
        cx[other] = 4;
        assert_eq!(cx[dbl], 8);
        cx.flush();
    });
}
