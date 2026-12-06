//! Purity tools (`FAMILIES.md` §3.9): the audit finds a rule that read what
//! the graph does not track; `trace` and `dependencies` extract what a
//! computation reads.
use craft_reactive::root;
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn the_audit_passes_pure_rules() {
    root(|cx| {
        let a = cx.input(1u64);
        let b = cx.input(2u64);
        let sum = cx.derive(move |cx| cx[a] + cx[b]);
        let words = cx.derive_in_place(String::new(), move |cx, s: &mut String| { let now = cx[sum].to_string(); if *s == now { false } else { *s = now; true } });
        cx.effect(move |cx| cx[sum] * 2, |_, _| {});
        let family = cx.bindings(|_, _: &mut (), _: &u64| {});
        family.bind(cx, (), move |cx| cx[a] * 10);
        let _ = (cx[sum], cx[words].len());
        cx[a] = 5;
        cx.flush();
        let _ = (cx[sum], cx[words].len());
        assert!(cx.__audit().is_empty(), "{:?}", cx.__audit());
    });
}

#[test]
fn the_audit_finds_an_untracked_read() {
    root(|cx| {
        // A value the graph cannot see (a thread-local, the window).
        let hidden = Rc::new(Cell::new(1u64));
        let h = hidden.clone();
        let a = cx.input(1u64);
        let derived = cx.derive(move |cx| cx[a] + h.get());
        let h = hidden.clone();
        let family = cx.bindings(|_, _: &mut (), _: &u64| {});
        family.bind(cx, (), move |cx| cx[a] * h.get());
        let h = hidden.clone();
        cx.effect(move |cx| cx[a] + h.get() * 100, |_, _| {});
        let _ = cx[derived];
        assert!(cx.__audit().is_empty());
        hidden.set(2);
        assert_eq!(cx.__audit().len(), 3, "the derive, the binding and the effect each read it untracked");
    });
}

#[test]
fn trace_and_dependencies_extract_reads() {
    root(|cx| {
        let flag = cx.input(true);
        let a = cx.input(1u64);
        let b = cx.input(2u64);
        // Dynamic dependencies: which cell depends on a value.
        let pick = cx.derive(move |cx| if cx[flag] { cx[a] } else { cx[b] });
        let (value, trace) = cx.trace(|cx| if cx[flag] { cx[a] } else { cx[b] });
        assert_eq!(value, 1);
        assert!(trace.reads(flag) && trace.reads(a) && !trace.reads(b));
        let _ = cx[pick];
        let deps = cx.dependencies(pick);
        assert!(deps.reads(flag) && deps.reads(a) && !deps.reads(b));
        cx[flag] = false;
        let _ = cx[pick];
        let deps = cx.dependencies(pick);
        assert!(deps.reads(flag) && deps.reads(b) && !deps.reads(a), "the last run's reads");
        // A trace subscribes to nothing.
        assert!(!cx.is_observed(b) || cx.dependencies(pick).reads(b));
        let (_, through) = cx.trace(|cx| cx[pick]);
        assert_eq!(through.len(), 1, "the derived cell read, not what it read");
    });
}
