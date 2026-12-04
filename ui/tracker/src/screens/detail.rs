//! One issue: its title, fields, description and comments, all editable,
//! and a button that opens it in a window of its own.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use crate::model::{Comment, Data, Issue, Priority, Status, Store, back};
use crate::screens::issues::person_name;
use crate::Ids;
use craft_ui::components::Notification;
use craft_ui::rx::components::{Avatar, Button, Select, Toasts};
use craft_ui::rx::Entry;
use craft_ui::prelude::*;
use craft_ui::rx::components::TextInput;
use craft_ui::window::open_window;

pub fn screen<'b>(cx: &mut Ui<'b>, store: &'b Store<'b>, toasts: &'b Toasts<'b>, data: Data, id: u32) -> View<'b> {
    if cx.ctx().get(store.issues, &id).is_none() { return label(Text::fixed("No such issue")).into() }
    // The issue itself, and its title, as places the inputs bind to.
    let entry: &'b Entry<'b, u32, Issue> = cx.alloc(Entry::new(store.issues, id));
    let title = cx.alloc(lens(entry, |i: &Issue| &i.title, |i: &mut Issue| &mut i.title));
    let editing = cx.input(false);
    let people: Vec<u32> = cx.ctx().keys(store.people).copied().collect();
    let draft = cx.input(String::new());

    column()
        .gap_4()
        .max_w(px(760.0))
        .child(row().gap_2().items_center()
            .child(Button::new(Text::fixed("Back")).ghost().compact().on_click(move |cx| back(cx, store)))
            .child(text(move |cx| craft_ui::rx::Text::data(cx.get(store.projects, &cx[entry].project).map(|p| format!("{}-{id}", p.key)).unwrap_or_default())).text_sm().text_color(ColorToken::MutedForeground))
            .item(div(), |it| it.flex_1())
            .child(Button::new(Text::fixed("Open in window")).outline().id(Ids::OpenWindow).on_click(move |_| {
                // The window reads the same shared records: live.
                let data = data.clone();
                open_window(&format!("Issue #{id}"), (480.0, 360.0), move |cx| window_view(cx, data, id));
            })))
        .child(show(move |cx| !cx[editing]).then(move |_| {
            row().gap_2().items_center()
                .item(text(move |cx| craft_ui::rx::Text::data(cx[entry].title.clone())).id(Ids::DetailTitle).text_2xl().font_bold(), |it| it.flex_1())
                .child(Button::new(Text::fixed("Edit")).ghost().id(Ids::EditTitle).on_click(move |cx| cx[editing] = true))
                .into()
        }))
        .child(show(move |cx| cx[editing]).then(move |_| {
            // Bound to the issue's title: every keystroke edits it.
            row().gap_2()
                .item(column().child(TextInput::new(title).id(Ids::EditTitle).on_submit(move |cx| finish(cx, entry, editing, toasts))), |it| it.flex_1())
                .child(Button::new(Text::fixed("Done")).primary().id(Ids::SaveTitle).on_click(move |cx| finish(cx, entry, editing, toasts)))
                .into()
        }))
        .child(grid().grid_cols(3).gap_4()
            .child(field("Status", Select::new(Binding::split(move |cx| Some(cx[entry].status), move |cx, s| if let Some(s) = s { cx[entry].status = s })).items(Status::ALL).id(Ids::DetailStatus)))
            .child(field("Priority", Select::new(Binding::split(move |cx| Some(cx[entry].priority), move |cx, p| if let Some(p) = p { cx[entry].priority = p })).items(Priority::ALL).id(Ids::DetailPriority)))
            .child(field("Assignee", Select::labeled(Binding::split(move |cx| cx[entry].assignee, move |cx, a| cx[entry].assignee = a), move |cx, id| Text::data(person_name(cx, store, id))).items(people).placeholder(Text::fixed("Unassigned")).id(Ids::DetailAssignee))))
        .child(text(move |cx| craft_ui::rx::Text::data(cx[entry].description.clone())).text_color(ColorToken::MutedForeground))
        .child(label(Text::fixed("Comments")).font_semibold())
        .child(for_each(move |cx| 0..cx[entry].comments.len()).key(|i| *i).row(move |Row { cx, item, .. }| {
            let at = cx[item];
            let comment = move |cx: &Ctx| cx[entry].comments.get(at).cloned();
            let author = move |cx: &Ctx| comment(cx).and_then(|c| cx.get(store.people, &c.author).map(|p| p.name.clone())).unwrap_or_default();
            row().id(Ids::Comment(at as u32)).gap_3()
                .child(Avatar::new().name(Text::data(&author(cx.ctx()))))
                .child(column()
                    .child(text(move |cx| craft_ui::rx::Text::data(author(cx))).text_sm().font_semibold())
                    .child(text(move |cx| craft_ui::rx::Text::data(comment(cx).map(|c| c.text).unwrap_or_default()))))
                .into()
        }))
        .child(row().gap_2()
            .item(column().child(TextInput::new(draft).placeholder(Text::fixed("Add a comment")).id(Ids::CommentDraft).on_submit(move |cx| add_comment(cx, store, entry, draft))), |it| it.flex_1())
            .child(Button::new(Text::fixed("Comment")).id(Ids::AddComment).disabled(move |cx| cx[draft].trim().is_empty()).on_click(move |cx| add_comment(cx, store, entry, draft))))
        .into()
}

fn field<'b>(name: &str, control: impl IntoView<'b>) -> Element<'b> {
    column().gap_1().child(label(Text::data(name)).text_sm().text_color(ColorToken::MutedForeground)).child(control)
}

/// Leave editing; an emptied title gets its old one back.
fn finish(cx: &mut Ui<'_>, entry: &Entry<'_, u32, Issue>, editing: &Input<'static, bool>, toasts: &Toasts<'_>) {
    let trimmed = cx[entry].title.trim().to_string();
    if trimmed.is_empty() {
        toasts.push(cx.ctx(), Notification::new(Text::fixed("A title can't be empty")));
        return;
    }
    cx[entry].title = trimmed;
    cx[editing] = false;
}

fn add_comment(cx: &mut Ui<'_>, store: &Store<'_>, entry: &Entry<'_, u32, Issue>, draft: &Input<'static, String>) {
    let text = core::mem::take(&mut cx[draft]);
    if text.trim().is_empty() { return; }
    let me = store.me;
    cx[entry].comments.push(Comment { author: me, text });
}

/// The issue in a window of its own: the same shared record, so it follows
/// edits made in the main window.
fn window_view<'b>(cx: &mut Ui<'b>, data: Data, id: u32) -> View<'b> {
    let issues = cx.shared(&data.issues);
    if cx.ctx().get(issues, &id).is_none() { return label(Text::fixed("No such issue")).into() }
    let entry: &'b Entry<'b, u32, Issue> = cx.alloc(Entry::new(issues, id));
    column().p_6().gap_3()
        .child(text(move |cx| craft_ui::rx::Text::data(cx[entry].title.clone())).id(Ids::DetailTitle).text_xl().font_bold())
        .child(text(move |cx| craft_ui::rx::Text::data(format!("{} · {}", cx[entry].status, cx[entry].priority))).id(Ids::DetailStatus).text_sm())
        .child(text(move |cx| craft_ui::rx::Text::data(cx[entry].description.clone())))
        .child(text(move |cx| craft_ui::rx::Text::data(format!("{} comments", cx[entry].comments.len()))).text_sm().text_color(ColorToken::MutedForeground))
        .into()
}
