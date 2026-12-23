//! Exercise the graph above the packed queue verified by verus/map_folds.rs.
use craft_planes::{
    reducers::{Reducer, count, sum},
    root,
};

#[test]
fn changing_members_at_word_boundaries_match_fresh_folds_after_every_pull() {
    root(|cx| {
        let rows = cx.keyed::<u32, i32>();
        let mapped = cx.map(rows, |_, _: &u32, x: &i32| i64::from(*x));
        let total = mapped.incremental_iter().sum(cx);
        let pair = mapped.incremental_iter().fold_with(cx, sum().fanout(count()));
        let mut expected = [None; 193];
        assert_eq!(cx[total], 0);
        assert_eq!(cx[pair], (0, 0));

        // The two readers start with different subscribed prefixes. Grow from
        // a partially occupied last word and leave the second reader behind.
        for k in 0..193u32 {
            let x = if k % 2 == 0 { i32::MAX } else { i32::MIN };
            cx.insert(rows, k, x);
            expected[k as usize] = Some(i64::from(x));
            if k == 62 || k == 127 || k == 191 {
                assert_eq!(cx[total], expected.iter().flatten().sum::<i64>());
            }
            if k == 64 {
                assert_eq!(cx[pair], (expected.iter().flatten().sum(), 65));
            }
        }

        // All subsets spanning both ends of four words, in unsorted order.
        // Pulling one member before either fold must not consume its change.
        let slots = [192u32, 0, 127, 128, 63, 191, 64, 1];
        for mask in 0..256 {
            cx.transaction(|cx| {
                for (bit, k) in slots.into_iter().enumerate() {
                    if mask & (1 << bit) != 0 {
                        cx.remove(rows, &k);
                        cx.insert(rows, k, 0);
                        cx.remove(rows, &k);
                        expected[k as usize] = None;
                    }
                }
                assert_eq!(cx.map_get(mapped, &127).copied(), expected[127]);
                assert_eq!(cx[total], expected.iter().flatten().sum::<i64>());
                for (bit, k) in slots.into_iter().enumerate() {
                    if mask & (1 << bit) != 0 {
                        let x = if k % 2 == 0 { i32::MAX } else { i32::MIN };
                        cx.insert(rows, k, x);
                        expected[k as usize] = Some(i64::from(x));
                    }
                }
                let fresh = expected.iter().flatten().sum::<i64>();
                // The second fold sees a remove/reinsert with no net change.
                assert_eq!(cx[pair], (fresh, expected.iter().flatten().count()));
                assert_eq!(cx[total], fresh);
            });
        }
        #[cfg(feature = "oracle")]
        assert!(cx.__oracle().is_empty());
    });
}

#[test]
fn direct_chain_records_first_and_final_even_for_an_equal_return() {
    use std::{cell::RefCell, rc::Rc};

    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        cx.insert(rows, 0, 7);
        cx.insert(rows, 1, 3);
        let calls = Rc::new(RefCell::new(Vec::new()));
        let log = calls.clone();
        let total = rows
            .incremental_iter()
            .inspect(move |_, &k, &v| log.borrow_mut().push((k, v)))
            .sum(cx);
        assert_eq!(cx[total], 10);
        calls.borrow_mut().clear();

        cx.transaction(|cx| {
            cx.insert(rows, 1, 99);
            cx.remove(rows, &0);
            cx.remove(rows, &1);
            cx.insert(rows, 0, 42);
            cx.insert(rows, 1, 3);
        });
        assert_eq!(cx[total], 45);
        assert_eq!(&*calls.borrow(), &[(1, 3), (1, 3), (0, 7), (0, 42)]);

        // A subsequent run must take its own first value after flags clear.
        calls.borrow_mut().clear();
        cx.remove(rows, &0);
        assert_eq!(cx[total], 3);
        assert_eq!(&*calls.borrow(), &[(0, 42)]);
    });
}
