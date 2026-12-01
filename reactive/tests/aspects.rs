//! Models and aspects, and panics in rules.

use craft_reactive::{model, root};
use std::cell::Cell;

model! {
    #[derive(PartialEq, Clone, Debug)]
    pub struct App: AppFields { pub title: String, pub count: u32, pub tags: Vec<String> }
}

fn app() -> App { App { title: "Tasks".into(), count: 0, tags: vec![] } }

#[test]
fn a_field_reader_reruns_only_for_its_field() {
    let title_runs = Cell::new(0);
    let whole_runs = Cell::new(0);
    root(|cx| {
        let app = cx.input(app());
        let title = cx.derive(|cx| { title_runs.set(title_runs.get() + 1); cx[app.title()].len() });
        let whole = cx.derive(|cx| { whole_runs.set(whole_runs.get() + 1); cx[app].count });
        cx[app.count()] += 1;
        cx[app.tags()].push("x".into());
        assert_eq!((cx[title], cx[whole]), (5, 1));
        assert_eq!((title_runs.get(), whole_runs.get()), (1, 2), "count and tags do not touch the title reader");
        cx[app.title()].push('!');
        assert_eq!(cx[title], 6);
        cx[app].count = 9;            // through the whole value: every aspect
        assert_eq!(cx[title], 6);
        assert_eq!(title_runs.get(), 3);
        cx.set(app.count(), 9);        // equal: nothing
        assert_eq!(cx[whole], 9);
        assert_eq!(whole_runs.get(), 3, "the title write and the whole-value write, read once");
    });
}

#[test]
fn effects_watch_a_field() {
    let delivered = Cell::new(0);
    root(|cx| {
        let app = cx.input(app());
        cx.effect(|cx| cx[app.title()].len(), |_, _| delivered.set(delivered.get() + 1));
        cx.transaction(|cx| cx[app.count()] = 3);
        assert_eq!(delivered.get(), 1, "only at creation");
        cx.transaction(|cx| cx[app.title()].clear());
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
