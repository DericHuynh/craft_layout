//! Cells beyond input and derive: `writable`, `derive_in_place`, `which`;
//! and `replace`, `take`, `is_observed`, a collection's `len` and `keys`.
//! Ported from craft_reactive's `solid.rs`, `core.rs`, `fuzz_core.rs`,
//! `scaling.rs`.

use craft_planes::root;
use std::cell::Cell;
use std::rc::Rc;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
}

fn seeds(normal: u64) -> u64 { std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(normal) }

#[test]
fn a_writable_derive_holds_a_write_until_its_source_changes() {
    let runs = Rc::new(Cell::new(0));
    root(|cx| {
        let name = cx.input(String::from("Ada"));
        let other = cx.input(0);
        let draft = cx.writable(move |cx| { let _ = cx[other]; cx[name].clone() });
        let r = runs.clone();
        let shown = cx.derive(move |cx| { r.set(r.get() + 1); cx[draft].len() });
        assert_eq!(cx[shown], 3);
        cx[draft] = "Edited".into();
        assert_eq!((cx[draft].as_str(), cx[shown]), ("Edited", 6), "readers see the write");
        // A source change runs the rule again; its result replaces the write.
        cx[name] = "Grace".into();
        assert_eq!(cx[draft], "Grace");
        // A source change before the write is taken in first: the write holds.
        cx[name] = "Linus".into();
        cx[draft] = "Mine".into();
        assert_eq!(cx[draft], "Mine");
        // A source that changes but gives the same result also resets.
        cx[other] += 1;
        assert_eq!(cx[draft], "Linus");
        // `set` skips an equal value: readers do not run again.
        assert_eq!(cx[shown], 5);
        runs.set(0);
        cx.set(draft, "Linus".into());
        assert_eq!(cx[shown], 5);
        assert_eq!(runs.get(), 0);
        cx.set(draft, "Lin".into());
        assert_eq!((cx[shown], runs.get()), (3, 1));
    });
}

/// Writable derives against a reference that tracks writes and sources.
#[test]
fn writable_derives_hold_writes_until_a_source_moves() {
    for seed in 0..seeds(150) {
        let mut rng = Rng(0x1f2e3d4c ^ (seed + 1).wrapping_mul(0x9e3779b97f4a7c15));
        root(|cx| {
            let a = cx.input(rng.below(10) as i64);
            let b = cx.input(rng.below(10) as i64);
            let w = cx.writable(move |cx| cx[a] * 10 + cx[b]);
            let reader = cx.derive(move |cx| cx[w] + 1);
            let effect_saw = Rc::new(Cell::new(0));
            let e = effect_saw.clone();
            cx.effect(move |cx| cx[w], move |_, v| e.set(v));
            let (mut av, mut bv) = (cx[a], cx[b]);
            let mut written: Option<i64> = None;
            for step in 0..200 {
                match rng.below(6) {
                    0 => { av = rng.below(10) as i64; cx[a] = av; written = None; }
                    1 => { bv = rng.below(10) as i64; cx[b] = bv; written = None; }
                    2 => { let v = rng.below(500) as i64; cx[w] = v; written = Some(v); }
                    3 => cx.set(a, av),
                    4 => { let v = rng.below(500) as i64; cx.set(w, v); written = Some(v); }
                    _ => {}
                }
                let want = written.unwrap_or(av * 10 + bv);
                cx.flush();
                assert_eq!((cx[w], cx[reader], effect_saw.get()), (want, want + 1, want), "seed {seed} step {step}");
            }
        });
    }
}

/// A cell edited in place: its readers run again only when the rule says it
/// changed, and its value keeps its buffer between runs.
#[test]
fn a_cell_edited_in_place_keeps_its_buffer() {
    let runs = Rc::new(Cell::new(0));
    root(|cx| {
        let name = cx.input(String::from("Ada"));
        let shown = cx.derive_in_place(String::with_capacity(64), move |cx, out: &mut String| {
            let now = cx[name].as_str();
            if out == now { return false; }
            out.clear();
            out.push_str(now);
            true
        });
        let r = runs.clone();
        let reader = cx.derive(move |cx| { r.set(r.get() + 1); cx[shown].len() });
        assert_eq!((cx[reader], runs.get()), (3, 1));
        let buffer = cx[shown].as_ptr();
        cx[name] = String::from("Grace");
        assert_eq!((cx[reader], runs.get()), (5, 2));
        assert_eq!(cx[shown].as_ptr(), buffer, "the same buffer, rewritten");
        cx[name] = String::from("Grace");
        assert_eq!((cx[reader], runs.get()), (5, 2), "unchanged: the reader stays");
    });
}

