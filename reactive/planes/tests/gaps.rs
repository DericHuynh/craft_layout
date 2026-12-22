//! What craft_syntax and craft_diff needed of craft_planes: a family's
//! member dropped by key (`forget`), a persistent set for `Members` that
//! finds its own change, shared sets as members' sources, `members_of`,
//! and the splice types lists replay. (The pool's `fill`, `map_with` and
//! `scope` are in `tests/parallel.rs`.)

use craft_planes::{host::{apply_splices, PersistentSet, Splice, SpliceLog}, root, Cx, MemberSet};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
}

fn seeds(normal: u64) -> u64 { std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(normal) }

#[cfg(feature = "oracle")]
fn oracle(cx: &Cx) { let bad = cx.__oracle(); assert!(bad.is_empty(), "{bad:?}"); }
#[cfg(not(feature = "oracle"))]
fn oracle(_: &Cx) {}

/// A forgotten member's value is dropped, its key reads afresh, and its
/// slot is taken by the next new key; a member a rule reads is kept.
#[test]
fn forget_drops_a_member_nothing_reads() {
    let calls = Rc::new(Cell::new(0u32));
    let drops = Rc::new(Cell::new(0u32));
    struct D(u32, Rc<Cell<u32>>);
    impl PartialEq for D { fn eq(&self, o: &Self) -> bool { self.0 == o.0 } }
    impl Drop for D { fn drop(&mut self) { self.1.set(self.1.get() + 1) } }
    root(|cx| {
        let base = cx.input(10u32);
        let (c, d) = (calls.clone(), drops.clone());
        let fam = cx.family(move |cx, k: &u32| { c.set(c.get() + 1); D(cx[base] + k, d.clone()) });
        assert_eq!(cx.at(fam, &1).0, 11);
        assert_eq!(cx.at(fam, &2).0, 12);
        assert_eq!(calls.get(), 2);
        let row = cx.derive(move |cx| cx.at(fam, &2).0);
        assert_eq!(cx[row], 12);
        assert!(!cx.forget(fam, &2), "a rule reads it");
        assert!(!cx.forget(fam, &9), "no member");
        let dropped = drops.get();
        assert!(cx.forget(fam, &1));
        assert_eq!(drops.get(), dropped + 1, "its value dropped");
        oracle(cx);
        // Its source no longer reaches it.
        cx[base] = 20;
        assert_eq!(cx[row], 22);
        let before = calls.get();
        assert_eq!(cx.at(fam, &1).0, 21, "made afresh");
        assert_eq!(calls.get(), before + 1);
        assert!(cx.forget(fam, &1));
        // The slot reused for another key.
        assert_eq!(cx.at(fam, &7).0, 27);
        assert_eq!(cx.at(fam, &1).0, 21);
        oracle(cx);
        assert_eq!(cx[row], 22);
    });
}

/// Random reads, forgets and writes against a plain function: values stay
/// right, forgotten keys are recomputed when read, and the oracle holds.
#[test]
fn forget_random_against_a_function() {
    for seed in 0..seeds(30) {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        root(|cx| {
            let inputs: Vec<_> = (0..4).map(|i| cx.input(i as u64)).collect();
            let ins = inputs.clone();
            let fam = cx.family(move |cx, k: &u64| cx[ins[(*k % 4) as usize]] * 1000 + k);
            let watched = cx.input(0u64);
            let row = cx.derive(move |cx| *cx.at(fam, &cx[watched]));
            let mut vals: Vec<u64> = (0..4).collect();
            for step in 0..200 {
                let k = rng.below(40);
                match rng.below(5) {
                    0 => { let i = rng.below(4) as usize; vals[i] = rng.below(100); cx[inputs[i]] = vals[i]; }
                    1 => { let _ = cx.forget(fam, &k); }
                    2 => { cx[watched] = k; }
                    _ => { assert_eq!(*cx.at(fam, &k), vals[(k % 4) as usize] * 1000 + k, "seed {seed} step {step}"); }
                }
                let w = cx[watched];
                assert_eq!(cx[row], vals[(w % 4) as usize] * 1000 + w);
                if step % 25 == 0 { oracle(cx); }
            }
            oracle(cx);
        });
    }
}

/// The persistent set's difference between versions is the sets'
/// symmetric difference, and equality is the sets'.
#[test]
fn persistent_set_differences_match_btreeset() {
    for seed in 0..seeds(40) {
        let mut rng = Rng(seed.wrapping_mul(0x2545_f491_4f6c_dd1d) | 1);
        let mut set = PersistentSet::<u32>::new();
        let mut plain = BTreeSet::new();
        for _ in 0..rng.below(300) { let k = rng.below(500) as u32; set.insert(k); plain.insert(k); }
        for _ in 0..40 {
            let old = set.clone();
            let old_plain = plain.clone();
            for _ in 0..rng.below(6) {
                let k = rng.below(500) as u32;
                if rng.below(2) == 0 { assert_eq!(set.insert(k), plain.insert(k)); } else { assert_eq!(set.remove(&k), plain.remove(&k)); }
            }
            let mut got = Vec::new();
            assert!(set.changes_since(&old, &mut |k| got.push(*k)));
            got.sort();
            let want: Vec<u32> = old_plain.symmetric_difference(&plain).copied().collect();
            assert_eq!(got, want);
            assert_eq!(set == old, plain == old_plain);
            assert_eq!(set.iter().copied().collect::<Vec<_>>(), plain.iter().copied().collect::<Vec<_>>());
            assert_eq!(set.len(), plain.len());
            // One shape whatever the history.
            assert!(set == plain.iter().rev().copied().collect::<PersistentSet<u32>>());
        }
    }
}

