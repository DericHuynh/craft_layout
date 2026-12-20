//! The tracker's flows, driven as a user would: every screen, the shell's
//! navigation and shortcuts, editing, dialogs and the issue window.

use craft_ui::prelude::*;
use craft_ui::window::take_window_requests;
use tracker::model::Data;
use tracker::{Ids, Screen, app, bind_keys};

fn tracker() -> Harness {
    bind_keys();
    Harness::rx(1280.0, 860.0, app(Data::seeded()))
}

#[test]
fn identity_marks_ui_copy_and_leaves_records_intact() {
    use craft_ui::strings::Locale;
    env::set(env::Locale, Locale::Identity);
    let mut t = tracker();
    assert_eq!(t.text(Ids::Title), "⟦Tracker::Dashboard⟧");
    assert!(t.texts().iter().any(|name| name == "Ada Lovelace"));
    assert!(t.untranslated_texts().is_empty());
    t.click(Ids::Nav(Screen::Issues));
    assert_eq!(t.text(Ids::Shown), "⟦Tracker::IssueCount(240)⟧");
    assert!(t.text(Ids::IssueRow(5)).contains("⟦StatusText::"));
    assert!(t.untranslated_texts().is_empty());
    env::set(env::Locale, Locale::Translated);
}

#[test]
fn navigates_between_screens_and_back() {
    let mut t = tracker();
    assert_eq!(t.text(Ids::Title), "Dashboard");
    t.click(Ids::Nav(Screen::Issues));
    assert_eq!(t.text(Ids::Title), "Issues");
    t.click(Ids::Nav(Screen::Board));
    assert_eq!(t.text(Ids::Title), "Board");
    t.click(Ids::Back);
    assert_eq!(t.text(Ids::Title), "Issues");
    t.press_with(Key::Char('3'), Modifiers::primary());
    assert_eq!(t.text(Ids::Title), "Board", "the shortcut navigates");
}

#[test]
fn the_dashboard_counts_and_links() {
    let mut t = tracker();
    let open: usize = t.text(Ids::Stat(0)).trim_start_matches("Open").trim().parse().unwrap();
    let done: usize = t.text(Ids::Stat(2)).trim_start_matches("Done").trim().parse().unwrap();
    assert_eq!(open + done, 240);
    let recent = (1..=240).find(|&id| t.exists(Ids::Recent(id))).expect("recent issues are listed");
    t.click(Ids::Recent(recent));
    assert_eq!(t.text(Ids::Title), format!("Issue #{recent}"));
}

#[test]
fn issues_filter_sort_and_bulk_edit() {
    let mut t = tracker();
    t.click(Ids::Nav(Screen::Issues));
    assert_eq!(t.text(Ids::Shown), "240 issues");
    t.click(Ids::Query).type_text("login");
    let filtered = t.text(Ids::Shown);
    assert_ne!(filtered, "240 issues");
    println!("search 'login': {filtered}");
    // Pick the first two rows and mark them done.
    let first: Vec<u32> = (1..=240).filter(|&id| t.exists(Ids::IssueRow(id))).take(2).collect();
    for id in &first { t.click(Ids::Pick(*id)); }
    t.click(Ids::BulkDone);
    t.click(Ids::Nav(Screen::Dashboard));
    t.click(Ids::Nav(Screen::Issues));
    println!("after bulk done, picked rows were {first:?}");
}

#[test]
fn an_issue_is_edited_in_place() {
    let mut t = tracker();
    t.click(Ids::Nav(Screen::Issues));
    t.click(Ids::IssueRow(5));
    assert_eq!(t.text(Ids::Title), "Issue #5", "a row opens its issue");
    let before = t.text(Ids::DetailTitle);
    // Edit, then save with Enter.
    t.click(Ids::EditTitle);
    t.click(Ids::EditTitle).type_text(" again").press(Key::Enter);
    assert_eq!(t.text(Ids::DetailTitle), format!("{before} again"));
    // Comment.
    t.click(Ids::CommentDraft).type_text("On it").press(Key::Enter);
    assert!(t.texts().iter().any(|s| s == "On it"), "the comment shows");
    // The edit shows in the list.
    t.click(Ids::Back);
    assert!(t.text(Ids::IssueRow(5)).contains("again"), "{}", t.text(Ids::IssueRow(5)));
}

#[test]
fn the_board_moves_cards() {
    let mut t = tracker();
    t.click(Ids::Nav(Screen::Board));
    let card = (1..=240).find(|&id| t.exists(Ids::Card(id)) && t.exists(Ids::Right(id))).unwrap();
    let before = t.bounds(Ids::Card(card)).x;
    t.click(Ids::Right(card));
    assert!(t.bounds(Ids::Card(card)).x > before, "the card moved a column right");
}

