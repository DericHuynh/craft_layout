//! Binding families against effects: a binding delivers what an effect
//! with the same compute would apply, value for value, per target, through
//! random writes, transactions, conditional reads, ended scopes and
//! unbinding.
use craft_planes::{root, Cx};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

type Log = Rc<RefCell<BTreeMap<u32, Vec<u64>>>>;

/// A target: where its deliveries are logged.
struct Target { id: u32, log: Log }

fn deliver(_: &mut Cx, target: &mut Target, value: &u64) { target.log.borrow_mut().entry(target.id).or_default().push(*value); }

/// A compute.
fn rule<F: Fn(&Cx) -> u64 + Copy>(f: F) -> F { f }

fn rng(mut seed: u64) -> impl FnMut() -> u64 { move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed } }

#[test]
fn bindings_deliver_what_effects_apply() {
    let scale: u64 = std::env::var("FUZZ_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    for seed in 1..=(if cfg!(miri) { 2 } else { 40 * scale }) {
        let mut next = rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let by_effect: Log = Rc::default();
        let by_binding: Log = Rc::default();
        root(|cx| {
            let inputs: Vec<_> = (0..6).map(|i| cx.input(i as u64)).collect();
            let family = cx.bindings(deliver);
            // A derived cell between some computes and the inputs.
            let (a, b) = (inputs[0], inputs[1]);
            let sum = cx.derive(move |cx| cx[a] + cx[b]);
            let mut bound = Vec::new();
            let mut scopes = Vec::new();
            for id in 0..(if cfg!(miri) { 6 } else { 24 }) as u32 {
                let (p, q, flag) = (inputs[(next() % 6) as usize], inputs[(next() % 6) as usize], inputs[(next() % 6) as usize]);
                let modulus = 1 + next() % 4;
                let compute = rule(move |cx| if cx[flag] % 2 == 0 { cx[p] % modulus } else { (cx[q] + cx[sum]) % modulus });
                let (le, lb) = (by_effect.clone(), by_binding.clone());
                if next() % 3 == 0 {
                    // In a scope: both end with it.
                    let (child, _) = cx.scope(|cx| {
                        cx.effect(compute, move |_, v| le.borrow_mut().entry(id).or_default().push(v));
                        cx.bind(family, Target { id, log: lb }, compute);
                    });
                    scopes.push(child);
                } else {
                    let effect = cx.effect(compute, move |_, v| le.borrow_mut().entry(id).or_default().push(v));
                    let binding = family.bind(cx, Target { id, log: lb }, compute);
                    bound.push((effect, binding));
                }
            }
            assert_eq!(*by_binding.borrow(), *by_effect.borrow(), "seed {seed}: first values");
            for round in 0..(if cfg!(miri) { 8 } else { 120 }) {
                match next() % 10 {
                    0 if !scopes.is_empty() => { let child = scopes.swap_remove((next() % scopes.len() as u64) as usize); cx.dispose(child); }
                    1 if !bound.is_empty() => { let (effect, binding) = bound.swap_remove((next() % bound.len() as u64) as usize); cx.dispose(effect); family.unbind(cx, binding); }
                    2..=4 => cx.transaction(|cx| for _ in 0..(1 + next() % 4) { let i = (next() % 6) as usize; cx[inputs[i]] = next() % 7; }),
                    _ => { let i = (next() % 6) as usize; cx[inputs[i]] = next() % 7; }
                }
                if next() % 2 == 0 { cx.flush(); }
                assert_eq!(*by_binding.borrow(), *by_effect.borrow(), "seed {seed}, round {round}");
            }
        });
    }
}