/// In-place cells made and disposed in scopes reuse slots, and drop what
/// they hold (values and first values) once.
#[test]
fn in_place_cells_in_scopes_drop_once() {
    let live = Rc::new(Cell::new(0i64));
    struct Counted(Rc<Cell<i64>>);
    impl Clone for Counted { fn clone(&self) -> Self { self.0.set(self.0.get() + 1); Counted(self.0.clone()) } }
    impl Drop for Counted { fn drop(&mut self) { self.0.set(self.0.get() - 1); } }
    root(|cx| {
        let n = cx.input(1u32);
        for round in 0..20 {
            live.set(live.get() + 1);
            let init = Counted(live.clone());
            let (child, ()) = cx.scope(|cx| {
                let c = cx.derive_in_place(init, move |cx, _: &mut Counted| cx[n] > 0);
                if round % 2 == 0 { let _ = &cx[c]; }
            });
            cx.dispose(child);
        }
    });
    assert_eq!(live.get(), 0, "every value and first value dropped");
}

/// `which`: a new choice runs the rules of the key it left and the key it
/// took, of 500.
#[test]
fn which_runs_two_rows_per_choice() {
    let runs: Rc<Vec<Cell<u32>>> = Rc::new((0..500).map(|_| Cell::new(0)).collect());
    root(|cx| {
        let chosen = cx.input(0u32);
        let selected = cx.which(move |cx| cx[chosen]);
        let rows: Vec<_> = (0..500u32).map(|id| { let runs = runs.clone(); cx.derive(move |cx| { runs[id as usize].set(runs[id as usize].get() + 1); selected.is(cx, &id) }) }).collect();
        macro_rules! read { ($cx:expr) => { rows.iter().map(|r| $cx[*r]).filter(|b| *b).count() } }
        assert_eq!(read!(cx), 1);
        for step in 1..50u32 {
            let before: Vec<u32> = runs.iter().map(Cell::get).collect();
            cx.transaction(|cx| cx[chosen] = step * 7 % 500);
            assert_eq!(read!(cx), 1);
            let ran = runs.iter().zip(&before).filter(|(r, b)| r.get() != **b).count();
            assert_eq!(ran, 2, "the old and the new row");
            assert!(cx[rows[(step * 7 % 500) as usize]]);
        }
        for key in 1000..1100u32 { assert!(!selected.is(cx, &key)); }
        assert_eq!(*selected.get(cx), 49 * 7 % 500);
    });
}

/// `which` outside rules makes nothing; a row asking about a new key
/// each run leaves members nothing reads, which are reused (a census
/// stays small), and the rows' answers stay right.
#[test]
fn which_members_nothing_reads_are_reused() {
    root(|cx| {
        let chosen = cx.input(3u32);
        let selected = cx.which(move |cx| cx[chosen]);
        let before = cx.__census().derived.iter().map(|d| d.1).sum::<usize>();
        for key in 0..1000u32 { assert_eq!(selected.is(cx, &key), key == 3); }
        assert_eq!(cx.__census().derived.iter().map(|d| d.1).sum::<usize>(), before, "outside rules: no members");
        let asked = cx.input(0u32);
        let row = cx.derive(move |cx| selected.is(cx, &cx[asked]));
        let fixed = cx.derive(move |cx| selected.is(cx, &3));
        for key in 0..300u32 {
            cx[asked] = key;
            assert_eq!(cx[row], key == 3, "{key}");
            assert!(cx[fixed]);
        }
        let members = cx.__census().derived.iter().map(|d| d.1).sum::<usize>() - before;
        assert!(members <= 6, "members: {members}");
        cx[chosen] = 7;
        assert!(!cx[fixed]);
        cx[asked] = 7;
        assert!(cx[row]);
        cx[chosen] = 3;
        assert!(cx[fixed] && !cx[row]);
    });
}

#[test]
fn replace_take_and_observed() {
    root(|cx| {
        let a = cx.input(vec![1, 2]);
        let n = cx.derive(move |cx| cx[a].len());
        assert!(!cx.is_observed(a), "nothing read it yet");
        assert_eq!(cx[n], 2);
        assert!(cx.is_observed(a));
        assert!(!cx.is_observed(n));
        assert_eq!(cx.replace(a, vec![3]), [1, 2]);
        assert_eq!(cx[n], 1);
        assert_eq!(cx.take(a), [3]);
        assert_eq!(cx[n], 0);
        let (child, ()) = cx.scope(|cx| { cx.effect(move |cx| cx[n], |_, _| {}); });
        cx.flush();
        assert!(cx.is_observed(n), "an effect reads it");
        cx.dispose(child);
        assert!(!cx.is_observed(n), "the effect went with its scope");
    });
}

