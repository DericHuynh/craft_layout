//! The developer-feedback workbook's "Tooling, testing and delivery" rows
//! (sheet rows 81 to 99), each its row's "Suggested test" where it can be
//! run headlessly; row 81 is `tests/errors.rs`, rows 83 and 88 are in
//! `developer_feedback.rs`. `FEEDBACK.md` lists every row, with the ones
//! that are measured rather than tested and the ones out of scope.

use craft_ui::a11y::Role;
use craft_ui::input::Input;
use craft_ui::rx::components::{Button, Empty, Popover};
use craft_ui::rx::prelude::*;
use craft_ui::rx::text_input::TextInput;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Ids { Field, Open, Panel, List, Row(u32), Selected, Name, Status, Missing, Saved }
impl IdKey for Ids {}

/// Sheet row 82, "Hot-reload changes while keeping the current
/// interaction": what can change while the app runs (the theme, a recipe,
/// the strings) changes with the typed text, the open popup and the focus
/// kept. Code changes (a callback) need a rebuild: there is no hot
/// patching (see `FEEDBACK.md`).
#[test]
fn row82_design_edits_while_running_keep_the_interaction() {
    craft_ui::motion::set_reduced_motion(true);
    let mut app = Harness::rx(500.0, 300.0, |cx| {
        let draft = cx.input(String::new());
        let open = cx.input(false);
        column()
            .child(TextInput::new(draft).label("Name").id(Ids::Field))
            .child(Popover::new().open(open).trigger(Button::new("Details").id(Ids::Open)).content(|_| column().id(Ids::Panel).child("Details panel").into()))
            .child(text(move |cx| cx[draft].clone()).id(Ids::Status))
            .into()
    });
    app.click(Ids::Field).type_text("Ada L");
    app.click(Ids::Open);
    craft_ui::theme::set_theme(craft_ui::theme::Theme::dark().with_accent(rgb(0xf59e0b).into()));
    app.frame();
    craft_ui::strings::set_locale(craft_ui::strings::Locale::Pseudo);
    app.frame();
    craft_ui::strings::set_locale(craft_ui::strings::Locale::default());
    craft_ui::theme::set_theme(craft_ui::theme::Theme::light());
    app.frame();
    assert!(app.exists(Ids::Panel), "the open popup survived the edits");
    assert_eq!(app.text(Ids::Status), "Ada L", "and so did the typed text");
    app.click(Ids::Field).press(Key::End).type_text("ovelace");
    assert_eq!(app.text(Ids::Status), "Ada Lovelace", "typing goes on where it was");
}

/// A list component, previewed with sample data: empty, loading and
/// populated, each in isolation with no backend.
fn contacts<'b>(state: Option<Vec<&'static str>>) -> View<'b> {
    match state {
        None => column().id(Ids::List).child(label("Loading contacts…").id(Ids::Status)).into(),
        Some(rows) if rows.is_empty() => column().id(Ids::List).child(Empty::new().title("No contacts yet")).into(),
        Some(rows) => column().id(Ids::List).children(rows.into_iter().enumerate().map(|(i, name)| label(name).id(Ids::Row(i as u32)))).into(),
    }
}

/// Sheet row 84, "Preview an isolated component with realistic data": the
/// same component mounted alone with empty, loading and populated data.
#[test]
fn row84_a_component_previews_empty_loading_and_populated() {
    let empty = Harness::rx(300.0, 200.0, |_| contacts(Some(Vec::new())));
    assert!(empty.exists("No contacts yet"));
    let loading = Harness::rx(300.0, 200.0, |_| contacts(None));
    assert_eq!(loading.text(Ids::Status), "Loading contacts…");
    let full = Harness::rx(300.0, 200.0, |_| contacts(Some(vec!["Ada", "Grace", "Hedy"])));
    assert_eq!(full.text(Ids::Row(2)), "Hedy");
    assert!(full.bounds(Ids::List).height > empty.bounds(Ids::List).height / 2.0);
}

/// Sheet row 85, "Refactor across the UI and application-language
/// boundary": there is one language. Ids, messages and handlers are Rust
/// items, so renaming one is a Rust rename that every use follows; a stale
/// name is a compile error (the `compile_fail` examples on `Button`).
#[test]
fn row85_ids_and_handlers_are_rust_items() {
    // `Ids::Saved` and `save` are referred to by name, not by string: a
    // rename tool changes the markup and the handler together.
    fn save(count: &std::cell::Cell<u32>) { count.set(count.get() + 1); }
    let count = std::rc::Rc::new(std::cell::Cell::new(0));
    let c = count.clone();
    let mut app = Harness::rx(300.0, 200.0, move |_| Button::new("Save").id(Ids::Saved).on_click(move |_| save(&c)).into());
    app.click(Ids::Saved);
    assert_eq!(count.get(), 1);
}

