//! The issue list: search, filters, sorting, selection and bulk actions.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use crate::model::{Issue, Priority, Route, Status, Store, go};
use crate::Ids;
use craft_ui::components::Notification;
use craft_ui::rx::components::{Avatar, Button, Checkbox, Select, Tag, Toasts};
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortBy { Priority, Updated, Title }

impl craft_ui::rx::ItemText for SortBy { fn item_text(&self) -> craft_ui::rx::Text { craft_ui::rx::Text::data(self.to_string()) } }

impl core::fmt::Display for SortBy {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self { SortBy::Priority => "Priority", SortBy::Updated => "Recently updated", SortBy::Title => "Title" })
    }
}

pub fn screen<'b>(cx: &mut Ui<'b>, store: &'b Store<'b>, toasts: &'b Toasts<'b>) -> View<'b> {
    let query = cx.input(String::new());
    let status = cx.input(None::<Status>);
    let assignee = cx.input(None::<u32>);
    let sort = cx.input(Some(SortBy::Priority));
    let picked = cx.input(BTreeSet::<u32>::new());

    // The rows: the issues the search box and the filters keep, in the
    // chosen order. The pick reads those cells, so the selection follows
    // them; an edit that keeps an issue's place re-runs only its row.
    let shown = cx.select(store.issues, move |cx, i: &Issue| {
        let q = cx[query].to_lowercase();
        let kept = (q.is_empty() || i.title.to_lowercase().contains(&q))
            && cx[status].is_none_or(|s| i.status == s)
            && cx[assignee].is_none_or(|a| i.assignee == Some(a));
        kept.then(|| match cx[sort].unwrap_or(SortBy::Priority) {
            SortBy::Priority => (Some(i.priority), None, None),
            SortBy::Updated => (None, Some(core::cmp::Reverse(i.updated)), None),
            SortBy::Title => (None, None, Some(i.title.clone())),
        })
    });
    let count = cx.derive(move |cx| {
        let q = cx[query].to_lowercase();
        cx.iter(store.issues).filter(|(_, i)| (q.is_empty() || i.title.to_lowercase().contains(&q)) && cx[status].is_none_or(|s| i.status == s) && cx[assignee].is_none_or(|a| i.assignee == Some(a))).count()
    });
    let people: Vec<u32> = cx.keys(store.people).copied().collect();

    column()
        .gap_4()
        .child(row().gap_2().items_center()
            .item(column().child(TextInput::new(query).placeholder(Text::fixed("Search issues")).id(Ids::Query)), |it| it.flex_1())
            .child(Select::new(status).items(Status::ALL).placeholder(Text::fixed("Any status")).id(Ids::StatusFilter))
            .child(Select::labeled(assignee, move |cx, id| Text::data(person_name(cx, store, id))).items(people).placeholder(Text::fixed("Anyone")).id(Ids::AssigneeFilter))
            .child(Select::new(sort).items([SortBy::Priority, SortBy::Updated, SortBy::Title]).id(Ids::SortBy)))
        .child(row().gap_2().items_center()
            .child(text(move |cx| craft_ui::rx::Text::data(format!("{} issues", cx[count]))).id(Ids::Shown).text_sm().text_color(ColorToken::MutedForeground))
            .child(spacer())
            .child(text(move |cx| craft_ui::rx::Text::data(if cx[picked].is_empty() { String::new() } else { format!("{} selected", cx[picked].len()) })).text_sm())
            .child(Button::new(Text::fixed("Mark done")).outline().id(Ids::BulkDone).disabled(move |cx| cx[picked].is_empty()).on_click(move |cx| {
                let ids = core::mem::take(&mut cx[picked]);
                for id in &ids { if let Some(i) = cx.get_mut(store.issues, id) { i.status = Status::Done; } }
                toasts.push(cx, Notification::new(craft_ui::rx::Text::data(format!("{} issues marked done", ids.len()))));
            }))
            .child(Button::new(Text::fixed("Assign to me")).outline().id(Ids::BulkMine).disabled(move |cx| cx[picked].is_empty()).on_click(move |cx| {
                let ids = core::mem::take(&mut cx[picked]);
                let me = store.me;
                for id in &ids { if let Some(i) = cx.get_mut(store.issues, id) { i.assignee = Some(me); } }
            })))
        .child(column().gap_1().child(for_each_in(shown).row(move |EntryRow { cx, item, .. }| issue_row(cx, store, item, picked))))
        .into()
}

/// One issue in the list: its row reads the issue itself.
fn issue_row<'c>(cx: &mut Ui<'c>, store: &'c Store<'c>, item: &'c craft_ui::rx::Entry<'_, u32, Issue>, picked: &'c Input<'static, BTreeSet<u32>>) -> View<'c> {
    let id = *item.key();
    let issue = move |cx: &Ctx| Some(cx[item].clone());
    let _ = cx;
    row()
        .id(Ids::IssueRow(id))
        .gap_3()
        .px_3()
        .py_2()
        .items_center()
        .rounded_md()
        .when(State::Hover, |s| s.bg(ColorToken::Accent))
        .when(env::Pref(crate::Density::Compact), |s| s.py_1())
        .child(Checkbox::new(Binding::split(move |cx| cx[picked].contains(&id), move |cx, on| { if on { cx[picked].insert(id); } else { cx[picked].remove(&id); } })).accessibility_label(Text::fixed("Select")).id(Ids::Pick(id)))
        .child(text(move |cx| craft_ui::rx::Text::data(issue(cx).map(|_| format!("#{id}")).unwrap_or_default())).text_sm().text_color(ColorToken::MutedForeground).w(px(48.0)))
        .item(text(move |cx| craft_ui::rx::Text::data(issue(cx).map(|i| i.title).unwrap_or_default())).on(Click, move |cx, _| go(cx, store, Route::Issue(id))), |it| it.flex_1())
        .child(text(move |cx| craft_ui::rx::Text::data(issue(cx).map(|i| i.status.to_string()).unwrap_or_default())).text_sm().w(px(96.0)))
        .child(text(move |cx| craft_ui::rx::Text::data(issue(cx).map(|i| i.priority.to_string()).unwrap_or_default())).text_sm().w(px(64.0)).style_with(move |cx, s| if issue(cx).is_some_and(|i| i.priority == Priority::Urgent) { s.text_color(ColorToken::Danger) } else { s }))
        .child(text(move |cx| craft_ui::rx::Text::data(issue(cx).and_then(|i| i.assignee).and_then(|a| cx.get(store.people, &a)).map(|p| p.initials.clone()).unwrap_or_else(|| "—".into()))).text_sm().w(px(32.0)))
        .into()
}

#[allow(dead_code)]
fn unused(_: Tag, _: Avatar) {}

/// A person's name, for selects that hold person ids.
pub fn person_name(cx: &Ctx, store: &Store<'_>, id: &u32) -> String {
    cx.get(store.people, id).map(|p| p.name.clone()).unwrap_or_default()
}
