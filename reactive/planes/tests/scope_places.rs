//! What a scope made leaves no trace once it ends: its families' and
//! collections' places go to later ones, and ending a scope costs what
//! the scope made, not what the graph holds. What outlives a scope and
//! read something of it is told, and never takes the next owner of the
//! place for the last.
use craft_planes::{host::Bindings, Cx, Derived, Family, Input, Keyed, Local, Model, Projection, fresh, root};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

struct Counting;
thread_local!(static LIVE: Cell<isize> = const { Cell::new(0) });
fn grew(by: isize) { let _ = LIVE.try_with(|l| l.set(l.get() + by)); }
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { grew(l.size() as isize); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { grew(-(l.size() as isize)); unsafe { System.dealloc(p, l) } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { grew(n as isize - l.size() as isize); unsafe { System.realloc(p, l, n) } }
}
#[global_allocator]
static ALLOC: Counting = Counting;

#[derive(Clone, PartialEq, Debug, Model)]
struct Note { title: String, size: u64 }

// Named brands: their handles are not checked, and work on until their
// place is taken, as `scope.rs` says.
craft_planes::brand!(Emptied);
craft_planes::brand!(Rounds);

struct Loud(Rc<Cell<u32>>);
impl Drop for Loud { fn drop(&mut self) { self.0.set(self.0.get() + 1) } }

/// One of everything a scope can make, all of it used.
macro_rules! everything {
    ($cx:ident, $outer:ident, $n:ident) => {{
        let x = $cx.input($n);
        let c = $cx.keyed::<u64, u64>();
        for i in 0..5 { $cx.insert(c, i, $n + i); }
        let sum = c.incremental_iter().map(move |cx, _, v| v + cx[x]).sum($cx);
        let sorted = c.incremental_iter().sort_by_key(|_, _, v| *v).collect($cx);
        let kept = c.incremental_iter().filter(|_, _, v| v % 2 == 0).collect($cx);
        let map = $cx.map(c, move |cx, _, v| v * cx[x]);
        let over = $cx.map(map, |_, _, v| v + 1);
        let folded = over.incremental_iter().sum($cx);
        let shown = $cx.project(move |cx, out| match out.changed(cx, c) {
            Some(keys) => for k in keys { match cx.get(c, &k) { Some(&v) => out.insert(k, v), None => out.remove(&k) } },
            None => out.reconcile(cx.iter(c).map(|(k, v)| (*k, *v))),
        });
        let family = $cx.family(move |cx, k: &u64| cx[$outer] + cx[x] + k);
        let selected = $cx.which(move |cx| cx[x] % 5);
        let notes = $cx.keyed::<u32, Note>();
        for i in 0..3 { $cx.insert(notes, i, Note { title: "a".repeat(i as usize), size: $n }); }
        let sizes = notes.incremental_iter().map(|_, _, n: &Note| n.size).sum($cx);
        let note = $cx.cells_of(notes, &1);
        $cx[note.size] = 7;
        let bound = $cx.bindings::<u64, Rc<Cell<u64>>>(|_, to, v| to.set(*v));
        let target = Rc::new(Cell::new(0));
        let to = target.clone();
        $cx.bind(bound, to, move |cx| cx[sum]);
        let whole = $cx.derive(move |cx| cx.iter(c).count() + cx.keys(shown).count() + cx.keys_in_order(kept).len());
        $cx.flush();
        assert_eq!($cx[sum], 10 + 10 * $n);
        assert_eq!(target.get(), $cx[sum]);
        assert_eq!($cx[sorted].len(), 5);
        assert_eq!($cx[folded], (0..5).map(|i| ($n + i) * $n + 1).sum::<u64>());
        assert_eq!($cx[sizes], 2 * $n + 7);
        assert_eq!(*$cx.at(family, &3), $cx[$outer] + $n + 3);
        assert!(selected.is($cx, &($n % 5)) && !selected.is($cx, &(($n + 1) % 5)));
        assert_eq!($cx.changed_since(c, 0).0, None);
        $cx.insert(c, 9, 1);
        $cx.remove(c, &0);
        let even = $cx.iter(c).filter(|e| e.1 % 2 == 0).count();
        assert_eq!($cx[whole], 10 + even);
        assert_eq!($cx.iter(shown).map(|e| *e.1).sum::<u64>(), $cx.iter(c).map(|e| *e.1).sum::<u64>());
        $cx.flush();
        assert_eq!(target.get(), $cx[sum]);
    }};
}

/// The bytes the second half of `rounds` leave behind.
fn left(rounds: u64, mut round: impl FnMut(u64)) -> isize {
    let mut before = 0;
    for n in 0..rounds { if n == rounds / 2 { before = LIVE.get(); } round(n % (rounds / 2)); }
    LIVE.get() - before
}

#[test]
fn scopes_leave_nothing() {
    root(|cx| {
        let outer = cx.input(1u64);
        let left = left(400, |n| { let (s, _) = cx.scope(|cx| everything!(cx, outer, n)); cx.dispose(s); });
        assert!(left <= 0, "{left} bytes after 200 scopes");
    });
}

#[test]
fn fresh_scopes_leave_nothing() {
    fresh(|cx| {
        let outer = cx.input(1u64);
        let left = left(400, |n| { let (s, _) = cx.scope(|cx| { let outer = outer.within(); everything!(cx, outer, n) }); cx.dispose(s); });
        assert!(left <= 0, "{left} bytes after 200 scopes");
    });
}

/// Nested scopes, ended by their parent, out of order.
#[test]
fn many_at_once_then_none() {
    root(|cx| {
        let outer = cx.input(1u64);
        let round = |cx: &mut Cx, n: u64| {
            let (parent, _) = cx.scope(|_| ());
            let mut open: Vec<_> = (0..8).map(|i| cx.scope_in(parent, |cx| { let n = n + i; everything!(cx, outer, n) }).0).collect();
            for at in [3, 0, 4] { cx.dispose(open.remove(at)); }
            for i in 0..3 { cx.scope_in(parent, |cx| { let n = n * i; everything!(cx, outer, n) }); }
            cx.dispose(parent);
        };
        let left = left(40, |n| round(cx, n));
        assert!(left < 4096, "{left} bytes after 220 scopes");
    });
}

/// Ending a scope costs the same beside many families as beside few.
#[test]
fn ending_a_scope_costs_its_own() {
    let time = |others: usize| root(|cx| {
        let held: Vec<Keyed<u32, u32>> = (0..others).map(|_| cx.keyed()).collect();
        let turn = |cx: &mut Cx| { let (s, _) = cx.scope(|cx| { let c = cx.keyed::<u32, u64>(); cx.insert(c, 1, 1); let sum = c.incremental_iter().sum(cx); cx[sum] }); cx.dispose(s); };
        for _ in 0..100 { turn(cx); }
        let best = (0..20).map(|_| { let t = std::time::Instant::now(); for _ in 0..50 { turn(cx); } t.elapsed() }).min().unwrap();
        assert_eq!(held.len(), others);
        best
    });
    let (few, many) = (time(10), time(20_000));
    assert!(many < few * 8, "{few:?} beside 10 collections, {many:?} beside 20000");
}

/// A cell that outlives a scope is handed the next scope's cells, which
/// have the last one's places: it follows them.
#[test]
fn a_survivor_follows_the_next_owner_of_a_place() {
    #[derive(Clone, Copy)]
    struct Made { x: Input<u64>, twice: Derived<u64>, c: Keyed<u64, u64>, sum: Derived<u64>, fam: Family<u64, u64>, shown: Projection<u64, u64> }
    fn make(cx: &mut Cx) -> Made {
        let x = cx.input(1u64);
        let twice = cx.derive(move |cx| cx[x] * 2);
        let c = cx.keyed();
        cx.insert(c, 1, 10);
        let sum = c.incremental_iter().sum(cx);
        let fam = cx.family(move |cx, k: &u64| cx[x] + k);
        let shown = c.incremental_iter().map(|_, _, v| v + 1).collect(cx);
        Made { x, twice, c, sum, fam, shown }
    }
    root(|cx| {
        let now = cx.input(None::<Made>);
        let one = |f: fn(&Cx, Made) -> u64| move |cx: &Cx| cx[now].map(|m| f(cx, m));
        let readers = [
            cx.derive(one(|cx, m| cx[m.twice])),
            cx.derive(one(|cx, m| cx.get(m.c, &1).copied().unwrap_or(0))),
            cx.derive(one(|cx, m| cx.iter(m.c).map(|e| *e.1).sum())),
            cx.derive(one(|cx, m| cx.keys(m.c).count() as u64)),
            cx.derive(one(|cx, m| cx[m.sum])),
            cx.derive(one(|cx, m| *cx.at(m.fam, &5))),
            cx.derive(one(|cx, m| cx.get(m.shown, &1).copied().unwrap_or(0))),
            cx.derive(one(|cx, m| cx.iter(m.shown).count() as u64)),
        ];
        let heard = Rc::new(Cell::new(None));
        let h = heard.clone();
        cx.effect(move |cx| cx[now].map(|m| cx[m.sum]), move |_, v| h.set(v));
        let all = |cx: &Cx| readers.map(|r| cx[r].unwrap());
        for _ in 0..5 {
            let (s, m) = cx.scope(make);
            cx[now] = Some(m);
            assert_eq!(all(cx), [2, 10, 10, 1, 10, 6, 11, 1]);
            cx[m.x] = 4;
            cx.insert(m.c, 1, 20);
            cx.insert(m.c, 2, 1);
            assert_eq!(all(cx), [8, 20, 21, 2, 21, 9, 21, 2]);
            cx.flush();
            assert_eq!(heard.get(), Some(21));
            cx.dispose(s);
        }
        cx[now] = None;
        assert!(readers.iter().all(|&r| cx[r].is_none()));
    });
}

/// A rule read a collection that ended, and is looked at again by way of
/// another source: it sees the collection empty.
#[test]
fn a_survivor_sees_a_collection_emptied() {
    let cx = &mut Cx::<Local, Emptied>::new();
    {
        let (s, c) = cx.scope(|cx| { let c = cx.keyed::<u32, u32>(); for i in 0..70 { cx.insert(c, i, i); } c });
        let y = cx.input(1);
        let near = cx.derive(move |cx| cx[y] / 10);
        let of_one = cx.derive(move |cx| { let _ = cx[near]; cx.get(c, &69).copied() });
        let all = cx.derive(move |cx| cx.iter(c).count());
        let sum = c.incremental_iter().sum(cx);
        let map = cx.map(c, |_, _, v| v + 1);
        let folded = map.incremental_iter().sum(cx);
        assert_eq!((cx[of_one], cx[all], cx[sum], cx[folded]), (Some(69), 70, 2415, 2485));
        cx.dispose(s);
        cx[y] = 2;
        assert_eq!((cx[of_one], cx[all], cx[sum], cx[folded]), (None, 0, 0, 0));
        // It works on, for a handle that outlives it, and the sinks that
        // did too: they keep its place from any other collection.
        let (_s, other) = cx.scope(|cx| { let c = cx.keyed::<u32, u32>(); cx.insert(c, 5, 1000); c });
        cx.insert(c, 5, 7);
        assert_eq!((cx[all], cx[sum], cx[folded], cx.get(other, &5)), (1, 7, 8, Some(&1000)));
    }
}

/// A scope ended by an effect: the rest of the round still looks at it.
#[test]
fn a_scope_ended_in_a_round() {
    let cx = &mut Cx::<Local, Rounds>::new();
    {
        let go = cx.input(0u32);
        let (s, (c, sum, fam)) = cx.scope(|cx| {
            let c = cx.keyed::<u32, Rc<u32>>();
            for i in 0..100 { cx.insert(c, i, Rc::new(i)); }
            let sum = c.incremental_iter().map(|_, _, v| **v).sum(cx);
            (c, sum, cx.family(|_, k: &u32| Rc::new(*k)))
        });
        let seen = Rc::new(RefCell::new(Vec::new()));
        let tell = seen.clone();
        cx.effect(move |cx| cx[go], move |cx, n| if n == 1 { cx.dispose(s); cx.insert(c, 7, Rc::new(1)); });
        cx.effect(move |cx| (cx[go], cx.iter(c).count(), cx.get(c, &7).map(|v| **v), cx[sum], **cx.at(fam, &3)), move |_, v| tell.borrow_mut().push(v));
        let bound: Bindings<usize, (), Rounds> = cx.bindings(|_, _, _| ());
        cx.bind(bound, (), move |cx| cx.keys(c).count());
        cx.flush();
        cx[go] = 1;
        cx.flush();
        cx[go] = 2;
        cx.flush();
        assert_eq!(seen.borrow()[0], (0, 100, Some(7), 4950, 3));
        assert_eq!(seen.borrow().last().unwrap().4, 3);
        assert_eq!(cx.iter(c).count(), seen.borrow().last().unwrap().1);
    }
}

#[test]
fn a_bindings_family_ends_with_its_scope_once() {
    let drops = Rc::new(Cell::new(0));
    root(|cx| {
        for n in 1..=5u32 {
            let d = drops.clone();
            let (s, _) = cx.scope(|cx| {
                let family = cx.bindings::<u32, Loud>(|_, _, _| ());
                cx.bind(family, Loud(d.clone()), |_| 1);
                let gone = cx.bind(family, Loud(d), |_| 2);
                cx.dispose(gone);
            });
            cx.flush();
            assert_eq!(drops.get(), 2 * n - 1);
            cx.dispose(s);
            assert_eq!(drops.get(), 2 * n);
        }
    });
    assert_eq!(drops.get(), 10);
}

/// A change count is of one collection's log: a rule that keeps one over
/// a collection that ended reads the next whole.
#[test]
fn a_change_count_does_not_pass_to_the_next_collection() {
    root(|cx| {
        let make = |cx: &mut Cx, n: u32| cx.scope(|cx| { let c = cx.keyed::<u32, u32>(); for i in 0..n { cx.insert(c, i, i); } c });
        let (s, c) = make(cx, 3);
        let now = cx.input(c);
        let copy = cx.project(move |cx, out| {
            let c = cx[now];
            match out.changed(cx, c) {
                Some(keys) => for k in keys { match cx.get(c, &k) { Some(&v) => out.insert(k, v), None => out.remove(&k) } },
                None => out.reconcile(cx.iter(c).map(|(k, v)| (*k, *v))),
            }
        });
        assert_eq!(cx.iter(copy).count(), 3);
        cx.insert(c, 10, 10);
        assert_eq!(cx.iter(copy).count(), 4);
        cx.dispose(s);
        let (_s, next) = make(cx, 8);
        cx[now] = next;
        assert_eq!(cx.keys_in_order(copy), (0..8).collect::<Vec<_>>());
        cx.insert(next, 20, 20);
        cx.remove(next, &0);
        assert_eq!(cx.keys_in_order(copy), [1, 2, 3, 4, 5, 6, 7, 20]);
    });
}

/// A model's field in any entry reaches the sums over its collection.
#[test]
fn a_field_of_a_later_entry_reaches_a_sum() {
    root(|cx| {
        let c = cx.keyed::<u32, Note>();
        for i in 0..4 { cx.insert(c, i, Note { title: "x".repeat(i as usize), size: 1000 + i as u64 }); }
        let sum = c.incremental_iter().map(|_, _, n: &Note| n.size + n.title.len() as u64).sum(cx);
        assert_eq!(cx[sum], 4006 + 6);
        for i in 0..4 { let cells = cx.cells_of(c, &i); cx[cells.size] = 1; cx[cells.title].push('!'); }
        assert_eq!(cx[sum], 4 + 6 + 4);
    });
}

struct Rng(u64);
impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }

