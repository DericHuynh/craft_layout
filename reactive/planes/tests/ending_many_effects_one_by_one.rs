//! Stopping a scope's effects one at a time (`dispose(effect)`) walks the
//! scope's list of cells for each: quadratic in what the scope made.
mod steady;
use craft_planes::{Cx, Effect, root};
use std::{cell::RefCell, rc::Rc, time::Instant};

#[test]
fn effects_of_one_scope_one_by_one() {
    let time = |n: u32| root(|cx| {
        let x = cx.input(0u32);
        let (_scope, effects) = cx.scope(|cx| (0..n).map(|_| cx.effect(move |cx| cx[x], |_, _| ())).collect::<Vec<_>>());
        cx.flush();
        let t = Instant::now();
        for e in effects { cx.dispose(e); }
        t.elapsed()
    });
    steady::grows_less(300, || time(2_000), || time(64_000));
}

/// Effects stopped and made at random in several scopes, their slots
/// passed around: those that live hear of a write, each once, and each is
/// dropped once.
#[test]
fn slots_go_around() {
    let mut n = 0x9E37_79B9_7F4A_7C15u64;
    let mut below = move |m: usize| { n ^= n << 13; n ^= n >> 7; n ^= n << 17; n as usize % m };
    root(|cx| {
        let x = cx.input(0u32);
        let heard: Rc<RefCell<Vec<u32>>> = Rc::default();
        let alive = Rc::new(());
        let mut made = 0;
        let mut make = |cx: &mut Cx| {
            made += 1;
            let (id, heard, alive) = (made, heard.clone(), alive.clone());
            (id, cx.effect(move |cx| (cx[x], Rc::strong_count(&alive) > 0), move |_, _| heard.borrow_mut().push(id)))
        };
        let mut scopes: Vec<(craft_planes::Scope, Vec<(u32, Effect)>)> = (0..4).map(|_| cx.scope(|_| Vec::new())).collect();
        for round in 1..400 {
            for _ in 0..below(40) {
                let (scope, effects) = &mut scopes[below(4)];
                if below(5) < 2 || effects.is_empty() { effects.push(cx.enter(*scope, |cx| make(cx)).unwrap()); }
                else { let at = below(effects.len()); cx.dispose(effects.swap_remove(at).1); }
            }
            if below(9) == 0 { let at = below(4); cx.dispose(scopes[at].0); scopes[at] = cx.scope(|_| Vec::new()); }
            cx.flush();
            heard.borrow_mut().clear();
            cx.set(x, round);
            cx.flush();
            let mut want: Vec<u32> = scopes.iter().flat_map(|(_, e)| e.iter().map(|e| e.0)).collect();
            want.sort();
            let mut got = heard.borrow().clone();
            got.sort();
            assert_eq!(got, want, "round {round}");
            assert_eq!(Rc::strong_count(&alive), 1 + want.len());
        }
    });
}
