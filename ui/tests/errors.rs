//! Compile errors a developer meets, as they read (sheet row 81): each
//! `tests/errors/*.rs` must fail with its `.stderr`.

#[test]
fn view_mistakes_explain_themselves() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/errors/*.rs");
}