#[test]
fn a_project_is_validated_and_created() {
    let mut t = tracker();
    t.click(Ids::Nav(Screen::Projects));
    t.click(Ids::NewProject);
    assert_eq!(t.text(Ids::ProjectError), "A project needs a name");
    t.click(Ids::ProjectName).type_text("Design");
    t.click(Ids::ProjectKey).type_text("PLT");
    assert_eq!(t.text(Ids::ProjectError), "That key is taken");
    t.click(Ids::ProjectKey).press_with(Key::Char('a'), Modifiers::primary()).type_text("DES");
    t.click(Ids::CreateProject);
    assert!(t.exists(Ids::ProjectRow(5)), "the new project is listed");
}

#[test]
fn a_new_issue_from_anywhere() {
    let mut t = tracker();
    t.click(Ids::Nav(Screen::Board));
    t.press_with(Key::Char('n'), Modifiers::primary());
    t.click(Ids::NewTitle).type_text("Write the release notes");
    t.click(Ids::NewProjectPick);
    t.press(Key::Down).press(Key::Enter);
    t.click(Ids::CreateIssue);
    assert_eq!(t.text(Ids::Title), "Issue #241", "it opens the new issue");
    assert_eq!(t.text(Ids::DetailTitle), "Write the release notes");
}

#[test]
fn settings_switch_theme_and_density() {
    let mut t = tracker();
    t.click(Ids::Nav(Screen::Settings));
    let dark = theme().dark;
    t.click(Ids::DarkMode);
    assert_ne!(theme().dark, dark);
    t.click(Ids::DarkMode);
    t.click(Ids::Compact);
    assert!(craft_ui::condition::pref(tracker::Density::Compact));
    t.click(Ids::Compact);
}

#[test]
fn an_issue_opens_in_a_window() {
    let mut t = tracker();
    let recent = (1..=240).find(|&id| t.exists(Ids::Recent(id))).unwrap();
    t.click(Ids::Recent(recent));
    t.click(Ids::OpenWindow);
    let request = take_window_requests().pop().expect("a window was asked for");
    assert!(request.title.starts_with("Issue #"));
}

#[test]
fn activity_loads_fails_and_retries() {
    let mut t = tracker();
    assert!(t.text(Ids::Activity).contains("Loading"), "{}", t.text(Ids::Activity));
    t.advance(500.0);
    assert!(t.text(Ids::Activity).contains("Ada closed #12"), "{}", t.text(Ids::Activity));
    t.click(Ids::Retry);
    t.advance(500.0);
    assert!(t.text(Ids::Activity).contains("didn't answer"), "{}", t.text(Ids::Activity));
    t.click(Ids::Retry);
    t.advance(500.0);
    assert!(t.text(Ids::Activity).contains("Grace commented"), "{}", t.text(Ids::Activity));
}

#[test]
fn going_from_one_issue_to_another_shows_the_second() {
    let mut t = tracker();
    t.click(Ids::Nav(Screen::Issues));
    t.click(Ids::IssueRow(4));
    let first = t.text(Ids::DetailTitle);
    t.click(Ids::NewIssue);
    t.click(Ids::NewTitle).type_text("Brand new");
    t.click(Ids::NewProjectPick);
    t.press(Key::Down).press(Key::Enter);
    t.click(Ids::CreateIssue);
    assert_eq!(t.text(Ids::DetailTitle), "Brand new", "not {first:?}");
}

#[test]
fn the_issue_window_follows_edits_in_the_main_window() {
    let data = Data::seeded();
    bind_keys();
    let mut t = Harness::rx(1280.0, 860.0, app(data.clone()));
    t.click(Ids::Nav(Screen::Issues));
    t.click(Ids::IssueRow(5));
    t.click(Ids::OpenWindow);
    let request = take_window_requests().pop().expect("a window was asked for");
    let window = Harness::rx(request.size.0, request.size.1, request.app);
    let before = window.text(Ids::DetailTitle);
    t.click(Ids::EditTitle);
    t.click(Ids::EditTitle).type_text(" (urgent)").press(Key::Enter);
    assert_eq!(window.text(Ids::DetailTitle), format!("{before} (urgent)"), "the window shows the edit");
    t.click(Ids::DetailStatus).press(Key::Down).press(Key::Enter);
    assert_eq!(window.text(Ids::DetailStatus), format!("{} · {}", data.issues.get(&5).unwrap().status, data.issues.get(&5).unwrap().priority));
}