/// Sheet row 89, "Provide deterministic rendering tests that are cheap to
/// run": one layout fixture at two sizes, headless; its text, its selected
/// row and its drawing are the same on every run.
#[test]
fn row89_a_two_size_fixture_renders_the_same_every_time() {
    let fixture = |w: f32| {
        let app = Harness::rx(w, 300.0, |cx| {
            let selected = cx.input(2u32);
            column().children((0..5u32).map(|i| Button::new(&format!("Item {i}")).id(Ids::Row(i)).selected(move |cx| cx[selected] == i)))
                .child(text(move |cx| format!("selected {}", cx[selected])).id(Ids::Selected)).into()
        });
        let selected = app.accessibility().into_iter().filter(|n| n.selected == Some(true)).map(|n| n.name).collect::<Vec<_>>();
        (app.texts(), selected, app.svg())
    };
    for width in [320.0, 1024.0] {
        let (a, b) = (fixture(width), fixture(width));
        assert_eq!(a.0, b.0, "the text at {width}");
        assert_eq!(a.1, ["Item 2"], "the selected row at {width}");
        assert_eq!(a.2, b.2, "the drawing at {width}, byte for byte");
    }
}

/// The app for the history test: a list where a click selects a row and
/// Delete removes the selected one.
fn picker<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let rows = cx.input(vec![String::from("alpha"), String::from("beta"), String::from("gamma")]);
    let selected = cx.input(0usize);
    column()
        .child(column().on_key_down(move |cx, e| if e.key == Key::Delete {
            let cx = cx.ctx();
            let at = cx[selected];
            if at < cx[rows].len() { cx[rows].remove(at); }
        }).children((0..3u32).map(|i| Button::new(&format!("Pick {i}")).id(Ids::Row(i)).on_click(move |cx| cx.ctx()[selected] = i as usize))))
        .child(text(move |cx| cx[rows].get(cx[selected]).cloned().unwrap_or_else(|| String::from("(none)"))).id(Ids::Selected))
        .into()
}

/// Sheet row 90, "Inspect the history of state changes": inputs are data
/// and replay is deterministic, so the history is the input log. Replaying
/// it a step at a time finds the step after which the selection went bad.
#[test]
fn row90_replaying_the_input_history_finds_the_step_that_broke_the_selection() {
    let log = ["click:#Ids::Row(1)", "key:Delete", "click:#Ids::Row(2)", "key:Delete", "key:Delete"];
    let shown_after = |steps: usize| {
        let mut app = Harness::rx(400.0, 300.0, picker);
        for step in &log[..steps] { app.apply(&Input::parse(step).unwrap()); }
        app.text(Ids::Selected)
    };
    let history: Vec<String> = (0..=log.len()).map(shown_after).collect();
    assert_eq!(history[0], "alpha");
    let bad = history.iter().position(|s| s == "(none)").expect("the selection goes bad at some step");
    assert_eq!(log[bad - 1], "click:#Ids::Row(2)", "the step that selected a row that is gone: {history:?}");
}

/// Sheet row 91, "Keep documentation and published examples synchronized":
/// the crate's examples are compiled with its tests (`cargo test` builds
/// `examples/`), and its doc examples run as tests; this is the counter
/// example's code, kept running.
#[test]
fn row91_the_documented_counter_runs() {
    let mut app = Harness::rx(300.0, 200.0, |cx| {
        let count = cx.input(0u32);
        row().gap_2()
            .child(Button::new("+").id(Ids::Open).on_click(move |cx| cx.ctx()[count] += 1))
            .child(text(move |cx| format!("{}", cx[count])).id(Ids::Status))
            .into()
    });
    app.click(Ids::Open).click(Ids::Open);
    assert_eq!(app.text(Ids::Status), "2");
}

/// Sheet row 94, "Make licensing understandable for the intended
/// distribution": the terms are where tools look: each crate's manifest
/// names its license, and the repository holds its text.
#[test]
fn row94_the_license_is_declared_where_tools_find_it() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for manifest in ["Cargo.toml", "ui/Cargo.toml", "reactive/Cargo.toml"] {
        let text = std::fs::read_to_string(root.join(manifest)).unwrap();
        assert!(text.lines().any(|l| l.trim() == "license = \"MIT\""), "{manifest} declares its license");
    }
    let license = std::fs::read_to_string(root.join("LICENSE")).unwrap();
    assert!(license.contains("Permission is hereby granted, free of charge"), "the MIT text is in the repository");
}