/// Random scopes, each with a collection and what is over it; readers and
/// sinks outside them, some of a scope that ended.
#[test]
fn random_scopes_against_their_contents() {
    for seed in 1..=std::env::var("SEEDS").map_or(8, |s| s.parse::<u64>().unwrap()) {
        root(|cx| {
            let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            type Live = (craft_planes::Scope, Keyed<u64, u64>, Derived<u64>, Family<u64, u64>, Projection<u64, u64>, BTreeMap<u64, u64>);
            let mut live: Vec<Live> = Vec::new();
            let at = cx.input(None::<(Keyed<u64, u64>, Derived<u64>, Projection<u64, u64>)>);
            let k = cx.input(1u64);
            let read = cx.derive(move |cx| cx[at].map(|(c, sum, shown)| (cx.iter(c).map(|e| *e.1).sum::<u64>(), cx.get(c, &2).copied(), cx[sum], cx.iter(shown).count())));
            // Sinks made at the root over a scope's collection.
            let mut over: Vec<(Derived<u64>, Derived<u64>, Option<Keyed<u64, u64>>)> = Vec::new();
            for step in 0..300 {
                match rng.below(12) {
                    0..3 => {
                        let n = rng.below(80);
                        let (s, (c, sum, fam, shown)) = cx.scope(|cx| {
                            let c = cx.keyed::<u64, u64>();
                            for i in 0..n { cx.insert(c, i, i); }
                            let map = cx.map(c, move |cx, _, v| v * cx[k]);
                            let sum = map.incremental_iter().sum(cx);
                            let fam = cx.family(move |cx, key: &u64| cx.get(c, key).copied().unwrap_or(1000) + cx[k]);
                            let shown = c.incremental_iter().filter(move |cx, _, v| *v > cx[k]).collect(cx);
                            (c, sum, fam, shown)
                        });
                        if rng.below(4) == 0 {
                            let sum = c.incremental_iter().sum(cx);
                            let map = cx.map(c, |_, _, v| v + 1);
                            over.push((sum, map.incremental_iter().sum(cx), Some(c)));
                        }
                        live.push((s, c, sum, fam, shown, (0..n).map(|i| (i, i)).collect()));
                    }
                    3..5 if !live.is_empty() => {
                        let (s, c, ..) = live.swap_remove(rng.below(live.len() as u64) as usize);
                        if cx[at].is_some_and(|a| format!("{:?}", a.0) == format!("{c:?}")) { cx[at] = None; }
                        cx.dispose(s);
                        for o in &mut over { if o.2.is_some_and(|x| format!("{x:?}") == format!("{c:?}")) { o.2 = None; } }
                    }
                    5 => cx[k] = rng.below(4),
                    6 if !live.is_empty() => { let l = &live[rng.below(live.len() as u64) as usize]; cx[at] = Some((l.1, l.2, l.4)); }
                    _ if !live.is_empty() => {
                        let i = rng.below(live.len() as u64) as usize;
                        let l = &mut live[i];
                        let key = rng.below(90);
                        if rng.below(2) == 0 { cx.insert(l.1, key, step); l.5.insert(key, step); } else { assert_eq!(cx.remove(l.1, &key), l.5.remove(&key)); }
                    }
                    _ => {}
                }
                let f = cx[k];
                for (_, c, sum, fam, shown, truth) in &live {
                    if rng.below(3) != 0 { continue; }
                    assert_eq!(cx[*sum], truth.values().sum::<u64>() * f, "seed {seed} step {step}");
                    assert_eq!(cx.iter(*c).count(), truth.len());
                    let key = rng.below(90);
                    assert_eq!(*cx.at(*fam, &key), truth.get(&key).copied().unwrap_or(1000) + f, "seed {seed} step {step}");
                    assert_eq!(cx.iter(*shown).count(), truth.values().filter(|&&v| v > f).count(), "seed {seed} step {step}");
                }
                if let (Some((c, ..)), Some(got)) = (cx[at], cx[read]) {
                    let l = live.iter().find(|l| format!("{:?}", l.1) == format!("{c:?}")).unwrap();
                    let total = l.5.values().sum::<u64>();
                    assert_eq!(got, (total, l.5.get(&2).copied(), total * f, l.5.values().filter(|&&v| v > f).count()), "seed {seed} step {step}");
                }
                for (sum, mapped, c) in &over {
                    let l = c.and_then(|c| live.iter().find(|l| format!("{:?}", l.1) == format!("{c:?}")));
                    let (total, n) = l.map_or((0, 0), |l| (l.5.values().sum::<u64>(), l.5.len() as u64));
                    assert_eq!((cx[*sum], cx[*mapped]), (total, total + n), "seed {seed} step {step}");
                }
                #[cfg(feature = "oracle")]
                if step % 20 == 0 { let bad = cx.__oracle(); assert!(bad.is_empty(), "seed {seed} step {step}: {bad:?}"); }
            }
        });
    }
}

