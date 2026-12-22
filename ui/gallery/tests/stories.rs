//! The storybook: every component story opens on a phone (from the rail) and
//! on a desktop (from the sidebar), with no text over other text and each
//! frame checked against a full repaint; a control rebuilds the component
//! and its code; the search narrows the explorer. Each story's explorer
//! runs and follows its tests, and the protocol lists, runs and reports
//! them. (The stories' own tests are `tests/cases/`.)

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
    use craft_ui::render::PaintOp;

    let mut problems = Vec::new();
    for width in [390.0, 1280.0] {
        let mut app = WebApp::rx(width, 900.0, gallery);
        let mut icons = std::collections::BTreeSet::new();
        app.check_frames();
        app.frame(0.0);
        let mut now = 0.0;
        for &story in Story::ALL {
            app.harness().click(story);
            app.harness().advance(600.0);
            now += 600.0;
            app.frame(now);
            assert!(app.harness().exists("#Ids::Stage"), "{story:?} at {width} px shows its stage");
            let untranslated = app.harness().untranslated_texts();
            assert!(untranslated.is_empty(), "{story:?} at {width} px has untranslated copy: {untranslated:?}");
            let stage = app.harness().bounds("#Ids::Stage");
            assert!(stage.width > 0.0 && stage.x >= 0.0 && stage.x + stage.width <= width + 0.5, "{story:?} at {width} px: the stage fits, {stage:?}");
            let chip = app.harness().paint_of(story).ops.into_iter().find_map(|op| match op {
                PaintOp::Icon { data, .. } => Some(data),
                _ => None,
            }).unwrap_or_else(|| panic!("{story:?} at {width} px has no catalog icon"));
            assert!(icons.insert(chip), "{story:?} at {width} px shares its icon with another story");
            overlaps(&mut app, &format!("{width} px, {story:?}"), &mut problems);
        }
    }
    assert!(problems.is_empty(), "{} overlaps:\n{}", problems.len(), problems.join("\n"));
    // Opening one story replaces the one open: never two at once, with
    // the same ids.
    let duplicates: Vec<_> = craft_ui::debug::take_warnings().into_iter().filter(|w| w.contains("duplicate id")).collect();
    assert!(duplicates.is_empty(), "{duplicates:#?}");
}

