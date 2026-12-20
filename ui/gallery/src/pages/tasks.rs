//! A task list: a store edited in place, a keyed list whose rows survive
//! reorders and filters, counts derived with memos, and an input that adds
//! on Enter.

use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::{IconName, Size};
use craft_ui::events::Key;
use craft_ui::prelude::*;
use craft_ui::rx;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    FilterRow,
    Filters,
    Progress,
    NewTask,
    Add,
    Clear,
    Toggle(u32),
    Delete(u32),
}

impl Names<kind::Id> for Ids {}


/// What the Tasks page says.
#[messages]
pub enum TasksMsg {
    #[text("Tasks")] Title,
    #[text("A store edited in place. Rows are keyed: toggling, filtering and reordering keep each row's element and state.")] Subtitle,
    #[text("Low")] Low,
    #[text("Normal")] Normal,
    #[text("High")] High,
    #[text("Sketch the onboarding flow")] Sketch,
    #[text("Review the layout benchmarks")] Review,
    #[text("Write release notes")] ReleaseNotes,
    #[text("Water the plants")] Plants,
    #[text("All")] All,
    #[text("Open")] Open,
    #[text("Done")] Done,
    #[text("What needs doing?")] WhatNeedsDoing,
    #[text("New task")] NewTask,
    #[text("Add")] Add,
    #[text("{0} of {1} done")] DoneOf(usize, usize),
    #[text("Nothing here.")] NothingHere,
    #[text("Clear completed")] ClearCompleted,
    #[text("Change priority")] ChangePriority,
    #[text("Delete")] Delete,
}

use TasksMsg as M;


#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Low,
    Normal,
    High,
}

