//! Phase J's gate: every text on every page meets WCAG 2 AA contrast (4.5,
//! or 3 for large text) in both themes, on phone and desktop layouts.
//! Findings from the contrast audit are also written to
//! `target/tmp/contrast.sarif`.

use craft_ui::a11y::audit::{self, Finding};
use craft_ui::web::WebApp;
use craft_ui_gallery::app as gallery;

fn failures(width: f32, theme_toggle: &str, dark: bool) -> Vec<Finding> {
    let mut app = WebApp::rx(width, 1100.0, gallery);
    app.frame(0.0);
    // The gallery opens dark.
    if !dark {
        app.harness().click(theme_toggle);
    }
    let mut now = 0.0;
    let mut out: Vec<Finding> = Vec::new();
    for page in craft_ui_gallery::Page::ALL {
        app.harness().click(page);
        app.harness().advance(600.0);
        now += 600.0;
        app.frame(now);
        let at = format!("{width}px/{}/{page:?}", if dark { "dark" } else { "light" });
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
    let mut problems = Vec::new();
    for (width, toggle) in [(390.0, "#Ids::BarTheme"), (1280.0, "#Ids::Theme")] {
        for dark in [false, true] {
            problems.extend(failures(width, toggle, dark));
        }
    }
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("contrast.sarif");
    std::fs::write(&path, audit::to_sarif(&problems, "ui/gallery/src/app.rs")).expect("write SARIF");
    let lines: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(problems.is_empty(), "{} texts below WCAG AA:\n{}", problems.len(), lines.join("\n"));
}
