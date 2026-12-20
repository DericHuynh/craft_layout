//! Errors that name the element: a panic in an element's style, text or
//! handler says which element it was for (`src/blame.rs`), and a harness
//! target that matches nothing says what is there instead. The panics run
//! in a child process, whose stderr the test reads.

use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Card,
    Label,
    Save,
}
impl Names<kind::Id> for Ids {}

/// An app whose card's style, label's text or button's handler panics once
/// the button is clicked, as `case` says.
fn app(case: &'static str) -> Harness {
    Harness::rx(300.0, 200.0, move |cx| {
        let broken = cx.input(false);
        column()
            .child(column().id(Ids::Card).style_with(move |cx, s| if cx[broken] && case == "style" { panic!("the card's style failed") } else { s }))
            .child(text(move |cx| if cx[broken] && case == "text" { panic!("the label failed") } else { Text::untranslated("ready") }).id(Ids::Label))
            .child(Button::new(Text::untranslated("Save")).id(Ids::Save).on_click(move |cx| if case == "handler" { panic!("saving failed") } else { cx[broken] = true }))
            .into()
    })
}

/// Runs `case` in a child process: its stderr.
fn stderr_of(case: &str) -> String {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env("BLAME_CASE", case)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The child: runs the case `BLAME_CASE` names (nothing without one).
#[test]
fn child() {
    if let Ok(case) = std::env::var("BLAME_CASE") {
        let case: &'static str = Box::leak(case.into_boxed_str());
        app(case).click(Ids::Save);
    }
}

fn blamed(err: &str) -> Vec<&str> {
    err.lines().filter(|l| l.starts_with("craft_ui: in the ")).collect()
}

#[test]
fn a_panic_in_a_style_names_the_element() {
    let err = stderr_of("style");
    assert!(err.contains("the card's style failed"), "{err}");
    let lines = blamed(&err);
    assert!(lines.iter().any(|l| l.starts_with("craft_ui: in the style of the Box element #Ids::Card made at ") && l.contains("tests/blame.rs:")), "{err}");
}

#[test]
fn a_panic_in_a_text_names_the_element() {
    let err = stderr_of("text");
    assert!(err.contains("the label failed"), "{err}");
    assert!(blamed(&err).iter().any(|l| l.starts_with("craft_ui: in the text of ") && l.contains("#Ids::Label") && l.contains("with text \"ready\"")), "{err}");
}

#[test]
fn a_panic_in_a_handler_names_the_element() {
    let err = stderr_of("handler");
    assert!(err.contains("saving failed"), "{err}");
    assert!(blamed(&err).iter().any(|l| l.starts_with("craft_ui: in the handler of ") && l.contains("#Ids::Save made at ")), "{err}");
}

#[test]
fn nothing_is_blamed_when_nothing_fails() {
    let err = stderr_of("none");
    assert!(blamed(&err).is_empty(), "{err}");
}

fn miss(f: impl FnOnce() + std::panic::UnwindSafe) -> String {
    let payload = std::panic::catch_unwind(f).expect_err("the target matches nothing");
    payload.downcast_ref::<String>().cloned().unwrap_or_default()
}

#[test]
fn a_missed_text_lists_the_texts_like_it() {
    let app = app("none");
    let message = miss(std::panic::AssertUnwindSafe(|| { app.bounds("sav"); }));
    assert!(message.starts_with("no element matches Text(\"sav\"): texts like it: \"Save\""), "{message}");
}

#[test]
fn a_missed_role_lists_that_role_s_names() {
    let app = app("none");
    let message = miss(std::panic::AssertUnwindSafe(|| { app.bounds(Role::Button.labeled("Saved")); }));
    assert!(message.contains("Buttons are named \"Save\""), "{message}");
}

#[test]
fn a_missed_id_lists_the_ids() {
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Other { Card }
    impl Names<kind::Id> for Other {}
    let app = app("none");
    let message = miss(std::panic::AssertUnwindSafe(|| { app.bounds(Other::Card); }));
    assert!(message.contains("ids now: Ids::Card, Ids::Label, Ids::Save"), "{message}");
}
