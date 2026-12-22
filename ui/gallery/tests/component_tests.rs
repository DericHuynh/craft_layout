//! craft_ui's component tests as the gallery runs them (`tests`): copied
//! from their files, every one of them is there and holds in the copy, with
//! its steps recorded.

use craft_ui_gallery::tests;

#[test]
fn every_component_test_is_copied_and_holds_in_the_gallery() {
    let all = tests::all();
    assert!(all.len() >= 240, "{} tests copied", all.len());
    let execute = |source: &tests::Test, failed: &mut Vec<String>| {
        let run = source.run();
        assert!(!run.steps.is_empty(), "{} recorded no steps", source.path());
        if !run.passed() {
            failed.push(format!(
                "{} ({}:{}): {}",
                source.path(),
                source.file,
                source.line,
                run.message.as_deref().unwrap_or("?")
            ));
        } else if source.is_case() {
            // A story should always open a painted stage. Imported tests
            // can also check pure values, which the viewer labels separately.
            assert!(
                run.actions().any(|(_, action)| {
                    action.size.0 > 0. && action.size.1 > 0. && !action.frame.ops.is_empty()
                }),
                "{} recorded no visible example",
                source.path()
            );
        }
        run
    };

    let mut failed = Vec::new();
    // A CTRF report of the run, for CI tools (`ctrf-io/github-test-reporter`),
    // and as JUnit XML beside it, when asked for: `CTRF_DIR=target/ctrf cargo test --test component_tests`.
    if let Ok(dir) = std::env::var("CTRF_DIR") {
        let report = craft_ui::trace::Report::new(
            all.iter().map(|test| execute(test, &mut failed)).collect(),
        );
        let path = report.write(&dir).expect("write the CTRF report");
        std::fs::write(path.with_file_name("junit.xml"), report.to_junit())
            .expect("write the JUnit report");
        // And as trace events, to open in Perfetto (ui.perfetto.dev).
        std::fs::write(path.with_file_name("trace.json"), report.to_chrome_trace())
            .expect("write the trace events");
    } else {
        // Each recording owns an entire scene per step. Without a report,
        // run independent windows on their own threads and release each
        // recording immediately. Only the failure messages cross threads.
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
        let jobs: Vec<_> = (0..workers)
            .map(|i| {
                std::thread::spawn(move || {
                    let mut errors = Vec::new();
                    for test in all.iter().skip(i).step_by(workers) {
                        execute(test, &mut errors);
                    }
                    errors
                })
            })
            .collect();
        for job in jobs {
            failed.extend(job.join().expect("component test worker"));
        }
    }
    assert!(
        failed.is_empty(),
        "{} tests failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

#[test]
fn tests_are_named_by_their_path() {
    let switch: Vec<_> = tests::named(&["kit::switch::*"]).map(|t| t.name).collect();
    assert!(
        switch.contains(&"canonical_pointer_activation_fires_once_and_focuses"),
        "{switch:?}"
    );
    assert!(tests::named(&["rx_components::*switch*"]).count() >= 1);
    let test = tests::all()
        .iter()
        .find(|t| t.name == "canonical_pointer_activation_fires_once_and_focuses")
        .unwrap();
    assert!(
        test.source
            .starts_with("fn canonical_pointer_activation_fires_once_and_focuses()"),
        "{}",
        test.source
    );
    assert!(test.source.ends_with('}'));
}

/// Catch missing or duplicated cases even when the rest of the catalogue
/// still passes. Read the original Rust modules, independently of build.rs.
#[test]
fn the_recordings_cover_the_rust_sources() {
    use std::collections::{BTreeMap, BTreeSet};
    let mut paths = BTreeSet::new();
    let mut listed = BTreeMap::new();
    for test in tests::all() {
        assert!(paths.insert(test.path()), "duplicate {}", test.path());
        let lines = listed.entry(test.file).or_insert_with(BTreeSet::new);
        assert!(
            lines.insert((test.line, test.name)),
            "duplicate {}:{}",
            test.file,
            test.line
        );
    }
    for file in std::fs::read_dir("tests/cases").unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") && path.file_stem().unwrap() != "main" {
            let suite = format!("cases/{}", path.file_stem().unwrap().to_str().unwrap());
            assert!(
                listed.contains_key(suite.as_str()),
                "missing story suite {suite}"
            );
        }
    }
    for (file, recordings) in listed {
        let root = if file.starts_with("cases/") {
            "tests"
        } else {
            "../tests"
        };
        let source = std::fs::read_to_string(format!("{root}/{file}.rs")).unwrap();
        let mut marked = false;
        for (line, code) in source.lines().enumerate() {
            let code = code.trim();
            if code == "#[test]" {
                marked = true;
            }
            if code.starts_with("#[ignore") || code.starts_with("#[should_panic") {
                marked = false;
            }
            if marked && let Some(name) = code.strip_prefix("fn ").and_then(|f| f.split_once('(')) {
                assert!(
                    recordings.contains(&(line + 1, name.0)),
                    "missing {file}::{}",
                    name.0
                );
                marked = false;
            }
        }
    }
}
