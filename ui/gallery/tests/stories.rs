//! The storybook: every component story opens on a phone (from the rail) and
//! on a desktop (from the sidebar), with no text over other text and each
//! frame checked against a full repaint; a control rebuilds the component
//! and its code; the search narrows the explorer. Every story's tests pass
//! when run as the storybook runs them, and over the script protocol.

use craft_ui::web::WebApp;
use craft_ui_gallery::{Story, app as gallery};

fn overlaps(app: &mut WebApp, at: &str, problems: &mut Vec<String>) {
    let inks = app.harness().text_inks();
    for (i, (a, ra)) in inks.iter().enumerate() {
        for (b, rb) in &inks[i + 1..] {
            let w = (ra.x + ra.width).min(rb.x + rb.width) - ra.x.max(rb.x);
            let h = (ra.y + ra.height).min(rb.y + rb.height) - ra.y.max(rb.y);
            if w > 0.5 && h > 0.5 {
                problems.push(format!("{at}: {a:?} at {ra:?} overlaps {b:?} at {rb:?}"));
            }
        }
    }
}

#[test]
fn every_story_opens_on_a_phone_and_a_desktop() {
    let mut problems = Vec::new();
    for width in [390.0, 1280.0] {
        let mut app = WebApp::rx(width, 900.0, gallery);
        app.check_frames();
        app.frame(0.0);
        let mut now = 0.0;
        for &story in Story::ALL {
            app.harness().click(story);
            app.harness().advance(600.0);
            now += 600.0;
            app.frame(now);
            assert!(app.harness().exists("#Ids::Stage"), "{story:?} at {width} px shows its stage");
            let stage = app.harness().bounds("#Ids::Stage");
            assert!(stage.width > 0.0 && stage.x >= 0.0 && stage.x + stage.width <= width + 0.5, "{story:?} at {width} px: the stage fits, {stage:?}");
            overlaps(&mut app, &format!("{width} px, {story:?}"), &mut problems);
        }
    }
    assert!(problems.is_empty(), "{} overlaps:\n{}", problems.len(), problems.join("\n"));
    // Opening one story replaces the one open: never two at once, with
    // the same ids.
    let duplicates: Vec<_> = craft_ui::debug::take_warnings().into_iter().filter(|w| w.contains("duplicate id")).collect();
    assert!(duplicates.is_empty(), "{duplicates:#?}");
}

#[test]
fn a_control_rebuilds_the_component_and_its_code() {
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.check_frames();
    app.frame(0.0);
    app.harness().click(Story::Button);
    app.harness().advance(400.0);
    app.frame(400.0);
    assert!(app.harness().exists("Save changes"), "the button, as its arguments say");
    app.harness().click("Danger");
    app.harness().advance(300.0);
    app.frame(700.0);
    app.harness().click("Code");
    app.harness().advance(300.0);
    app.frame(1000.0);
    let code = app.harness().text("#Ids::CodeBlock");
    assert!(code.contains("Button::new(\"Save changes\")") && code.contains(".danger()"), "the code follows the controls: {code}");
}

#[test]
fn the_search_narrows_the_explorer() {
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.frame(0.0);
    let shown = |app: &mut WebApp, text: &str| app.harness().text_inks().iter().any(|(t, b)| t == text && b.x < 272.0);
    assert!(shown(&mut app, "Dashboard") && shown(&mut app, "Tasks"));
    app.harness().click("#Ids::Search");
    app.harness().type_text("slid");
    app.harness().advance(100.0);
    app.frame(100.0);
    assert!(shown(&mut app, "Slider"), "a match stays");
    assert!(!shown(&mut app, "Tasks") && !shown(&mut app, "Dashboard") && !shown(&mut app, "Checkbox"), "the rest go");
}

/// Run every test, on a phone and on a desktop: each story's every test,
/// played live from the story as it opens, passes. On the desktop it is the
/// sidebar's button; on the phone, the script protocol's `tests.run`.
#[test]
fn every_test_passes_on_a_phone_and_a_desktop() {
    let mut failures = Vec::new();
    for width in [390.0, 1280.0] {
        let mut app = WebApp::rx(width, 844.0, gallery);
        app.frame(0.0);
        let h = app.harness();
        if width > 700.0 {
            h.click("#Ids::RunEvery");
        } else {
            let reply = craft_ui::remote::respond(h, r#"{"jsonrpc":"2.0","id":1,"method":"tests.run"}"#);
            assert!(reply.contains(&format!("\"started\":{}", craft_ui_gallery::all_scripts().len())), "{reply}");
        }
        h.finish_run();
        let results = craft_ui::script::results();
        assert_eq!(results.len(), craft_ui_gallery::all_scripts().len(), "every test ran");
        for r in results {
            if let craft_ui::script::Outcome::Failed(why) = &r.outcome {
                failures.push(format!("{width} px, {} › {} step {}: {why}", r.suite, r.name, r.step + 1));
            }
        }
    }
    assert!(failures.is_empty(), "{} failed:\n{}", failures.len(), failures.join("\n"));
}

/// Every story has more than one test, and a test's name says what it
/// tests once in its story.
#[test]
fn each_story_has_a_suite_of_named_tests() {
    for &story in Story::ALL {
        let scripts = craft_ui_gallery::scripts(story);
        assert!(!scripts.is_empty(), "{story:?} has tests");
        let mut names: Vec<_> = scripts.iter().map(|s| s.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), scripts.len(), "{story:?}'s tests have their own names");
        assert!(scripts.iter().all(|s| s.suite == story.name()), "in the story's suite");
    }
}

