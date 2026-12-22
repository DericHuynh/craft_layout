//! A test's steps, recorded as it runs (`trace::record`).

use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use craft_ui::trace::{self, Status};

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

fn actions(test: &trace::Test) -> Vec<&str> { test.actions().map(|(s, _)| s.name.as_str()).collect() }

#[test]
fn each_action_is_a_step_with_its_target_and_the_frame_it_left() {
    let ((), test) = trace::record(|| {
        let mut app = counter();
        app.click("#Ids::More").click("#Ids::More").press(Key::Tab).advance(100.0);
    });
    assert_eq!(actions(&test), ["open 300x200", "click:#Ids::More", "click:#Ids::More", "key:Tab", "wait 100ms"]);
    let a: Vec<&trace::Action> = test.actions().map(|(_, a)| a).collect();
    assert!(a[0].target.is_none(), "opening aims at nothing");
    let button = a[1].target.expect("a click aims at its target");
    assert!(button.width > 0.0 && button.height > 0.0);
    assert_eq!(a[1].size, (300.0, 200.0));
    // Each frame is the one after its step: the count changes between them.
    assert_ne!(a[0].frame, a[1].frame);
    assert_ne!(a[1].frame, a[2].frame);
    let mut again = counter();
    again.click("#Ids::More");
    assert_eq!(*a[1].frame, again.paint(), "the frame after one click");
    assert!(test.attachments.is_empty(), "no SVG unless asked");
}

#[test]
fn checks_are_steps_after_the_action_they_follow_and_failures_fail_the_test() {
    let ((), test) = trace::record(|| {
        let mut app = counter();
        trace::check("starts at 0", None);
        app.click("#Ids::More");
        trace::check("counts 1", None);
        trace::check("counts 9", Some("1".into()));
    });
    let names: Vec<&str> = test.steps.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["open 300x200", "starts at 0", "click:#Ids::More", "counts 1", "counts 9"]);
    assert_eq!(test.checks_after(0).count(), 1);
    assert_eq!(test.checks_after(1).map(|c| c.name.as_str()).collect::<Vec<_>>(), ["counts 1", "counts 9"]);
    assert_eq!(test.checks(), 3);
    assert_eq!(test.steps[4].status, Status::Failed);
    assert_eq!(test.status, Status::Failed);
    assert_eq!(test.message.as_deref(), Some("counts 9: found 1"));
}

#[test]
fn a_drag_is_one_step() {
    let ((), test) = trace::record(|| { counter().drag_by("#Ids::More", (20.0, 0.0)); });
    assert_eq!(test.steps.len(), 2);
    assert!(test.steps[1].name.starts_with("drag from"));
}

#[test]
fn nothing_is_recorded_outside_a_recording() {
    counter().click("#Ids::More");
    assert!(!trace::recording());
    let ((), test) = trace::record(|| ());
    assert!(test.steps.is_empty(), "the earlier harness left nothing");
    assert!(test.passed());
}