/// An unbound binding delivers nothing more, and its slot is reused.
#[test]
fn unbinding_from_a_delivery_stops_it() {
    root(|cx| {
        let x = cx.input(0u64);
        let log: Log = Rc::default();
        let family = cx.bindings(deliver);
        let binding = family.bind(cx, Target { id: 0, log: log.clone() }, move |cx| cx[x]);
        cx[x] = 1;
        // A write outside a transaction delivers at the next flush.
        cx.flush();
        family.unbind(cx, binding);
        cx[x] = 2;
        cx.flush();
        assert_eq!(log.borrow()[&0], [0, 1]);
        // Its slot is reused by the next binding.
        family.bind(cx, Target { id: 1, log: log.clone() }, move |cx| cx[x] * 10);
        cx[x] = 3;
        cx.flush();
        assert_eq!(log.borrow()[&1], [20, 30]);
    });
}

/// An owner's effect ends a binding's scope before the binding re-runs,
/// whichever was made first: bindings deliver after the effects.
#[test]
fn an_owner_ends_a_binding_before_it_reruns() {
    root(|cx| {
        let log: Log = Rc::default();
        let family = cx.bindings(deliver);
        let rows = cx.keyed::<u32, u64>();
        cx.insert(rows, 1, 10);
        let child = Rc::new(std::cell::Cell::new(None));
        // The binding before its owner's effect: no order between them is
        // needed, since bindings deliver after the effects.
        let l = log.clone();
        let (made, _) = cx.scope(move |cx| {
            // Reads its key, which must be there: it panics if re-run after
            // the key went.
            cx.bind(family, Target { id: 1, log: l }, move |cx| *cx.get(rows, &1).expect("its row"));
        });
        child.set(Some(made));
        let c = child.clone();
        cx.effect(move |cx| cx.get(rows, &1).is_some(), move |cx, present| if !present && let Some(row) = c.take() { cx.dispose(row) });
        cx.insert(rows, 1, 11);
        cx.flush();
        cx.transaction(|cx| { cx.remove(rows, &1); });
        assert_eq!(log.borrow()[&1], [10, 11]);
        assert!(child.get().is_none(), "the owner ended it");
    });
}

/// The projection's law: an effect does not see what bindings deliver in
/// the same flush; bindings deliver after the effects have settled.
#[test]
fn bindings_deliver_after_the_effects() {
    root(|cx| {
        let x = cx.input(1u64);
        let delivered = Rc::new(std::cell::Cell::new(0u64));
        let family = cx.bindings(|_, target: &mut Rc<std::cell::Cell<u64>>, v: &u64| target.set(*v));
        family.bind(cx, delivered.clone(), move |cx| cx[x]);
        assert_eq!(delivered.get(), 1, "its first value, in the transaction it was made in");
        let seen: Rc<RefCell<Vec<u64>>> = Rc::default();
        let (d, s) = (delivered.clone(), seen.clone());
        cx.effect(move |cx| cx[x], move |_, _| s.borrow_mut().push(d.get()));
        // The first value arrives at the next flush.
        cx.flush();
        cx.transaction(|cx| cx[x] = 2);
        cx.transaction(|cx| cx[x] = 3);
        assert_eq!(*seen.borrow(), [1, 1, 2], "each effect ran before its flush's bindings");
        assert_eq!(delivered.get(), 3);
    });
}

/// Bindings deliver once per flush, after every round of effects: an
/// effect chain writing what a binding reads over several rounds gives the
/// binding one delivery, the settled value.
#[test]
fn bindings_deliver_once_after_all_rounds() {
    root(|cx| {
        let a = cx.input(0u64);
        let b = cx.input(0u64);
        let c = cx.input(0u64);
        let d = cx.input(0u64);
        cx.effect(move |cx| cx[a], move |cx, v| cx[b] = v + 1);
        cx.effect(move |cx| cx[b], move |cx, v| cx[c] = v + 1);
        cx.effect(move |cx| cx[c], move |cx, v| cx[d] = v + 1);
        let log: Log = Rc::default();
        let family = cx.bindings(deliver);
        family.bind(cx, Target { id: 0, log: log.clone() }, move |cx| cx[b] * 100 + cx[d]);
        assert_eq!(log.borrow()[&0], [103]);
        cx.transaction(|cx| cx[a] = 10);
        assert_eq!(log.borrow()[&0], [103, 1113], "one delivery: the settled value");
    });
}

