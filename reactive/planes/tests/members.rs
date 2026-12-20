//! `members`: a set a cell chooses, asked per key (COLLECTIONS.md §7.2).
//! Checked against a naive rule per row: the answers agree, and exactly
//! the rows whose answer changed run again.

use craft_planes::{root, KeySet, MemberSet};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
}

fn seeds(normal: u64) -> u64 { std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(normal) }

/// A random edit of a selection over keys `0..keys`: add, remove, toggle
/// all, replace, clear, or the same set again.
fn edit(rng: &mut Rng, set: &mut KeySet<u32>, keys: u32) {
    let k = rng.below(keys as u64) as u32;
    match (rng.below(10), &mut *set) {
        (0, _) => *set = KeySet::All,
        (1, _) => *set = KeySet::Keys(BTreeSet::new()),
        (2, _) => *set = KeySet::Keys((0..rng.below(keys as u64 / 2) as u32).map(|_| rng.below(keys as u64) as u32).collect()),
        (3, _) => {}
        (_, KeySet::All) => *set = KeySet::Keys((0..keys).filter(|&j| j != k).collect()),
        (n, KeySet::Keys(ks)) => { if n % 2 == 0 { ks.insert(k); } else { ks.remove(&k); } }
    }
}

/// Rows over keys `0..rows` (some keys never asked, the set reaching keys
/// past the rows): after random edits, in transactions of one to three,
/// each row's answer is the set's, and the rows that ran are exactly
/// those whose answer changed. Both ways of finding the change are
/// exercised: few rows and many keys (each member asked), many rows and
/// few keys (the sets' difference walked).
#[test]
fn members_agree_with_a_rule_per_row_and_run_only_changed_rows() {
    for seed in 0..seeds(40) {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let (rows, keys) = if seed % 2 == 0 { (8u32, 400u32) } else { (300u32, 320u32) };
        let runs: Rc<Vec<Cell<u32>>> = Rc::new((0..rows).map(|_| Cell::new(0)).collect());
        root(|cx| {
            let chosen = cx.input(KeySet::<u32>::default());
            let selected = cx.members(move |cx| cx[chosen].clone());
            let handles: Vec<_> = (0..rows).map(|r| { let runs = runs.clone(); cx.derive(move |cx| { runs[r as usize].set(runs[r as usize].get() + 1); selected.is(cx, &r) }) }).collect();
            let mut set = KeySet::default();
            let mut was: Vec<bool> = handles.iter().map(|&h| cx[h]).collect();
            assert!(was.iter().all(|b| !b));
            for step in 0..60 {
                let before: Vec<u32> = runs.iter().map(Cell::get).collect();
                cx.transaction(|cx| for _ in 0..1 + rng.below(3) { edit(&mut rng, &mut set, keys); cx[chosen] = set.clone(); });
                let now: Vec<bool> = handles.iter().map(|&h| cx[h]).collect();
                for r in 0..rows {
                    assert_eq!(now[r as usize], set.has(&r), "seed {seed} step {step} row {r}");
                    let ran = runs[r as usize].get() != before[r as usize];
                    assert_eq!(ran, now[r as usize] != was[r as usize], "seed {seed} step {step} row {r}: ran only if its answer changed");
                }
                // Outside rules: the set itself, for keys never asked too.
                for k in (0..keys).step_by(37) { assert_eq!(selected.is(cx, &k), set.has(&k)); }
                assert_eq!(selected.count(cx), match &set { KeySet::Keys(ks) => Some(ks.len()), KeySet::All => None });
                assert_eq!(*selected.get(cx), set);
                was = now;
            }
        });
    }
}

/// A row asking about a different key each run, and effects reading
/// rows: answers stay right through member reuse and flush rounds.
#[test]
fn members_follow_a_moving_question_and_reach_effects() {
    root(|cx| {
        let chosen = cx.input(KeySet::Keys(BTreeSet::from([3u32, 5])));
        let selected = cx.members(move |cx| cx[chosen].clone());
        let asked = cx.input(0u32);
        let row = cx.derive(move |cx| selected.is(cx, &cx[asked]));
        let seen = Rc::new(Cell::new(false));
        let s = seen.clone();
        cx.effect(move |cx| selected.is(cx, &5), move |_, v| s.set(v));
        cx.flush();
        assert!(seen.get());
        for key in 0..200u32 {
            cx[asked] = key;
            assert_eq!(cx[row], key == 3 || key == 5, "{key}");
        }
        cx.transaction(|cx| cx[chosen] = KeySet::Keys(BTreeSet::from([3])));
        assert!(!seen.get());
        cx.transaction(|cx| cx[chosen] = KeySet::All);
        assert!(seen.get() && cx[row]);
    });
}

