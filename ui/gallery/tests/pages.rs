//! Every page, driven through the headless window as a user would, with
//! each frame checked against a full repaint.

use craft_ui::prelude::*;
use craft_ui::web::WebApp;
use craft_ui_gallery::app as gallery;

fn app() -> WebApp {
    let mut app = WebApp::rx(1280.0, 820.0, gallery);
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
    let tiles = app.harness().bounds("#Ids::Tiles");
    app.harness().click("#Ids::Shuffle");
    step(&mut app, 600.0);
    app.resize(620.0, 820.0);
    step(&mut app, 32.0);
    step(&mut app, 32.0);
    assert!(app.harness().bounds("#Ids::Tiles").width < tiles.width);
}

/// A large source image must not size its own button beyond the preview.
#[test]
fn workspace_thumbnails_are_visible_and_keep_their_aspect_ratio() {
    use craft_ui::a11y::Role;
    for width in [390.0, 1280.0] {
        let mut app = WebApp::rx(width, 1500.0, gallery);
        app.frame(0.0);
        open(&mut app, craft_ui_gallery::Page::Workspace);
        step(&mut app, 600.0);
        let h = app.harness();
        let view = h.bounds("#Ids::Content");
        let [a, b] = ["Sunrise above coral hills", "Moon over blue hills"].map(|alt| {
            let thumb = h.bounds(Role::Button.labeled(alt));
            assert!(thumb.x >= view.x && thumb.x + thumb.width <= view.x + view.width,
                "{width}: thumbnail {thumb:?} outside the viewport {view:?}");
            assert!(thumb.height > 40.0 && (thumb.width / thumb.height - 16.0 / 9.0).abs() < 0.02, "{thumb:?}");
            thumb
        });
        assert!(a.x + a.width <= b.x || a.y + a.height <= b.y, "{width}: {a:?}, {b:?}");
    }
}

/// Summary rows stay readable when the sidebar changes from a rail to a
/// panel. Each metric keeps its icon and unit inside the same grid cell.
#[test]
fn dashboard_summary_uses_two_phone_columns_and_four_desktop_columns() {
    let mut app = app();
    for (width, columns) in [(1280.0, 4), (390.0, 2), (320.0, 1), (1440.0, 4)] {
        app.resize(width, 1000.0);
        step(&mut app, 300.0);
        let h = app.harness();
        let grid = h.bounds("#Ids::Tiles");
        let labels = ["Revenue", "Active users", "Response time", "Uptime"].map(|name| h.bounds(name));
        for (index, label) in labels.iter().enumerate() {
            assert!(label.x >= grid.x && label.x + label.width <= grid.x + grid.width, "{width}: {label:?} outside {grid:?}");
            if index >= columns {
                assert!(label.y > labels[index - columns].y, "{width}: {labels:?}");
            }
            if index % columns != 0 {
                let previous = labels[index - 1];
                assert!(label.x >= previous.x + previous.width, "{width}: {labels:?}");
                assert!((label.y - previous.y).abs() < 16.0, "{width}: {labels:?}");
            }
        }
    }
}

#[test]
fn the_phone_app_bar_keeps_its_shadow_over_a_retained_scroll_layer() {
    let mut app = WebApp::rx(390.0, 844.0, gallery);
    app.set_pixel_scale(2.0);
    craft_ui::debug::set_compositing(true);
    craft_ui::debug::set_clips_cut(true);
    app.frame(0.0);
    app.harness().click("#Page::Controls");
    app.frame(16.0);
    let port = app.harness().bounds("#Ids::Content");
    let mut id = None;
    for (time, delta) in [(32.0, 24.0), (48.0, 4.0), (64.0, -12.0)] {
        app.wheel(port.x + port.width / 2.0, port.y + 200.0, 0.0, delta, Default::default());
        let (frame, _) = app.frame_passes(time).expect("scrolling draws a new frame");
        let scroll = frame.layers.iter().find(|layer| layer.clear.a == 1.0 && layer.clip.y0 == (port.y * 2.0) as i32)
            .expect("the main scrollport keeps its own layer");
        assert_eq!(*id.get_or_insert(scroll.id), scroll.id, "the same scroll layer is reused");
        assert!(frame.layers.iter().any(|layer| layer.clear.a == 0.0 && layer.clip.y0 == 0), "the fixed chrome has an overlap layer for its shadow");
    }
    craft_ui::debug::set_compositing(false);
    craft_ui::debug::set_clips_cut(false);
}

#[test]
fn tasks_are_added_toggled_filtered_and_cleared() {
    let mut app = app();
    app.harness().click("#Page::Tasks");
    assert!(app.harness().exists("Write release notes"));
    app.harness().click("#Ids::NewTask");
    app.harness().type_text("Ship the gallery");
    app.harness().press(craft_ui::events::Key::Enter);
    assert!(app.harness().exists("Ship the gallery"), "Enter adds the task");
    assert!(app.harness().exists("1 of 5 done"));
    app.harness().click("#Ids::Toggle(5)");
    assert!(app.harness().exists("2 of 5 done"));
    app.harness().click("Open");
    assert!(!app.harness().exists("Ship the gallery"), "the Open filter hides done tasks");
    app.harness().click("All");
    app.harness().click("#Ids::Clear");
    assert!(app.harness().exists("0 of 3 done"));
    // The tasks outlive the page: back on the dashboard and here again,
    // they are as they were.
    app.harness().click("#Page::Dashboard");
    app.harness().click("#Page::Tasks");
    assert!(app.harness().exists("0 of 3 done"));
    step(&mut app, 16.0);
}