/// Sinks, maps and selections a scope makes over what is not its own.
#[test]
fn sinks_over_an_outside_collection_leave_nothing() {
    root(|cx| {
        let c = cx.keyed::<u64, u64>();
        for i in 0..20 { cx.insert(c, i, i); }
        cx.insert(c, 50, 0);
        let chosen = cx.input(3u64);
        let set = cx.input(std::collections::BTreeSet::from([1u64, 2]));
        let shared = cx.map(c, |_, _, v| v + 1);
        let left = left(400, |n| {
            let (s, _) = cx.scope(|cx| {
                let sum = c.incremental_iter().sum(cx);
                let map = cx.map(c, |_, _, v| v * 2);
                let over = cx.map(shared, |_, _, v| v * 2);
                let folded = map.incremental_iter().sum(cx);
                let deep = over.incremental_iter().max(cx);
                let shown = c.incremental_iter().filter(|_, _, v| v % 2 == 0).collect(cx);
                let which = cx.which(move |cx| cx[chosen]);
                let members = cx.members_of(set);
                let family = cx.family(move |cx, k: &u64| cx.get(c, k).copied());
                assert_eq!((cx[sum], cx[folded], cx.iter(shown).count()), (190 + n, 380 + 2 * n, 10 + (n % 2 == 0) as usize));
                assert_eq!(cx[deep].map(|m| m.1), Some(40.max(2 * n + 2)));
                assert!(which.is(cx, &3) && !which.is(cx, &4) && members.is(cx, &1) && !members.is(cx, &5));
                assert_eq!((*cx.at(family, &3), *cx.at(family, &100)), (Some(3), None));
            });
            cx.dispose(s);
            // The next round's value of an entry past those above.
            cx.insert(c, 50, (n + 1) % 200);
        });
        assert!(left <= 0, "{left} bytes after 200 scopes");
    });
}