/// Counts `has` calls and walks of the listed keys: the work a change
/// costs the family.
#[derive(Clone)]
struct Counted(KeySet<u32>);
thread_local! { static ASKED: Cell<u64> = const { Cell::new(0) }; static WALKED: Cell<u64> = const { Cell::new(0) }; static COMPARED: Cell<u64> = const { Cell::new(0) }; }
impl PartialEq for Counted { fn eq(&self, o: &Self) -> bool { COMPARED.with(|c| c.set(c.get() + 1)); self.0 == o.0 } }
impl MemberSet<u32> for Counted {
    fn has(&self, key: &u32) -> bool { ASKED.with(|a| a.set(a.get() + 1)); self.0.has(key) }
    fn listed<'s>(&'s self) -> Option<(usize, impl Iterator<Item = &'s u32>)> where u32: 's {
        self.0.listed().map(|(n, it)| (n, it.inspect(|_| WALKED.with(|w| w.set(w.get() + 1)))))
    }
}
fn work() -> (u64, u64) { (ASKED.with(Cell::get), WALKED.with(Cell::get)) }

/// Selecting all of a million keys, and back to a million listed ones,
/// with fifty rows mounted (and with none): the family asks each row's
/// member twice at most and walks no key; the rows whose answer moved run,
/// no other.
#[test]
fn selecting_all_of_a_million_keys_costs_the_rows_not_the_keys() {
    let million: BTreeSet<u32> = (0..1_000_000).filter(|k| k % 2 == 0).collect();
    for mounted in [0u32, 50] {
        let runs = Rc::new(Cell::new(0u32));
        root(|cx| {
            let chosen = cx.input(Counted(KeySet::Keys(million.clone())));
            let selected = cx.members(move |cx| cx[chosen].clone());
            let rows: Vec<_> = (0..mounted).map(|r| { let runs = runs.clone(); cx.derive(move |cx| { runs.set(runs.get() + 1); selected.is(cx, &(r * 1000 + 1)) }) }).collect();
            for &h in &rows { assert!(!cx[h]); }
            let (runs0, (asked0, walked0)) = (runs.get(), work());
            cx.transaction(|cx| cx[chosen] = Counted(KeySet::All));
            for &h in &rows { assert!(cx[h]); }
            let (asked, walked) = work();
            assert!(asked - asked0 <= 2 * mounted as u64 + mounted as u64, "asked {}", asked - asked0);
            assert_eq!(walked - walked0, 0, "no key of the million walked");
            assert_eq!(runs.get() - runs0, mounted, "every row's answer moved");
            // Back to the listed half: the rows' keys (odd) all leave.
            cx.transaction(|cx| cx[chosen] = Counted(KeySet::Keys(million.clone())));
            for &h in &rows { assert!(!cx[h]); }
            let (asked2, walked2) = work();
            assert!(asked2 - asked <= 3 * mounted as u64, "asked {}", asked2 - asked);
            assert_eq!(walked2 - walked, 0);
            assert_eq!(runs.get() - runs0, 2 * mounted);
            // One more key, among a million: few rows, so each member is
            // asked rather than the two sets walked.
            let mut more = million.clone();
            more.insert(1);
            let (asked3, walked3) = work();
            cx.transaction(|cx| cx[chosen] = Counted(KeySet::Keys(more)));
            for &h in &rows { let _ = cx[h]; }
            let (asked4, walked4) = work();
            assert_eq!(walked4 - walked3, 0);
            assert!(asked4 - asked3 <= 3 * mounted as u64);
            assert_eq!(runs.get() - runs0, 2 * mounted + mounted.min(1), "row 0 (key 1) alone");
        });
    }
}

/// Many rows, a small set: a change walks the two sets (their difference
/// looked up among the members), not every row.
#[test]
fn a_small_change_among_many_rows_walks_the_sets() {
    let runs = Rc::new(Cell::new(0u32));
    root(|cx| {
        let chosen = cx.input(Counted(KeySet::Keys(BTreeSet::from([1, 2]))));
        let selected = cx.members(move |cx| cx[chosen].clone());
        let rows: Vec<_> = (0..5000u32).map(|r| { let runs = runs.clone(); cx.derive(move |cx| { runs.set(runs.get() + 1); selected.is(cx, &r) }) }).collect();
        for &h in &rows { let _ = cx[h]; }
        let (runs0, (asked0, walked0)) = (runs.get(), work());
        cx.transaction(|cx| cx[chosen] = Counted(KeySet::Keys(BTreeSet::from([2, 4000]))));
        for &h in &rows { let _ = cx[h]; }
        let (asked, walked) = work();
        assert_eq!(runs.get() - runs0, 2, "rows 1 and 4000");
        assert!(walked - walked0 <= 4, "walked {}", walked - walked0);
        assert!(asked - asked0 <= 4, "asked {}: the two rows that ran", asked - asked0);
        assert!(cx[rows[2]] && cx[rows[4000]] && !cx[rows[1]]);
    });
}

