//! Order matters here: cat("a","b") != cat("b","a"). A fold goes by the
//! entries' slots, which is `iter`'s order until a slot is used again.
use craft_planes::{Cx, root};
use std::{cell::Cell, rc::Rc};

fn cat(l: &String, r: &String) -> String {
    format!("{l}{r}")
}

#[test]
fn every_subset_visits_only_the_exact_union_of_paths() {
    root(|cx| {
        let rows = cx.keyed::<u32, u64>();
        for k in 0..8 {
            cx.insert(rows, k, k as u64);
        }
        let joins = Rc::new(Cell::new(0));
        let calls = joins.clone();
        let sum = rows.incremental_iter().fold(cx, 0, move |x, y| {
            calls.set(calls.get() + 1);
            x + y
        });
        assert_eq!(cx[sum], 28);
        for mask in 0..256 {
            joins.set(0);
            let mut parents = std::collections::BTreeSet::new();
            // No guarantee of sorted changes. Repeated writes are one leaf.
            for k in [6, 1, 3, 2, 0, 4, 7, 5] {
                if mask & (1 << k) != 0 {
                    *cx.get_mut(rows, &k).unwrap() += 1;
                    *cx.get_mut(rows, &k).unwrap() += 2;
                    let mut pos = 8 + k;
                    while pos > 1 {
                        pos /= 2;
                        parents.insert(pos);
                    }
                }
            }
            assert_eq!(cx[sum], cx.iter(rows).map(|(_, v)| *v).sum::<u64>());
            assert_eq!(joins.get(), parents.len(), "mask {mask}");
        }
    });
}
#[test]
fn grow_remove_reinsert_filter_reorder_and_read_mid_transaction() {
    root(|cx| {
        let c = cx.keyed::<u32, String>();
        let reduce = c.incremental_iter().reduce(cx, cat);
        let mapped = cx.map(c, |_, _: &u32, v: &String| v.to_uppercase());
        let mapped_fold = mapped.incremental_iter().fold(cx, String::new(), cat);
        let filtered = c
            .incremental_iter()
            .filter(|_: &Cx, _, s: &String| s.starts_with('a'))
            .fold(cx, String::new(), cat);
        // The items of a fold: a letter and digits each.
        let items = |s: &str| -> Vec<String> {
            s.split_inclusive(|c: char| c.is_ascii_digit())
                .fold(vec![], |mut l: Vec<String>, p| {
                    match l.last_mut() {
                        Some(last) if !p.starts_with(['a', 'b']) => last.push_str(p),
                        _ => l.push(p.into()),
                    }
                    l
                })
        };
        let check = |cx: &Cx| {
            // Every entry once, and in one order for all three.
            let all = cx[reduce].clone().unwrap_or_default();
            let (mut got, mut want) = (items(&all), cx.iter(c).map(|(_, s)| s.clone()).collect::<Vec<_>>());
            let subset = got.iter().filter(|s| s.starts_with('a')).cloned().collect::<String>();
            got.sort();
            want.sort();
            assert_eq!(got, want);
            assert_eq!(cx[reduce].is_none(), want.is_empty());
            assert_eq!(cx[mapped_fold], all.to_uppercase());
            assert_eq!(cx[filtered], subset);
        };
        check(cx);
        let mut seed = 7u32;
        for step in 0..300 {
            cx.transaction(|cx| {
                for j in 0..(1 + step % 23) {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let k = (seed >> 10) % 133;
                    if seed % 3 == 0 {
                        cx.remove(c, &k);
                    } else {
                        cx.insert(
                            c,
                            k,
                            format!("{}{k}", if seed % 2 == 0 { "a" } else { "b" }),
                        );
                    }
                    if j == 5 {
                        check(cx);
                    }
                }
            });
            check(cx);
        }
        for k in 0..133 {
            cx.remove(c, &k);
        }
        check(cx);
    });
}

#[test]
fn ordered_cursor_handles_misses_repeats_reverse_jumps_and_block_splits() {
    root(|cx| {
        let rows = cx.keyed::<u32, u64>();
        let mut model = std::collections::BTreeMap::new();
        for i in 0..5000 {
            let k = (i * 173) % 5000 * 2;
            cx.insert(rows, k, 0);
            model.insert(k, 0);
        }
        for i in (0..10000).step_by(14) {
            cx.remove(rows, &i);
            model.remove(&i);
        }
        let keys: Vec<u32> = (0..12000)
            .chain((0..11000).rev())
            .chain([500, 500, 501, 502, 502, 0, 11000, 4])
            .collect();
        let mut actual = Vec::new();
        cx.update_keys(rows, &keys, |k, v| {
            *v += 1;
            actual.push((*k, *v))
        });
        let mut expected = Vec::new();
        for k in keys {
            if let Some(v) = model.get_mut(&k) {
                *v += 1;
                expected.push((k, *v));
            }
        }
        assert_eq!(actual, expected);
        for (k, v) in model {
            assert_eq!(cx.get(rows, &k), Some(&v));
        }
    });
}

