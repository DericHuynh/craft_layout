//! Behavior of cells and outputs.

use craft_reactive::{root, Cx, Diagnostic, Input};

use std::cell::{Cell, RefCell};

#[test]
fn reads_writes_and_derives() {
    root(|cx| {
        let count = cx.input(0);
        let doubled = cx.derive(|cx| cx[count] * 2);
        cx[count] += 1;
        assert_eq!(cx[count], 1);
        assert_eq!(cx[doubled], 2);
        cx[count] = cx[count] + cx[doubled];
        assert_eq!(cx[doubled], 6);
        cx.set(count, 4);
        assert_eq!(cx[doubled], 8);
    });
}

#[test]
fn in_place_mutation_of_non_clone_values() {
    struct NoClone(Vec<u32>);
    root(|cx| {
        let list = cx.input(NoClone(vec![]));
        let len = cx.derive(|cx| cx[list].0.len());
        cx[list].0.push(7);
        let x = cx[len];
        cx[list].0.push(x as u32);
        assert_eq!(cx[len], 2);
    });
}

#[test]
fn derives_are_lazy_and_run_once_per_change() {
    let runs = Cell::new(0);
    root(|cx| {
        let a = cx.input(1);
        let d = cx.derive(|cx| { runs.set(runs.get() + 1); cx[a] + 1 });
        assert_eq!(runs.get(), 1, "computed once at creation");
        for i in 0..10 { cx[a] = i; }
        assert_eq!(runs.get(), 1, "writes alone compute nothing");
        assert_eq!(cx[d], 10);
        assert_eq!(cx[d], 10);
        assert_eq!(runs.get(), 2, "one recompute for ten writes, two reads");
    });
}

#[test]
fn equal_results_stop_propagation() {
    let downstream = Cell::new(0);
    root(|cx| {
        let n = cx.input(3);
        let parity = cx.derive(|cx| cx[n] % 2);
        let label = cx.derive(|cx| { downstream.set(downstream.get() + 1); if cx[parity] == 0 { "even" } else { "odd" } });
        assert_eq!(cx[label], "odd");
        cx[n] = 5;
        assert_eq!(cx[label], "odd");
        assert_eq!(downstream.get(), 1, "parity unchanged, so label did not re-run");
        cx[n] = 6;
        assert_eq!(cx[label], "even");
        assert_eq!(downstream.get(), 2);
    });
}

#[test]
fn conditional_dependencies_switch() {
    let runs = Cell::new(0);
    root(|cx| {
        let premium = cx.input(true);
        let base = cx.input(10);
        let discount = cx.input(2);
        let price = cx.derive(|cx| { runs.set(runs.get() + 1); if cx[premium] { cx[base] * cx[discount] } else { cx[base] } });
        assert_eq!(cx[price], 20);
        cx[premium] = false;
        assert_eq!(cx[price], 10);
        let before = runs.get();
        cx[discount] = 5;
        assert_eq!(cx[price], 10);
        assert_eq!(runs.get(), before, "discount is no longer a dependency");
        cx[premium] = true;
        assert_eq!(cx[price], 50);
    });
}

#[test]
fn diamond_is_glitch_free_and_delivered_once() {
    let seen = RefCell::new(Vec::new());
    root(|cx| {
        let count = cx.input(1);
        let doubled = cx.derive(|cx| cx[count] * 2);
        let tripled = cx.derive(|cx| cx[count] * 3);
        let sum = cx.derive(|cx| cx[doubled] + cx[tripled]);
        cx.effect(|cx| cx[sum], |_, sum| seen.borrow_mut().push(sum));
        cx.transaction(|cx| cx[count] = 5);
        cx.transaction(|cx| { cx[count] = 2; cx[count] = 7; });
    });
    assert_eq!(*seen.borrow(), vec![5, 25, 35], "once at creation, then once per transaction");
}

#[test]
fn outputs_skip_transactions_where_nothing_they_watch_changed() {
    let delivered = Cell::new(0);
    root(|cx| {
        let n = cx.input(1);
        let other = cx.input(0);
        let parity = cx.derive(|cx| cx[n] % 2);
        cx.effect(|cx| cx[parity], |_, _| delivered.set(delivered.get() + 1));
        cx.transaction(|cx| cx[other] = 1);
        cx.transaction(|cx| cx[n] = 3);
        assert_eq!(delivered.get(), 1, "only at creation: parity stayed odd");
        cx.transaction(|cx| cx[n] = 4);
        assert_eq!(delivered.get(), 2);
    });
}

