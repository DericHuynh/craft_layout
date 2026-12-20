//! The accessibility gate, on every page: each control has a role and a
//! name, and Tab goes through the controls in reading order (top to
//! bottom, left to right, a column at a time). Contrast has its own gate
//! (`contrast.rs`). The checks are craft_ui's audit (`craft_ui::a11y::audit`);
//! the findings are also written as SARIF (`target/tmp/accessibility.sarif`).

use craft_ui::a11y::audit::{self, Finding, Rule};
use craft_ui::prelude::Key;
use craft_ui::web::WebApp;
use craft_ui_gallery::app as gallery;

fn problems() -> Vec<Finding> {
    let mut app = WebApp::rx(1280.0, 1100.0, gallery);
    app.frame(0.0);
    let mut now = 0.0;
    let mut out = Vec::new();
    for page in craft_ui_gallery::Page::ALL {
        app.harness().click(page);
        app.harness().advance(600.0);
        now += 600.0;
        app.frame(now);
        let nodes = app.harness().accessibility();
        let at = format!("{page:?}");
        out.extend(audit::tree(&nodes).into_iter().map(|f| f.at(at.clone())));
        let expected: Vec<u64> = nodes.iter().filter(|n| audit::tab_stop(n)).map(|n| n.id).collect();
        // Tab from where the page's click left focus (its button in the
        // navigation) round to it again: every stop, in that order.
        let Some(start) = nodes.iter().find(|n| n.focused).and_then(|n| expected.iter().position(|&id| id == n.id)) else {
            out.push(Finding::new(Rule::FocusOrder, "its navigation button is not focused after a click").at(at));
            continue;
        };
        let mut seen = Vec::new();
        for _ in 0..expected.len() {
            app.harness().press(Key::Tab);
            match app.harness().accessibility().into_iter().find(|n| n.focused) {
                Some(node) => seen.push(node.id),
                None => { seen.push(u64::MAX); break }
            }
        }
        let rotated: Vec<u64> = expected[start + 1..].iter().chain(&expected[..=start]).copied().collect();
        if let Some(i) = seen.iter().zip(&rotated).position(|(a, b)| a != b) {
            let name = |id: u64| nodes.iter().find(|n| n.id == id).map_or_else(|| String::from("nothing"), audit::describe);
            out.push(Finding::new(Rule::FocusOrder, format!("Tab reaches {} where reading order has {}", name(seen[i]), name(rotated[i]))).at(at));
        }
    }
    out
}

#[test]
fn every_control_has_a_role_and_a_name_and_tab_follows_reading_order() {
    let problems = problems();
    write_sarif("accessibility.sarif", &problems);
    let lines: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(problems.is_empty(), "{} accessibility problems:\n{}", problems.len(), lines.join("\n"));
}

/// The findings as SARIF beside the test's build (`target/tmp`), for code
/// scanning to read.
fn write_sarif(name: &str, findings: &[Finding]) {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, audit::to_sarif(findings, "ui/gallery/src/app.rs")).expect("write SARIF");
}
