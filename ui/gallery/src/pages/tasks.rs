//! A task list: a store edited in place, a keyed list whose rows survive
//! reorders and filters, counts derived with memos, and an input that adds
//! on Enter.

use crate::ui::{caption, card, heading, t};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::events::Key;
use craft_ui::prelude::*;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Filters,
    NewTask,
    Add,
    Clear,
    Toggle(u32),
    Delete(u32),
}

impl craft_ui::name::IdKey for Ids {}

/// The task row's group: its delete button shows on the row's hover.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Group {
    Row,
}

impl craft_ui::name::GroupKey for Group {}

craft_ui::messages! {
/// What the Tasks page says.
pub enum TasksMsg in tasks_msg_views {
    Title => "Tasks",
    Subtitle => "A store edited in place. Rows are keyed: toggling, filtering and reordering keep each row's element and state.",
    Low => "Low",
    Normal => "Normal",
    High => "High",
    Sketch => "Sketch the onboarding flow",
    Review => "Review the layout benchmarks",
    ReleaseNotes => "Write release notes",
    Plants => "Water the plants",
    All => "All",
    Open => "Open",
    Done => "Done",
    WhatNeedsDoing => "What needs doing?",
    NewTask => "New task",
    Add => "Add",
    DoneOf(usize, usize) => "{0} of {1} done",
    NothingHere => "Nothing here.",
    ClearCompleted => "Clear completed",
    ChangePriority => "Change priority",
    Delete => "Delete",
}
}

use TasksMsg as M;


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Low,
    Normal,
    High,
}

impl Priority {
    fn tag<'a>(self) -> Tag<'a> {
        match self {
            Priority::Low => Tag::secondary().child(text(msg(M::Low))),
            Priority::Normal => Tag::info().child(text(msg(M::Normal))),
            Priority::High => Tag::danger().child(text(msg(M::High))),
        }
    }

