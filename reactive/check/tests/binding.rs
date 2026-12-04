//! How a name is bound where an error uses it.

use cargo_craft::{Binding, binding};

fn at(src: &str, marker: &str) -> usize { src.find(marker).expect("marker") }

#[test]
fn a_closure_parameter_names_its_method() {
    let src = "root(|cx| { let x = cx.input(1); cx.derive(move |cx| cx[x] * 2); cx[x] += 1; });";
    let inner = at(src, "cx[x] * 2");
    assert_eq!(binding(src, inner, "cx"), Some(Binding::Closure { callee: Some("derive".into()), annotation: None }));
    // After the inner closure ends, the outer binding holds.
    let outer = at(src, "cx[x] += 1");
    assert_eq!(binding(src, outer, "cx"), Some(Binding::Closure { callee: Some("root".into()), annotation: None }));
    assert!(binding(src, outer, "cx").unwrap().is_context("cx"));
}

#[test]
fn a_second_argument_and_a_turbofish() {
    let src = "cx.effect(move |cx| cx[a], move |cx, now| { cx[b] = now; }); cx.keyed::<u32, T>(|cx| cx[c]);";
    assert_eq!(binding(src, at(src, "cx[b]"), "cx"), Some(Binding::Closure { callee: Some("effect".into()), annotation: None }));
    assert_eq!(binding(src, at(src, "cx[c]"), "cx"), Some(Binding::Closure { callee: Some("keyed".into()), annotation: None }));
}

#[test]
fn parameters_and_lets_by_their_types() {
    let src = "fn view<'b>(cx: &mut Ui<'b>, n: u32) { cx[a] = 1; }";
    let b = binding(src, at(src, "cx[a]"), "cx").unwrap();
    assert_eq!(b, Binding::Param { annotation: "&mut Ui<'b>".into() });
    assert!(b.is_context("cx"));
    let src = "fn f(v: &mut Vec<u32>) { let mut cx = vec![1]; cx[0] = 2; }";
    let b = binding(src, at(src, "cx[0]"), "cx").unwrap();
    assert_eq!(b, Binding::Let { annotation: None });
    assert!(!b.is_context("cx"));
}

#[test]
fn std_names_need_a_context_type_or_cx() {
    let src = "items.iter().map(|it| it[0]); rows.map(|cx| cx[0]); xs.map(|c: &Ctx| c[0]);";
    assert!(!binding(src, at(src, "it[0]"), "it").unwrap().is_context("it"));
    assert!(binding(src, at(src, "cx[0]"), "cx").unwrap().is_context("cx"));
    assert!(binding(src, at(src, "c[0]"), "c").unwrap().is_context("c"));
    let src = "let f = |cx: &Vec<u32>| { cx[0] += 1; };";
    assert!(!binding(src, at(src, "cx[0]"), "cx").unwrap().is_context("cx"));
}