/// Members over a persistent set (through `members_of`) and over a shared
/// `Rc<BTreeSet>`: each row reruns exactly when its answer flips.
#[test]
fn members_over_persistent_and_shared_sets_rerun_only_flipped_rows() {
    let rows = 400u32;
    for shared in [false, true] {
        let mut rng = Rng(7);
        let runs: Rc<Vec<Cell<u32>>> = Rc::new((0..rows).map(|_| Cell::new(0)).collect());
        root(|cx| {
            let pset = cx.input(PersistentSet::<u32>::new());
            let rcset = cx.input(Rc::new(BTreeSet::<u32>::new()));
            let by_p = cx.members_of(pset);
            let by_rc = cx.members_of(rcset);
            let handles: Vec<_> = (0..rows).map(|r| {
                let runs = runs.clone();
                cx.derive(move |cx| { runs[r as usize].set(runs[r as usize].get() + 1); if shared { by_rc.is(cx, &r) } else { by_p.is(cx, &r) } })
            }).collect();
            let mut plain = BTreeSet::new();
            let mut was: Vec<bool> = handles.iter().map(|&h| cx[h]).collect();
            for step in 0..80 {
                let before: Vec<u32> = runs.iter().map(Cell::get).collect();
                for _ in 0..1 + rng.below(4) { let k = rng.below(rows as u64 + 50) as u32; if !plain.insert(k) { plain.remove(&k); } }
                cx.transaction(|cx| {
                    let mut p = cx[pset].clone();
                    for k in 0..rows + 50 { p.set(k, plain.contains(&k)); }
                    cx[pset] = p;
                    cx[rcset] = Rc::new(plain.clone());
                });
                let now: Vec<bool> = handles.iter().map(|&h| cx[h]).collect();
                for r in 0..rows {
                    assert_eq!(now[r as usize], plain.contains(&r), "step {step} row {r}");
                    assert_eq!(runs[r as usize].get() != before[r as usize], now[r as usize] != was[r as usize], "step {step} row {r}");
                }
                was = now;
            }
            oracle(cx);
        });
    }
}

/// The splice log replays from a count it kept, and splices apply.
#[test]
fn splice_log_replays_kept_counts() {
    let mut log = SpliceLog::<Splice<char>>::new();
    log.begin(0);
    log.push(Splice::In(0, 'a'));
    log.extend([Splice::In(1, 'b'), Splice::In(0, 'c')]);
    log.end(1, true, 3);
    log.begin(1);
    log.push(Splice::Out(1));
    log.end(2, true, 2);
    let mut list = Vec::new();
    apply_splices(&mut list, &log.since(0).unwrap());
    assert_eq!(list, vec!['c', 'b']);
    assert_eq!(log.since(1).unwrap(), vec![Splice::Out(1)]);
    assert_eq!(log.since(2).unwrap(), vec![]);
    assert_eq!(log.since(5), None);
    assert_eq!(log.to(), 2);
    log.begin(2);
    log.end(3, false, 2);
    assert_eq!(log.since(2), None, "built whole: nothing to replay");
    assert_eq!(Splice::In(3, 'x').map(|c| c as u32).at(), 3);
}

/// A rule reading many members, then other ones: the members it left are
/// unread, and forgotten.
#[test]
fn members_a_rule_stopped_reading_can_be_forgotten() {
    root(|cx| {
        let fam = cx.family(|_, k: &u32| *k * 2);
        let from = cx.input(0u32);
        let sum = cx.derive(move |cx| { let f = cx[from]; (f..f + 100).map(|k| *cx.at(fam, &k)).sum::<u32>() });
        assert_eq!(cx[sum], (0..100).map(|k| k * 2).sum::<u32>());
        cx[from] = 50;
        let _ = cx[sum];
        let gone = (0..50).filter(|k| cx.forget(fam, k)).count();
        assert_eq!(gone, 50);
        assert!(!cx.forget(fam, &60));
        oracle(cx);
    });
}

#[test]
fn members_left_by_a_large_reader_can_be_forgotten() {
    let mut rng = Rng(11);
    root(|cx| {
        let fam = cx.family(|_, k: &u32| *k * 2);
        let ver = cx.input(0u32);
        let keys = Rc::new(std::cell::RefCell::new(Vec::<u32>::new()));
        let k2 = keys.clone();
        let sum = cx.derive(move |cx| { let _ = cx[ver]; k2.borrow().iter().map(|k| *cx.at(fam, k)).sum::<u32>() });
        let mut made = BTreeSet::new();
        for step in 0..60 {
            let n = 300 + rng.below(400) as usize;
            let now: Vec<u32> = (0..n).map(|_| rng.below(5000) as u32).collect();
            *keys.borrow_mut() = now.clone();
            cx[ver] += 1;
            // Forgotten before the reader runs again (as craft_syntax
            // does): what it read last run is kept, and goes next time.
            let live: BTreeSet<u32> = now.iter().copied().collect();
            made.retain(|k| live.contains(k) || !cx.forget(fam, k));
            let want: u32 = now.iter().map(|k| k * 2).sum();
            assert_eq!(cx[sum], want);
            made.extend(now.iter().copied());
            let prev = made.len();
            made.retain(|k| live.contains(k) || !cx.forget(fam, k));
            assert_eq!(made.len(), live.len(), "step {step} (was {prev})");
            oracle(cx);
        }
    });
}
