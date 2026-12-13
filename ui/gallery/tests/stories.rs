//! The storybook: every component story opens on a phone (from Browse) and
//! on a desktop (from the sidebar), with no text over other text and each
//! frame checked against a full repaint; a control rebuilds the component
//! and its code; the search narrows the explorer.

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
        for story in Story::ALL {
            if !app.harness().exists(story) {
                app.harness().click("#Ids::Browse");
                app.harness().advance(400.0);
                now += 400.0;
                app.frame(now);
            }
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