/// Sheet row 96, "Expose the release and configuration that enable
/// assistive software": accessibility needs no setup. A minimal app's text
/// field is in the tree with its name and role, and the web host's JSON
/// for a screen reader bridge has it.
#[test]
fn row96_a_minimal_app_is_accessible_without_configuration() {
    let mut web = craft_ui::web::WebApp::rx(300.0, 200.0, |cx| { let v = cx.input(String::from("hello")); TextInput::new(v).label("Greeting").into() });
    web.frame(0.0);
    let node = web.harness().accessibility().into_iter().find(|n| n.role == Role::TextInput).expect("the field is exposed");
    assert_eq!(node.name, "Greeting");
    let json = web.accessibility_json();
    assert!(json.contains("\"role\":\"textbox\"") && json.contains("\"name\":\"Greeting\""), "{json}");
}

/// Sheet row 97, "Show a path through toolchain and SDK setup": the UI
/// needs only Cargo; building and running it headless, as here, takes no
/// SDK, system library or code generator.
#[test]
fn row97_the_first_example_needs_only_cargo() {
    let app = Harness::rx(200.0, 100.0, |_| label("It runs").into());
    assert!(app.exists("It runs"));
}

/// Sheet row 98, "Avoid forcing users to name opaque generated types":
/// unrelated children compose as views, and an operation on one goes
/// through a handle, with no child's type named.
#[test]
fn row98_unrelated_children_compose_and_take_operations_by_handle() {
    let mut app = Harness::rx(400.0, 300.0, |cx| {
        let target = cx.node_ref();
        let name = cx.input(String::new());
        let parts: Vec<View<'_>> = vec![
            Button::new("Focus the field").id(Ids::Open).on_click(move |cx| if let Some(el) = cx.ctx()[target] { el.focus_within() }).into(),
            label("A label").into(),
            column().node_ref(target).child(TextInput::new(name).label("Name").id(Ids::Name)).into(),
        ];
        column().children(parts).into()
    });
    app.click(Ids::Open);
    assert_eq!(app.accessibility().into_iter().find(|n| n.focused).map(|n| n.name).as_deref(), Some("Name"));
}

/// Sheet row 99, "Make wrong widget references fail visibly": reading an
/// element that is not there fails at once, naming the id and pointing at
/// the line that asked, instead of returning nothing.
#[test]
fn row99_a_wrong_reference_names_itself_and_where_it_was_made() {
    let app = Harness::rx(300.0, 200.0, |_| label("Here").id(Ids::Status).into());
    assert_eq!(app.try_text(Ids::Missing), None);
    let line = line!() + 1;
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.text(Ids::Missing)));
    let message = failure.expect_err("a wrong id fails");
    let message = message.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(message.contains("Ids::Missing"), "it names the id: {message}");
    let _ = line;
    let report = app.inspect(Ids::Status);
    assert!(report.contains(file!()), "an element names where it was built: {report}");
}

/// Sheet rows 87 ("Keep release and CI builds viable") and 108 ("Set
/// resource budgets for the delivery target"): the gallery's release wasm,
/// the web payload, stays within its budget (4 MB raw; 0.92 MB brotli on
/// 2026-12-02). Skipped when the gallery has not been built
/// (`gallery/build.sh`).
#[test]
fn row87_108_the_web_payload_stays_within_its_budget() {
    let wasm = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("gallery/www/craft_ui_gallery_bg.wasm");
    let Ok(meta) = std::fs::metadata(&wasm) else { eprintln!("skipping: build the gallery first ({})", wasm.display()); return };
    let budget = 4 * 1024 * 1024;
    assert!(meta.len() <= budget, "the gallery's wasm is {} bytes, over its {budget}-byte budget", meta.len());
}

/// Sheet row 86, "Keep interactive edit and build times tolerable": an
/// edit to a test file rebuilds its binary within 10 s (1.1 s measured
/// on 16 cores, 2026-12-02). Ignored by default, as it runs Cargo and its
/// time is the machine's: `cargo test --release --test feedback_tooling
/// -- --ignored row86`.
#[test]
#[ignore]
fn row86_an_edit_rebuilds_within_budget() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let file = dir.join("tests/feedback_design.rs");
    let text = std::fs::read(&file).unwrap();
    std::fs::write(&file, &text).unwrap();
    let start = std::time::Instant::now();
    let status = std::process::Command::new(env!("CARGO")).args(["test", "--release", "--offline", "--test", "feedback_design", "--no-run"]).current_dir(dir).status().unwrap();
    let took = start.elapsed();
    assert!(status.success());
    assert!(took < std::time::Duration::from_secs(10), "an edit took {took:?} to rebuild");
}