/// A write of an equal set wakes nobody; nor does one the source's rule
/// maps to an equal set.
#[test]
fn an_equal_set_wakes_nobody() {
    let runs = Rc::new(Cell::new(0u32));
    root(|cx| {
        let chosen = cx.input(vec![4u32, 1, 4]);
        let selected = cx.members(move |cx| cx[chosen].iter().copied().collect::<BTreeSet<u32>>());
        let rows: Vec<_> = (0..100u32).map(|r| { let runs = runs.clone(); cx.derive(move |cx| { runs.set(runs.get() + 1); selected.is(cx, &r) }) }).collect();
        let read = |cx: &mut craft_planes::Cx| rows.iter().map(|&h| cx[h]).filter(|b| *b).count();
        assert_eq!(read(cx), 2);
        let before = runs.get();
        cx.transaction(|cx| cx[chosen] = vec![4, 1, 4]);
        assert_eq!(read(cx), 2);
        cx.transaction(|cx| cx[chosen] = vec![1, 4]);
        assert_eq!(read(cx), 2);
        assert_eq!(runs.get(), before, "an equal set wakes nobody");
        cx.transaction(|cx| cx[chosen] = vec![1]);
        assert_eq!(read(cx), 1);
        assert_eq!(runs.get(), before + 1, "row 4 alone");
    });
}

/// `Option<K>` is a set of one or none: `which` over an optional choice.
#[test]
fn an_option_is_a_set_of_one() {
    let runs: Rc<Vec<Cell<u32>>> = Rc::new((0..50).map(|_| Cell::new(0)).collect());
    root(|cx| {
        let chosen = cx.input(None::<u32>);
        let selected = cx.members(move |cx| cx[chosen]);
        let rows: Vec<_> = (0..50u32).map(|id| { let runs = runs.clone(); cx.derive(move |cx| { runs[id as usize].set(runs[id as usize].get() + 1); selected.is(cx, &id) }) }).collect();
        assert_eq!(rows.iter().filter(|&&h| cx[h]).count(), 0);
        for (step, next) in [Some(3), Some(7), None, Some(7)].into_iter().enumerate() {
            let before: Vec<u32> = runs.iter().map(Cell::get).collect();
            let old: Vec<bool> = rows.iter().map(|&h| cx[h]).collect();
            cx.transaction(|cx| cx[chosen] = next);
            let now: Vec<bool> = rows.iter().map(|&h| cx[h]).collect();
            for r in 0..50 {
                assert_eq!(now[r], next == Some(r as u32), "step {step}");
                assert_eq!(runs[r].get() != before[r], now[r] != old[r], "step {step} row {r}");
            }
        }
    });
}

/// A `members` made in a scope, with its rows: they work while the scope
/// lives, and once it is disposed the family is off the settle list (a
/// write after reaches nothing freed; Miri checks).
#[test]
fn a_scoped_members_goes_with_its_scope() {
    root(|cx| {
        let chosen = cx.input(KeySet::Keys(BTreeSet::from([1u32])));
        let seen = Rc::new(Cell::new(0u32));
        let s = seen.clone();
        let (child, ()) = cx.scope(|cx| {
            let selected = cx.members(move |cx| cx[chosen].clone());
            let count = cx.derive(move |cx| (0..10u32).filter(|k| selected.is(cx, k)).count() as u32);
            cx.effect(move |cx| cx[count], move |_, n| s.set(n));
        });
        cx.flush();
        assert_eq!(seen.get(), 1);
        cx.transaction(|cx| cx[chosen] = KeySet::All);
        assert_eq!(seen.get(), 10);
        cx.dispose(child);
        cx.transaction(|cx| cx[chosen] = KeySet::Keys(BTreeSet::from([2, 3])));
        cx.transaction(|cx| cx[chosen] = KeySet::All);
        assert_eq!(seen.get(), 10, "the disposed rows no longer run");
        assert!(cx[chosen] == KeySet::All);
    });
}

/// Reads from outside rules, with no change of the set between them, cost
/// the family no comparison of sets (the source's rule did not run); a
/// change costs one.
#[test]
fn reads_with_no_change_compare_nothing() {
    root(|cx| {
        let chosen = cx.input(Counted(KeySet::Keys((0..10_000).collect())));
        let selected = cx.members(move |cx| cx[chosen].clone());
        let rows: Vec<_> = (0..100u32).map(|r| cx.derive(move |cx| selected.is(cx, &r))).collect();
        for &h in &rows { assert!(cx[h]); }
        let before = COMPARED.with(Cell::get);
        for _ in 0..10 { for &h in &rows { assert!(cx[h]); } }
        assert_eq!(COMPARED.with(Cell::get), before, "nothing ran: nothing compared");
        cx.transaction(|cx| cx[chosen] = Counted(KeySet::All));
        for &h in &rows { assert!(cx[h]); }
        let after = COMPARED.with(Cell::get) - before;
        assert!(after <= 2, "the source's cutoff and the family's: {after}");
    });
}