/// Every handle of a scope that ended is refused, before and after its
/// place is another's.
#[test]
fn handles_of_an_ended_scope_are_refused() {
    fn refused(what: &str, f: impl FnOnce()) {
        let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) else { panic!("{what}: went through") };
        let m = e.downcast_ref::<&str>().map(|m| m.to_string()).or(e.downcast_ref::<String>().cloned()).unwrap_or_default();
        assert!(m.contains("disposed"), "{what}: {m}");
    }
    root(|cx| {
        macro_rules! make { ($cx:ident) => { $cx.scope(|cx| {
            let x = cx.input(String::from("x"));
            let state = cx.state::<u64>();
            let twice = cx.derive(move |cx| cx[x].len() * 2);
            let write = cx.writable(move |cx| cx[x].len());
            let c = cx.keyed::<u64, u64>();
            cx.insert(c, 1, 1);
            let sum = c.incremental_iter().sum(cx);
            let map = cx.map(c, |_, _, v| v + 1);
            let shown = c.incremental_iter().collect(cx);
            let family = cx.family(move |cx, k: &u64| cx[x].len() as u64 + k);
            let notes = cx.keyed::<u32, Note>();
            cx.insert(notes, 1, Note { title: "a".into(), size: 1 });
            let note = cx.cells_of(notes, &1);
            let model = cx.model(Note { title: "m".into(), size: 1 });
            let which = cx.which(move |cx| cx[x].len());
            let bound = cx.bindings::<u64, ()>(|_, _, _| ());
            (x, state, twice, write, c, sum, map, shown, family, note, model, which, bound)
        }) } }
        let (s, old) = make!(cx);
        assert!(cx.is_alive(old.0) && cx.is_alive(old.4) && cx.is_alive(old.5) && cx.is_alive(old.9.size));
        cx.dispose(s);
        let check = |cx: &mut Cx| {
            let (x, state, twice, write, c, sum, map, shown, family, note, model, which, bound) = old;
            assert!(!cx.is_alive(x) && !cx.is_alive(state) && !cx.is_alive(twice) && !cx.is_alive(write) && !cx.is_alive(c) && !cx.is_alive(sum));
            assert!(!cx.is_alive(map) && !cx.is_alive(shown) && !cx.is_alive(family) && !cx.is_alive(note.size) && !cx.is_alive(model.size));
            refused("input read", || { let _ = &cx[x]; });
            refused("input write", || cx[x].push('!'));
            refused("input set", || cx.set(x, String::new()));
            refused("state read", || { let _ = cx[state]; });
            refused("state set", || cx.set(state, 1));
            refused("derived", || { let _ = cx[twice]; });
            refused("writable", || cx.set(write, 1));
            refused("insert", || cx.insert(c, 1, 2));
            refused("remove", || { cx.remove(c, &1); });
            refused("get", || { cx.get(c, &1); });
            refused("iter", || { cx.iter(c).count(); });
            refused("sum", || { let _ = cx[sum]; });
            refused("sink over", || { let _ = c.incremental_iter().sum(cx); });
            refused("map", || { cx.map_get(map, &1); });
            refused("shown", || { cx.iter(shown).count(); });
            refused("family", || { cx.at(family, &1); });
            refused("entry field", || cx[note.size] = 3);
            refused("model field", || cx[model.title].push('!'));
            refused("which", || { which.is(cx, &1); });
            refused("bind", || { cx.bind(bound, (), |_| 1); });
            refused("on_change", || { cx.on_change(x, |_| ()); });
            refused("watching a field", || { cx.on_change(model.size, |_| ()); });
        };
        check(cx);
        let (s, new) = make!(cx);
        check(cx);
        assert!(cx.is_alive(new.0) && cx.is_alive(new.4) && cx.is_alive(new.10.title));
        assert_eq!((&*cx[new.0], cx[new.5], cx[new.10.size], cx.iter(new.4).count()), ("x", 1, 1, 1));
        cx.dispose(s);
    });
}

/// A chain or a fence takes no other context's handle.
#[test]
fn another_contexts_collection_is_refused() {
    let refused = |f: &mut dyn FnMut()| assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err());
    let mut one = Cx::<Local>::new();
    let mut two = Cx::<Local>::new();
    let c = one.keyed::<u64, String>();
    one.insert(c, 1, "one".into());
    let _ = two.keyed::<u64, u64>();
    refused(&mut || { let _ = c.incremental_iter().map(|_, _, s| s.len()).sum(&mut two); });
    refused(&mut || { let _ = c.incremental_iter().collect(&mut two); });
    refused(&mut || { let _ = c.incremental_iter().sort_by_key(|_, _, s| s.len()).collect(&mut two); });
    let b = one.bindings::<u64, ()>(|_, _, _| ());
    refused(&mut || two.fence(b));
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| two.is_alive(c))).is_err());
}