    fn next(self) -> Self {
        match self {
            Priority::Low => Priority::Normal,
            Priority::Normal => Priority::High,
            Priority::High => Priority::Low,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub id: u32,
    pub title: String,
    pub done: bool,
    pub priority: Priority,
}

/// The tasks the gallery starts with.
pub fn starter() -> Vec<Task> {
    [(M::Sketch, Priority::High, false), (M::Review, Priority::Normal, true), (M::ReleaseNotes, Priority::Normal, false), (M::Plants, Priority::Low, false)]
        .into_iter()
        .zip(1..)
        .map(|((title, priority, done), id)| Task { id, title: t(title), done, priority })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filter {
    All,
    Open,
    Done,
}

impl Filter {
    const ALL: [Filter; 3] = [Filter::All, Filter::Open, Filter::Done];

    fn keeps(self, task: &Task) -> bool {
        match self {
            Filter::All => true,
            Filter::Open => !task.done,
            Filter::Done => task.done,
        }
    }

    fn label(self) -> TasksMsg {
        match self {
            Filter::All => M::All,
            Filter::Open => M::Open,
            Filter::Done => M::Done,
        }
    }
}

pub fn page<'a>(cx: Cx<'a>, tasks: &'a Store<'_, Vec<Task>>) -> View<'a> {
    let draft = cx.signal(String::new());
    let filter = cx.signal(Filter::All);
    let shown = cx.memo(move || tasks.with(|tasks| tasks.iter().filter(|task| filter.get().keeps(task)).cloned().collect::<Vec<Task>>()));
    let done = cx.memo(move || tasks.with(|tasks| tasks.iter().filter(|task| task.done).count()));
    let total = cx.memo(move || tasks.with(Vec::len));

    // Shared by the Add button and Enter in the field.
    let add: &dyn Fn() = cx.alloc(move || {
        let title = draft.with_untracked(|draft| String::from(draft.trim()));
        if title.is_empty() {
            return;
        }
        tasks.update(move |tasks| {
            let id = tasks.iter().map(|task| task.id).max().unwrap_or(0) + 1;
            tasks.push(Task { id, title, done: false, priority: Priority::Normal });
        });
        draft.set(String::new());
    });

    let filters = Filter::ALL.into_iter().fold(ButtonGroup::new().id(Ids::Filters).outline().selected(filter), |group, this| group.option(this, Button::new().label(msg(this.label()))));

    column()
        .gap_6()
        .child(heading(msg(M::Title), msg(M::Subtitle)))
        .child(
            card()
                .child(
                    row().items_center()
                        .gap_2()
                        .on_key_down(move |event| {
                            if event.is(Key::Enter) {
                                add();
                            }
                        })
                        .item(column().child(TextInput::new(draft).id(Ids::NewTask).placeholder(t(M::WhatNeedsDoing)).label(t(M::NewTask))), |it| it.flex_1())
                        .child(Button::new().id(Ids::Add).label(msg(M::Add)).icon(IconName::Plus).primary().on_click(move |_| add())),
                )
                .child(
                    row().items_center()
                        .justify_between()
                        .child(filters)
                        .child(caption(move || t(M::DoneOf(done.get(), total.get())))),
                )
                .child(Separator::horizontal())
                .child(
                    show(move || shown.with(|shown| !shown.is_empty()), move |_| {
                        column().gap_1().child(for_each(move || shown.get(), |task| task.id, move |_, task, _| task_row(tasks, task))).into_view()
                    })
                    .fallback(|_| column().items_center().gap_2().py_8().child(Icon::new(IconName::Inbox).size(px(28.0)).text_color(colors().muted_foreground)).child(caption(msg(M::NothingHere))).into_view()),
                )
                .child(
                    row().items_center().justify_end().child(
                        Button::new().id(Ids::Clear)
                            .label(msg(M::ClearCompleted))
                            .ghost()
                            .small()
                            .disabled(move || done.get() == 0)
                            .on_click(move |_| tasks.update(|tasks| tasks.retain(|task| !task.done))),
                    ),
                ),
        )
        .into_view()
}

/// One task. It edits the store by the task's id, so it needs nothing but
/// the store and its own item.
fn task_row<'a>(tasks: &'a Store<'_, Vec<Task>>, task: &'a ReadSignal<Task>) -> View<'a> {
    let id = task.with_untracked(|task| task.id);
    let edit = move |f: fn(&mut Task)| {
        tasks.update(move |tasks| {
            if let Some(task) = tasks.iter_mut().find(|task| task.id == id) {
                f(task);
            }
        })
    };
    let done = move || task.with(|task| task.done);
    row().items_center()
        .group(Group::Row)
        .gap_3()
        .px_2()
        .py_2()
        .rounded_md()
        .hover(|s| s.bg(colors().accent))
        .child(
            button()
                .id(Ids::Toggle(id))
                .size_5()
                .rounded_md()
                .border_1()
                .flex_row()
                .items_center()
                .justify_center()
                .reactive(move |s| if done() { s.bg(colors().primary).border_color(colors().primary).text_color(colors().primary_foreground) } else { s.border_color(colors().border) })
                .on_click(move |_| edit(|task| task.done = !task.done))
                .child(dynamic(move || done().then(|| Icon::new(IconName::Check).size(px(12.0))))),
        )
        .item(column().text_sm().reactive(move |s| if done() { s.line_through().text_color(colors().muted_foreground) } else { s }).child(text(move || task.with(|task| task.title.clone()))), |it| it.flex_1())
        .child(button().on_click(move |_| edit(|task| task.priority = task.priority.next())).child(dynamic(move || task.with(|task| task.priority).tag())).tooltip(t(M::ChangePriority)))
        .child(
            column()
                .opacity(0.0)
                // Shown on the row's hover, and while the keyboard is on it.
                .group_hover(Group::Row, |s| s.opacity(1.0))
                .group_focus_within(Group::Row, |s| s.opacity(1.0))
                .child(Button::new().id(Ids::Delete(id)).icon(IconName::Trash).ghost().xsmall().tooltip(msg(M::Delete)).on_click(move |_| tasks.update(move |tasks| tasks.retain(|task| task.id != id)))),
        )
        .into_view()
}
