//! Every page, driven through the headless window as a user would, with
//! each frame checked against a full repaint.

use craft_ui::prelude::*;
use craft_ui::web::WebApp;
use craft_ui_gallery::gallery;

fn app() -> WebApp {
    let mut app = WebApp::new(1280.0, 820.0, gallery);
    app.check_frames();
    app.frame(0.0);
    app
}

fn step(app: &mut WebApp, ms: f64) {
    app.harness().advance(ms);
    app.frame(ms);
}

#[test]
fn the_dashboard_reflows_and_shuffles() {
    let mut app = app();
    assert!(app.harness().exists("Revenue") && app.harness().exists("Deploys"));
    let tiles = app.harness().bounds("#tiles");
    app.harness().click("#shuffle");
    step(&mut app, 600.0);
    app.resize(620.0, 820.0);
    step(&mut app, 32.0);
    step(&mut app, 32.0);
    assert!(app.harness().bounds("#tiles").width < tiles.width);
}

#[test]
fn tasks_are_added_toggled_filtered_and_cleared() {
    let mut app = app();
    app.harness().click("#nav-tasks");
    assert!(app.harness().exists("Write release notes"));
    app.harness().click("#new-task");
    app.harness().type_text("Ship the gallery");
    app.harness().press(craft_ui::events::Key::Enter);
    assert!(app.harness().exists("Ship the gallery"), "Enter adds the task");
    assert!(app.harness().exists("1 of 5 done"));
    app.harness().click("#toggle-5");
    assert!(app.harness().exists("2 of 5 done"));
    app.harness().click("#Open");
    assert!(!app.harness().exists("Ship the gallery"), "the Open filter hides done tasks");
    app.harness().click("#All");
    app.harness().click("#clear");
    assert!(app.harness().exists("0 of 3 done"));
    // The tasks outlive the page: back on the dashboard and here again,
    // they are as they were.
    app.harness().click("#nav-dashboard");
    app.harness().click("#nav-tasks");
    assert!(app.harness().exists("0 of 3 done"));
    step(&mut app, 16.0);
}

#[test]
fn async_data_loads_refetches_fails_and_retries() {
    let mut app = app();
    app.harness().click("#nav-data");
    assert!(app.harness().exists("Requesting…"));
    assert!(!app.harness().exists("Ada Lovelace"), "behind the loading boundary");
    step(&mut app, 800.0);
    assert!(app.harness().exists("Ada Lovelace") && app.harness().exists("Attempt 1 succeeded"));
    app.harness().click("#next");
    step(&mut app, 100.0);
    assert!(app.harness().exists("Ada Lovelace"), "a refetch keeps the old page on screen");
    step(&mut app, 800.0);
    assert!(app.harness().exists("Barbara Liskov"));
    app.harness().click("#fail");
    step(&mut app, 800.0);
    assert!(app.harness().exists("the server answered 503"), "the boundary shows the failure");
    app.harness().click("#retry");
    step(&mut app, 800.0);
    assert!(app.harness().exists("Attempt 3 succeeded"));
    app.harness().click("#like");
    assert!(app.harness().exists("42") && app.harness().exists("Saving…"), "optimistic");
    step(&mut app, 800.0);
    assert!(app.harness().exists("42") && app.harness().exists("Saved"));
}

#[test]
fn the_menu_opens_chooses_and_closes() {
    let mut app = app();
    app.harness().click("#nav-overlays");
    app.harness().click("#menu-trigger");
    assert!(app.harness().exists("Duplicate"));
    app.harness().click("#Duplicate");
    assert!(app.harness().exists("Chose: Duplicate") && !app.harness().exists("Rename"), "a choice closes the menu");
    app.harness().hover("#bold");
    step(&mut app, 600.0);
    assert!(app.harness().exists("Bold"));
}

#[test]
fn ten_thousand_rows_mount_a_window_and_filter() {
    let mut app = app();
    app.harness().click("#nav-lists");
    assert!(app.harness().element_count() < 1500, "{} elements", app.harness().element_count());
    assert!(app.harness().exists("10000 of 10000"));
    app.harness().scroll("#tickets", 20_000.0);
    step(&mut app, 32.0);
    app.harness().click("#filter");
    app.harness().type_text("infra");
    assert!(app.harness().exists("1667 of 10000"));
    app.harness().click("#density");
    step(&mut app, 32.0);
}