#[test]
fn a_report_is_ctrf_json_with_steps_failures_and_frames_attached() {
    let ((), test) = trace::record_with(trace::Capture::svg(), || {
        let mut app = counter();
        app.click("#Ids::More");
        trace::check("counts \"9\"", Some("1".into()));
    });
    assert_eq!(test.attachments.len(), 2, "a frame per action");
    assert!(test.attachments[1].body.starts_with("<svg"));
    let (_, passing) = trace::record(|| { counter(); });
    let report = trace::Report::new(vec![
        test.named("counts").in_suite(["trace"]).at("ui/tests/trace.rs", 1),
        passing.named("opens"),
    ]).environment("appName", "counter");
    let json = report.to_json();
    for part in [
        r#"{"reportFormat":"CTRF","specVersion":"0.3.0","timestamp":""#,
        r#""tool":{"name":"craft_ui","version":""#,
        r#""summary":{"tests":2,"passed":1,"failed":1,"skipped":0,"pending":0,"other":0,"start":"#,
        r#"{"name":"counts","status":"failed","duration":"#,
        r#""suite":["trace"],"filePath":"ui/tests/trace.rs","line":1,"message":"counts \"9\": found 1""#,
        r#""assertionFailures":[{"message":"counts \"9\"","actual":"1"}]"#,
        r#"{"name":"click:#Ids::More","status":"passed","extra":{"craft_ui.kind":"action","craft_ui.window":0,"craft_ui.size":[300,200],"craft_ui.target":{"x":"#,
        r#""craft_ui.frame":"attachments/0-1.svg"}}"#,
        r#"{"name":"counts \"9\"","status":"failed","extra":{"craft_ui.kind":"check","craft_ui.found":"1"}}"#,
        r#""attachments":[{"name":"frame after step 0: open 300x200","contentType":"image/svg+xml","path":"attachments/0-0.svg"}"#,
        r#""environment":{"appName":"counter"}}}"#,
    ] {
        assert!(json.contains(part), "{part}\nnot in\n{json}");
    }
    let dir = std::env::temp_dir().join(format!("craft_ui_ctrf_{}", std::process::id()));
    let path = report.write(&dir).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), json);
    assert!(std::fs::read_to_string(dir.join("attachments/0-1.svg")).unwrap().starts_with("<svg"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_run_that_panics_is_failed_with_the_panic_as_its_message() {
    fn test_fn() {
        let mut app = counter();
        app.click("#Ids::More");
        assert_eq!(app.text(Ids::Count), "2", "counts twice");
    }
    let test = trace::run("panics", trace::Capture::default(), test_fn);
    assert_eq!(test.status, Status::Failed);
    assert!(test.message.as_deref().unwrap().contains("counts twice"), "{:?}", test.message);
    assert_eq!(actions(&test), ["open 300x200", "click:#Ids::More"], "steps up to the panic are kept");
}

#[test]
fn windows_are_numbered_in_the_order_they_open() {
    let ((), test) = trace::record(|| {
        let mut a = counter();
        let mut b = counter();
        b.click("#Ids::More");
        a.click("#Ids::More");
    });
    let windows: Vec<usize> = test.actions().map(|(_, a)| a.window).collect();
    assert_eq!(windows, [0, 1, 1, 0]);
}

#[test]
fn a_recorded_frame_draws_inset_and_scaled_where_a_canvas_puts_it() {
    use craft_ui::render::PaintOp;
    use std::rc::Rc;
    let recorded = Rc::new(counter().paint());
    let glyphs = |scene: &craft_ui::render::Scene| scene.iter().filter(|op| matches!(op, PaintOp::Glyphs { .. })).count();
    let inset = Rc::clone(&recorded);
    let app = Harness::rx(400.0, 300.0, move |_| {
        let inset = Rc::clone(&inset);
        row().child(div().w(px(150.0)).h(px(100.0)).paint(move |_, canvas, _| { canvas.scene(Rc::clone(&inset), 10.0, 20.0, 0.5); })).into()
    });
    let scene = app.paint();
    assert_eq!(glyphs(&scene), glyphs(&recorded), "every glyph run of the frame is drawn");
    // The first glyph lands at half its place, moved to the corner.
    let first = |scene: &craft_ui::render::Scene| scene.iter().find_map(|op| match op { PaintOp::Glyphs { start, size, .. } => Some((scene.glyphs.get(*start as usize), *size)), _ => None }).unwrap();
    let ((was, was_size), (now, now_size)) = (first(&recorded), first(&scene));
    assert!((now.x - (10.0 + was.x * 0.5)).abs() < 0.01 && (now.y - (20.0 + was.y * 0.5)).abs() < 0.01, "{was:?} drawn at {now:?}");
    assert_eq!(now_size, was_size * 0.5);
}

/// A recorded frame brings its own clips into the canvas's element: its
/// units are drawn under them, and a clip that changes repaints what it
/// cuts.
#[test]
fn a_recorded_frame_with_clips_repaints_as_a_full_paint_would() {
    use std::rc::Rc;
    let clipped = |width: f32| Rc::new(Harness::rx(300.0, 200.0, move |_| {
        column().p(px(20.0)).child(div().w(px(width)).h(px(30.0)).overflow_hidden().rounded(px(6.0))
            .child(div().w(px(200.0)).text_no_wrap().bg(rgb(0x38bdf8)).child(text(|_| Text::untranslated("Clipped words run long")))))
            .into()
    }).paint());
    let frames = [clipped(80.0), clipped(50.0)];
    assert!(frames[0].iter().any(|op| matches!(op, craft_ui::render::PaintOp::PushClip { .. })), "the frame clips");
    let mut app = craft_ui::web::WebApp::rx(400.0, 300.0, move |cx| {
        let frames = frames.clone();
        let n = cx.input(0usize);
        column()
            .child(Button::new(Text::untranslated("More")).id(Ids::More).on_click(move |cx| cx[n] += 1))
            .child(div().w(px(150.0)).h(px(100.0)).paint(move |cx, canvas, _| { canvas.scene(Rc::clone(&frames[cx[n] % 2]), 10.0, 20.0, 0.5); }))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    app.harness().click(Ids::More);
    app.frame(16.7);
}

#[test]
fn a_handler_runs_a_test_outside_its_window_and_hears_back_inside_it() {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    enum Shell { Run, Steps }
    impl Names<kind::Id> for Shell {}
    let steps = HostCell::new(0usize);
    let shown = steps.clone();
    let mut app = Harness::rx(300.0, 200.0, move |_| {
        column()
            .child(Button::new(Text::untranslated("Run")).id(Shell::Run).on_click(move |_| {
                let back = steps.clone();
                craft_ui::app::outside(
                    || trace::record(|| { counter().click("#Ids::More"); }).1,
                    move |test| back.set(test.steps.len()),
                );
            }))
            .child(text(move |cx| Text::data(shown.get(cx).to_string())).id(Shell::Steps))
            .into()
    });
    app.click("#Shell::Run");
    assert_eq!(app.text(Shell::Steps), "2", "the test's two steps, shown in the app's own window");
    app.click("#Shell::Run");
    assert_eq!(app.text(Shell::Steps), "2");
}

#[test]
fn a_report_is_junit_xml_too_for_tools_that_read_only_that() {
    let (_, failing) = trace::record(|| {
        counter().click("#Ids::More");
        trace::check("count < 1 & \"one\"", Some("1".into()));
    });
    let (_, passing) = trace::record(|| { counter(); });
    let report = trace::Report::new(vec![
        failing.named("counts").in_suite(["trace", "counter"]).at("ui/tests/trace.rs", 7),
        passing.named("opens"),
    ]);
    let xml = report.to_junit();
    for part in [
        r#"<testsuites name="craft_ui" tests="2" failures="1" skipped="0" time=""#,
        r#"<testsuite name="trace::counter" tests="1" failures="1" skipped="0" time=""#,
        r#"<testcase name="counts" classname="trace::counter" time=""#,
        r#" file="ui/tests/trace.rs" line="7">"#,
        r#"<failure message="count &lt; 1 &amp; &quot;one&quot;: found 1">count &lt; 1 &amp; &quot;one&quot;: found 1"#,
        "<system-out>open 300x200\nclick:#Ids::More\n✗ count &lt; 1",
        r#"<testsuite name="craft_ui" tests="1" failures="0""#,
        r#"<testcase name="opens" classname="craft_ui" time=""#,
    ] {
        assert!(xml.contains(part), "{part}\nnot in\n{xml}");
    }
}

/// The report as Chrome trace events, which Perfetto opens: the test a
/// process, each action a timed slice on its window's track with the
/// engine's work, each check a mark on the test's track.
#[test]
fn a_report_opens_in_perfetto_as_trace_events() {
    use craft_ui::json::{self, Value};
    let ((), test) = trace::record(|| {
        // Each click adds a row: the column lays out again.
        let mut app = Harness::rx(300.0, 200.0, |cx| {
            let n = cx.input(1usize);
            column()
                .child(Button::new(Text::untranslated("More")).id(Ids::More).on_click(move |cx| cx[n] += 1))
                .child(for_each(move |cx| (0..cx[n]).collect::<Vec<usize>>()).key(|i: &usize| *i).row(|row| { let i = row.cx[row.item]; label(Text::data(format!("Row {i}"))).into() }))
                .into()
        });
        app.click("#Ids::More");
        trace::check("it counted", None);
    });
    let (_, click) = test.actions().nth(1).unwrap();
    assert!(click.work.layout > 0, "the click laid the column out again: {:?}", click.work);
    assert!(test.steps.windows(2).all(|w| w[0].at_us <= w[1].at_us), "steps are in time order");
    let trace = trace::Report::new(vec![test.named("counts").in_suite(["kit"])]).to_chrome_trace();
    let parsed = json::parse(&trace).expect("valid JSON");
    let Some(Value::Array(events)) = parsed.get("traceEvents") else { panic!("no traceEvents: {trace}") };
    let field = |e: &Value, k: &str| e.get(k).and_then(Value::as_str).map(String::from);
    let slices: Vec<(String, String)> = events.iter().filter(|e| field(e, "ph").as_deref() == Some("X")).map(|e| (field(e, "cat").unwrap(), field(e, "name").unwrap())).collect();
    assert_eq!(slices, [("test".into(), "kit::counts".into()), ("action".into(), "open 300x200".into()), ("action".into(), "click:#Ids::More".into())]);
    let marks: Vec<String> = events.iter().filter(|e| field(e, "ph").as_deref() == Some("i")).filter_map(|e| field(e, "name")).collect();
    assert_eq!(marks, ["it counted"]);
    assert!(events.iter().any(|e| field(e, "ph").as_deref() == Some("M") && e.get("args").and_then(|a| field(a, "name")).as_deref() == Some("window 0")), "the window's track is named");
    assert!(events.iter().any(|e| field(e, "ph").as_deref() == Some("C")), "work is a counter");
}

/// A step aimed by role reads as the role and name, as a person would say it.
#[test]
fn a_role_target_reads_as_its_role_and_name() {
    let ((), test) = trace::record(|| {
        let mut app = counter();
        app.click(craft_ui::a11y::Role::Button.labeled("More"));
    });
    assert_eq!(actions(&test)[1], r#"click:button "More""#);
}

/// While recorded (a gallery runs the test in its page, where a panic
/// stops the page), a target nothing matches is the test's failed check,
/// saying what is there instead, and the test goes on; outside a
/// recording it panics as before.
#[test]
fn a_missed_target_fails_the_recorded_test_instead_of_panicking() {
    let ((), test) = trace::record(|| {
        let mut app = counter();
        app.click("#Ids::Nowhere");
        assert_eq!(app.bounds("No such text"), Bounds::default());
        assert_eq!(app.text("#Ids::Nowhere"), "");
        app.click("#Ids::More");
    });
    assert_eq!(test.status, Status::Failed);
    let failed: Vec<&str> = test.steps.iter().filter(|s| s.status == Status::Failed).map(|s| s.name.as_str()).collect();
    assert_eq!(failed.len(), 3, "{failed:?}");
    assert!(failed[0].starts_with("no element matches") && failed[0].contains("ids"), "{failed:?}");
    assert!(actions(&test).contains(&"click:#Ids::More"), "and it went on");
    let outside = std::panic::catch_unwind(|| { counter().click("#Ids::Nowhere"); });
    assert!(outside.is_err(), "a panic in cargo test");
}

#[test]
fn replay_preserves_rotations_clips_layer_alpha_and_icon_strokes() {
    use craft_ui::components::IconName;
    use craft_ui::render::{PaintOp, Scene};

    let (_, trace) = trace::record(|| Harness::rx(240., 150., |_| {
        column().p(px(20.)).child(
            row().w(px(140.)).h(px(48.)).bg(rgb(0x123456))
                .visual_rotate(90.).overflow_hidden().rounded(px(6.)).opacity(0.5)
                .child(craft_ui::rx::icon(IconName::Star).w(px(24.)).h(px(24.)))
                .child(text(|_| Text::untranslated("Replay")))
        ).into()
    }));
    let original = &trace.actions().next().unwrap().1.frame;
    let inset = original.clone();
    let app = Harness::rx(500., 360., move |_| {
        let inset = inset.clone();
        column().p(px(40.)).child(
            div().id(Ids::Count).w(px(180.)).h(px(160.)).opacity(0.5)
                .paint(move |_, canvas, _| { canvas.scene(inset.clone(), 10., 20., 0.5); })
        ).into()
    });
    let host = app.bounds(Ids::Count);
    let scene = app.paint();
    let inset_point = |(x, y): (f32, f32)| (host.x + 10. + x * 0.5, host.y + 20. + y * 0.5);
    let turn = |scene: &Scene, (x, y): (f32, f32)| scene.iter().find_map(|op| match op {
        PaintOp::PushTransform { matrix: [a, b, c, d, e, f] } => Some((a * x + c * y + e, b * x + d * y + f)),
        _ => None,
    }).expect("the replay keeps the recorded rotation");
    for p in [(20., 20.), (160., 68.)] {
        assert_eq!(turn(&scene, inset_point(p)), inset_point(turn(original, p)));
    }
    let stroke = |scene: &Scene| scene.iter().find_map(|op| match op {
        PaintOp::Icon { stroke_width, bounds, .. } => Some((*stroke_width, bounds.width)),
        _ => None,
    }).expect("the icon survives replay");
    let (width, size) = stroke(original);
    assert_eq!(stroke(&scene), (width, size * 0.5), "stroke units are local to the icon");
    assert!(scene.iter().any(|op| matches!(op, PaintOp::PushClip { radius, .. } if radius[0] == 3.)));
    assert!(scene.iter().any(|op| matches!(op, PaintOp::PushLayer { opacity } if *opacity == 0.5)));
    let alpha = |scene: &Scene| scene.iter().filter_map(|op| match op {
        PaintOp::Quad { opacity, .. } | PaintOp::Icon { opacity, .. } | PaintOp::Glyphs { opacity, .. } => Some(*opacity),
        _ => None,
    }).collect::<Vec<_>>();
    let old = alpha(original);
    assert!(old.len() >= 3, "record a quad, icon and glyphs");
    assert_eq!(alpha(&app.paint_of(Ids::Count)), old.iter().map(|a| a * 0.5).collect::<Vec<_>>());
}

#[test]
fn changing_a_replayed_rotation_damages_the_turned_extent() {
    use std::rc::Rc;
    let capture = |degrees| Rc::new(Harness::rx(220., 200., move |_| {
        column().p(px(40.)).child(
            row().w(px(120.)).h(px(30.)).visual_rotate(degrees).overflow_hidden().bg(rgb(0xeeeeee))
                .child(text(|_| Text::untranslated("Turned ink")))
        ).into()
    }).paint());
    let frames = [capture(90.), capture(180.)];
    let mut app = craft_ui::web::WebApp::rx(480., 320., move |cx| {
        let frames = frames.clone();
        let n = cx.input(0usize);
        column().p(px(20.))
            .child(Button::new(Text::untranslated("Rotate")).id(Ids::More).on_click(move |cx| cx[n] += 1))
            .child(div().w(px(260.)).h(px(220.)).paint(move |cx, canvas, _| {
                canvas.scene(frames[cx[n] % 2].clone(), 15., 35., 0.75);
            })).into()
    });
    app.check_frames();
    app.frame(0.);
    for i in 1..=3 {
        app.harness().click(Ids::More);
        app.frame(i as f64 * 17.);
    }
}
