//! craft_ui's component tests as the gallery runs them (`tests`): copied
//! from their files, every one of them is there and holds in the copy, with
//! its steps recorded.

use craft_ui_gallery::tests;

#[test]
fn every_component_test_is_copied_and_holds_in_the_gallery() {
    let all = tests::all();
    assert!(all.len() >= 240, "{} tests copied", all.len());
    let report = craft_ui::trace::Report::new(all.iter().map(|t| t.run()).collect());
    // A CTRF report of the run, for CI tools (`ctrf-io/github-test-reporter`),
    // and as JUnit XML beside it, when asked for: `CTRF_DIR=target/ctrf cargo test --test component_tests`.
    if let Ok(dir) = std::env::var("CTRF_DIR") {
        let path = report.write(&dir).expect("write the CTRF report");
        std::fs::write(path.with_file_name("junit.xml"), report.to_junit()).expect("write the JUnit report");
        // And as trace events, to open in Perfetto (ui.perfetto.dev).
        std::fs::write(path.with_file_name("trace.json"), report.to_chrome_trace()).expect("write the trace events");
    }
    let mut failed = Vec::new();
    for test in &report.tests {
        assert!(!test.steps.is_empty(), "{} recorded no steps", test.name);
        if !test.passed() {
            failed.push(format!("{} ({}:{}): {}", test.name, test.file_path.as_deref().unwrap_or("?"), test.line.unwrap_or(0), test.message.as_deref().unwrap_or("?")));
        }
    }
    assert!(failed.is_empty(), "{} tests failed:\n{}", failed.len(), failed.join("\n"));
}

#[test]
fn tests_are_named_by_their_path() {
    let switch: Vec<_> = tests::named(&["kit::switch::*"]).map(|t| t.name).collect();
    assert!(switch.contains(&"canonical_pointer_activation_fires_once_and_focuses"), "{switch:?}");
    assert!(tests::named(&["rx_components::*switch*"]).count() >= 1);
    let test = tests::all().iter().find(|t| t.name == "canonical_pointer_activation_fires_once_and_focuses").unwrap();
    assert!(test.source.starts_with("fn canonical_pointer_activation_fires_once_and_focuses()"), "{}", test.source);
    assert!(test.source.ends_with('}'));
}