#[test]
fn bulk_edits_preserve_notifications_and_equality_cutoff() {
    root(|cx| {
        let rows = cx.keyed_dense::<u32, u32>(|&key| key);
        for key in 1..=4 {
            cx.insert(rows, key, key);
        }
        let product = rows.incremental_iter().product(cx);
        let calls = Rc::new(Cell::new(0));
        let observed = calls.clone();
        let reader = cx.derive(move |cx| {
            observed.set(observed.get() + 1);
            cx[product]
        });
        let single = cx.derive(move |cx| cx.get(rows, &2).copied());
        assert_eq!(cx[reader], 24);
        assert_eq!(cx[single], Some(2));
        cx.transaction(|cx| {
            cx.update_keys(rows, &[1, 2, 7], |&k, v| *v = 3 - k);
            assert_eq!(cx[reader], 24);
            assert_eq!(calls.get(), 1);
            assert_eq!(cx[single], Some(1));
            cx.update_keys(rows, &[2], |_, v| *v += 2);
            assert_eq!(cx[single], Some(3));
            assert_eq!(cx[reader], 72);
            assert_eq!(calls.get(), 2);
        });
        cx.update_keys(rows, &[], |_, _| unreachable!());
        assert_eq!(cx[reader], 72);
    });
}

#[test]
fn sparse_map_updates_do_not_compare_unrelated_members() {
    #[derive(Clone)]
    struct Counted(u64, Rc<Cell<usize>>);
    impl PartialEq for Counted {
        fn eq(&self, other: &Self) -> bool {
            self.1.set(self.1.get() + 1);
            self.0 == other.0
        }
    }
    root(|cx| {
        let rows = cx.keyed::<u32, u64>();
        for i in 0..8192 {
            cx.insert(rows, i, 1);
        }
        let comparisons = Rc::new(Cell::new(0));
        let counter = comparisons.clone();
        let upstream = cx.input(4u64);
        let factor = cx.derive(move |cx| cx[upstream] / 2);
        let mapped = cx.map(rows, move |cx, &i: &u32, &v: &u64| {
            Counted(if i == 4123 { v * cx[factor] } else { v }, counter.clone())
        });
        let sum = mapped
            .incremental_iter()
            .reduce(cx, |a, b| Counted(a.0 + b.0, a.1.clone()));
        assert_eq!(cx[sum].as_ref().unwrap().0, 8193);
        comparisons.set(0);
        cx[upstream] = 5;
        assert_eq!(cx[sum].as_ref().unwrap().0, 8193);
        cx[upstream] = 6;
        assert_eq!(cx.map_get(mapped, &4123).unwrap().0, 3);
        assert_eq!(cx[sum].as_ref().unwrap().0, 8194);
        assert!(comparisons.get() < 12, "a clean member was visited");
    });
}

#[test]
fn independent_map_folds_follow_transitive_changes_and_slot_growth() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        let factors = core::array::from_fn::<_, 8, _>(|i| cx.input(i as i64 + 1));
        let weighted = cx.map(rows, move |cx, k: &u32, v: &i64| {
            *v * cx[factors[(*k as usize + *v as usize) % 8]]
        });
        let nested = cx.map(weighted, |_, _: &u32, v: &i64| v + 1);
        let sum = nested.incremental_iter().sum(cx);
        let fold = nested.incremental_iter().fold(cx, 0, |a, b| a + b);
        let most = nested.incremental_iter().max(cx);
        assert_eq!(cx[sum], 0);
        assert_eq!(cx[fold], 0);
        let mut seed = 27u32;
        for pass in 0..550 {
            cx.transaction(|cx| {
                for _ in 0..(pass % 13 + 1) {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let k = (seed >> 8) % 421;
                    match seed % 9 {
                        0 => {
                            cx.remove(rows, &k);
                        }
                        1 => cx[factors[(k % 8) as usize]] = (seed % 19) as i64,
                        2 => {
                            let _ = cx.map_get(nested, &k);
                        }
                        _ => cx.insert(rows, k, (seed % 131) as i64),
                    }
                }
            });
            let values: Vec<_> = cx
                .iter(rows)
                .map(|(&k, &v)| (k, v * cx[factors[(k as usize + v as usize) % 8]] + 1))
                .collect();
            let expected = values.iter().map(|&(_, v)| v).sum::<i64>();
            if pass % 3 == 0 {
                assert_eq!(cx[fold], expected);
            }
            if pass % 7 == 0 {
                assert_eq!(
                    cx[most],
                    values.iter().max_by_key(|&&(k, v)| (v, k)).copied()
                );
            }
            assert_eq!(cx[sum], expected);
            #[cfg(feature = "oracle")]
            if pass % 47 == 0 {
                assert_eq!(cx.__oracle(), Vec::<String>::new());
            }
        }
    });
}

