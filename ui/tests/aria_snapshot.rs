//! ARIA snapshots (`craft_ui::a11y::aria`): the tree as Playwright's
//! `ariaSnapshot()` YAML, and templates matched as `toMatchAriaSnapshot`
//! matches them. `gallery/aria_check.mjs` compares the YAML with
//! Playwright's own, of the web mirror, on every gallery page.

use craft_ui::a11y::Role;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::Link;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    Mentions,
}

impl Names<kind::Id> for Ids {}

fn app() -> WebApp {
    let mut web = WebApp::rx(400.0, 400.0, |cx| {
        let count = cx.input(0);
        let on = cx.input(true);
        column()
            .child(column().role(Role::Heading(1)).child(Text::untranslated("Settings")))
            .child(column().child(Text::untranslated("Plain")).child(Text::untranslated("words  here")))
            .child(rx::button().w_16().h_8().on(Click, move |cx, _| cx[count] += 1).child(Text::untranslated("Save")))
            .child(column().id(Ids::Mentions).role(Role::Checkbox).focusable().size_4().checked(move |cx| cx[on]).aria_label(Text::untranslated("Mentions"))
                .on(Click, move |cx, _| cx[on] = !cx[on]))
            .child(Link::new(Text::untranslated("Docs")).href(craft_ui::url::Url::from_static("https://example.com")))
            .child(text(move |cx| Text::data(format!("saved {}", cx[count]))))
            // A list item is named by its text.
            .child(column().role(Role::List)
                .child(column().role(Role::ListItem).child(Text::untranslated("One")))
                .child(column().role(Role::ListItem).child(Text::untranslated("Off"))))
            .into()
    });
    web.frame(0.0);
    web
}

#[test]
fn the_snapshot_reads_as_playwrights() {
    let mut web = app();
    assert_eq!(
        web.harness().aria_snapshot(),
        [
            "- heading \"Settings\" [level=1]",
            "- text: Plain words here",
            "- button \"Save\"",
            "- checkbox \"Mentions\" [checked]",
            "- link \"Docs\":",
            "  - /url: https://example.com",
            "- text: saved 0",
            "- list:",
            "  - listitem \"One\"",
            "  - listitem \"Off\"",
        ]
        .join("\n")
    );
}

#[test]
fn templates_match_in_order_and_in_part() {
    let mut web = app();
    let h = web.harness();
    h.assert_aria_snapshot("- heading \"Settings\"\n- checkbox [checked]\n- text: saved 0");
    h.assert_aria_snapshot("- list:\n  - listitem \"Off\"");
    // A list found anywhere in the tree.
    h.assert_aria_snapshot("- listitem \"One\"");
    h.click("Save");
    h.click("#Ids::Mentions");
    h.assert_aria_snapshot("- checkbox \"Mentions\" [checked=false]\n- text: saved 1");
    let tree = h.accessibility();
    let wrong = |t: &str| craft_ui::a11y::aria::matches(&tree, t).expect_err(t);
    // Out of order, a state it is not in, a name it does not have, a
    // list that holds more than these.
    wrong("- text: saved 1\n- heading \"Settings\"");
    wrong("- checkbox [checked]");
    wrong("- button \"Cancel\"");
    assert!(wrong("- list:\n  - /children: equal\n  - listitem \"One\"").contains("- listitem \"One\""), "the snapshot is in the message");
    assert!(wrong("- button /Sa.e/").contains("regular expression"));
}