/// A test's Run plays it live: the story is built afresh first, the window
/// follows each step on its clock, and every step passes.
#[test]
fn a_test_card_plays_one_test_live() {
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.check_frames();
    app.frame(0.0);
    app.harness().click(Story::Button);
    app.harness().advance(400.0);
    // Changed first: the test starts from the story as it opens.
    app.harness().click("Ghost");
    app.harness().click("#Ids::Run(1)");
    let mut now = 1000.0;
    let mut ringed = false;
    for _ in 0..300 {
        now += 100.0;
        app.frame(now);
        let p = craft_ui::script::progress();
        ringed |= p.as_ref().is_some_and(|p| p.target.is_some());
        if p.as_ref().is_some_and(|p| p.done) { break; }
    }
    let p = craft_ui::script::progress().expect("a test played");
    assert_eq!((p.suite, p.name), ("Button", "Variant and size"));
    assert!(p.passed(), "{p:?}");
    assert!(ringed, "the window showed where steps act");
    assert_eq!(craft_ui::script::results().len(), 1, "only that test ran");
}

/// The protocol lists every story's tests, runs a suite of them, and
/// reports how they went as CTRF.
#[test]
fn the_protocol_lists_runs_and_reports_tests() {
    use craft_ui::remote::respond;
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.frame(0.0);
    let h = app.harness();
    let list = respond(h, r#"{"jsonrpc":"2.0","id":1,"method":"tests.list"}"#);
    assert!(list.contains(r#"{"suite":"Card","name":"Title and description","steps":["#), "{list}");
    let run = respond(h, r#"{"jsonrpc":"2.0","id":2,"method":"tests.run","params":{"suite":"Tag"}}"#);
    assert!(run.contains(r#""started":2"#), "{run}");
    let during = respond(h, r#"{"jsonrpc":"2.0","id":3,"method":"tests.results"}"#);
    assert!(during.contains(r#""running":true"#), "{during}");
    h.finish_run();
    let after = respond(h, r#"{"jsonrpc":"2.0","id":4,"method":"tests.results"}"#);
    assert!(after.contains(r#""running":false"#) && after.contains(r#""tests":2,"passed":2,"failed":0"#), "{after}");
    let none = respond(h, r#"{"jsonrpc":"2.0","id":5,"method":"tests.run","params":{"suite":"Nope"}}"#);
    assert!(none.contains("-32602"), "{none}");
}

/// Each step a test took keeps the canvas as it left it: choosing the
/// step shows that picture in its test, and choosing it again hides it.
#[test]
fn a_step_that_ran_shows_the_canvas_it_left() {
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.check_frames();
    app.frame(0.0);
    app.harness().click(Story::Button);
    app.harness().advance(400.0);
    app.harness().click("#Ids::Run(1)");
    app.harness().finish_run();
    app.frame(60_000.0);
    let ran = craft_ui::script::results();
    assert_eq!(ran[0].shots.len(), 4, "a picture for each step");
    assert!(!app.harness().exists("#Ids::Shot"));
    app.harness().click("#Ids::Step(1, 1)");
    app.frame(60_100.0);
    let shot = app.harness().bounds("#Ids::Shot");
    assert!(shot.width > 300.0 && (shot.width / shot.height - 1280.0 / 900.0).abs() < 0.02, "the window's shape at the card's width: {shot:?}");
    assert!(app.harness().texts().iter().any(|t| t == "After step 2"));
    // The steps say what they do and check.
    assert!(app.harness().texts().iter().any(|t| t == "click Danger\nexpect Danger is selected"), "{:?}", app.harness().texts());
    app.harness().click("#Ids::Step(1, 1)");
    app.frame(60_200.0);
    assert!(!app.harness().exists("#Ids::Shot"));
}

/// The run strip pauses a run before its next step, does one step at a
/// time, and goes on; after a run, it plays its failures again.
#[test]
fn the_run_strip_pauses_steps_and_reruns_failures() {
    use craft_ui::script::{self, Check, Outcome, Script, Step};
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.check_frames();
    app.frame(0.0);
    let mut now = 0.0;
    let mut wait = |app: &mut WebApp, n: usize| for _ in 0..n { now += 100.0; app.frame(now); };
    app.harness().click("#Ids::RunEvery");
    wait(&mut app, 3);
    app.harness().click("#Ids::PauseRun");
    wait(&mut app, 30);
    let p = script::progress().unwrap();
    assert!(p.paused, "{p:?}");
    let at = (p.run.0, p.at);
    assert!(app.harness().texts().iter().any(|t| t.starts_with("Paused before step")));
    wait(&mut app, 30);
    assert_eq!({ let p = script::progress().unwrap(); (p.run.0, p.at) }, at, "it waits");
    app.harness().click("#Ids::StepRun");
    wait(&mut app, 40);
    let p = script::progress().unwrap();
    assert!(p.paused && (p.run.0, p.at) != at, "one step on, and waits again: {p:?}");
    app.harness().click("#Ids::StopRun");
    wait(&mut app, 2);
    // A run with a failure: Re-run failed plays just that test again.
    script::play_all(vec![Script::new("Shows its label", vec![Step::see("Wrong").check(Check::text("#Ids::Subject", "No such label"))]).in_suite("Button")]);
    app.harness().finish_run();
    wait(&mut app, 2);
    assert!(matches!(script::results()[0].outcome, Outcome::Failed(_)));
    assert!(app.harness().texts().iter().any(|t| t == "1 failed"));
    app.harness().click("#Ids::RerunFailed");
    app.harness().finish_run();
    wait(&mut app, 2);
    let ran = script::results();
    assert_eq!(ran.iter().map(|r| (r.suite, r.name, r.outcome.clone())).collect::<Vec<_>>(), [("Button", "Shows its label", Outcome::Passed)]);
}

/// Each pattern of a story's Component tests card names a test: a test
/// renamed or moved shows up here, not as a card gone quiet.
#[test]
fn every_component_test_pattern_names_a_test() {
    let mut stale = Vec::new();
    for &story in Story::ALL {
        for pattern in craft_ui_gallery::component_test_patterns(story) {
            if craft_ui_gallery::tests::named(&[pattern]).next().is_none() { stale.push(format!("{story:?}: {pattern}")); }
        }
    }
    assert!(stale.is_empty(), "patterns that name no test:\n{}", stale.join("\n"));
    let covered = Story::ALL.iter().filter(|&&s| !craft_ui_gallery::component_tests(s).is_empty()).count();
    assert!(covered >= 50, "{covered} stories have component tests");
}

/// The Component tests card runs a story's tests in the page, one a turn
/// (the page keeps answering), and follows each as the follow-through tests
/// are: a player shows each action's window, a step at a time, and can be
/// paused and stopped; a test's listed action opens its window there.
#[test]
fn the_component_tests_card_runs_and_follows_its_tests() {
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    let mut now = 0.0;
    app.frame(now);
    let mut wait = |app: &mut WebApp, ms: f64| { app.harness().advance(ms); now += ms; app.frame(now); };
    app.harness().click(Story::Carousel);
    wait(&mut app, 600.0);
    let tests = craft_ui_gallery::component_tests(Story::Carousel);
    let n = tests.len();
    assert!(app.harness().exists(format!("{n} tests").as_str()), "the card counts the tests");
    // One test, followed: its first step, then its second.
    app.harness().click("#Ids::UnitRun(0)");
    wait(&mut app, 50.0);
    assert!(app.harness().exists("#UnitIds::Player"), "the player opens");
    assert!(app.harness().exists("@After step 1"), "on the window its first action left");
    let steps = |app: &mut WebApp| app.harness().texts().into_iter().find(|t| t.starts_with("Step ")).unwrap_or_default();
    let first = steps(&mut app);
    assert!(first.starts_with("Step 1 of "), "{first}");
    let actions: usize = first.rsplit(' ').next().unwrap().parse().unwrap();
    if actions > 1 {
        wait(&mut app, 750.0);
        let later = steps(&mut app);
        assert!(!later.starts_with("Step 1 of "), "it moves on by itself: {later}");
        // Paused, it stays.
        app.harness().click("#UnitIds::Pause");
        let held = steps(&mut app);
        wait(&mut app, 2000.0);
        assert_eq!(steps(&mut app), held, "paused");
        app.harness().click("#UnitIds::Resume");
    }
    // Run all: every test runs and passes, one a turn, followed.
    app.harness().click("#Ids::UnitRunAll");
    let passed = format!("{n} of {n} passed");
    for _ in 0..400 {
        if app.harness().exists(passed.as_str()) && !app.harness().exists("#UnitIds::Pause") { break; }
        wait(&mut app, 250.0);
    }
    assert!(app.harness().exists(passed.as_str()), "{:?}", app.harness().texts());
    // A test's listed action opens its window in the player (Run opened
    // the first test's list; its name folds and unfolds it).
    assert!(app.harness().exists("#Ids::UnitStep(0, 0)"), "its actions are listed");
    app.harness().click(format!("@{}", tests[0].path()).as_str());
    wait(&mut app, 100.0);
    assert!(!app.harness().exists("#Ids::UnitStep(0, 0)"), "folded");
    app.harness().click(format!("@{}", tests[0].path()).as_str());
    wait(&mut app, 100.0);
    app.harness().click("#Ids::UnitStep(0, 0)");
    wait(&mut app, 100.0);
    assert!(app.harness().exists("@After step 1") && app.harness().exists("Test 1 of {n}".replace("{n}", &n.to_string()).as_str()), "the window it left shows");
    // Closed, the player goes.
    app.harness().click("#UnitIds::Close");
    wait(&mut app, 100.0);
    assert!(!app.harness().exists("#UnitIds::Player"));
}

/// Parity with GPUI-Kit (`gpuikit/src/elements.rs`): each of its public
/// element modules has a story here that builds the kit's counterpart,
/// with cases a person can run and the component's unit tests beside them.
#[test]
fn every_gpuikit_element_has_a_story_with_cases_and_tests() {
    use Story as S;
    // GPUI-Kit module → the story that shows the kit's counterpart.
    const PARITY: &[(&str, Story)] = &[
        ("accordion", S::Accordion), ("alert", S::Alert), ("aspect_ratio", S::AspectRatio), ("avatar", S::Avatar),
        ("badge", S::Badge), ("breadcrumb", S::Breadcrumb), ("button", S::Button), ("button_group", S::ToggleGroup),
        ("calendar", S::Calendar), ("card", S::Card), ("checkbox", S::Checkbox), ("collapsible", S::Collapsible),
        ("combobox", S::Combobox), ("command", S::CommandPalette), ("context_menu", S::ContextMenu), ("dialog", S::Dialog),
        ("empty", S::Empty), ("field", S::Field), ("form", S::Fieldset), ("icon_button", S::Button),
        ("input", S::TextField), ("kbd", S::Kbd), ("label", S::Label), ("list", S::List),
        ("loading_indicator", S::Spinner), ("popover", S::Popover), ("progress", S::Progress), ("radio_group", S::RadioGroup),
        ("scroll_area", S::ScrollArea), ("select", S::Select), ("separator", S::Separator), ("sidebar", S::Sidebar),
        ("slider", S::Slider), ("splitter", S::Resizable), ("switch", S::Switch), ("table", S::Table),
        ("tabs", S::Tabs), ("text_field", S::TextField), ("textarea", S::TextField), ("toast", S::Toast),
        ("toggle", S::Toggle), ("toggle_group", S::ToggleGroup), ("tooltip", S::Tooltip), ("typography", S::Typography),
        // Beyond `elements`: its markdown view and its code editor.
        ("markdown", S::Markdown), ("editor", S::CodeEditor),
    ];
    assert_eq!(PARITY.len(), 44 + 2, "every public module of gpuikit/src/elements.rs, and markdown and editor");
    let mut missing = Vec::new();
    for &(module, story) in PARITY {
        let cases = craft_ui_gallery::scripts(story).len();
        let tests = craft_ui_gallery::component_tests(story).len();
        if cases == 0 || tests == 0 { missing.push(format!("{module} → {story:?}: {cases} cases, {tests} unit tests")); }
    }
    assert!(missing.is_empty(), "GPUI-Kit elements without a tested story:\n{}", missing.join("\n"));
}

/// The Table story: a click selects a row and anchors a run; a
/// Shift-click checks the rows from it to the one clicked (the story's
/// cases do the same with Shift and the arrows).
#[test]
fn a_shift_click_checks_a_run_of_table_rows() {
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.check_frames();
    app.frame(0.0);
    app.harness().click(Story::Table);
    app.harness().advance(400.0);
    app.frame(400.0);
    assert_eq!(app.harness().text("#Ids::Subject"), "0 checked");
    app.harness().click("Pro");
    app.harness().click_with("Enterprise", craft_ui::events::Modifiers { shift: true, ..Default::default() });
    app.frame(800.0);
    assert_eq!(app.harness().text("#Ids::Subject"), "3 checked", "Pro, Team and Enterprise");
    app.harness().click_with("Hobby", craft_ui::events::Modifiers { shift: true, ..Default::default() });
    app.frame(1200.0);
    assert_eq!(app.harness().text("#Ids::Subject"), "2 checked", "the run from Pro back to Hobby, in place of the last");
}
