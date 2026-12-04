//! The typed semantic tree (`STYLING.md` §4.10): labels come back as the
//! app's messages, tests target role and typed name, and `within` narrows a
//! search to one element's subtree.

use craft_ui::a11y::{ExhaustiveLabel, Label, MessageKey, Untyped};
use craft_ui::rx::components::{Button, Checkbox};
use craft_ui::prelude::*;
use craft_ui::rx;
use std::any::Any;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum IssueMsg {
    NewIssue,
    Done,
}

impl Message for IssueMsg {
    fn english(&self) -> String {
        match self {
            IssueMsg::NewIssue => "New issue".into(),
            IssueMsg::Done => "Done".into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum SettingsMsg {
    SignOut,
}

impl Message for SettingsMsg {
    fn english(&self) -> String {
        "Sign out".into()
    }
}

/// The app's root: composes the features' messages.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum AppMessage {
    Issues(IssueMsg),
    Settings(SettingsMsg),
}

impl Message for AppMessage {
    fn english(&self) -> String {
        match self {
            AppMessage::Issues(m) => m.english(),
            AppMessage::Settings(m) => m.english(),
        }
    }

    fn from_message(message: &dyn Any) -> Option<Self> {
        IssueMsg::from_message(message).map(AppMessage::Issues).or_else(|| SettingsMsg::from_message(message).map(AppMessage::Settings))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Issues {
    Row(u32),
}
impl Names<kind::Id> for Issues {}

fn issues<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let mut list = column().child(Button::message(IssueMsg::NewIssue));
    for n in [1u32, 2] {
        let done = cx.input(false);
        list = list.child(row().items_center().id(Issues::Row(n)).child(Checkbox::new(done).message(IssueMsg::Done)).child(label(craft_ui::rx::Text::data(&format!("Issue {n}")))));
    }
    list.child(rx::button().aria_label_message(SettingsMsg::SignOut).child(rx::icon(IconName::Close))).into()
}

use craft_ui::components::IconName;

#[test]
fn labels_come_back_as_the_apps_messages() {
    let app = Harness::rx(400.0, 300.0, issues);
    let tree = app.semantics::<AppMessage>();
    let new_issue = tree.find(|node| node.role == Role::Button && node.label.message() == Some(&AppMessage::Issues(IssueMsg::NewIssue)));
    assert!(new_issue.is_some(), "a button named by its message text");
    let sign_out = tree.find(|node| node.label.message() == Some(&AppMessage::Settings(SettingsMsg::SignOut)));
    assert!(sign_out.is_some(), "an icon button named by `aria_label_message`");
    let rows = tree.walk().filter(|node| node.id.and_then(|id| id.get::<Issues>()).is_some()).count();
    assert_eq!(rows, 0, "rows are not exposed (no role): their ids show on exposed descendants' ancestors only");
}

#[test]
fn literals_that_never_went_through_a_message_are_listed() {
    let app = Harness::rx(400.0, 300.0, issues);
    let literals: Vec<String> = app
        .semantics::<AppMessage>()
        .walk()
        .filter_map(|node| match node.label.clone().try_into_exhaustive() {
            Err(Untyped::Text(text)) => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(literals, ["Issue 1", "Issue 2"], "only the free text is untyped");
}

#[test]
fn a_message_of_another_hierarchy_is_unknown_not_a_wrong_match() {
    let app = Harness::rx(400.0, 300.0, issues);
    let tree = app.semantics::<SettingsMsg>();
    let new_issue = tree.find(|node| matches!(&node.label, Label::Unknown(MessageKey(key)) if key == "IssueMsg::NewIssue"));
    assert!(new_issue.is_some(), "an `IssueMsg` read as `SettingsMsg` is `Unknown`, with its key");
    let sign_out = tree.find(|node| matches!(node.label.clone().try_into_exhaustive(), Ok(ExhaustiveLabel::Message(SettingsMsg::SignOut))));
    assert!(sign_out.is_some());
}

#[test]
fn tests_target_role_and_typed_name_within_an_id() {
    let mut app = Harness::rx(400.0, 300.0, |cx| {
        let clicked = cx.input(None::<u32>);
        let mut list = column().child(Button::message(IssueMsg::NewIssue));
        for n in [1u32, 2] {
            list = list.child(row().items_center().id(Issues::Row(n)).child(Checkbox::new(Binding::split(|_| false, move |cx, _| cx[clicked] = Some(n))).message(IssueMsg::Done)).child(label(craft_ui::rx::Text::data(&format!("Issue {n}")))));
        }
        list.child(row().id(Issues::Row(9)).child(text(move |cx| format!("{:?}", cx[clicked])))).into()
    });
    assert!(app.exists(Role::Button.named(IssueMsg::NewIssue)));
    assert!(!app.exists(Role::Checkbox.named(IssueMsg::NewIssue)), "the role must match too");
    app.within(Issues::Row(2)).click(Role::Checkbox.named(IssueMsg::Done));
    assert_eq!(app.text(Issues::Row(9)), "Some(2)", "the click reached row 2's checkbox, not the first in reading order");
    assert!(!app.within(Issues::Row(1)).exists("Issue 2"), "within narrows the search to the row");
    assert!(app.exists(Role::Checkbox.labeled("Done")), "text names work too");
}

#[test]
fn the_inspector_header_gives_the_identity_and_a_target() {
    let app = Harness::rx(400.0, 300.0, issues);
    let checkbox = app.within_bounds_of_row_checkbox();
    let report = app.inspect(checkbox);
    assert!(report.starts_with("identity Issues::Row(1)\n"), "{report}");
    assert!(report.contains("checkbox IssueMsg::Done (message)  [checked: false]"), "{report}");
    assert!(report.contains("target: within(Issues::Row(1)).click(Role::Checkbox.named(IssueMsg::Done))"), "{report}");
}

trait RowCheckbox {
    fn within_bounds_of_row_checkbox(&self) -> (f32, f32);
}

impl RowCheckbox for Harness {
    fn within_bounds_of_row_checkbox(&self) -> (f32, f32) {
        self.bounds(Role::Checkbox.named(IssueMsg::Done)).center()
    }
}
