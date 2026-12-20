//! Triage, driven headless through a working session: every step checked,
//! then the same app in German with nothing left untranslated. The app is
//! `app.rs`; this is its test.
//!
//! Run: `cargo run --example triage` (from `ui/`). It prints "triage: every
//! check passed", or panics at the first step that does not hold.

extern crate alloc;

mod app;

use app::{German, Ids, M, app};
use craft_ui::a11y::Role;
use craft_ui::prelude::*;
use craft_ui::rx::Shared;

fn main() {
    app::bind_keys();
    env::set(env::ReducedMotion, true);
    let online = HostCell::new(true);
    let labels = Shared::new();
    labels.insert(1, "bug");
    let (host, shared) = (online.clone(), labels.clone());
    let mut ui = Harness::rx(1400.0, 1000.0, move |cx| app(cx, host.clone(), &shared));
    assert_eq!(ui.text(Ids::Status), "3 open");

    // A new issue: the save action is disabled until it has a title; Enter
    // submits the dialog.
    ui.click(Ids::NewIssue);
    let save = |ui: &Harness| ui.accessibility().into_iter().find(|n| n.role == Role::Button && n.name == "Save").map(|n| n.disabled);
    assert_eq!(save(&ui), Some(true));
    ui.click(Ids::Draft);
    ui.type_text("Dark mode");
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Status), "4 open");
    assert!(ui.exists("Saved"), "a toast");

    // Search narrows the table; clearing it brings the rows back.
    ui.click(Ids::Search);
    ui.type_text("slow");
    assert_eq!(ui.text(Ids::Status), "1 open");
    for _ in 0..4 { ui.press(Key::Backspace); }
    assert_eq!(ui.text(Ids::Status), "4 open");

    // Selecting a row opens its detail; Enter on it closes the issue.
    ui.within(Ids::Table).click("Typo in settings");
    assert!(ui.exists(Ids::Detail));
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Status), "3 open");

    // Two fields written together, from one handler.
    ui.within(Ids::Table).click("Crash on save");
    ui.click(Ids::Reviewed);

    // Comments: the count loads from the server, a post shows at once and
    // stays when the server's answer lands.
    ui.click(Role::Tab.named(M::Activity));
    assert_eq!(ui.text(Ids::Comments), "Loading");
    ui.advance(10.0);
    assert_eq!(ui.text(Ids::Comments), "0 comments");
    ui.click(Ids::CommentDraft);
    ui.type_text("Reproduced");
    ui.click(Role::Button.named(M::Post));
    assert!(ui.exists("Reproduced"), "shown before the server has it");
    ui.advance(40.0);
    assert!(ui.exists("Reproduced"));
    assert_eq!(ui.text(Ids::Comments), "1 comments");

    // The palette by its shortcut; a command by its name.
    ui.press_with(Key::Char('k'), Modifiers { control: true, ..Modifiers::default() });
    ui.type_text("close every");
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Status), "0 open");
    assert!(ui.exists("No issues match"), "the empty state");

    // A sync from the palette: the status bar says so until it lands.
    ui.press_with(Key::Char('k'), Modifiers { control: true, ..Modifiers::default() });
    ui.type_text("sync");
    ui.press(Key::Enter);
    assert!(ui.exists("Syncing"));
    ui.advance(30.0);
    assert!(!ui.exists("Syncing") && ui.exists("Synced"));

    // The board: a card's click asks the app, through an app event, to
    // open its issue.
    ui.click(Role::Button.named(M::Board));
    let card = |stage| Id::new(Ids::Column(app::column_of(&stage))).child(Ids::Card(1));
    assert!(!ui.exists(card(app::Stage::Doing)));
    ui.click(card(app::Stage::Review));
    assert!(ui.exists(Ids::Detail), "the board card opened its issue");

    // Insights: every query in one line.
    ui.click(Role::Button.named(M::Insights));
    let probe = ui.text(Ids::Probe);
    assert!(probe.starts_with("points 0 done 4 prios 3 top [1, 3] page [1, 3] urgent 1 titles 4 owners 4 words 10 shouted [\"CRASH ON SAVE\"] goal 2 load 0/0 labels 1"), "{probe}");
    assert!(ui.exists("Review 2"), "two fields written together moved the crash into review: {:?}", ui.texts());
    labels.insert(2, "ux");
    assert!(ui.text(Ids::Probe).ends_with("labels 2"), "a shared collection, written from outside");

    // The host's network state, set from outside the graph.
    online.set(false);
    assert!(ui.exists("You are offline"));

    // Settings: an app key provided to a subtree; scoped ids.
    ui.click(Role::Button.named(M::Settings));
    assert!(ui.exists(Id::new(Ids::Settings).child(Part::Search)));
    assert!(ui.exists(Id::new(Ids::Reviewers).child(Part::Search)));
    assert!(ui.exists("Grace is the owner"));
    assert_eq!(ui.text(craft_ui::name::Id::new(Ids::Scoped).child(Ids::Value)), "Profile");
    assert!(ui.semantics::<M>().find(|n| matches!(n.label, craft_ui::a11y::Label::Message(M::Settings))).is_some(), "the semantic tree names elements by message");

    // A link from outside opens an issue; F9, handled by the window, logs.
    craft_ui::window::open(craft_ui::window::OpenRequest::Url("triage://issue/3".into()));
    ui.advance(1.0);
    assert!(ui.exists(Ids::Detail));
    ui.press(Key::F(9));

    // The same app in German: the environment changes, not the code, and
    // nothing is left in English, the kit's words included.
    craft_ui::strings::clear_untranslated();
    let shared = labels.clone();
    let german = Harness::rx(1400.0, 1000.0, move |_| env::refine(env::Translation, German, { let shared = shared.clone(); move |cx| app(cx, HostCell::new(true), &shared) }));
    assert_eq!(german.text(Ids::Status), "3 offen");
    assert!(german.exists("Tickets") && german.exists("Dringend"));
    assert!(craft_ui::strings::untranslated().is_empty(), "{:?}", craft_ui::strings::untranslated());
    let warnings = craft_ui::debug::take_warnings();
    assert!(!warnings.iter().any(|w| w.starts_with("duplicate id ")), "{warnings:?}");
    println!("triage: every check passed");
}
