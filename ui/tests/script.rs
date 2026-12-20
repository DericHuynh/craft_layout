//! Test scripts: run in a test, and recorded step by step.

use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use craft_ui::script::{Check, Script, Step};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Ids { More, Count }
impl Names<kind::Id> for Ids {}

fn counter() -> Harness {
    Harness::rx(300.0, 200.0, |cx| {
        let n = cx.input(0u32);
        column()
            .child(Button::new(Text::untranslated("More")).id(Ids::More).on_click(move |cx| cx[n] += 1))
            .child(text(move |cx| Text::data(cx[n].to_string())).id(Ids::Count))
            .into()
    })
}

fn twice() -> Script {
    Script::new("counter", vec![
        Step::see("It starts at nothing").check(Check::text("#Ids::Count", "0")),
        Step::new("click:#Ids::More", "Press More").check(Check::text("#Ids::Count", "1")),
        Step::new("click:#Ids::More", "Press it again").check(Check::text("#Ids::Count", "2")),
    ])
}

#[test]
fn a_script_runs_in_a_test() {
    let mut app = counter();
    app.play(&twice()).unwrap();
    assert_eq!(app.text(Ids::Count), "2");
}

#[test]
fn a_step_names_a_control_by_its_accessible_name() {
    use craft_ui::components::IconName;
    let mut app = Harness::rx(300.0, 200.0, |cx| {
        let n = cx.input(0u32);
        column()
            .child(Button::blank().icon(IconName::Plus).tooltip(Text::untranslated("Add one")).on_click(move |cx| cx[n] += 1))
            .child(text(move |cx| Text::data(cx[n].to_string())).id(Ids::Count))
            .into()
    });
    let add = Script::new("named", vec![Step::new("click:@Add one", "Press the icon button").check(Check::text("#Ids::Count", "1"))]);
    app.play(&add).unwrap();
    let wrong = Script::new("named", vec![Step::new("click:@Remove", "Press what is not there")]);
    let error = app.play(&wrong).unwrap_err();
    assert!(error.contains("\"Add one\""), "the names there: {error}");
}

#[test]
fn a_failing_step_says_which_and_what_was_found() {
    let mut app = counter();
    let wrong = Script::new("counter", vec![Step::new("click:#Ids::More", "Press More").check(Check::text("#Ids::Count", "5"))]);
    let error = app.play(&wrong).unwrap_err();
    assert!(error.contains("step 1 (Press More)") && error.contains("\"1\""), "{error}");
}

/// Recorded, a script is its steps in words, each a section with its
/// action and its checks under it: what a test viewer shows.
#[test]
fn a_recorded_script_is_its_steps_each_with_its_action_and_checks() {
    use craft_ui::trace::{self, Kind};
    let ((), test) = trace::record(|| { counter().play(&twice()).unwrap(); });
    let outline: Vec<String> = test.steps.iter().filter(|s| !s.name.starts_with("open ")).map(|s| match &s.kind {
        Kind::Section { level } => format!("{level} {}", s.name),
        Kind::Action(_) => format!("  {}", s.name),
        Kind::Check { found } => format!("  ✓{} {}", if found.is_some() { "✗" } else { "" }, s.name),
    }).collect();
    assert_eq!(outline, [
        "1 It starts at nothing", "  look", "  ✓ #Ids::Count has text \"0\"",
        "1 Press More", "  click:#Ids::More", "  ✓ #Ids::Count has text \"1\"",
        "1 Press it again", "  click:#Ids::More", "  ✓ #Ids::Count has text \"2\"",
    ]);
    assert!(test.passed());
    // A check that fails is recorded failed, and fails the test.
    let wrong = Script::new("counter", vec![Step::new("click:#Ids::More", "Press More").check(Check::text("#Ids::Count", "5"))]);
    let (_, test) = trace::record(|| counter().play(&wrong));
    assert!(!test.passed() && test.message.as_deref().is_some_and(|m| m.contains("has text \"5\"")), "{:?}", test.message);
}

/// A check reads as a test lists it.
#[test]
fn a_check_says_what_it_asks() {
    assert_eq!(Check::text("#Ids::Count", "1").to_string(), r##"#Ids::Count has text "1""##);
    assert_eq!(Check::checked("Wi-Fi", false).to_string(), "Wi-Fi is not checked");
    assert_eq!(Check::value("Volume", 30.0).to_string(), "Volume has value 30");
}