#[test]
fn sparse_growth_repairs_the_old_left_spine() {
    root(|cx| {
        let rows = cx.keyed::<u32, String>();
        let selected = rows
            .incremental_iter()
            .filter(|_: &Cx, _, v: &String| !v.is_empty())
            .reduce(cx, cat);
        cx.insert(rows, 0, "a".into());
        assert_eq!(cx[selected].as_deref(), Some("a"));
        for n in [501, 512, 8192, 8193] {
            for i in cx.len(rows) as u32..n {
                cx.insert(rows, i, String::new());
            }
            cx.insert(rows, n, "b".into());
            let expected = cx.iter(rows).map(|(_, v)| v.as_str()).collect::<String>();
            assert_eq!(cx[selected].as_ref(), Some(&expected));
        }
    });
}

#[test]
fn map_fold_coalesces_dense_writes_and_keeps_independent_readers_current() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        let calls = Rc::new(Cell::new(0));
        let count = calls.clone();
        let mapped = cx.map(rows, move |_, _: &u32, v: &i64| {
            count.set(count.get() + 1);
            2 * v
        });
        let sum = mapped.incremental_iter().sum(cx);
        let observed = cx.derive(move |cx| cx[sum] + 1);
        assert_eq!(cx[observed], 1);
        for i in 0..129 {
            cx.insert(rows, i, 1);
        }
        assert_eq!(cx[observed], 259);
        calls.set(0);
        cx.transaction(|cx| {
            for i in (0..129).rev() {
                *cx.get_mut(rows, &i).unwrap() += 1;
                *cx.get_mut(rows, &i).unwrap() += 1;
            }
            assert_eq!(cx.map_get(mapped, &64), Some(&6));
            assert_eq!(cx[observed], 775);
            assert_eq!(calls.get(), 129);
            *cx.get_mut(rows, &64).unwrap() += 1;
            assert_eq!(cx[observed], 777);
            assert_eq!(calls.get(), 130);
        });
        let other = mapped.incremental_iter().max(cx);
        assert_eq!(cx[other], Some((64, 8)));
        cx.remove(rows, &64);
        cx.insert(rows, 128, 5);
        assert_eq!(cx[other], Some((128, 10)));
        assert_eq!(cx[observed], 773);
        cx.insert(rows, 64, 7);
        assert_eq!(cx[observed], 787);
        assert_eq!(cx[other], Some((64, 14)));
    });
}

#[test]
fn replacing_tree_slots_keeps_stage_order_and_filtered_removals() {
    root(|cx| {
        let rows = cx.keyed::<u32, i64>();
        cx.insert(rows, 0, 1);
        cx.insert(rows, 1, 2);
        let log = Rc::new(std::cell::RefCell::new(Vec::new()));
        let visits = log.clone();
        let total = rows
            .incremental_iter()
            .inspect(move |_, _, v| visits.borrow_mut().push(*v))
            .filter(|_, _, v| *v > 0)
            .reduce(cx, |x, y| x + y);
        assert_eq!(cx[total], Some(3));
        log.borrow_mut().clear();
        cx.transaction(|cx| {
            cx.insert(rows, 0, 4);
            cx.insert(rows, 0, 5);
            cx.insert(rows, 1, -2);
        });
        assert_eq!(cx[total], Some(5));
        assert_eq!(&*log.borrow(), &[1, 5, 2, -2]);
        cx.remove(rows, &0);
        assert_eq!(cx[total], None);
        cx.insert(rows, 1, 7);
        assert_eq!(cx[total], Some(7));
    });
}

#[test]
fn direct_tree_replacements_do_not_clone_previous_values() {
    #[derive(PartialEq)]
    struct Item(i32, Rc<Cell<usize>>);
    impl Clone for Item {
        fn clone(&self) -> Self {
            self.1.set(self.1.get() + 1);
            Self(self.0, self.1.clone())
        }
    }
    root(|cx| {
        let rows = cx.keyed::<u32, Item>();
        let clones = Rc::new(Cell::new(0));
        cx.insert(rows, 0, Item(1, clones.clone()));
        let value = rows.incremental_iter().reduce(cx, |a, _| a.clone());
        assert_eq!(cx[value].as_ref().unwrap().0, 1);
        clones.set(0);
        cx.get_mut(rows, &0).unwrap().0 += 1;
        assert_eq!(clones.get(), 0);
        assert_eq!(cx[value].as_ref().unwrap().0, 2);
    });
}