impl Priority {
    fn tag(self) -> rx::components::Tag {
        use rx::components::Tag;
        match self {
            Priority::Low => Tag::new(M::Low),
            Priority::Normal => Tag::new(M::Normal).info(),
            Priority::High => Tag::new(M::High).danger(),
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
    title: TaskTitle,
    pub done: bool,
    pub priority: Priority,
}

// Keep starter copy translatable when a user switches languages. Typed
// tasks are user data and must survive a language switch verbatim.
#[derive(Clone, Debug, PartialEq)]
enum TaskTitle { Starter(TasksMsg), User(String) }

impl TaskTitle {
    fn text(&self) -> Text {
        match self {
            Self::Starter(message) => message.clone().into(),
            Self::User(title) => Text::data(title),
        }
    }
}

/// The tasks the gallery starts with.
pub fn starter() -> Vec<Task> {
    [(M::Sketch, Priority::High, false), (M::Review, Priority::Normal, true), (M::ReleaseNotes, Priority::Normal, false), (M::Plants, Priority::Low, false)]
        .into_iter()
        .zip(1..)
        .map(|((title, priority, done), id)| Task { id, title: TaskTitle::Starter(title), done, priority })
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

/// The page: the tasks are the app's (the sidebar counts them), so they
/// outlive the page.
#[view]
pub fn page<'b>(cx: &mut rx::Ui<'b>, tasks: rx::Input<'b, Vec<Task>>) {
    use crate::ui::rx::{caption, card, heading};
    use rx::components::{Button, ButtonGroup, Separator};
    let draft = cx.input(String::new());
    let filter = cx.input(Filter::All);
    let shown = cx.derive(move |cx| cx[tasks].iter().filter(|task| cx[filter].keeps(task)).cloned().collect::<Vec<Task>>());
    let done = cx.derive(move |cx| cx[tasks].iter().filter(|task| task.done).count());
    // Shared by the Add button and Enter in the field.
    let add = move |cx: &mut rx::Ctx<'b>| {
        let title = String::from(cx[draft].trim());
        if title.is_empty() {
            return;
        }
        let id = cx[tasks].iter().map(|task| task.id).max().unwrap_or(0) + 1;
        cx[tasks].push(Task { id, title: TaskTitle::User(title), done: false, priority: Priority::Normal });
        cx[draft] = String::new();
    };
    let filters = Filter::ALL.into_iter().fold(ButtonGroup::new().id(Ids::Filters).compact().outline().selected(filter), |group, this| group.option(this, Button::new(this.label())));
    let list = rx::div().gap_1().child(for_each(move |cx| cx[shown].clone()).key(|task: &Task| task.id).row(move |row| task_row(row.cx, tasks, row.item)));
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        .child(
            card()
                .child(
                    rx::row().items_center()
                        .gap_2()
                        .on(KeyDown, move |cx, event| if event.is(Key::Enter) { add(cx) })
                        .child(rx::div().child(rx::components::TextInput::new(draft).id(Ids::NewTask).placeholder(M::WhatNeedsDoing).label(M::NewTask)).flex_1())
                        .child(Button::new(M::Add).id(Ids::Add).icon(IconName::Plus).primary().on_click(move |cx| add(cx))),
                )
                .child(
                    rx::row().id(Ids::FilterRow).items_center().flex_wrap().gap_2()
                        .justify_between()
                        .child(filters)
                        .child(caption(rx::text(move |cx| M::DoneOf(cx[done], cx[tasks].len()))).id(Ids::Progress)),
                )
                .child(Separator::horizontal())
                .child(rx::show(move |cx| cx[shown].is_empty()).then_element(|_| {
                    rx::div().items_center().gap_2().py_8().child(rx::icon(IconName::Inbox).size(Axes::BOTH, px(28.0)).text_color(colors().muted_foreground)).child(caption(rx::label(M::NothingHere)))
                }))
                .child(list)
                .child(
                    rx::row().items_center().justify_end().child(
                        Button::new(M::ClearCompleted).id(Ids::Clear)
                            .ghost()
                            .with_size(Size::Small)
                            .disabled(move |cx| cx[done] == 0)
                            .on_click(move |cx| cx[tasks].retain(|task| !task.done)),
                    ),
                ),
        )
}

/// One task. It edits the tasks by its id, so it needs nothing but them and
/// its own item.
#[view]
fn task_row<'c, 'b: 'c>(cx: &mut rx::Sub<'c, 'b>, tasks: rx::Input<'b, Vec<Task>>, task: rx::Input<'c, Task>) {
    use rx::components::Button;
    let id = cx[task].id;
    let edit = move |cx: &mut rx::Ctx<'c>, f: fn(&mut Task)| {
        if let Some(task) = cx[tasks].iter_mut().find(|task| task.id == id) { f(task); }
    };
    let done = move |cx: &rx::Ctx<'c>| cx[task].done;
    // The delete button shows on the row's hover, and while the keyboard is
    // on it: cells the row's and the button's own handlers set.
    let hovered = cx.input(false);
    let focused = cx.input(false);
    rx::row().items_center()
        .gap_3()
        .px_2()
        .py_2()
        .rounded_md()
        .when(State::Hover, |s| s.bg(colors().accent))
        .on(Hover, move |cx, &on| cx[hovered] = on)
        .child(
            rx::button()
                .id(Ids::Toggle(id))
                .role(craft_ui::a11y::Role::Checkbox)
                .aria_label_with(move |cx| cx[task].title.text())
                .state(craft_ui::a11y::State::Checked, move |cx| done(cx))
                .focusable()
                .size_5()
                .rounded_md()
                .border_1()
                .flex_row()
                .items_center()
                .justify_center()
                .style_with(move |cx, s| if done(cx) { s.bg(colors().primary).border_color(Sides::ALL, colors().primary).text_color(colors().primary_foreground) } else { s.border_color(Sides::ALL, colors().border) })
                .on(Click, move |cx, _| edit(cx, |task| task.done = !task.done))
                .child(rx::show(move |cx| done(cx)).then_element(|_| rx::icon(IconName::Check).size(Axes::BOTH, px(12.0)))),
        )
        .child(rx::div().text_sm().style_with(move |cx, s| if done(cx) { s.line_through().text_color(colors().muted_foreground) } else { s }).child(rx::text(move |cx| cx[task].title.text())).flex_1())
        .child(rx::components::with_tooltip(
            rx::button().aria_label(M::ChangePriority)
                .on(Click, move |cx, _| edit(cx, |task| task.priority = task.priority.next()))
                .child(dynamic(move |cx| cx[task].priority, |_, priority| priority.tag().into())),
            M::ChangePriority,
        ))
        .child(
            rx::div()
                .style_with(move |cx, s| s.opacity(if cx[hovered] || cx[focused] { 1.0 } else { 0.0 }))
                .on(Focus, move |cx, &on| cx[focused] = on)
                .child(Button::icon_only(IconName::Trash, M::Delete).id(Ids::Delete(id)).ghost().with_size(Size::XSmall).on_click(move |cx| cx[tasks].retain(|task| task.id != id))),
        )
}
