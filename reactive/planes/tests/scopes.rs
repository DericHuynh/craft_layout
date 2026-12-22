//! Scopes and disposal.

use craft_planes::{Cx, Derived, Input};
use rand::{Rng, SeedableRng, rngs::StdRng};
use std::cell::RefCell;
use std::rc::Rc;

/// A disposed scope's effects stop, its cleanups run (children's first,
/// newest first), and what reads the root goes on.
#[test]
fn dispose_stops_effects_and_runs_cleanups() {
    craft_planes::root(|cx| {
        let log = Rc::new(RefCell::new(Vec::new()));
        let x = cx.input(1u64);
        let l = log.clone();
        let (outer, ()) = cx.scope(|cx| {
            let l2 = l.clone();
            cx.effect(move |cx| cx[x], move |_, v| l2.borrow_mut().push(format!("outer {v}")));
            let l3 = l.clone();
            cx.on_cleanup(move |_| l3.borrow_mut().push("outer cleanup 1".into()));
            let l4 = l.clone();
            cx.on_cleanup(move |_| l4.borrow_mut().push("outer cleanup 2".into()));
            cx.scope(|cx| {
                let l5 = l.clone();
                cx.effect(move |cx| cx[x] * 10, move |_, v| l5.borrow_mut().push(format!("inner {v}")));
                let l6 = l.clone();
                cx.on_cleanup(move |_| l6.borrow_mut().push("inner cleanup".into()));
            });
        });
        cx.flush();
        cx.transaction(|cx| cx[x] = 2);
        cx.dispose(outer);
        cx.transaction(|cx| cx[x] = 3);
        assert_eq!(*log.borrow(), ["outer 1", "inner 10", "outer 2", "inner 20", "inner cleanup", "outer cleanup 2", "outer cleanup 1"]);
        // A stale scope does nothing.
        cx.dispose(outer);
    });
}

/// Show and hide: an effect of a scope makes and ends a child scope.
#[test]
fn an_effect_shows_and_hides_a_child() {
    craft_planes::root(|cx| {
        let shown = cx.input(true);
        let count = cx.input(0u64);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        let (_, ()) = cx.scope(|cx| {
            let this = cx.this().unwrap();
            let child = Rc::new(RefCell::new(None));
            cx.effect(move |cx| cx[shown], move |cx, shown| {
                if let Some(c) = child.borrow_mut().take() { cx.dispose(c); }
                if shown {
                    let s = s.clone();
                    let (c, ()) = cx.scope_in(this, |cx| {
                        let label = cx.derive(move |cx| cx[count] + 100);
                        cx.effect(move |cx| cx[label], move |_, v| s.borrow_mut().push(v));
                    });
                    *child.borrow_mut() = Some(c);
                }
            });
        });
        cx.flush();
        cx.transaction(|cx| cx[count] = 1);
        cx.transaction(|cx| cx[shown] = false);
        cx.transaction(|cx| cx[count] = 2);
        cx.transaction(|cx| cx[shown] = true);
        assert_eq!(*seen.borrow(), [100, 101, 102]);
    });
}

/// An effect's apply disposing its own scope: it finishes running; its
/// closures go after the flush.
#[test]
fn an_effect_disposes_its_own_scope() {
    craft_planes::root(|cx| {
        let x = cx.input(0u64);
        let me = Rc::new(RefCell::new(None));
        let runs = Rc::new(RefCell::new(0));
        let (m, r) = (me.clone(), runs.clone());
        let (scope, ()) = cx.scope(|cx| {
            cx.effect(move |cx| cx[x], move |cx, v| {
                *r.borrow_mut() += 1;
                if v == 1 { if let Some(s) = m.borrow_mut().take() { cx.dispose(s); } }
            });
        });
        *me.borrow_mut() = Some(scope);
        cx.flush();
        cx.transaction(|cx| cx[x] = 1);
        cx.transaction(|cx| cx[x] = 2);
        assert_eq!(*runs.borrow(), 2);
    });
}

#[test]
#[should_panic(expected = "a handle used after its scope was disposed")]
fn reading_a_disposed_cell_panics() {
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        let (s, d) = cx.scope(|cx| cx.derive(move |cx| cx[x] + 1));
        assert_eq!(cx[d], 2);
        cx.dispose(s);
        let _ = cx[d];
    });
}

/// Churn: scopes made and disposed many times reuse their slots, and drop
/// what they held.
#[test]
fn churn_reuses_slots_and_drops_values() {
    let held = Rc::new(());
    craft_planes::root(|cx| {
        let x = cx.input(1u64);
        for round in 0..10_000u64 {
            let h = held.clone();
            let (s, d) = cx.scope(|cx| {
                let own = cx.input(round);
                let h2 = h.clone();
                let d = cx.derive(move |cx| { let _ = &h2; cx[x] + cx[own] });
                cx.effect(move |cx| cx[d], move |_, v| { let _ = &h; assert_eq!(v, 1 + round); });
                cx.on_change(d, |_| {});
                d
            });
            cx.flush();
            assert_eq!(cx[d], 1 + round);
            cx.dispose(s);
        }
        let (slots, free) = cx.__slots();
        assert!(slots < 16, "slots made: {slots} (free {free})");
        assert_eq!(Rc::strong_count(&held), 1, "closures dropped");
    });
}