#[test]
fn sinks_write_and_their_writes_form_the_next_round() {
    root(|cx| {
        let celsius = cx.input(0.0f64);
        let fahrenheit = cx.input(32.0f64);
        cx.effect(|cx| cx[celsius], |cx, c| cx.set(fahrenheit, c * 9.0 / 5.0 + 32.0));
        cx.effect(|cx| cx[fahrenheit], |cx, f| cx.set(celsius, (f - 32.0) * 5.0 / 9.0));
        cx.transaction(|cx| cx[celsius] = 100.0);
        assert_eq!(cx[fahrenheit], 212.0);
        assert!(cx.take_diagnostics().is_empty(), "`set` lets the pair settle");
    });
}

/// Effects skip equal results: a pair writing each other in place (each
/// write a change) settles once the values agree.
#[test]
fn sinks_writing_each_other_in_place_settle_on_equal_values() {
    root(|cx| {
        let a = cx.input(0);
        let b = cx.input(0);
        let applied = cx.input(0u32);
        cx.effect(|cx| cx[a], move |cx, v| { cx[b] = v; cx[applied] += 1; });
        cx.effect(|cx| cx[b], |cx, v| cx[a] = v);
        cx.transaction(|cx| cx[a] = 1);
        assert!(cx.take_diagnostics().is_empty(), "the pair settles");
        assert_eq!((cx[a], cx[b]), (1, 1));
        assert_eq!(cx[applied], 2, "once at creation, once for the new value");
    });
}

/// Effects that keep changing what the other reads never settle: the round
/// limit stops them.
#[test]
fn sinks_that_never_agree_hit_the_round_limit() {
    root(|cx| {
        let a = cx.input(0);
        let b = cx.input(0);
        cx.effect(|cx| cx[a], |cx, v| cx[b] = v + 1);
        cx.effect(|cx| cx[b], |cx, v| cx[a] = v + 1);
        let _ = cx.take_diagnostics(); // the loop starts at creation already
        cx.transaction(|cx| cx[a] = 1);
        let diagnostics = cx.take_diagnostics();
        assert!(matches!(diagnostics.as_slice(), [Diagnostic::RoundLimit { outputs }] if !outputs.is_empty()), "{diagnostics:?}");
    });
}

/// An effect over one field of a whole model applies only when that field
/// changes, though the model changes in other fields.
#[test]
fn an_effect_on_one_field_of_a_model_skips_writes_to_others() {
    #[derive(Clone, PartialEq)]
    struct Chrome { open: bool, opened: u32 }
    root(|cx| {
        let model = cx.input(Chrome { open: false, opened: 0 });
        cx.effect(|cx| cx[model].open, move |cx, on| if on { cx[model].opened += 1 });
        cx.transaction(|cx| cx[model].open = true);
        cx.transaction(|cx| cx[model].opened += 10);
        assert!(cx.take_diagnostics().is_empty(), "writing the model from the effect does not loop");
        assert_eq!(cx[model].opened, 11);
    });
}

/// A cyclic read panics: handing out the old value is unsound
/// (`DESIGN_LOG.md`, counterexample 5).
#[test]
#[should_panic(expected = "cycle")]
fn a_cycle_panics() {
    root(|cx| {
        let target: &Input<Option<&craft_reactive::Derived<i32>>> = cx.input(None);
        let a = cx.derive(|cx| match cx[target] { Some(d) => cx[d] + 1, None => 0 });
        cx[target] = Some(a);
        let _ = cx[a];
    });
}

#[test]
fn closures_that_capture_only_handles_need_no_move() {
    #[derive(Clone, Copy)]
    struct Handles<'s> { a: &'s Input<'s, i32>, b: &'s Input<'s, i32> }
    root(|cx| {
        let count = cx.input(1);
        let h = Handles { a: count, b: cx.input(2) };
        let sum = cx.derive(|cx| cx[h.a] + cx[h.b]);
        let doubled = cx.derive(|cx| cx[sum] * 2);
        cx.effect(|cx| cx[doubled], |cx, _| { cx[count] += 0; });
        cx[count] += 1;
        assert_eq!(cx[doubled], 8);
    });
}

#[test]
fn rules_borrow_the_environment() {
    let config = String::from("prefix");
    let label = root(|cx| {
        let n = cx.input(3);
        let label = cx.derive(|cx| format!("{config}-{}", cx[n]));
        cx[label].clone()
    });
    assert_eq!(label, "prefix-3");
}

