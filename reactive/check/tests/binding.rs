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

#[test]
fn fresh_and_context_callbacks_do_not_require_the_name_cx() {
    let src = "craft_planes::fresh(|app| { app.on_cleanup(|owner| owner[x] = 0); app[x] += 1; });";
    for (name, marker) in [("app", "app[x]"), ("owner", "owner[x]")] {
        assert!(binding(src, at(src, marker), name).unwrap().is_context(name));
    }
    let src = "fn read(ctx: &craft_planes::Cx) { let _ = ctx[x]; }";
    assert!(binding(src, at(src, "ctx[x]"), "ctx").unwrap().is_context("ctx"));
}

#[test]
fn newly_recognized_method_names_also_belong_to_std() {
    for method in ["all", "any", "inspect", "sort_by_key"] {
        let src = format!("rows.{method}(|row| row[0]);");
        assert!(!binding(&src, at(&src, "row[0]"), "row").unwrap().is_context("row"));
    }
}

/// The notes for a region error on the text of `src` from `from` to `to`.
fn region_notes(src: &str, from: &str, to: &str) -> Vec<String> {
    let start = at(src, from);
    let diagnostic = serde_json::json!({ "message": "lifetime may not live long enough", "code": null, "children": [], "spans": [{
        "file_name": "a.rs", "byte_start": start, "byte_end": start + at(&src[start..], to) + to.len(), "is_primary": true,
        "label": "returning this value requires that `'b` must outlive `'static`" }] });
    cargo_craft::explain(&diagnostic, &mut |_| Some(src.to_string()))
}

#[test]
fn a_shared_handler_is_found_inside_the_expression_blamed() {
    let src = "fn f<'b>(_: &mut Ui<'b>) -> View<'b> { view(|cx| { let count = cx.input(0); let add = move |cx: &mut Ui| cx[count] += 1; b(add) }) }";
    let notes = region_notes(src, "view(", "b(add) })");
    assert!(notes.len() == 1 && notes[0].contains("Move `count` and the closure into a `#[view]` function"), "{notes:?}");
}

#[test]
fn an_expression_without_a_shared_handler_of_its_own_gets_no_note() {
    for body in [
        // Its scope is named, or inferred where it is passed.
        "let count = cx.input(0); let add = move |cx: &mut Ui<'b>| cx[count] += 1; b(add)",
        "let count = cx.input(0); b(move |cx: &mut Ui| cx[count] += 1)",
        // It uses another cell, a name that only starts alike, or no craft cell.
        "let count = cx.input(0); let add = move |cx: &mut Ui| cx[other] += 1; b(add)",
        "let count = cx.input(0); let add = move |cx: &mut Ui| cx[counter] += 1; b(add)",
        "let count = items.len(); let add = move |cx: &mut Ui| v[count] += 1; b(add)",
    ] {
        let src = format!("fn f<'b>(_: &mut Ui<'b>) -> View<'b> {{ view(|cx| {{ {body} }}) }}");
        assert_eq!(region_notes(&src, "view(", " })"), Vec::<String>::new(), "{body}");
    }
    // A handler past the expression blamed is another matter.
    let src = "fn f<'b>(cx: &mut Ui<'b>) { view(|cx| { let count = cx.input(0); b() }); let add = move |cx: &mut Ui| cx[count] += 1; }";
    assert_eq!(region_notes(src, "view(", "b() })"), Vec::<String>::new());
}
