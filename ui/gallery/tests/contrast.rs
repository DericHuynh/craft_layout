//! Phase J's gate: every text on every page meets WCAG 2 AA contrast (4.5,
//! or 3 for large text) in both the light and the dark theme.

use craft_ui::web::WebApp;
use craft_ui_gallery::app as gallery;

fn failures(dark: bool) -> Vec<String> {
    let mut app = WebApp::rx(1280.0, 1100.0, gallery);
    app.frame(0.0);
    // The gallery opens dark.
    if !dark {
        app.harness().click("#Ids::Theme");
    }
    let mut now = 0.0;
    let mut out = Vec::new();
    for page in craft_ui_gallery::Page::ALL {
        app.harness().click(page);
        app.harness().advance(600.0);
        now += 600.0;
        app.frame(now);
        for c in app.harness().text_contrasts() {
            if !c.meets_aa() {
                out.push(format!("{} {page:?}: {:?} is {} on {} ({:.2}{})", if dark { "dark" } else { "light" }, c.text, c.color.hex(), c.background.hex(), c.ratio, if c.large { ", large" } else { "" }));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

#[test]
fn every_text_meets_wcag_aa_in_both_themes() {
    let mut problems = failures(false);
    problems.extend(failures(true));
    assert!(problems.is_empty(), "{} texts below WCAG AA:\n{}", problems.len(), problems.join("\n"));
}