#[test]
fn async_data_loads_refetches_fails_and_retries() {
    let mut app = app();
    app.harness().click("#Page::Data");
    assert!(app.harness().exists("Requesting…"));
    assert!(!app.harness().exists("Ada Lovelace"), "behind the loading boundary");
    step(&mut app, 800.0);
    assert!(app.harness().exists("Ada Lovelace") && app.harness().exists("Attempt 1 succeeded"));
    app.harness().click("#Ids::Next");
    step(&mut app, 100.0);
    assert!(app.harness().exists("Ada Lovelace"), "a refetch keeps the old page on screen");
    step(&mut app, 800.0);
    assert!(app.harness().exists("Barbara Liskov"));
    app.harness().click("#Ids::Fail");
    step(&mut app, 800.0);
    assert!(app.harness().exists("the server answered 503"), "the boundary shows the failure: {:?} fail {:?}", app.harness().texts(), app.harness().bounds("#Ids::Fail"));
    app.harness().click("#Ids::Retry");
    step(&mut app, 800.0);
    assert!(app.harness().exists("Attempt 3 succeeded"));
    app.harness().click("#Ids::Like");
    assert!(app.harness().exists("42") && app.harness().exists("Saving…"), "optimistic");
    step(&mut app, 800.0);
    assert!(app.harness().exists("42") && app.harness().exists("Saved"));
}

#[test]
fn the_menu_opens_chooses_and_closes() {
    let mut app = app();
    app.harness().click("#Page::Overlays");
    app.harness().click("#Ids::MenuTrigger");
    assert!(app.harness().exists("Duplicate"));
    app.harness().click("Duplicate");
    assert!(app.harness().exists("Chose: Duplicate") && !app.harness().exists("Rename"), "a choice closes the menu");
    app.harness().hover("#Ids::Bold");
    step(&mut app, 600.0);
    assert!(app.harness().exists("Bold"));
}

#[test]
fn ten_thousand_rows_mount_a_window_and_filter() {
    let mut app = app();
    app.harness().click("#Page::Lists");
    assert!(app.harness().element_count() < 1500, "{} elements", app.harness().element_count());
    assert!(app.harness().exists("10000 of 10000"));
    app.harness().scroll("#Ids::Tickets", 20_000.0);
    step(&mut app, 32.0);
    app.harness().click("#Ids::Filter");
    app.harness().type_text("infra");
    assert!(app.harness().exists("1667 of 10000"));
    app.harness().click("#Ids::Density");
    step(&mut app, 32.0);
}

/// Every row the list shows is one the filter keeps, through typing and
/// deleting: a row is its ticket's, not a place a stale ticket stays in.
#[test]
fn the_filtered_list_shows_only_matching_tickets() {
    let mut app = app();
    app.harness().click("#Page::Lists");
    app.harness().click("#Ids::Filter");
    let shown = |app: &mut WebApp| app.harness().texts().into_iter().filter(|t| t.starts_with("Ticket #")).collect::<Vec<_>>();
    for (typed, want) in [("g", "g"), ("r", "gr"), ("\u{8}", "g")] {
        if typed == "\u{8}" { app.harness().press(craft_ui::events::Key::Backspace); } else { app.harness().type_text(typed); }
        step(&mut app, 32.0);
        let rows = shown(&mut app);
        assert!(!rows.is_empty(), "rows for {want:?}");
        for row in &rows {
            assert!(row.to_lowercase().contains(want), "{row:?} shown for the filter {want:?}");
        }
    }
    // The first row is the first match.
    assert_eq!(shown(&mut app)[0], "Ticket #00001 — Design");
}

/// No text is drawn over other text, on any page, from a narrow window to a
/// wide one: where glyphs are drawn (not just the boxes, which a line that
/// does not wrap can overrun), every pair of runs is apart.
#[test]
fn no_text_overlaps_other_text_on_any_page() {
    let problems = overlaps_on_every_page(&[390.0, 448.0, 760.0, 980.0, 1280.0], false);
    assert!(problems.is_empty(), "{} overlaps:\n{}", problems.len(), problems.join("\n"));
}

/// Opens `page` as a user would: from the sidebar (on a phone, its rail).
fn open(app: &mut WebApp, page: craft_ui_gallery::Page) {
    app.harness().click(page);
}

/// Where text is drawn over other text, on every page at each width; right
/// to left (`Locale::PseudoRtl` and its direction), with each frame checked
/// against a full repaint.
fn overlaps_on_every_page(widths: &[f32], rtl: bool) -> Vec<String> {
    let mut problems = Vec::new();
    for &width in widths {
        if rtl {
            env::set(env::Locale, craft_ui::strings::Locale::PseudoRtl);
        }
        let mut app = WebApp::rx(width, 1100.0, gallery);
        if rtl {
            env::set(env::Layout, LayoutDefaults { dir: craft_ui::strings::Locale::PseudoRtl.dir(), ..LayoutDefaults::CRAFT });
            app.check_frames();
        }
        app.frame(0.0);
        let mut now = 0.0;
        for page in craft_ui_gallery::Page::ALL {
            open(&mut app, page);
            app.harness().advance(600.0);
            now += 600.0;
            app.frame(now);
            let inks = app.harness().text_inks();
            for (i, (a, ra)) in inks.iter().enumerate() {
                for (b, rb) in &inks[i + 1..] {
                    let w = (ra.x + ra.width).min(rb.x + rb.width) - ra.x.max(rb.x);
                    let h = (ra.y + ra.height).min(rb.y + rb.height) - ra.y.max(rb.y);
                    if w > 0.5 && h > 0.5 {
                        problems.push(format!("{width} px, {page:?}: {a:?} at {ra:?} overlaps {b:?} at {rb:?}"));
                    }
                }
            }
        }
    }
    problems
}

