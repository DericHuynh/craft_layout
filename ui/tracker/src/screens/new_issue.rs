//! The "New issue" dialog, reachable from anywhere.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use crate::model::{Issue, Priority, Route, Status, Store, go, next_key};
use crate::Ids;
use craft_ui::components::Notification;
use craft_ui::rx::components::{Button, Dialog, Field, Select, Toasts};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;

pub fn dialog<'b>(store: &'b Store<'b>, open: &'b Input<'static, bool>, toasts: &'b Toasts<'b>) -> View<'b> {
    view(move |cx| {
        let title = cx.input(String::new());
        let project = cx.input(None::<u32>);
        Dialog::new(open)
            .title(craft_ui::rx::Text::fixed("New issue"))
            .content(move |_| {
                column().gap_3()
                    .child(Field::new(craft_ui::rx::Text::fixed("Title"), TextInput::new(title).placeholder(craft_ui::rx::Text::fixed("What needs doing?"))).id(Ids::NewTitle))
                    .child(Select::labeled(project, move |cx, id| cx.get(store.projects, id).map(|p| p.name.clone()).unwrap_or_default())
                        .items_with(move |cx| cx.keys(store.projects).copied().collect())
                        .placeholder(craft_ui::rx::Text::fixed("Project"))
                        .id(Ids::NewProjectPick))
                    .into()
            })
            .footer(move |_| {
                row().gap_2().justify_end()
                    .child(Button::new(craft_ui::rx::Text::fixed("Cancel")).ghost().on_click(move |cx| cx[open] = false))
                    .child(Button::new(craft_ui::rx::Text::fixed("Create")).primary().id(Ids::CreateIssue)
                        .disabled(move |cx| cx[title].trim().is_empty() || cx[project].is_none())
                        .on_click(move |cx| {
                            let Some(project_id) = cx[project] else { return };
                            let id = next_key(cx.ctx(), store.issues);
                            let now = cx[store.clock];
                            let issue = Issue { project: project_id, title: cx[title].trim().into(), description: String::new(), status: Status::Todo, priority: Priority::Medium, assignee: None, comments: Vec::new(), updated: now };
                            cx.ctx().insert(store.issues, id, issue);
                            cx[title].clear();
                            cx[open] = false;
                            toasts.push(cx.ctx(), Notification::new(format!("Created issue #{id}")));
                            go(cx, store, Route::Issue(id));
                        }))
                    .into()
            })
            .into()
    })
}