/// Shared computes (`share`, `bind_shared`): many bindings of one closure,
/// each given its target (a template's site and its rows), deliver what a
/// binding with its own compute would, through writes, unbinding and
/// `unshare` while bindings remain.
#[test]
fn shared_computes_deliver_what_own_computes_do() {
    for seed in 1..=(if cfg!(miri) { 2u64 } else { 30 }) {
        let mut next = rng(seed.wrapping_mul(0x2545_f491_4f6c_dd1d));
        let by_own: Log = Rc::default();
        let by_shared: Log = Rc::default();
        root(|cx| {
            // A row's entry: an input per key.
            let entries: Vec<_> = (0..8).map(|i| cx.input(i as u64 * 3)).collect();
            let theme = cx.input(1u64);
            let family = cx.bindings(deliver);
            let entries2 = entries.clone();
            let shared = cx.share(family, move |cx, t: &Target| cx[entries2[t.id as usize % 8]] * cx[theme] + t.id as u64);
            let mut bound = Vec::new();
            let mut unshared = false;
            for round in 0..(if cfg!(miri) { 10 } else { 150 }) {
                match next() % 6 {
                    0 | 1 if !unshared => {
                        let id = (next() % 1000) as u32 + 100 * round;
                        let e = entries[id as usize % 8];
                        let own = family.bind(cx, Target { id, log: by_own.clone() }, move |cx| cx[e] * cx[theme] + id as u64);
                        let sh = cx.bind_shared(shared, Target { id, log: by_shared.clone() });
                        bound.push((own, sh));
                    }
                    2 if !bound.is_empty() => {
                        let (own, sh) = bound.swap_remove((next() % bound.len() as u64) as usize);
                        family.unbind(cx, own);
                        cx.dispose(sh);
                    }
                    3 if !unshared && round > 50 => { cx.unshare(shared); unshared = true; }
                    4 => { let t = cx[theme]; cx[theme] = t % 3 + 1; }
                    _ => { let i = (next() % 8) as usize; cx[entries[i]] = next() % 50; }
                }
                assert_eq!(*by_shared.borrow(), *by_own.borrow(), "seed {seed}, round {round}");
            }
        });
    }
}

/// A shared compute's handle kept past its end is refused, though its place
/// is another's by then: it named that one.
#[test]
fn a_stale_shared_compute_is_refused() {
    let log: Log = Rc::default();
    let target = |id| Target { id, log: log.clone() };
    let said = |f: &mut dyn FnMut()| std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).err().map(|p| p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap());
    root(|cx| {
        let family = cx.bindings(deliver);
        let old = cx.share(family, |_, t: &Target| 100 + t.id as u64);
        cx.unshare(old);
        let new = cx.share(family, |_, t: &Target| 200 + t.id as u64);
        assert_eq!(said(&mut || { cx.bind_shared(old, target(1)); }).as_deref(), Some("a shared compute bound after it went"));
        assert!(log.borrow().is_empty());
        // Unshared again, with bindings and without: not the other.
        cx.unshare(old);
        let b = cx.bind_shared(new, target(2));
        cx.unshare(old);
        let c = cx.bind_shared(new, target(3));
        assert_eq!(*log.borrow(), BTreeMap::from([(2, vec![202]), (3, vec![203])]));
        // One that goes with its last binding is as gone.
        cx.unshare(new);
        assert!(said(&mut || { cx.bind_shared(new, target(4)); }).is_some());
        cx.dispose(b);
        cx.dispose(c);
        let third = cx.share(family, |_, t: &Target| 300 + t.id as u64);
        cx.unshare(new);
        assert!(said(&mut || { cx.bind_shared(new, target(5)); }).is_some());
        cx.bind_shared(third, target(6));
        assert_eq!(log.borrow().len(), 3);
        assert_eq!(log.borrow()[&6], [306]);
    });
}