#[test]
fn len_and_keys() {
    let runs = Rc::new(Cell::new(0));
    root(|cx| {
        let c = cx.keyed::<u32, u32>();
        let r = runs.clone();
        let len = cx.derive(move |cx| { r.set(r.get() + 1); cx.len(c) });
        let keys = cx.derive(move |cx| cx.keys(c).copied().collect::<Vec<_>>());
        assert_eq!((cx[len], cx[keys].clone()), (0, vec![]));
        cx.insert(c, 5, 0);
        cx.insert(c, 2, 0);
        assert_eq!((cx[len], cx[keys].clone()), (2, vec![5, 2]), "slot order");
        cx.remove(c, &5);
        assert_eq!((cx[len], cx[keys].clone()), (1, vec![2]));
        cx.insert(c, 5, 1);
        assert_eq!((cx[len], cx[keys].clone()), (2, vec![5, 2]), "a key back takes its slot back");
        assert_eq!(runs.get(), 4);
    });
}

/// An app: setup builds the graph and its handler; each event a
/// transaction, effects delivered at its end.
#[test]
fn an_app_handles_events() {
    let shown = Rc::new(Cell::new(0u32));
    let s = shown.clone();
    let mut app = craft_planes::App::new(move |cx| {
        let count = cx.input(0u32);
        let doubled = cx.derive(move |cx| cx[count] * 2);
        let s = s.clone();
        cx.effect(move |cx| cx[doubled], move |_, v| s.set(v));
        Box::new(move |cx, by: u32| cx[count] += by)
    });
    assert_eq!(shown.get(), 0);
    app.send(3);
    assert_eq!(shown.get(), 6);
    app.send(1);
    assert_eq!(shown.get(), 8);
    assert_eq!(app.poll(), 0);
}

/// A lens reads and writes a part of a place; a reader of the lens
/// tracks the whole place.
#[test]
fn a_lens_is_a_part_of_a_place() {
    root(|cx| {
        let pair = cx.input((String::from("a"), 1u32));
        let first = craft_planes::lens(pair, |p: &(String, u32)| &p.0, |p: &mut (String, u32)| &mut p.0);
        let len = cx.derive(move |cx| cx[first].len());
        assert_eq!(cx[len], 1);
        cx[first].push_str("bc");
        assert_eq!(cx[len], 3);
        assert_eq!(cx[pair].0, "abc");
        cx[pair].1 = 2;
        assert_eq!(cx[first], "abc");
    });
}

/// An entry as a place: read and written by `cx[&entry]`, tracking its key.
#[test]
fn an_entry_is_a_place() {
    let runs = Rc::new(Cell::new(0));
    root(|cx| {
        let c = cx.keyed::<u32, String>();
        cx.insert(c, 1, "a".into());
        cx.insert(c, 2, "b".into());
        let one = c.entry(1);
        assert_eq!(*one.key(), 1);
        let r = runs.clone();
        let e = one.clone();
        let len = cx.derive(move |cx| { r.set(r.get() + 1); e.get(cx).map_or(0, |s| s.len()) });
        assert_eq!(cx[len], 1);
        one.get_mut(cx).unwrap().push_str("bc");
        assert_eq!(cx[len], 3);
        c.entry(2).get_mut(cx).unwrap().push('!');
        assert_eq!((cx[len], runs.get()), (3, 2), "another key: not run");
        cx.remove(c, &1);
        assert_eq!((one.get(cx), cx[len]), (None, 0), "absent: none");
    });
}

/// `bind_boxed`, and a task ready at once.
#[test]
fn small_parity_pieces() {
    let mut cx = craft_planes::Cx::new();
    let x = cx.input(1u64);
    let seen = Rc::new(Cell::new(0u64));
    let family = cx.bindings(|_, t: &mut Rc<Cell<u64>>, v: &u64| t.set(*v));
    cx.bind_boxed(family, seen.clone(), Box::new(move |cx: &craft_planes::Cx| cx[x] * 7));
    assert_eq!(seen.get(), 7);
    let d = cx.derive(move |cx| cx[x] + 1);
    assert_eq!(cx[d], 2);
    let t = cx.task(std::future::ready(5u64), move |cx, v| cx[x] = v);
    let _ = t;
    assert_eq!(cx[x], 5);
    assert_eq!(cx.poll_ready(), 0, "nothing woken");
}
