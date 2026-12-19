use craft_ui::a11y::Role;
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::{Button, LiveAnnouncer, LivePriority}};

#[test]
fn a_live_log_clears_its_entries_and_cancels_their_expiry() {
    let mut app = Harness::rx(400.0, 250.0, |cx| {
        let log = LiveAnnouncer::new(cx);
        rx::column()
            .child(Button::new(Text::untranslated("Send")).on_click(move |cx| {
                log.announce(cx, LivePriority::Polite, Text::untranslated("Saved"));
                log.announce(cx, LivePriority::Assertive, Text::untranslated("Offline"));
            }))
            .child(Button::new(Text::untranslated("Clear")).on_click(move |cx| log.clear(cx, LivePriority::Assertive)))
            .child(Button::new(Text::untranslated("Send again")).on_click(move |cx| {
                log.announce(cx, LivePriority::Assertive, Text::untranslated("Offline"));
            }))
            .child(log.region(LivePriority::Polite, Text::untranslated("Polite")))
            .child(log.region(LivePriority::Assertive, Text::untranslated("Assertive")))
            .into()
    });
    let regions = app.accessibility();
    let polite = regions.iter().find(|n| n.role == Role::Log && n.name == "Polite").unwrap();
    let assertive = regions.iter().find(|n| n.role == Role::Log && n.name == "Assertive").unwrap();
    assert!(polite.live && !polite.live_assertive);
    assert!(assertive.live && assertive.live_assertive);

    app.click("@Send");
    let mut read = app.announcements();
    read.sort();
    assert_eq!(read, ["Offline", "Saved"]);
    app.advance(4_000.0).click("@Clear");

    let state = app.accessibility();
    assert!(state.iter().any(|n| n.id == assertive.id));
    assert!(state.iter().all(|n| n.parent != Some(assertive.id)));
    assert!(state.iter().any(|n| n.parent == Some(polite.id) && n.name == "Saved"));
    assert!(app.announcements().is_empty());

    app.click("@Send again");
    assert_eq!(app.announcements(), ["Offline"]);
    app.advance(3_100.0);
    let state = app.accessibility();
    assert!(state.iter().all(|n| n.parent != Some(polite.id)));
    assert!(state.iter().any(|n| n.parent == Some(assertive.id) && n.name == "Offline"));
}