#[derive(Clone, Copy)]
enum H<'s> { I(&'s Input<'s, i64>), D(&'s craft_reactive::Derived<'s, i64>) }

fn read<'s>(cx: &Cx<'s, '_>, h: &H<'s>) -> i64 { match *h { H::I(x) => cx[x], H::D(x) => cx[x] } }

/// The engine against an interpreter that recomputes every derived cell from
/// scratch after each write: random graphs of inputs and derived cells, with
/// conditional reads, random in-place writes and `set`s, and reads checked
/// after each step.
#[test]
fn matches_a_from_scratch_reference() {
    #[derive(Clone, Copy)]
    enum Rule { Sum(usize, usize), Pick(usize, usize, usize), Neg(usize) }
    fn eval(rules: &[Option<Rule>], inputs: &[i64], i: usize) -> i64 {
        match rules[i] {
            None => inputs[i],
            Some(Rule::Sum(a, b)) => eval(rules, inputs, a).wrapping_add(eval(rules, inputs, b)),
            Some(Rule::Pick(c, a, b)) => if eval(rules, inputs, c) % 3 == 0 { eval(rules, inputs, a) } else { eval(rules, inputs, b) },
            Some(Rule::Neg(a)) => eval(rules, inputs, a).wrapping_neg() % 1000,
        }
    }
    let mut seed = 0x9e3779b97f4a7c15u64;
    let mut next = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n as u64) as usize };
    for _graph in 0..200 {
        let size = 4 + next(28);
        let mut rules: Vec<Option<Rule>> = Vec::new();
        let mut inputs = vec![0i64; size];
        for i in 0..size {
            rules.push(if i < 2 || next(3) == 0 { None } else {
                match next(3) { 0 => Some(Rule::Sum(next(i), next(i))), 1 => Some(Rule::Pick(next(i), next(i), next(i))), _ => Some(Rule::Neg(next(i))) }
            });
            inputs[i] = next(10) as i64;
        }
        let steps: Vec<(usize, usize, i64, bool)> = (0..40).map(|_| (next(size), next(size), next(10) as i64, next(2) == 0)).collect();
        root(|cx| {
            let mut handles: Vec<H> = Vec::new();
            for i in 0..size {
                let h = match rules[i] {
                    None => H::I(cx.input(inputs[i])),
                    Some(rule) => {
                        let get = |j: usize| handles[j];
                        let d = match rule {
                            Rule::Sum(a, b) => { let (a, b) = (get(a), get(b)); cx.derive(move |cx| read(cx, &a).wrapping_add(read(cx, &b))) }
                            Rule::Pick(c, a, b) => { let (c, a, b) = (get(c), get(a), get(b)); cx.derive(move |cx| if read(cx, &c) % 3 == 0 { read(cx, &a) } else { read(cx, &b) }) }
                            Rule::Neg(a) => { let a = get(a); cx.derive(move |cx| read(cx, &a).wrapping_neg() % 1000) }
                        };
                        H::D(d)
                    }
                };
                handles.push(h);
            }
            for &(write, read, value, in_place) in &steps {
                if let H::I(x) = handles[write] {
                    if in_place { cx[x] += value; inputs[write] += value; } else { cx.set(x, value); inputs[write] = value; }
                }
                let expected = eval(&rules, &inputs, read);
                let got = match handles[read] { H::I(x) => cx[x], H::D(x) => cx[x] };
                assert_eq!(got, expected);
            }
        });
    }
}

/// A cell edited in place: its readers re-run only when the rule says it
/// changed, and its value keeps its buffer between runs.
#[test]
fn a_cell_edited_in_place_keeps_its_buffer() {
    use std::cell::Cell;
    let runs = Cell::new(0);
    craft_reactive::root(|cx| {
        let name = cx.input(String::from("Ada"));
        let shown = cx.derive_in_place(String::with_capacity(64), move |cx, out: &mut String| {
            let now = cx[name].as_str();
            if out == now { return false; }
            out.clear();
            out.push_str(now);
            true
        });
        let reader = cx.derive(|cx| { runs.set(runs.get() + 1); cx[shown].len() });
        assert_eq!((cx[reader], runs.get()), (3, 1));
        let buffer = cx[shown].as_ptr();
        cx[name] = String::from("Grace");
        assert_eq!((cx[reader], runs.get()), (5, 2));
        assert_eq!(cx[shown].as_ptr(), buffer, "the same buffer, rewritten");
        cx[name] = String::from("Grace");
        assert_eq!((cx[reader], runs.get()), (5, 2), "unchanged: the reader stays");
    });
}
