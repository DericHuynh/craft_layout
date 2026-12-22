//! `trace`, `dependencies`, `__audit`, `__census`.

use craft_planes::root;
#[cfg(feature = "audit")]
use std::cell::Cell;
#[cfg(feature = "audit")]
use std::rc::Rc;

#[test]
fn a_trace_is_what_a_computation_read() {
    root(|cx| {
        let (a, b, c) = (cx.input(1u32), cx.input(2u32), cx.input(3u32));
        let d = cx.derive(move |cx| cx[a] + cx[b]);
        let (v, t) = cx.trace(|cx| cx[d] * cx[c]);
        assert_eq!(v, 9);
        assert!(t.reads(d) && t.reads(c));
        assert!(!t.reads(a), "only what it read itself");
        assert_eq!(t.len(), 2);
        assert!(!cx.is_observed(d), "a trace subscribes to nothing");
        let deps = cx.dependencies(d);
        assert!(deps.reads(a) && deps.reads(b) && !deps.reads(c));
        assert!(cx.dependencies(a).is_empty());
        // Inside a rule: the rule's reads, an empty trace.
        let inner = cx.derive(move |cx| cx.trace(|cx| cx[c]).1.len());
        assert_eq!(cx[inner], 0);
        assert!(cx.dependencies(inner).reads(c));
    });
}

#[test]
#[cfg(feature = "audit")]
fn an_audit_finds_a_rule_reading_what_is_not_tracked() {
    let hidden = Rc::new(Cell::new(1u32));
    root(|cx| {
        let a = cx.input(1u32);
        let h = hidden.clone();
        let fine = cx.derive(move |cx| cx[a] * 2);
        let leaky = cx.derive(move |cx| cx[a] + h.get());
        let members = cx.family(move |cx, &k: &u32| cx[a] + k);
        assert_eq!((cx[fine], cx[leaky], *cx.at(members, &3)), (2, 2, 4));
        assert!(cx.__audit().is_empty());
        hidden.set(5);
        let m = cx.__audit();
        assert_eq!(m.len(), 1, "{m:?}");
        assert_eq!(cx[leaky], 2, "reported, not repaired");
        assert_eq!(cx.__audit(), m, "still there");
        assert!(!cx.is_observed(a) || cx.dependencies(fine).reads(a));
        let census = cx.__census();
        assert_eq!(census.inputs, 1);
        assert_eq!(census.derived.iter().map(|d| d.1).sum::<usize>(), 3);
    });
}

#[test]
fn generic_cell_apis_reject_foreign_handles_even_at_identical_coordinates() {
    let foreign = root(|cx| cx.input(1_u32));
    root(|cx| {
        let local = cx.input(2_u32);
        let rejects = |f: &mut dyn FnMut()| {
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err());
        };
        let (_, trace) = cx.trace(|cx| cx[local]);
        rejects(&mut || { trace.reads(foreign); });
        rejects(&mut || { cx.dependencies(foreign); });
        rejects(&mut || { cx.is_observed(foreign); });
        rejects(&mut || { cx.on_change(foreign, |_| {}); });
        rejects(&mut || { cx.is_pending(foreign); });
        rejects(&mut || { cx.is_fetching(foreign); });
        rejects(&mut || { cx.is_loading(foreign); });
        rejects(&mut || { cx.reset(foreign); });
        assert!(!cx.is_observed(local));
    });
}

#[test]
fn safe_handle_implementations_cannot_address_missing_columns_or_slots() {
    use craft_planes::{Dynamic, Handle};
    #[derive(Clone, Copy)]
    struct Coordinate(u64);
    impl Handle<Dynamic> for Coordinate {
        fn raw(self) -> u64 { self.0 }
    }
    root(|cx| {
        let a = cx.input(0_u32);
        let bad_slot = <_ as Handle<Dynamic>>::raw(a) | u32::MAX as u64;
        for x in [u64::MAX, bad_slot] {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.dependencies(Coordinate(x))));
            assert!(result.is_err());
        }
    });
}