/// Row tables (`row_table`, `site`, `add_row`, `put_member`, `end_row`): a
/// row's members, placed at its slot in each site, deliver what bindings
/// with their own computes do, through writes to the rows' entries (read
/// through the table's one edge per row), writes the members read of
/// their own, rows ended and their slots reused, and the table's scope
/// ended. A site that keeps no value delivers each run: its deliveries,
/// equal neighbours merged, are the own bindings'.
#[test]
fn row_tables_deliver_what_own_computes_do() {
    for seed in 1..=(if cfg!(miri) { 2u64 } else { 30 }) {
        let mut next = rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let by_own: Log = Rc::default();
        let by_kept: Log = Rc::default();
        let by_each: Log = Rc::default();
        root(|cx| {
            let entries: Vec<_> = (0..8).map(|i| cx.input(i as u64 * 3)).collect();
            let theme = cx.input(1u64);
            let family = cx.bindings(deliver);
            let (scope, (table, kept, each)) = cx.scope(|cx| {
                let table = cx.row_table();
                let e1 = entries.clone();
                let kept = cx.site(table, true, move |cx, _row, t: &Target| cx[e1[t.id as usize % 8]] * cx[theme] + t.id as u64, |cx, t, v| deliver(cx, t, v));
                let e2 = entries.clone();
                let each = cx.site(table, false, move |cx, _row, t: &Target| cx[e2[t.id as usize % 8]] + 2 * t.id as u64, |cx, t, v| deliver(cx, t, v));
                (table, kept, each)
            });
            let mut rows = Vec::new();
            for round in 0..(if cfg!(miri) { 10 } else { 150 }) {
                match next() % 6 {
                    0 | 1 => {
                        let id = (next() % 1000) as u32 + 1000 * round;
                        let e = entries[id as usize % 8];
                        let own = family.bind(cx, Target { id, log: by_own.clone() }, move |cx| cx[e] * cx[theme] + id as u64);
                        let own2 = family.bind(cx, Target { id: id + 500_000, log: by_own.clone() }, move |cx| cx[e] + 2 * id as u64);
                        let row = cx.add_row(table, |cx| { let _ = cx[e]; });
                        assert!(!rows.iter().any(|r: &(u32, _, _)| r.0 == row), "a live row's slot given again");
                        cx.put_member(kept, row, Target { id, log: by_kept.clone() });
                        cx.put_member(each, row, Target { id, log: by_each.clone() });
                        rows.push((row, own, own2));
                    }
                    2 if !rows.is_empty() => {
                        let (row, own, own2) = rows.swap_remove((next() % rows.len() as u64) as usize);
                        family.unbind(cx, own);
                        family.unbind(cx, own2);
                        cx.end_row(table, row);
                    }
                    3 => { let t = cx[theme]; cx[theme] = t % 3 + 1; }
                    _ => { let i = (next() % 8) as usize; cx[entries[i]] = next() % 50; }
                }
                let own = by_own.borrow();
                assert_eq!(*by_kept.borrow(), own.iter().filter(|e| *e.0 < 500_000).map(|(k, v)| (*k, v.clone())).collect::<BTreeMap<_, _>>(), "seed {seed}, round {round}");
                let mut each = by_each.borrow().clone();
                for v in each.values_mut() { v.dedup(); }
                assert_eq!(each, own.iter().filter(|e| *e.0 >= 500_000).map(|(k, v)| (*k - 500_000, v.clone())).collect::<BTreeMap<_, _>>(), "seed {seed}, round {round}");
            }
            cx.dispose(scope);
            // Ended with its scope: a row ended late does nothing.
            if let Some(&(row, ..)) = rows.first() { cx.end_row(table, row); }
        });
    }
}
