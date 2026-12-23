//! `group_by(..).sum` over a type of the caller's own that rounds: the
//! first inexact step of a group starts the whole sink over, once a group
//! (and once more for each group made again), not once a sink.
use craft_planes::root;
use std::{cell::Cell, ops::{Add, Sub}, rc::Rc};

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Money(f64);
impl Add for Money { type Output = Money; fn add(self, o: Money) -> Money { Money(self.0 + o.0) } }
impl Sub for Money { type Output = Money; fn sub(self, o: Money) -> Money { Money(self.0 - o.0) } }

#[test]
fn a_new_group_costs_itself() {
    root(|cx| {
        let rows = cx.keyed::<u32, Money>();
        let seen = Rc::new(Cell::new(0u32));
        let count = seen.clone();
        for k in 0..2_000 { cx.insert(rows, k, Money(0.1 * k as f64)); }
        // Ten items a group.
        let sums = rows.incremental_iter().map(move |_, _, v| { count.set(count.get() + 1); *v }).group_by(|_, k, _| k / 10).sum(cx);
        assert_eq!(cx.len(sums), 200);
        seen.set(0);
        // Twenty groups more, item by item.
        for k in 2_000..2_200 {
            cx.insert(rows, k, Money(0.1 * k as f64));
            let want = (k / 10 * 10..=k).fold(0.0, |s, k| s + 0.1 * k as f64);
            assert!((cx.get(sums, &(k / 10)).unwrap().0 - want).abs() < 1e-9);
        }
        assert!(seen.get() < 1_000, "{} items folded for 200 inserts", seen.get());
    });
}
