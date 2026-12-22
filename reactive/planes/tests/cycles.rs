//! The panic of a rule that reads its own value names the rules on the way.
use craft_planes::{Derived, Family, root};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// What `f` panicked with.
fn panic_of(f: impl FnOnce()) -> String {
    let p = catch_unwind(AssertUnwindSafe(f)).expect_err("it panics");
    p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).expect("a message")
}

#[test]
fn a_cycle_names_the_rules_and_keys_on_the_way() {
    root(|cx| {
        let next = cx.input(vec![1u32, 2, 1]);
        let walk = cx.recursive_family(move |cx, walk: Family<u32, u32>, &k: &u32| cx.at(walk, &cx[next][k as usize]) + 1);
        let start = cx.derive(move |cx| *cx.at(walk, &0));
        let text = panic_of(|| { let _ = cx[start]; });
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "cycle: a rule reads its own value");
        assert_eq!(lines.len(), 4, "0 leads to the loop, and is not on it: {text}");
        for (line, key) in lines[1..].iter().zip(["for key 1 ", "for key 2 ", "for key 1 "]) {
            assert!(line.contains("a_cycle_names_the_rules_and_keys_on_the_way") && line.contains(key), "{text}");
        }
        assert!(lines[2].starts_with("  reads ") && lines[1].split(" for ").next().unwrap().trim() == lines[3].split(" for ").next().unwrap().trim().trim_start_matches("reads "), "{text}");
        // The graph works on.
        cx[next] = vec![1, 2, 3, 3];
        assert!(catch_unwind(AssertUnwindSafe(|| { let _ = cx[start]; })).is_err());
    });
}

/// A loop closed by an update passes through cells that are only being
/// checked: they are named too.
#[test]
fn a_cycle_through_cells_being_checked() {
    root(|cx| {
        let closed = cx.input(false);
        let link = cx.input(None::<Derived<u32>>);
        let a = cx.derive(move |cx| if cx[closed] { cx[cx[link].unwrap()] } else { 1 });
        let b = cx.derive(move |cx| cx[a] + 1);
        let c = cx.derive(move |cx| cx[b] + 1);
        assert_eq!(cx[c], 3);
        cx[link] = Some(c);
        cx[closed] = true;
        let text = panic_of(|| { let _ = cx[c]; });
        for cell in [a, b, c] {
            let place = format!("{cell:?}");
            let place = &place[place.find('(').unwrap()..];
            assert!(text.contains(place), "{place} in {text}");
        }
    });
}

#[test]
fn a_long_loop_is_cut_short() {
    root(|cx| {
        let round = cx.recursive_family(move |cx, round: Family<String, u32>, k: &String| *cx.at(round, &((k.parse::<u32>().unwrap() + 1) % 500).to_string()));
        let text = panic_of(|| { cx.at(round, &"0".to_string()); });
        assert_eq!(text.lines().count(), 1 + 16 + 1, "{text}");
        assert!(text.contains("... 485 more ...") && text.contains("for key \"499\""), "{text}");
    });
}

/// `catch_cycle` gives the loop as a value, and the rule that caught it
/// follows the cells the loop goes by.
#[cfg(feature = "std")]
#[test]
fn a_cycle_is_caught_and_followed() {
    root(|cx| {
        let next = cx.keyed::<u32, u32>();
        for (k, to) in [(1, 2), (2, 3), (3, 0)] { cx.insert(next, k, to); }
        let steps = cx.recursive_family(move |cx, steps: Family<u32, u32>, k: &u32| match cx.get(next, k) { Some(to) => 1 + *cx.at(steps, to), None => 0 });
        let shown = cx.derive(move |cx| cx.catch_cycle(|cx| *cx.at(steps, &1)).map_err(|c| c.to_string()));
        assert_eq!(cx[shown], Ok(3));
        for _ in 0..3 {
            cx.insert(next, 3, 1);
            let text = cx[shown].clone().unwrap_err();
            assert!(text.starts_with("cycle: a rule reads its own value") && text.contains("for key 3"), "{text}");
            cx.insert(next, 3, 0);
            assert_eq!(cx[shown], Ok(3));
        }
    });
}

/// Outside rules it works too, and with no `catch_cycle` a cycle panics.
#[cfg(feature = "std")]
#[test]
fn a_cycle_is_caught_outside_rules() {
    root(|cx| {
        let closed = cx.input(true);
        let link = cx.input(None::<Derived<u32>>);
        let a = cx.derive(move |cx| if cx[closed] { cx[cx[link].unwrap()] } else { 1 });
        let b = cx.derive(move |cx| cx[a] + 1);
        cx[link] = Some(b);
        assert!(cx.catch_cycle(|cx| cx[b]).is_err());
        assert!(panic_of(|| { let _ = cx[b]; }).starts_with("cycle"));
        cx[closed] = false;
        assert_eq!(cx.catch_cycle(|cx| cx[b]).ok(), Some(2));
    });
}

/// A rule on the loop does not catch it: whichever cell is read first, the
/// reader outside the loop is told.
#[cfg(feature = "std")]
#[test]
fn a_rule_on_the_loop_does_not_catch_it() {
    for first in [0, 1] {
        root(|cx| {
            let links = cx.input(Vec::<Derived<u32>>::new());
            let a = cx.derive(move |cx| cx.catch_cycle(|cx| cx[cx[links][1]]).unwrap_or(7));
            let b = cx.derive(move |cx| cx[a] + 1);
            cx[links] = vec![a, b];
            assert!(cx.catch_cycle(|cx| cx[[a, b][first]]).is_err(), "reading {first} first");
        });
    }
}

/// Another panic passes through, and an effect shows the loop, then its end.
#[cfg(feature = "std")]
#[test]
fn an_effect_catches_a_cycle() {
    root(|cx| {
        let boom = cx.derive(|_| -> u32 { panic!("boom") });
        assert_eq!(panic_of(|| { let _ = cx.catch_cycle(|cx| cx[boom]); }), "boom");
        let closed = cx.input(false);
        let link = cx.input(None::<Derived<u32>>);
        let a = cx.derive(move |cx| if cx[closed] { cx[cx[link].unwrap()] } else { 1 });
        let b = cx.derive(move |cx| cx[a] + 1);
        cx[link] = Some(b);
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = seen.clone();
        cx.effect(move |cx| cx.catch_cycle(|cx| cx[b]).ok(), move |_, v| log.borrow_mut().push(v));
        cx.flush();
        cx[closed] = true;
        cx.flush();
        cx[closed] = false;
        cx.flush();
        assert_eq!(*seen.borrow(), [Some(2), None, Some(2)]);
    });
}
