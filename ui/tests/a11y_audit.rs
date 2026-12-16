//! The accessibility audit (`craft_ui::a11y::audit`): what it finds in a
//! frame, and its SARIF 2.1.0 log (checked by `a11y_sarif.mjs` when node is
//! there).

use craft_ui::a11y::audit::{self, Finding, Rule};
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Mute,
    Card,
    Below,
    Above,
}

impl Names<kind::Id> for Ids {}

#[test]
fn the_audit_finds_unnamed_controls_focus_without_a_role_and_low_contrast() {
    let mut web = WebApp::rx(400.0, 300.0, |_| {
        column()
            .bg(rgb(0xffffff))
            // A button with an icon's glyph and no name.
            .child(rx::button().id(Ids::Mute).size_8())
            // A card that takes focus but is no control.
            .child(column().id(Ids::Card).focusable().w_16().h_8())
            // Pale gray on white: 1.5:1.
            .child(column().text_color(rgb(0xcccccc)).child(Text::untranslated("Faint")))
            .child(column().text_color(rgb(0x111111)).child(Text::untranslated("Clear")))
            .into()
    });
    web.frame(0.0);
    let found = web.harness().audit();
    let rules: Vec<Rule> = found.iter().map(|f| f.rule).collect();
    assert_eq!(rules, [Rule::ButtonName, Rule::FocusRole, Rule::ColorContrast], "{found:#?}");
    assert_eq!(found[0].key.as_deref(), Some("Ids::Mute"));
    assert!(found[0].bounds.is_some_and(|b| b.width == 32.0));
    assert!(found[2].message.starts_with("\"Faint\" is #cccccc on #ffffff"), "{}", found[2].message);
    assert_eq!(found[0].clone().at("Home").to_string(), "Home: a button has no name [button-name]");

    let sarif = audit::to_sarif(&found.into_iter().map(|f| f.at("Home")).collect::<Vec<_>>(), "ui/tests/a11y_audit.rs");
    assert!(sarif.starts_with("{\"$schema\":\"https://json.schemastore.org/sarif-2.1.0.json\",\"version\":\"2.1.0\""));
    assert!(sarif.contains("\"ruleId\":\"button-name\",\"ruleIndex\":0"));
    assert!(sarif.contains("\"fullyQualifiedName\":\"Home/Ids::Mute\""));
    assert!(sarif.contains("\"tags\":[\"accessibility\",\"wcag2aa\",\"wcag143\"]"));
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("a11y-audit.sarif");
    std::fs::write(&path, &sarif).unwrap();
    // The log is JSON that code scanning reads: node parses it and checks
    // what GitHub requires of each result.
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/a11y_sarif.mjs");
    match std::process::Command::new("node").arg(&script).arg(&path).output() {
        Ok(out) => assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        Err(_) => eprintln!("node is not installed: the SARIF log is not checked"),
    }
}

#[test]
fn tab_stops_out_of_reading_order_are_found() {
    // A reversed column: the lower button comes first in the tree, so Tab
    // goes up the column.
    let mut web = WebApp::rx(400.0, 300.0, |_| {
        column()
            .child(column().flex_col_reverse()
                .child(rx::button().id(Ids::Below).w_16().h_8().child(Text::untranslated("Below")))
                .child(rx::button().id(Ids::Above).w_16().h_8().child(Text::untranslated("Above"))))
            .into()
    });
    web.frame(0.0);
    let found: Vec<Finding> = web.harness().audit();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].rule, Rule::FocusOrder);
    assert_eq!(found[0].key.as_deref(), Some("Ids::Above"));
    assert!(found[0].message.starts_with("Tab goes from button \"Below\""), "{}", found[0].message);
}
