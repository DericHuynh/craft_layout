//! Binding families (FAMILIES.md §3.7) against effects: a binding delivers
//! what an effect with the same compute would apply, value for value, per
//! target, through random writes, transactions, conditional reads, ended
//! scopes and unbinding; and waits through a transition as a held effect.
use craft_reactive::{root, Cx};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

type Log = Rc<RefCell<BTreeMap<u32, Vec<u64>>>>;

/// A target: where its deliveries are logged.
struct Target { id: u32, log: Log }

fn deliver(_: &mut Cx<'_, '_>, target: &mut Target, value: &u64) { target.log.borrow_mut().entry(target.id).or_default().push(*value); }

/// A compute, its context's lifetimes inferred from where it is used.
fn rule<'s, 'env, F: Fn(&Cx<'s, 'env>) -> u64 + Copy>(f: F) -> F { f }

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
                    0 if !scopes.is_empty() => { let child = scopes.swap_remove((next() % scopes.len() as u64) as usize); cx.dispose_scope(child); }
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

fn waker() -> Context<'static> { Context::from_waker(Waker::noop()) }

#[derive(Clone, Default)]
struct Server { replies: Rc<RefCell<BTreeMap<u32, u64>>> }
struct Reply { server: Server, request: u32 }
impl Future for Reply {
    type Output = u64;
    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<u64> {
        match self.server.replies.borrow_mut().remove(&self.request) { Some(v) => Poll::Ready(v), None => Poll::Pending }
    }
}
impl Server {
    fn answer(&self, cx: &mut Cx<'_, '_>, request: u32, value: u64) { self.replies.borrow_mut().insert(request, value); cx.poll(&mut waker()); }
}

/// As `async_spec::d25`: a binding that read held work waits, and delivers
/// once, the committed answer, as an effect does.
#[test]
fn a_held_binding_delivers_once_at_commit() {
    let server = Server::default();
    let (by_effect, by_binding): (Log, Log) = (Rc::default(), Rc::default());
    root(|cx| {
        let user = cx.input(1u32);
        let s = server.clone();
        let name = cx.resource(|cx| cx[user], move |id| Reply { server: s.clone(), request: id });
        let compute = rule(move |cx| cx[user] as u64 * 1000 + cx[name].unwrap_or(0));
        let le = by_effect.clone();
        cx.effect(compute, move |_, v| le.borrow_mut().entry(0).or_default().push(v));
        let family = cx.bindings(deliver);
        family.bind(cx, Target { id: 0, log: by_binding.clone() }, compute);
        server.answer(cx, 1, 7);
        cx.transaction(|cx| cx[user] = 2);
        cx.transaction(|cx| cx[user] = 3);
        assert_eq!(*by_binding.borrow(), *by_effect.borrow());
        server.answer(cx, 2, 8);
        assert_eq!(*by_binding.borrow(), *by_effect.borrow(), "a superseded answer reveals nothing");
        server.answer(cx, 3, 9);
        assert_eq!(*by_binding.borrow(), *by_effect.borrow());
        assert_eq!(by_binding.borrow()[&0].last(), Some(&3009));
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
        cx.effect(move |cx| cx.get(rows, &1).is_some(), move |cx, present| if !present && let Some(row) = c.take() { cx.dispose_scope(row) });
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
        cx.transaction(|cx| cx[x] = 2);
        cx.transaction(|cx| cx[x] = 3);
        assert_eq!(*seen.borrow(), [1, 1, 2], "each effect ran before its flush's bindings");
        assert_eq!(delivered.get(), 3);
    });
}
