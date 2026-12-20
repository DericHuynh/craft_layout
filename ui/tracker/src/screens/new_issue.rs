//! The "New issue" dialog, reachable from anywhere.

use crate::messages::Msg;
use crate::model::{Issue, Priority, Route, Status, Store, go, next_key};
use crate::Ids;
use craft_ui::components::Notification;
use craft_ui::rx::components::{Button, Dialog, Field, Select, Toasts};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;

impl<'b> Store<'b> {
    #[view]
    pub(crate) fn new_issue(self, cx: &mut Ui<'b>, open: Input<'b, bool>, toasts: &'b Toasts<'b>) {
        let title = cx.input(String::new());
        let project = cx.input(None::<u32>);
        Dialog::new(open)
            .title(Msg::NewIssue)
            .content_element(move |_| {
                column().gap_3()
                    .child(Field::new(Msg::Title, TextInput::new(title).placeholder(Msg::TitleHint)).id(Ids::NewTitle))
                    .child(Select::labeled(project, move |cx, id| Text::data(cx.get(self.projects, id).map(|p| p.name.clone()).unwrap_or_default()))
                        .items_with(move |cx| cx.keys(self.projects).copied().collect())
                        .placeholder(Msg::Project)
                        .id(Ids::NewProjectPick))
            })
            .footer_element(move |_| {
                row().gap_2().justify_end()
                    .child(Button::new(Msg::Cancel).ghost().on_click(move |cx| cx[open] = false))
                    .child(Button::new(Msg::Create).primary().id(Ids::CreateIssue)
                        .disabled(move |cx| cx[title].trim().is_empty() || cx[project].is_none())
                        .on_click(move |cx| {
                            let Some(project_id) = cx[project] else { return };
                            let id = next_key(cx, self.issues);
                            let now = cx[self.clock];
                            let issue = Issue { project: project_id, title: cx[title].trim().into(), description: String::new(), status: Status::Todo, priority: Priority::Medium, assignee: None, comments: Vec::new(), updated: now };
                            cx.insert(self.issues, id, issue);
                            cx[title].clear();
                            cx[open] = false;
                            toasts.push(cx, Notification::new(Msg::CreatedIssue(id)));
                            go(cx, self, Route::Issue(id));
                        }))
            })
    }
}
