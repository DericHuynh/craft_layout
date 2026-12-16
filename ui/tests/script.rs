//! Test scripts: run in a test, and played live on the app's clock.

use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use craft_ui::script::{self, Check, Outcome, Script, Step};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Ids { More, Count }
impl Names<kind::Id> for Ids {}

fn counter() -> Harness {
    Harness::rx(300.0, 200.0, |cx| {
        let n = cx.input(0u32);
        column()
            .child(Button::new(Text::untranslated("More")).id(Ids::More).on_click(move |cx| cx[n] += 1))
            .child(text(move |cx| Text::data(cx[n].to_string())).id(Ids::Count))
            .child(script::follow())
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

#[test]
fn a_script_plays_live_a_step_at_a_time() {
    let mut app = counter();
    script::play(twice());
    app.advance(1.0);
    let progress = |app: &mut Harness| { app.advance(0.0); script::progress() };
    let p = progress(&mut app).expect("playing");
    assert_eq!((p.name, p.at, p.done), ("counter", 0, false));
    // Each step aims, acts, settles and is read: a person can follow it.
    let mut seen_target = false;
    for _ in 0..60 {
        app.advance(100.0);
        let p = progress(&mut app).unwrap();
        seen_target |= p.target.is_some();
        if p.done { break; }
    }
    let p = progress(&mut app).unwrap();
    assert!(p.passed(), "{p:?}");
    assert!(seen_target, "the ring showed where a step acts");
    assert_eq!(app.text(Ids::Count), "2", "the live steps acted on the app");
    assert!(p.steps.iter().all(|(_, o)| *o == Outcome::Passed));
}

#[test]
fn a_live_failure_stops_there() {
    let mut app = counter();
    script::play(Script::new("wrong", vec![
        Step::new("click:#Ids::More", "Press More").check(Check::text("#Ids::Count", "7")),
        Step::new("click:#Ids::More", "Never reached"),
    ]));
    app.advance(5000.0);
    for _ in 0..30 { app.advance(200.0); }
    let p = script::progress().unwrap();
    assert!(p.done && matches!(p.steps[0].1, Outcome::Failed(_)) && p.steps[1].1 == Outcome::Waiting, "{p:?}");
    assert_eq!(app.text(Ids::Count), "1");
}

/// A run plays its scripts one after another, each from where the last
/// left the app, and goes on past a failure; each outcome is kept.
#[test]
fn a_run_goes_on_past_a_failure_and_keeps_each_outcome() {
    let mut app = counter();
    let press = Script::new("press", vec![Step::new("click:#Ids::More", "Press More")]).in_suite("counter");
    let wrong = Script::new("wrong", vec![
        Step::new("click:#Ids::More", "Press More").check(Check::text("#Ids::Count", "9")),
        Step::new("click:#Ids::More", "Never reached"),
    ]).in_suite("counter");
    let results = app.play_live(vec![press.clone(), wrong, press]);
    let outcomes: Vec<_> = results.iter().map(|r| (r.name, matches!(r.outcome, Outcome::Failed(_)), r.step)).collect();
    assert_eq!(outcomes, [("press", false, 1), ("wrong", true, 0), ("press", false, 1)]);
    assert!(results.iter().all(|r| r.suite == "counter" && r.ms > 0.0));
    assert_eq!(app.text(Ids::Count), "3", "each script acted");
    assert!(!script::running());
    let report = script::results_ctrf(&results);
    assert!(report.contains(r#""summary":{"tests":3,"passed":2,"failed":1,"pending":0"#), "{report}");
    assert!(report.contains(r#""message":"step 1: #Ids::Count says \"2\", not \"9\"""#), "{report}");
}

/// While a run plays, `Playing` names each script and its place in the
/// run, so the app can open what it tests before it starts.
#[test]
fn a_run_says_which_script_plays() {
    let mut app = counter();
    let one = Script::new("one", vec![Step::see("Look")]).in_suite("a");
    let two = Script::new("two", vec![Step::see("Look again")]).in_suite("b");
    script::play_all(vec![one, two]);
    let mut seen = Vec::new();
    while script::running() {
        app.advance(50.0);
        if let Some(p) = script::progress() { if seen.last() != Some(&(p.suite, p.run)) { seen.push((p.suite, p.run)); } }
    }
    assert_eq!(seen, [("a", (0, 2)), ("b", (1, 2))]);
}

/// Paused, a run waits before its next step until it is stepped (one
/// step, then it waits again) or resumed.
#[test]
fn a_paused_run_waits_and_goes_a_step_at_a_time() {
    let mut app = counter();
    // The clock, a host's frames apart: a live step takes several.
    let wait = |app: &mut Harness| for _ in 0..100 { app.advance(50.0); };
    script::play(twice());
    script::pause();
    wait(&mut app);
    let p = script::progress().unwrap();
    assert!(p.paused && p.at == 0, "it waits before the first step: {p:?}");
    script::step();
    wait(&mut app);
    let p = script::progress().unwrap();
    assert_eq!((p.paused, p.at, p.steps[0].1.clone()), (true, 1, Outcome::Passed), "one step done, then it waits");
    assert_eq!(app.text(Ids::Count), "0");
    script::step();
    wait(&mut app);
    assert_eq!(app.text(Ids::Count), "1", "the second step pressed More");
    assert!(script::running() && script::paused());
    script::resume();
    app.finish_run();
    assert_eq!(app.text(Ids::Count), "2");
    assert!(script::results()[0].outcome == Outcome::Passed && !script::paused());
}

/// Each step a run does leaves a picture of the window, the failed one
/// too: what a person steps back through.
#[test]
fn a_run_keeps_the_window_after_each_step() {
    let mut app = counter();
    let wrong = Script::new("wrong", vec![
        Step::new("click:#Ids::More", "Press More").check(Check::text("#Ids::Count", "3")),
        Step::new("click:#Ids::More", "Press it again").check(Check::text("#Ids::Count", "9")),
        Step::see("Never reached"),
    ]);
    let results = app.play_live(vec![twice(), wrong]);
    assert_eq!(results.iter().map(|r| r.shots.len()).collect::<Vec<_>>(), [3, 2]);
    let says = |shot: &script::Shot| shot.scene.ops.iter().any(|op| matches!(op, craft_ui::render::PaintOp::Glyphs { .. }));
    assert!(results.iter().flat_map(|r| &r.shots).all(|s| s.size == (300.0, 200.0) && says(s)));
    assert!(results[0].shots[0] != results[0].shots[1], "each its own");
}

/// A check reads as a test lists it.
#[test]
fn a_check_says_what_it_asks() {
    assert_eq!(Check::text("#Ids::Count", "1").to_string(), r##"#Ids::Count has text "1""##);
    assert_eq!(Check::checked("Wi-Fi", false).to_string(), "Wi-Fi is not checked");
    assert_eq!(Check::value("Volume", 30.0).to_string(), "Volume has value 30");
}
