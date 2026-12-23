#![cfg(feature = "diagnostics")]
//! A report says where a cell was made: in the caller's code.
use craft_planes::{Cx, DiagnosticTarget, Dynamic, reducers, root};

fn at(cx: &Cx, h: impl DiagnosticTarget<Dynamic>, what: &str, line: u32, wrong: &mut Vec<String>) {
    let report = cx.explain(h);
    let site = report.nodes[&report.target].created_at.unwrap();
    if (site.file(), site.line()) != (file!(), line) { wrong.push(format!("{what}: {site}")); }
}

#[test]
fn every_cell_names_the_line_that_made_it() {
    root(|cx| {
        let wrong = &mut Vec::new();
        macro_rules! check { ($what:expr, $make:expr) => {{ let h = $make; at(cx, h, $what, line!(), wrong); }} }
        let rows = cx.keyed::<u32, u64>();
        let mapped = cx.map(rows, |_, _, v| v + 1);
        let a = cx.input(1u64);
        check!("input", cx.input(1u64));
        check!("state", cx.state::<u64>());
        check!("derive", cx.derive(move |cx| cx[a]));
        check!("derive async", cx.derive(move |cx| { let v = cx[a]; async move { v } }));
        check!("derive_in_place", cx.derive_in_place(0u64, move |cx, v| { *v = cx[a]; true }));
        check!("writable", cx.writable(move |cx| cx[a]));
        check!("effect", cx.effect(move |cx| cx[a], |_, _| ()));
        check!("on_change", cx.on_change(a, |_| ()));
        check!("sum", rows.incremental_iter().sum(cx));
        check!("count", rows.incremental_iter().count(cx));
        check!("max", rows.incremental_iter().max(cx));
        check!("any", rows.incremental_iter().any(cx, |_, _, v| *v > 1));
        check!("fold", rows.incremental_iter().fold(cx, 0, |a, b| a + b));
        check!("fold_with", rows.incremental_iter().fold_with(cx, reducers::count()));
        check!("take collect", rows.incremental_iter().sort_by_key(|_, _, v| *v).take(3).collect(cx));
        check!("first", rows.incremental_iter().first(cx));
        check!("map sum", mapped.incremental_iter().sum(cx));
        check!("map count", mapped.incremental_iter().count(cx));
        check!("map fold", mapped.incremental_iter().fold(cx, 0, |a, b| a + b));
        check!("loading", cx.loading(move |cx| cx[a], |_| 0));
        check!("when_ready", cx.when_ready(move |cx| Some(cx[a]), |_| 0));
        check!("resource", cx.resource(move |cx| cx[a], |a| async move { a }).cell());
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    });
}