/// Every story's text is in a font the gallery ships: the web has no
/// platform fonts to fall back to (its Hebrew is Noto Sans Hebrew's). A
/// window tall enough to paint each story whole.
#[test]
fn every_storys_text_is_in_a_shipped_font() {
    let mut app = WebApp::rx(1280.0, 6000.0, gallery);
    app.frame(0.0);
    let (mut problems, mut now, mut hebrew) = (Vec::new(), 0.0, false);
    for &story in Story::ALL {
        app.harness().click(story);
        app.harness().advance(600.0);
        now += 600.0;
        app.frame(now);
        let scene = app.harness().paint();
        let missing = (0..scene.glyphs.len()).filter(|&i| scene.glyphs.get(i).id == 0).count();
        if missing > 0 { problems.push(format!("{story:?}: {missing} glyphs no shipped font has")); }
        hebrew |= app.harness().aria_snapshot().contains("עברית");
    }
    assert!(hebrew, "a story shows Hebrew, so this checks a second script");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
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

#[test]
fn text_input_presets_share_one_catalog_entry_and_keep_their_targets() {
    use craft_ui::a11y::Role;

    let mut app = WebApp::rx(1280.0, 1400.0, gallery);
    app.frame(0.0);
    app.harness().click("#Ids::Search");
    app.harness().type_text("text input");
    app.harness().advance(100.0);
    app.frame(100.0);
    let nodes = app.harness().accessibility();
    let entry = nodes.iter().find(|node| node.role == Role::Group && node.name == "Text input").unwrap();
    for label in ["Text field", "Search field"] {
        assert!(nodes.iter().any(|node| node.parent == Some(entry.id) && node.role == Role::Button && node.name == label));
    }

    app.harness().click(Story::TextField);
    app.harness().advance(600.0);
    app.frame(700.0);
    assert!(app.harness().accessibility().iter().any(|node| node.role == Role::TextInput && node.name == "Text field"));

    app.harness().click(Story::SearchField);
    app.harness().advance(600.0);
    app.frame(1300.0);
    assert!(app.harness().accessibility().iter().any(|node| node.role == Role::Searchbox && node.name == "Find a contact"));
}

/// The protocol lists every test the page has (the stories' cases and
/// craft_ui's component tests, the `#[test]` functions themselves), runs a
/// suite of them, and reports how they went as CTRF, each step a section.
#[test]
fn the_protocol_lists_runs_and_reports_tests() {
    use craft_ui::remote::respond;
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.frame(0.0);
    let h = app.harness();
    let list = respond(h, r#"{"jsonrpc":"2.0","id":1,"method":"tests.list"}"#);
    assert!(list.contains(r#"{"suite":"cases/display::carousel","name":"#), "{list}");
    assert!(list.contains(r#"{"suite":"kit::switch","name":"#), "{list}");
    let run = respond(h, r#"{"jsonrpc":"2.0","id":2,"method":"tests.run","params":{"suite":"cases/actions::toggle_group"}}"#);
    let ran = craft_ui_gallery::tests::all().iter().filter(|t| t.file == "cases/actions" && t.module == "toggle_group").count();
    assert!(ran > 1 && run.contains(&format!(r#""ran":{ran},"passed":{ran},"failed":0"#)), "{run}");
    let report = respond(h, r#"{"jsonrpc":"2.0","id":3,"method":"tests.results"}"#);
    assert!(report.contains(r#"craft_ui.kind\":\"section"#) || report.contains(r#"craft_ui.kind":"section"#), "{report}");
    let none = respond(h, r#"{"jsonrpc":"2.0","id":4,"method":"tests.run","params":{"suite":"Nope"}}"#);
    assert!(none.contains("-32602"), "{none}");
}

/// Every pattern a story names its component's tests by names a test: a
/// test renamed or moved shows up here, not as a story gone quiet.
#[test]
fn every_component_test_pattern_names_a_test() {
    let mut stale = Vec::new();
    for &story in Story::ALL {
        for pattern in craft_ui_gallery::explorer::patterns(story) {
            if craft_ui_gallery::tests::named(&[pattern]).next().is_none() { stale.push(format!("{story:?}: {pattern}")); }
        }
    }
    assert!(stale.is_empty(), "patterns that name no test:\n{}", stale.join("\n"));
    let covered = Story::ALL.iter().filter(|&&s| !craft_ui_gallery::explorer::patterns(s).is_empty()).count();
    assert!(covered >= 50, "{covered} stories have component tests");
}

/// A story's explorer: its tests in a tree (file, module, test, and after
/// a run, each part and step); a test's Run follows it a step at a time,
/// the tree's selection moving with it, and Pause holds it; the Source tab
/// shows its code; Run all with Follow off runs every one straight
/// through, and the Report tab says how one went.
#[test]
fn a_storys_explorer_runs_follows_and_reports_its_tests() {
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    let mut now = 0.0;
    app.frame(now);
    let mut wait = |app: &mut WebApp, ms: f64| { app.harness().advance(ms); now += ms; app.frame(now); };
    app.harness().click(Story::Carousel);
    wait(&mut app, 600.0);
    let tests = craft_ui_gallery::explorer::of(Story::Carousel);
    let n = tests.len();
    let case = tests.iter().find(|t| t.is_case()).expect("the story has its own tests");
    assert!(tests.iter().any(|t| !t.is_case()), "and its component's");
    assert!(app.harness().exists(format!("{n} tests").as_str()), "the explorer counts them");
    // A test, in its folder (its file and module, shown as one).
    app.harness().click(format!("{}.rs › {}", case.file, case.module).as_str());
    wait(&mut app, 100.0);
    app.harness().click(case.title().as_str());
    wait(&mut app, 100.0);
    assert!(app.harness().exists("Not run yet: Run it to record its steps."));
    // Run, followed: its first action, then the next by itself.
    app.harness().click("#ExplorerIds::Run");
    wait(&mut app, 50.0);
    assert!(app.harness().exists("#ExplorerIds::Player"), "{:?}", app.harness().texts());
    assert!(app.harness().exists("#ExplorerIds::Frame"), "the window the step left");
    assert!(app.harness().exists("#ExplorerIds::Preview"));
    assert!(app.harness().exists("Story test"));
    assert!(app.harness().exists("1280 × 844"));
    let step = |app: &mut WebApp| app.harness().texts().into_iter().find(|t| t.starts_with("Step ") && t.contains(" of ")).unwrap_or_default();
    assert!(step(&mut app).starts_with("Step 1 of "), "{}", step(&mut app));
    wait(&mut app, 700.0);
    let later = step(&mut app);
    assert!(!later.starts_with("Step 1 of "), "it moves on by itself: {later}");
    assert!(app.harness().exists("Desktop"), "the steps are in the tree, by part");
    app.harness().click("#ExplorerIds::Pause");
    wait(&mut app, 2000.0);
    assert_eq!(step(&mut app), later, "paused");
    app.harness().click("#ExplorerIds::Next");
    wait(&mut app, 100.0);
    assert_ne!(step(&mut app), later, "Next goes a step on");
    app.harness().click("#ExplorerIds::Stop");
    // Its code.
    app.harness().click("#ExplorerIds::SourceTab");
    wait(&mut app, 100.0);
    assert!(app.harness().texts().iter().any(|t| t.contains("play(Story::Carousel")), "{:?}", app.harness().texts());
    // Every test, straight through.
    app.harness().click("#ExplorerIds::Follow");
    app.harness().click("#ExplorerIds::RunAll");
    let passed = format!("{n} of {n} passed");
    for _ in 0..200 {
        if app.harness().exists(passed.as_str()) { break; }
        wait(&mut app, 50.0);
    }
    assert!(app.harness().exists(passed.as_str()), "{:?}", app.harness().texts());
    app.harness().click("#ExplorerIds::ReportTab");
    wait(&mut app, 100.0);
    assert!(app.harness().exists("Passed"));
    assert!(app.harness().texts().iter().any(|t| t.contains(r#""status": "passed""#) || t.contains(r#""status":"passed""#)), "the CTRF report");
}

/// Run a framework test whose fixture intentionally consists of one
/// unpadded switch. Its own window stays light inside a dark gallery.
#[cfg(feature = "component-tests")]
mod replay {
    use craft_ui::prelude::*;
    use craft_ui::theme::ColorToken;
    use craft_ui_gallery::explorer::{ExplorerIds, ExplorerMsg};
    use craft_ui_gallery::testing::{Story, story_page};

    #[ui_test]
    #[devices(phone, desktop)]
    fn component_recordings_keep_the_fixture_inside_the_gallery_preview(app: &mut TestApp) {
        app.mount(story_page(Story::Switch));
        app.get("kit.rs › switch").click();
        app.get("An explicit accessibility label replaces the visible one").click();
        app.button(ExplorerMsg::Run).click();
        app.advance(50.0);

        let h = app.harness();
        assert!(h.exists("Component test"));
        assert!(h.exists("300 × 100"));
        let frame = h.reveal(ExplorerIds::Frame).expect("the window is painted");
        let preview = h.bounds(ExplorerIds::Preview);
        assert!(frame.width > 0.0 && frame.height > 0.0);
        assert!((frame.width - 3.0 * frame.height).abs() <= 2.0, "{frame:?}");
        assert!(frame.x > preview.x && frame.y > preview.y);
        assert!(frame.x + frame.width < preview.x + preview.width);
        assert!(frame.y + frame.height < preview.y + preview.height);
        assert!(h.exists(Role::Image.named(ExplorerMsg::Frame(1))));
        let surface = h.theme_at(ExplorerIds::Preview).color(ColorToken::Background);
        let original = Theme::light().color(ColorToken::Background);
        assert_ne!(surface, original);
        let colors = h.paint_of(ExplorerIds::Preview).colors();
        assert!(colors.contains(&surface) && colors.contains(&original));
        assert!(!h.paint_of(ExplorerIds::Frame).glyphs.is_empty());
        app.expect_valid_frames();
    }
}

/// The Tests page: every test the page has, by directory.
#[test]
fn the_tests_page_shows_every_test() {
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.frame(0.0);
    app.harness().click(craft_ui_gallery::Page::Tests);
    app.harness().advance(400.0);
    let n = craft_ui_gallery::tests::all().len();
    assert!(app.harness().exists(format!("{n} tests").as_str()), "{:?}", app.harness().texts());
    assert!(app.harness().exists("ui/tests") && app.harness().exists("ui/gallery/tests") && app.harness().exists("ui/tests"), "{:?}", app.harness().texts());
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
        let all = craft_ui_gallery::explorer::of(story);
        let cases = all.iter().filter(|t| t.is_case()).count();
        let tests = all.len() - cases;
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

#[test]
fn source_tab_exposes_the_compiled_example_for_the_open_story() {
    let mut app = WebApp::rx(1280.0, 900.0, gallery);
    app.frame(0.0);
    let h = app.harness();
    h.click(Story::Button).advance(400.0).click("#Ids::SourceTab").advance(300.0);
    let source = Story::Button.starter();
    assert!(source.contains("#[view]\nfn app(cx: &mut Ui)"));
    assert!(source.contains("Button::new("));
    assert!(h.accessibility().iter().any(|n| n.read_only && n.value_text.as_deref() == Some(source)));
}
