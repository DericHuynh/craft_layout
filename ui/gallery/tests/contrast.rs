//! Phase J's gate: every text on every page meets WCAG 2 AA contrast (4.5,
//! or 3 for large text) in both the light and the dark theme. The check is
//! craft_ui's audit (`craft_ui::a11y::audit::contrast`); the findings are
//! also written as SARIF (`target/tmp/contrast.sarif`).

use craft_ui::a11y::audit::{self, Finding};
use craft_ui::web::WebApp;
use craft_ui_gallery::app as gallery;

fn failures(dark: bool) -> Vec<Finding> {
    let mut app = WebApp::rx(1280.0, 1100.0, gallery);
    app.frame(0.0);
    // The gallery opens dark.
    if !dark {
        app.harness().click("#Ids::Theme");
    }
    let mut now = 0.0;
    let mut out: Vec<Finding> = Vec::new();
    for page in craft_ui_gallery::Page::ALL {
        app.harness().click(page);
        app.harness().advance(600.0);
        now += 600.0;
        app.frame(now);
        let at = format!("{}/{page:?}", if dark { "dark" } else { "light" });
        for f in audit::contrast(&app.harness().text_contrasts()) {
            // A text shared by every page (the navigation) is reported once.
            if !out.iter().any(|o| o.message == f.message) {
                out.push(f.at(at.clone()));
            }
        }
    }
    out
}

#[test]
fn every_text_meets_wcag_aa_in_both_themes() {
    let mut problems = failures(false);
    problems.extend(failures(true));
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("contrast.sarif");
    std::fs::write(&path, audit::to_sarif(&problems, "ui/gallery/src/app.rs")).expect("write SARIF");
    let lines: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(problems.is_empty(), "{} texts below WCAG AA:\n{}", problems.len(), lines.join("\n"));
}