/// The gallery right to left, in the right-to-left pseudo-locale (accented
/// text about 40% longer, shown right to left): it mirrors (the sidebar on
/// the right, its navigation working there) and no text overlaps.
#[test]
fn the_gallery_mirrors_right_to_left_with_no_overlap() {
    {
        env::set(env::Locale, craft_ui::strings::Locale::PseudoRtl);
        let mut app = WebApp::rx(1280.0, 820.0, gallery);
        env::set(env::Layout, LayoutDefaults { dir: Dir::Rtl, ..LayoutDefaults::CRAFT });
        app.check_frames();
        app.frame(0.0);
        let nav = app.harness().bounds(craft_ui_gallery::Page::Tasks);
        assert!(nav.x > 1280.0 / 2.0, "the sidebar is on the right: {nav:?}");
        app.harness().click(craft_ui_gallery::Page::Tasks);
        app.frame(16.0);
        assert!(app.harness().exists("#Ids::NewTask"), "its navigation works there");
    }
    let problems = overlaps_on_every_page(&[980.0, 1280.0], true);
    env::set(env::Locale, craft_ui::strings::Locale::Translated);
    assert!(problems.is_empty(), "{} overlaps right to left:\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn reactivity_shows_optimistic_items_ranks_ratings_failures_and_a_measure() {
    let mut app = app();
    app.harness().click("#Page::Reactive");
    step(&mut app, 500.0);
    assert!(app.harness().exists("Milk") && app.harness().exists("Bread"));
    // An action: the item shows at once, through the save and the reload.
    app.harness().click("#Rx::Draft");
    app.harness().type_text("Eggs");
    app.harness().click("#Rx::Add");
    step(&mut app, 16.0);
    assert!(app.harness().exists("Eggs") && app.harness().exists("Saving…"), "optimistic");
    step(&mut app, 900.0);
    assert!(app.harness().exists("Eggs"), "held while the reload is in flight");
    step(&mut app, 500.0);
    assert!(app.harness().exists("Eggs") && app.harness().exists("Synced"), "the server's list");
    // With the server failing, the item rolls back.
    app.harness().click("#Rx::Fails");
    app.harness().click("#Rx::Draft");
    app.harness().type_text("Jam");
    app.harness().click("#Rx::Add");
    step(&mut app, 16.0);
    assert!(app.harness().exists("Jam"));
    step(&mut app, 950.0);
    assert!(!app.harness().exists("Jam"), "rolled back");
    assert!(app.harness().exists("Rolled back: the server refused it"));
    // Ranks follow places.
    assert!(app.harness().bounds("Ada").y < app.harness().bounds("Barbara").y, "Ada leads");
    app.harness().click("#Rx::Shuffle");
    step(&mut app, 16.0);
    let ink = |app: &mut WebApp, text: &str| app.harness().text_inks().into_iter().find(|(t, _)| t == text).map(|(_, b)| b.y).unwrap_or_else(|| panic!("no {text:?}"));
    assert!((ink(&mut app, "901 pts") - ink(&mut app, "#1")).abs() < 8.0, "the new top score is ranked #1");
    assert!(app.harness().exists("901 pts") && !app.harness().exists("920 pts"), "with new points: {:?}", app.harness().texts().into_iter().filter(|t| t.ends_with("pts")).collect::<Vec<_>>());
    app.harness().click("#Rx::Shuffle");
    step(&mut app, 16.0);
    assert!(app.harness().exists("902 pts") && !app.harness().exists("901 pts"), "and again");
    // Repeat: a rating, and skeleton rows by count.
    app.harness().click("#Rx::Star(4)");
    step(&mut app, 16.0);
    assert!(app.harness().exists("5 of 5"));
    // Errored: broken at first, then a retry with the server fixed.
    step(&mut app, 900.0);
    assert!(app.harness().exists("503: profile service unavailable"));
    app.harness().click("#Rx::Break");
    step(&mut app, 950.0);
    assert!(app.harness().exists("Profile loaded (attempt 1)"));
    // On settled: measured once, after layout.
    assert!(!app.harness().exists("Not measured yet"), "measured after the first layout");
}

/// Overlays leave nothing behind as they go, at a phone's width: a dialog
/// closing, and the newest of two toasts dismissed, each frame of their
/// exits checked against a full repaint.
#[test]
fn overlays_leave_nothing_behind_as_they_go() {
    let mut app = WebApp::rx(400.0, 860.0, gallery);
    app.check_frames();
    let mut now = 0.0;
    let mut frames = |app: &mut WebApp, ms: f64| {
        let mut left = ms;
        while left > 0.0 {
            app.harness().advance(16.0);
            now += 16.0;
            app.frame(now);
            left -= 16.0;
        }
    };
    app.frame(0.0);
    app.harness().click(craft_ui_gallery::Page::Controls);
    frames(&mut app, 300.0);
    let at = app.harness().bounds("#Ids::OpenDelete");
    app.harness().scroll("#Ids::Content", at.y - 300.0);
    frames(&mut app, 100.0);
    app.harness().click("#Ids::OpenDelete");
    frames(&mut app, 400.0);
    app.harness().click("Cancel");
    frames(&mut app, 600.0);
    assert!(!app.harness().exists("#Ids::DeleteDialog"), "the dialog closed");
    app.harness().click("#Ids::Notify");
    frames(&mut app, 100.0);
    app.harness().click("#Ids::Notify");
    frames(&mut app, 400.0);
    // The newest toast is the lowest; its Close goes, the older stays.
    let mut closes: Vec<_> = app.harness().text_inks().into_iter().filter(|(t, _)| t == "Close").map(|(_, b)| b).collect();
    closes.sort_by(|a, b| a.y.total_cmp(&b.y));
    assert_eq!(closes.len(), 2, "two toasts: {closes:?}");
    let newest = closes[1];
    let (x, y) = (newest.x + newest.width / 2.0, newest.y + newest.height / 2.0);
    app.pointer_down(x, y, craft_ui::events::MouseButton::Left, Default::default());
    app.pointer_up(x, y, craft_ui::events::MouseButton::Left, Default::default());
    frames(&mut app, 800.0);
    let left: Vec<_> = app.harness().text_inks().into_iter().filter(|(t, _)| t == "Close").collect();
    assert_eq!(left.len(), 1, "one toast left: {left:?}");
}

/// The editing card's status bar reads the field's caret, which the field
/// keeps in the page's cell.
#[test]
fn the_status_bar_follows_the_fields_caret() {
    let mut app = app();
    app.harness().click(craft_ui_gallery::Page::Controls);
    step(&mut app, 300.0);
    assert!(app.harness().exists("Ln 1, Col 1"));
    app.harness().click("#Ids::Draft");
    app.harness().press(craft_ui::events::Key::End);
    step(&mut app, 16.0);
    assert!(app.harness().exists("Ln 1, Col 20"), "{:?}", app.harness().texts().into_iter().filter(|t| t.starts_with("Ln")).collect::<Vec<_>>());
    app.harness().press(craft_ui::events::Key::Left);
    step(&mut app, 16.0);
    assert!(app.harness().exists("Ln 1, Col 19"));
}

/// The Notebook page's case for field tracking, measured in three parts
/// of a session: typing a search, six sync checks, and (search cleared)
/// typing in a note. Read by field, the sync runs the status bar alone, and
/// typing in a note runs its preview and word count, not the list, the
/// other notes or the toolbar. Read as whole values, every panel reading
/// the model runs for every write to it.
#[test]
fn the_notebook_runs_fewer_rules_reading_fields() {
    fn session(whole: bool) -> [Vec<u32>; 3] {
        let mut app = WebApp::rx(1280.0, 820.0, gallery);
        app.frame(0.0);
        app.harness().click(craft_ui_gallery::Page::Notebook);
        app.harness().advance(100.0);
        if whole { app.harness().click("#Nb::Whole"); }
        let typing = |app: &mut WebApp, text: &str| for ch in text.chars() {
            app.harness().type_text(&ch.to_string());
            app.harness().advance(16.0);
        };
        let counts = |app: &mut WebApp| -> Vec<u32> {
            app.harness().advance(600.0);
            let out = (0..4).map(|i| app.harness().text(craft_ui_gallery::Nb::Runs(i)).parse().unwrap()).collect();
            app.harness().click("Reset counts");
            out
        };
        app.harness().click("Reset counts");
        app.harness().click("#Nb::Search");
        typing(&mut app, "lis");
        assert!(app.harness().exists("Trip to Lisbon"), "the search kept the trip");
        let search = counts(&mut app);
        // Clear the search, in the search field.
        app.harness().click("#Nb::Search");
        app.harness().press(craft_ui::events::Key::End);
        for _ in 0..3 { app.harness().press(craft_ui::events::Key::Backspace); app.harness().advance(16.0); }
        assert!(app.harness().exists("Groceries"), "the search is cleared");
        app.harness().click("Reset counts");
        app.harness().advance(6.0 * 1200.0 - 600.0);
        let sync = counts(&mut app);
        app.harness().click("#Nb::Body");
        app.harness().press(craft_ui::events::Key::End);
        typing(&mut app, " Bring a coat");
        let note = counts(&mut app);
        [search, sync, note]
    }
    let (fields, whole) = (session(false), session(true));
    eprintln!("runs [list, preview, toolbar, status] — search: fields {:?} whole {:?}; sync: fields {:?} whole {:?}; note: fields {:?} whole {:?}",
        fields[0], whole[0], fields[1], whole[1], fields[2], whole[2]);
    // Typing in a note: neither the list nor the toolbar runs.
    assert_eq!((fields[2][0], fields[2][2]), (0, 0), "{:?}", fields[2]);
    // Sync checks: the status bar alone.
    assert_eq!((fields[1][0], fields[1][1], fields[1][2]), (0, 0, 0), "{:?}", fields[1]);
    // Read whole, the toolbar runs for every write to the model.
    assert!(whole[1][2] >= 6 && whole[2][2] >= 13, "{:?} {:?}", whole[1], whole[2]);
}

#[test]
fn design_drag_feedback_tracks_only_the_moving_or_resizing_shape() {
    use craft_ui::render::PaintOp;
    use craft_ui_gallery::{Ds, Page};

    let mut app = app();
    app.harness().click(Page::Design);
    step(&mut app, 100.0);
    let shape = Ds::Shape(3);
    let lifted = |app: &mut WebApp, id| {
        let h = app.harness();
        let shadow = h.paint_of(id).ops.iter().any(|op| matches!(op,
            PaintOp::Quad { shadows, .. } if !shadows.is_empty()
        ));
        assert_eq!(h.in_state(id, State::Dragging), Some(shadow));
        shadow
    };
    app.harness().click(shape);
    step(&mut app, 16.0);
    let before = app.harness().bounds(shape);
    let (x, y) = before.center();
    let to = (x + 24.0, y + 8.0);
    app.harness().pointer_down((x, y));
    step(&mut app, 16.0);
    assert!(!lifted(&mut app, shape), "selection alone does not lift a shape");
    app.harness().pointer_move(to, true);
    step(&mut app, 16.0);
    assert!(lifted(&mut app, shape));
    assert!(!lifted(&mut app, Ds::Shape(4)));
    let moved = app.harness().bounds(shape);
    assert!(moved.x > before.x && moved.y > before.y);
    app.harness().pointer_up(to);
    step(&mut app, 16.0);
    assert!(!lifted(&mut app, shape));
    assert_eq!(app.harness().bounds(shape), moved);

    let handle = app.harness().bounds(Ds::Handle(3)).center();
    app.harness().pointer_down(handle).pointer_move((handle.0 + 16.0, handle.1 + 8.0), true);
    step(&mut app, 16.0);
    assert!(lifted(&mut app, shape));
    assert!(app.harness().bounds(shape).width > moved.width);
    app.pointer_cancel();
    step(&mut app, 16.0);
    assert!(!lifted(&mut app, shape), "host cancellation clears the preview without a release");
}

/// The Design page: a drag moves the shape and runs its own canvas rule
/// and the inspector's numbers, nothing in the layers; selecting restyles
/// the shapes whose answer changed; deleting a frame drops the scopes of
/// everything in it, and undo brings them back.
#[test]
fn the_design_editor_drags_selects_deletes_and_undoes_in_scopes() {
    use craft_ui_gallery::Ds;
    let mut app = app();
    app.harness().click(craft_ui_gallery::Page::Design);
    step(&mut app, 100.0);
    let num = |app: &mut WebApp, id: Ds| -> u32 { app.harness().advance(600.0); app.harness().text(id).parse().unwrap() };
    let live = |app: &mut WebApp| (0..3).map(|i| num(app, Ds::Live(i))).collect::<Vec<_>>();
    assert_eq!(live(&mut app), [6, 6, 0], "six shapes, six layer rows, no inspector");
    // Select the card (on the canvas) and reset the counts.
    app.harness().click(Ds::Shape(5));
    step(&mut app, 16.0);
    assert_eq!(live(&mut app)[2], 1, "the selection's inspector");
    assert_eq!(app.harness().text(Ds::X), "380");
    app.harness().click("Reset counts");
    // Selecting another shape restyles two: the old and the new.
    app.harness().click(Ds::Shape(6));
    step(&mut app, 16.0);
    let canvas = num(&mut app, Ds::Runs(0));
    assert_eq!(canvas, 2, "two shapes restyled");
    app.harness().click("Reset counts");
    // Drag the avatar by (48, 16): the canvas runs its rule alone, the
    // layers do nothing, the inspector follows X and Y.
    app.harness().drag_by(Ds::Shape(6), (48.0, 16.0));
    step(&mut app, 16.0);
    assert_eq!((app.harness().text(Ds::X), app.harness().text(Ds::Y)), ("448".into(), "320".into()), "snapped to 8");
    let runs: Vec<u32> = (0..3).map(|i| num(&mut app, Ds::Runs(i))).collect();
    eprintln!("drag runs [canvas, layers, inspector]: {runs:?}");
    assert!(runs[0] >= 1 && runs[0] <= 4, "{runs:?}");
    assert_eq!(runs[1], 0, "the layers stay put: {runs:?}");
    assert!(runs[2] <= 2 * 4, "the inspector's X and Y alone: {runs:?}");
    // Delete the hero frame: its three children's scopes go with it.
    app.harness().click(Ds::Layer(1));
    step(&mut app, 16.0);
    app.harness().click(Ds::Delete);
    step(&mut app, 16.0);
    assert_eq!(live(&mut app), [2, 2, 0], "the frame and its children are gone");
    assert!(!app.harness().exists(Ds::Shape(3)));
    app.harness().click(Ds::Undo);
    step(&mut app, 16.0);
    assert_eq!(live(&mut app)[..2], [6, 6], "undo brings them back");
    app.harness().click(Ds::Undo);
    step(&mut app, 16.0);
    app.harness().click(Ds::Layer(6));
    step(&mut app, 16.0);
    assert_eq!((app.harness().text(Ds::X), app.harness().text(Ds::Y)), ("400".into(), "300".into()), "and the drag before it");
    // Add a rectangle into the selected frame, and type its name.
    app.harness().click(Ds::Layer(1));
    app.harness().click(Ds::Add(0));
    step(&mut app, 16.0);
    assert!(app.harness().exists("Rectangle 7"));
    let (frame, rect) = (app.harness().bounds(Ds::Shape(1)), app.harness().bounds(Ds::Shape(7)));
    assert!(rect.x >= frame.x && rect.y >= frame.y, "inside the frame: {rect:?} {frame:?}");
}

/// On a phone, the sidebar opened over the content scrolls under a finger,
/// and a quick swipe coasts on after the finger lifts, or after the browser
/// takes the touch away mid-swipe; with frames as a browser times them
/// (16.7 ms, not whole steps of the fling's).
#[test]
fn the_phone_sidebar_scrolls_and_flings_under_a_finger() {
    use craft_ui_gallery::Page;
    let mut app = WebApp::rx(390.0, 700.0, gallery);
    app.check_frames();
    app.frame(0.0);
    app.harness().click("#Ids::BarMenu");
    let mut now = 0.0;
    let top = |app: &mut WebApp| app.harness().bounds(Page::Design).y;
    // A swipe up over the sidebar: 30 px every 10 ms, then lifted (kind 2)
    // or taken away (kind 3).
    for lift in [2, 3] {
        let start = top(&mut app);
        let (x, mut y, mut t) = (150.0, 600.0, now);
        app.touch(1, x, y, t);
        for _ in 0..8 { y -= 30.0; t += 10.0; app.touch(0, x, y, t); }
        let panned = top(&mut app);
        assert!(panned < start - 100.0, "kind {lift}: the sidebar's list follows the finger ({start} to {panned})");
        app.touch(lift, x, y, t);
        now = t;
        for _ in 0..10 { now += 16.7; app.frame(now); }
        let coasted = top(&mut app);
        assert!(coasted < panned - 150.0, "kind {lift}: it coasts on after the finger ({panned} to {coasted})");
        for _ in 0..200 { now += 16.0; app.frame(now); }
        // Back to the top for the next swipe.
        app.touch(1, x, 300.0, now);
        for i in 1..=40 { app.touch(0, x, 300.0 + 30.0 * i as f32, now + i as f64 * 40.0); }
        now += 1700.0;
        app.touch(2, x, 1500.0, now);
        for _ in 0..4 { now += 16.0; app.frame(now); }
    }
}

/// Scrolled down, the ticket list shows tickets from further down, all
/// the way to the last.
#[test]
fn the_ticket_list_scrolls_to_its_last_row() {
    let mut app = app();
    app.harness().click("#Page::Lists");
    let shown = |app: &mut WebApp| app.harness().texts().into_iter().filter(|t| t.starts_with("Ticket #")).collect::<Vec<_>>();
    let mut last = 0u32;
    for _ in 0..40 {
        app.harness().scroll("#Ids::Tickets", 2_000.0);
        step(&mut app, 32.0);
        let rows = shown(&mut app);
        let most = rows.iter().filter_map(|t| t[8..13].parse::<u32>().ok()).max().unwrap_or(0);
        assert!(most > last || most == 9999, "scrolling moves on: {most} after {last}");
        last = most;
        if most == 9999 { break; }
    }
    app.harness().scroll("#Ids::Tickets", 1_000_000.0);
    step(&mut app, 32.0);
    assert!(app.harness().exists("Ticket #09999 — Platform") || shown(&mut app).iter().any(|t| t.contains("09999")), "{:?}", shown(&mut app));
}

/// The table holds every ticket and mounts a window of them: End selects
/// the last and scrolls it into view; Home goes back to the first.
#[test]
fn the_ticket_table_windows_ten_thousand_rows() {
    let mut app = app();
    app.harness().click("#Page::Lists");
    assert!(app.harness().element_count() < 1500, "{} elements", app.harness().element_count());
    let tickets = |app: &mut WebApp| app.harness().texts().into_iter().filter(|t| t.len() == 6 && t.starts_with('#')).collect::<Vec<_>>();
    let shown = tickets(&mut app);
    assert!(shown.len() < 30 && shown[0] == "#00001", "{shown:?}");
    app.harness().click("#Ids::TicketTable");
    app.harness().press(craft_ui::events::Key::End);
    step(&mut app, 32.0);
    let shown = tickets(&mut app);
    assert!(shown.last().map(String::as_str) == Some("#10000") && !shown.contains(&"#00002".into()), "the last row, selected, in view: {shown:?}");
    app.harness().press(craft_ui::events::Key::Home);
    step(&mut app, 32.0);
    let shown = tickets(&mut app);
    assert!(shown[0] == "#00001" && !shown.contains(&"#10000".into()), "{shown:?}");
}

/// On a phone the sidebar is a rail of icons beside the content; its
/// button in the app bar opens it over the content (which stays where it
/// is), with its settings folded behind a heading; choosing a page, Escape
/// or a tap on the content folds it back.
/// On a wide window the same button folds it to the rail and the content
/// takes the room.
#[test]
fn the_sidebar_folds_to_a_rail_and_opens_over_a_phone() {
    use craft_ui::prelude::Key;
    use craft_ui_gallery::Page;
    let mut app = WebApp::rx(390.0, 800.0, gallery);
    app.check_frames();
    let mut now = 0.0;
    app.frame(now);
    let mut wait = |app: &mut WebApp| for _ in 0..4 { now += 50.0; app.frame(now); };
    wait(&mut app);
    let width = |app: &mut WebApp| app.harness().bounds("#Ids::Sidebar").width;
    let content = |app: &mut WebApp| app.harness().bounds("#Ids::Content").x;
    assert_eq!(width(&mut app), 56.0, "a phone opens with the rail");
    assert_eq!(content(&mut app), 56.0, "the content is right of the rail");
    assert!(!app.harness().exists("#Ids::Search"), "the search is folded away");
    // A page from the rail.
    app.harness().click(Page::Lists);
    wait(&mut app);
    assert!(app.harness().exists("#Ids::Tickets"), "the rail's chips open pages");
    // Opened over the content: the content stays, the settings show.
    for close in 0..3 {
        app.harness().click("#Ids::BarMenu");
        wait(&mut app);
        assert_eq!(width(&mut app), 272.0, "opened ({close})");
        assert_eq!(content(&mut app), 56.0, "the content stays under it ({close})");
        assert!(app.harness().exists("#Ids::Search"), "the search shows ({close})");
        if close == 0 {
            // A phone's settings fold behind their heading.
            assert!(!app.harness().exists("#Ids::Theme"), "the settings are folded");
            app.harness().click("#Ids::SettingsHeading");
            wait(&mut app);
            assert!(app.harness().exists("#Ids::Theme"), "and unfold");
        }
        match close {
            0 => { app.harness().click(Page::Tasks); }
            1 => { app.harness().focus("#Ids::Search").press(Key::Escape); }
            _ => { app.harness().pointer_down((340.0, 500.0)).pointer_up((340.0, 500.0)); }
        }
        wait(&mut app);
        assert_eq!(width(&mut app), 56.0, "folded again ({close})");
    }
    assert!(app.harness().exists("#Ids::NewTask"), "choosing a page opened it");
    // A wide window: open beside the content; its button folds it.
    let mut app = WebApp::rx(1280.0, 800.0, gallery);
    app.check_frames();
    app.frame(0.0);
    assert_eq!(width(&mut app), 272.0);
    assert_eq!(content(&mut app), 272.0);
    app.harness().click("#Ids::Menu");
    app.frame(100.0);
    assert_eq!(width(&mut app), 56.0, "folded to the rail");
    assert_eq!(content(&mut app), 56.0, "the content takes the room");
    app.harness().click(Page::Controls);
    app.frame(200.0);
    assert_eq!(width(&mut app), 56.0, "choosing a page keeps a wide window's rail");
    app.harness().click("#Ids::Menu");
    app.frame(300.0);
    assert_eq!(width(&mut app), 272.0, "and the button opens it again");
}

#[test]
fn sidebar_effects_clear_when_the_drawer_closes_or_becomes_a_desktop_sidebar() {
    use craft_ui::render::PaintOp;
    use craft_ui::style::Background;

    let mut app = WebApp::rx(390.0, 800.0, gallery);
    app.check_frames();
    app.frame(0.0);
    let effects = |app: &mut WebApp| {
        let harness = app.harness();
        let shadow = harness.paint_of("#Ids::Sidebar").ops.iter().any(|op| matches!(op,
            PaintOp::Quad { bounds, shadows, .. } if bounds.height > 700.0 && !shadows.is_empty()
        ));
        let scrim = harness.exists("#Ids::Scrim") && harness.paint_of("#Ids::Scrim").ops.iter().any(|op| matches!(op,
            PaintOp::Quad { background: Some(Background::Solid(fill)), .. } if *fill == rgb(0x000000).with_alpha(0.3)
        ));
        (shadow, scrim)
    };

    assert_eq!(effects(&mut app), (false, false));
    app.harness().click("#Ids::BarMenu");
    app.frame(50.0);
    assert_eq!(effects(&mut app), (true, true), "the open phone drawer paints its shadow and scrim");
    app.harness().click((340.0, 500.0));
    app.frame(100.0);
    assert_eq!(effects(&mut app), (false, false), "taking down the drawer clears both effects");

    app.harness().click("#Ids::BarMenu");
    app.frame(150.0);
    app.resize(1280.0, 800.0);
    app.frame(200.0);
    assert_eq!(effects(&mut app), (false, false), "the desktop sidebar has neither phone effect");
    assert_eq!(app.harness().bounds("#Ids::Content").x, 272.0, "the sidebar now sits beside the content");
}

#[test]
fn the_explorer_uses_the_shared_resizable_sidebar() {
    use craft_ui::{a11y::Role, events::Modifiers};
    use craft_ui_gallery::ShellMsg;
    let mut web = app();
    let h = web.harness();
    let handle = Role::Separator.named(ShellMsg::ResizeNavigation);
    let width = |h: &Harness| h.bounds("#Ids::Sidebar").width;
    let bounds = h.bounds(handle);
    assert_eq!(bounds.height, 820.0);
    assert_eq!(h.bounds("#Ids::Content").width, 1280.0 - 272.0);
    let (x, y) = bounds.center();
    assert!((x - 272.0).abs() <= 1.0, "divider at {x}");
    h.drag_by(Target::Point(x + 10.0, y), (18.0, 0.0));
    assert_eq!(width(h), 290.0);
    assert_eq!(h.bounds("#Ids::Content").x, 290.0);
    assert_eq!(h.bounds("#Ids::Content").width, 1280.0 - 290.0);
    h.focus(handle).press_with(Key::Left, Modifiers { shift: true, ..Default::default() });
    assert_eq!(width(h), 289.0);
    h.click("#Ids::Menu");
    assert!(!h.exists(handle));
    assert_eq!(width(h), 56.0);
    h.click("#Ids::Menu");
    assert_eq!(width(h), 289.0);
    h.focus(handle).press(Key::Home);
    assert_eq!(width(h), 240.0);
    h.press(Key::End);
    assert_eq!(width(h), 300.0);
}

#[test]
fn the_explorer_filters_groups_and_keeps_rail_labels_accessible() {
    use craft_ui::a11y::Role;
    use craft_ui_gallery::Page;
    let mut web = app();
    let h = web.harness();
    h.click("#Ids::Search").type_text("qzzzzzzz");
    assert!(!h.exists(Page::Tasks));
    assert!(!h.exists("Examples"));
    h.press(Key::Escape);
    assert!(h.exists(Page::Tasks));
    h.click("#Ids::Menu").hover(Page::Tasks).advance(2000.0);
    assert!(h.accessibility().iter().any(|n| n.role == Role::Tooltip));
    assert!(h.exists(Role::Button.labeled("Tasks")));
    h.click(Page::Tasks).advance(2000.0);
    assert!(!h.accessibility().iter().any(|n| n.role == Role::Tooltip));
    h.hover(Page::Notebook).click(Page::Notebook).advance(2000.0);
    assert!(!h.accessibility().iter().any(|n| n.role == Role::Tooltip));
}

#[test]
fn the_sidebar_example_keeps_its_width_and_opens_folders_from_the_rail() {
    use craft_ui::a11y::Role;
    use craft_ui_gallery::Story;
    let mut web = app();
    web.harness().click(Story::Sidebar);
    step(&mut web, 600.0);
    let h = web.harness();
    let panel = Role::Navigation.labeled("Mailboxes");
    let grip = Role::Separator.named(KitMessage::ResizeHandle);
    assert_eq!(h.bounds(panel).width, 256.0);
    h.focus(grip).press(Key::Right);
    assert_eq!(h.bounds(panel).width, 264.0);
    h.click(Role::Button.named(KitMessage::ToggleSidebar));
    assert_eq!(h.bounds(panel).width, 56.0);
    h.click(Role::Button.labeled("Folders"));
    assert_eq!(h.bounds(panel).width, 264.0);
    h.click(Role::Button.labeled("Travel"));
    assert!(h.is_focused(Role::Button.labeled("Travel")));
}

/// Both explorers are live when a story is opened from Tests. A story
/// must neither overwrite the page's ids nor clear them on unmount.
#[cfg(feature = "component-tests")]
#[test]
fn the_tests_page_keeps_its_controls_when_a_story_opens_and_closes() {
    use craft_ui::a11y::State;
    use craft_ui_gallery::{Page, Story, explorer::ExplorerIds};

    let mut app = app();
    open(&mut app, Page::Tests);
    step(&mut app, 600.0);
    let follow = Id::new(Page::Tests).child(ExplorerIds::Follow);
    assert_eq!(app.harness().in_state(follow, State::Checked), Some(false));
    app.harness().click(follow);
    app.harness().click(Story::Carousel);
    step(&mut app, 600.0);
    app.harness().click(ExplorerIds::Follow);
    assert_eq!(app.harness().in_state(ExplorerIds::Follow, State::Checked), Some(false));

    open(&mut app, Page::Tests);
    step(&mut app, 600.0);
    assert_eq!(app.harness().in_state(follow, State::Checked), Some(true));
    app.harness().click(follow);
    assert_eq!(app.harness().in_state(follow, State::Checked), Some(false));
    assert!(!app.harness().exists(ExplorerIds::Follow));
    let warnings = craft_ui::debug::take_warnings();
    assert!(!warnings.iter().any(|w| w.contains("duplicate id")), "{warnings:?}");
}

#[cfg(not(feature = "component-tests"))]
#[test]
fn the_empty_explorer_has_a_count_and_no_invisible_tab_stop() {
    let mut app = app();
    app.harness().click(craft_ui_gallery::Page::Tests);
    step(&mut app, 600.0);
    let h = app.harness();
    assert!(h.exists("#ExplorerIds::Count"));
    assert!(h.exists("0 tests"));
    assert!(!h.exists("#ExplorerIds::Tree"));
    assert!(!h.exists("#ExplorerIds::RunAll"));
    assert!(!h.exists("#ExplorerIds::StepsTab"));

    use craft_ui_gallery::{Page, Story, explorer::ExplorerIds};
    h.click(Story::Carousel);
    step(&mut app, 600.0);
    assert!(app.harness().exists(Id::new(Story::Carousel).child(ExplorerIds::Count)));
    open(&mut app, Page::Tests);
    step(&mut app, 600.0);
    assert!(app.harness().exists(ExplorerIds::Count));
    let warnings = craft_ui::debug::take_warnings();
    assert!(!warnings.iter().any(|w| w.contains("duplicate id")), "{warnings:?}");
}
