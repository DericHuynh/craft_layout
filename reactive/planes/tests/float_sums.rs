//! Sums by differences of values whose subtraction does not undo their
//! addition: a NaN, an infinity, a float that rounds, a type that saturates.
use craft_planes::{Input, root};
use std::ops::{Add, Sub};

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Money(f64);
impl Add for Money { type Output = Money; fn add(self, o: Money) -> Money { Money(self.0 + o.0) } }
impl Sub for Money { type Output = Money; fn sub(self, o: Money) -> Money { Money(self.0 - o.0) } }

/// Adds, then stops at 100.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Capped(u32);
impl Add for Capped { type Output = Capped; fn add(self, o: Capped) -> Capped { Capped((self.0 + o.0).min(100)) } }
impl Sub for Capped { type Output = Capped; fn sub(self, o: Capped) -> Capped { Capped(self.0.saturating_sub(o.0)) } }

#[test]
fn a_nan_or_a_huge_value_leaves_with_its_entry() {
    root(|cx| {
        let c = cx.keyed::<u32, f64>();
        for i in 0..100 { cx.insert(c, i, 1.0); }
        let sum = c.incremental_iter().sum(cx);
        let map = cx.map(c, |_, _, v| *v);
        let mapped = map.incremental_iter().sum(cx);
        assert_eq!((cx[sum], cx[mapped]), (100.0, 100.0));
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300, 1e17] {
            cx.insert(c, 500, bad);
            assert!(cx[sum] != 100.0 && cx[mapped] != 100.0);
            cx.remove(c, &500);
            assert_eq!((cx[sum], cx[mapped]), (100.0, 100.0), "after {bad}");
            // Written over, not removed.
            cx.insert(c, 7, bad);
            assert!(cx[sum] != 100.0 && cx[mapped] != 100.0);
            cx.insert(c, 7, 1.0);
            assert_eq!((cx[sum], cx[mapped]), (100.0, 100.0), "over {bad}");
        }
    });
}

#[test]
fn a_float_sum_does_not_drift() {
    root(|cx| {
        let c = cx.keyed::<u32, f64>();
        for i in 0..64 { cx.insert(c, i, 0.1 * i as f64); }
        let sum = c.incremental_iter().sum(cx);
        let start = cx[sum];
        for n in 0..20_000u32 {
            cx.insert(c, n % 64, 0.1 + n as f64 / 3.0);
            let _ = cx[sum];
        }
        for i in 0..64 { cx.insert(c, i, 0.1 * i as f64); }
        assert_eq!(cx[sum], start, "the same entries, the same sum");
    });
}

#[test]
fn a_type_of_the_callers_own_is_found_out() {
    root(|cx| {
        let c = cx.keyed::<u32, f64>();
        for i in 0..10 { cx.insert(c, i, 1.0); }
        let scale: Input<f64> = cx.input(1.0);
        let sum = c.incremental_iter().map(|_, _, v| Money(*v)).sum(cx);
        let scaled = c.incremental_iter().map(move |cx, _, v| Money(*v * cx[scale])).sum(cx);
        let map = cx.map(c, |_, _, v| Money(*v));
        let mapped = map.incremental_iter().sum(cx);
        assert_eq!((cx[sum], cx[scaled], cx[mapped]), (Money(10.0), Money(10.0), Money(10.0)));
        cx.insert(c, 99, f64::NAN);
        assert!(cx[sum].0.is_nan() && cx[scaled].0.is_nan() && cx[mapped].0.is_nan());
        cx.remove(c, &99);
        assert_eq!((cx[sum], cx[scaled], cx[mapped]), (Money(10.0), Money(10.0), Money(10.0)));
        // Everything again, the tree in place.
        cx[scale] = 2.0;
        assert_eq!(cx[scaled], Money(20.0));

        // Inexact on the very first run.
        let caps = cx.keyed::<u32, Capped>();
        for i in 0..5 { cx.insert(caps, i, Capped(40)); }
        let total = caps.incremental_iter().sum(cx);
        assert_eq!(cx[total], Capped(100));
        for i in 1..5 { cx.remove(caps, &i); }
        assert_eq!(cx[total], Capped(40));
    });
}

#[test]
fn a_stage_sees_each_item_once_while_steps_are_exact() {
    root(|cx| {
        let seen = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = seen.clone();
        let c = cx.keyed::<u32, i64>();
        for i in 0..50 { cx.insert(c, i, i as i64); }
        let sum = c.incremental_iter().map(move |_, _, v| { count.set(count.get() + 1); *v }).sum(cx);
        assert_eq!(cx[sum], (0..50).sum::<i64>());
        assert_eq!(seen.replace(0), 50);
        cx.insert(c, 3, 100);
        assert_eq!(cx[sum], (0..50).sum::<i64>() + 97);
        assert_eq!(seen.get(), 2);
    });
}