/// Random scope trees: cells of a scope read the root's inputs, their
/// scope's own cells and their ancestors'; scopes are made (nested, or
/// under an earlier one from outside) and disposed at random; every live
/// cell's value is checked against its formula computed directly.
#[test]
fn random_scopes() {
    let seeds: u64 = std::env::var("SEEDS").map_or(300, |s| s.parse().unwrap());
    for seed in 0..seeds { random(seed); }
}

/// A cell's formula: the sum of what it reads, plus its own number.
#[derive(Clone)]
struct Model { reads: Vec<usize>, add: u64 }

fn random(seed: u64) {
    let mut r = StdRng::seed_from_u64(seed);
    let mut cx: Cx = Cx::new();
    let inputs: Vec<Input<u64>> = (0..6).map(|i| cx.input(i)).collect();
    let mut vals: Vec<u64> = (0..6).collect();
    // Cells: (handle, model, scope index or none, alive). Their reads are
    // indices of earlier cells (in the root, their scope or an ancestor's)
    // or of inputs (as `usize::MAX - i`).
    let mut cells: Vec<(Derived<u64>, Model, Option<usize>, bool)> = Vec::new();
    // Scopes: (handle, parent, alive).
    let mut scopes: Vec<(craft_planes::Scope, Option<usize>, bool)> = Vec::new();
    fn ancestors(scopes: &[(craft_planes::Scope, Option<usize>, bool)], mut s: Option<usize>) -> Vec<usize> {
        let mut v = Vec::new();
        while let Some(i) = s { v.push(i); s = scopes[i].1; }
        v
    }
    fn eval(cells: &[(Derived<u64>, Model, Option<usize>, bool)], vals: &[u64], m: &Model) -> u64 {
        m.reads.iter().map(|&k| if k >= usize::MAX - 16 { vals[usize::MAX - k] } else { eval(cells, vals, &cells[k].1) }).fold(m.add, u64::wrapping_add)
    }
    for _step in 0..60 {
        match r.random_range(0..10) {
            0..4 => {
                // A new scope, under a live one or the root, with a few cells.
                let live: Vec<usize> = (0..scopes.len()).filter(|&i| scopes[i].2).collect();
                let parent = if !live.is_empty() && r.random_range(0..2) == 0 { Some(live[r.random_range(0..live.len())]) } else { None };
                let anc = ancestors(&scopes, parent);
                let me = scopes.len();
                let readable: Vec<usize> = (0..cells.len()).filter(|&k| cells[k].3 && cells[k].2.is_none_or(|s| anc.contains(&s))).collect();
                let n = r.random_range(1..5);
                let mut made = Vec::new();
                for j in 0..n {
                    let mut reads = Vec::new();
                    for _ in 0..r.random_range(0..3) {
                        match r.random_range(0..3) {
                            0 if !readable.is_empty() => reads.push(readable[r.random_range(0..readable.len())]),
                            1 if j > 0 => reads.push(cells.len() + made.len() - 1 - r.random_range(0..j)),
                            _ => reads.push(usize::MAX - r.random_range(0..6)),
                        }
                    }
                    made.push(Model { reads, add: r.random_range(0..100) });
                }
                let handles: Vec<Option<Derived<u64>>> = cells.iter().map(|c| c.3.then_some(c.0)).collect();
                let build = |cx: &mut Cx, handles: &Vec<Option<Derived<u64>>>| {
                    let mut out: Vec<Derived<u64>> = Vec::new();
                    for m in &made {
                        let srcs: Vec<Result<Input<u64>, Derived<u64>>> = m.reads.iter().map(|&k| if k >= usize::MAX - 16 { Ok(inputs[usize::MAX - k]) } else if k < handles.len() { Err(handles[k].unwrap()) } else { Err(out[k - handles.len()]) }).collect();
                        let add = m.add;
                        out.push(cx.derive(move |cx| srcs.iter().map(|s| match s { Ok(i) => cx[*i], Err(d) => cx[*d] }).fold(add, u64::wrapping_add)));
                    }
                    out
                };
                let (scope, out) = match parent {
                    Some(p) if r.random_range(0..2) == 0 => cx.scope_in(scopes[p].0, |cx| build(cx, &handles)),
                    _ => cx.scope(|cx| build(cx, &handles)),
                };
                let parent = if out.is_empty() { None } else { parent };
                let parent = parent.filter(|_| true);
                scopes.push((scope, parent, true));
                for (h, m) in out.into_iter().zip(made) { cells.push((h, m, Some(me), true)); }
                // `scope` (not `scope_in`) under no build: the root.
                let _ = parent;
            }
            4..6 => {
                // Dispose a live scope (and its descendants).
                let live: Vec<usize> = (0..scopes.len()).filter(|&i| scopes[i].2).collect();
                if live.is_empty() { continue; }
                let s = live[r.random_range(0..live.len())];
                cx.dispose(scopes[s].0);
                for i in 0..scopes.len() { if ancestors(&scopes, Some(i)).contains(&s) { scopes[i].2 = false; } }
                for c in cells.iter_mut() { if c.2.is_some_and(|i| !scopes[i].2) { c.3 = false; } }
            }
            _ => {
                let i = r.random_range(0..6);
                let v = r.random_range(0..1000);
                cx[inputs[i]] = v;
                vals[i] = v;
            }
        }
        for (k, c) in cells.iter().enumerate() {
            if c.3 { assert_eq!(cx[c.0], eval(&cells, &vals, &c.1), "seed {seed}: cell {k}"); }
        }
    }
}
