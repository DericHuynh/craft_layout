//! A task list: a store edited in place, a keyed list whose rows survive
//! reorders and filters, counts derived with memos, and an input that adds
//! on Enter.

use crate::ui::t;
use alloc::vec;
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
    Filters,
    NewTask,
    Add,
    Clear,
    Toggle(u32),
    Delete(u32),
}

impl craft_ui::name::IdKey for Ids {}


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
    fn tag(self) -> rx::components::Tag {
        use rx::components::Tag;
        match self {
            Priority::Low => Tag::message(M::Low),
            Priority::Normal => Tag::message(M::Normal).info(),
            Priority::High => Tag::message(M::High).danger(),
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

/// The page: the tasks are the app's (the sidebar counts them), so they
/// outlive the page.
pub fn page<'b>(cx: &mut rx::Ui<'b>, tasks: &'b rx::Input<'static, Vec<Task>>) -> rx::View<'b> {
    use crate::ui::rx::{caption, card, heading};
    use rx::components::{Button, ButtonGroup, Separator};
    let draft = cx.input(String::new());
    let filter = cx.input(Filter::All);
    let shown = cx.derive(move |cx| cx[tasks].iter().filter(|task| cx[filter].keeps(task)).cloned().collect::<Vec<Task>>());
    let done = cx.derive(move |cx| cx[tasks].iter().filter(|task| task.done).count());
    // Shared by the Add button and Enter in the field.
    let add = move |cx: &mut rx::Ctx| {
        let title = String::from(cx[draft].trim());
        if title.is_empty() {
            return;
        }
        let id = cx[tasks].iter().map(|task| task.id).max().unwrap_or(0) + 1;
        cx[tasks].push(Task { id, title, done: false, priority: Priority::Normal });
        cx[draft] = String::new();
    };
    let filters = Filter::ALL.into_iter().fold(ButtonGroup::new().id(Ids::Filters).outline().selected(filter), |group, this| group.option(this, Button::message(this.label())));
    let list = rx::div().gap_1().child(rx::each(move |cx| cx[shown].clone(), |task: &Task| task.id, move |row| task_row(row.cx, tasks, row.item)));
    rx::div()
        .gap_6()
        .child(heading(M::Title, M::Subtitle))
        .child(
            card()
                .child(
                    rx::row().items_center()
                        .gap_2()
                        .on_key_down(move |cx, event| if event.is(Key::Enter) { add(cx.ctx()) })
                        .item(rx::div().child(rx::components::TextInput::new(draft).id(Ids::NewTask).placeholder(&t(M::WhatNeedsDoing)).label(&t(M::NewTask))), |it| it.flex_1())
                        .child(Button::message(M::Add).id(Ids::Add).icon(IconName::Plus).primary().on_click(move |cx| add(cx.ctx()))),
                )
                .child(
                    rx::row().items_center()
                        .justify_between()
                        .child(filters)
                        .child(caption(rx::text(move |cx| t(M::DoneOf(cx[done], cx[tasks].len()))))),
                )
                .child(Separator::horizontal())
                .child(rx::show(move |cx| cx[shown].is_empty(), |_| {
                    rx::div().items_center().gap_2().py_8().child(rx::icon(IconName::Inbox).size(px(28.0)).text_color(colors().muted_foreground)).child(caption(rx::msg(M::NothingHere))).into()
                }))
                .child(list)
                .child(
                    rx::row().items_center().justify_end().child(
                        Button::message(M::ClearCompleted).id(Ids::Clear)
                            .ghost()
                            .with_size(Size::Small)
                            .disabled(move |cx| cx[done] == 0)
                            .on_click(move |cx| cx[tasks].retain(|task| !task.done)),
                    ),
                ),
        )
        .into()
}

/// One task. It edits the tasks by its id, so it needs nothing but them and
/// its own item.
fn task_row<'c, 'b: 'c>(cx: &mut rx::Sub<'c, 'b>, tasks: &'b rx::Input<'static, Vec<Task>>, task: &'c rx::Input<'static, Task>) -> rx::View<'c> {
    use rx::components::Button;
    let id = cx.ctx()[task].id;
    let edit = move |cx: &mut rx::Ctx, f: fn(&mut Task)| {
        if let Some(task) = cx[tasks].iter_mut().find(|task| task.id == id) { f(task); }
    };
    let done = move |cx: &rx::Ctx| cx[task].done;
    // The delete button shows on the row's hover, and while the keyboard is
    // on it: cells the row's and the button's own handlers set.
    let hovered = cx.input(false);
    let focused = cx.input(false);
    rx::row().items_center()
        .gap_3()
        .px_2()
        .py_2()
        .rounded_md()
        .hover(|s| s.bg(colors().accent))
        .on_hover(move |cx, on| cx[hovered] = on)
        .child(
            rx::button()
                .id(Ids::Toggle(id))
                .role(craft_ui::a11y::Role::Checkbox)
                .state(craft_ui::a11y::State::Checked, move |cx| done(cx))
                .focusable()
                .size_5()
                .rounded_md()
                .border_1()
                .flex_row()
                .items_center()
                .justify_center()
                .style_with(move |cx, s| if done(cx) { s.bg(colors().primary).border_color(colors().primary).text_color(colors().primary_foreground) } else { s.border_color(colors().border) })
                .on_click(move |cx| edit(cx.ctx(), |task| task.done = !task.done))
                .child(rx::show(move |cx| done(cx), |_| rx::icon(IconName::Check).size(px(12.0)).into())),
        )
        .item(rx::div().text_sm().style_with(move |cx, s| if done(cx) { s.line_through().text_color(colors().muted_foreground) } else { s }).child(rx::text(move |cx| cx[task].title.clone())), |it| it.flex_1())
        .child(rx::components::with_tooltip(
            rx::button().aria_label(&t(M::ChangePriority))
                .on_click(move |cx| edit(cx.ctx(), |task| task.priority = task.priority.next()))
                .child(rx::keyed(move |cx| vec![(cx[task].priority as u8, ())], move |row| { let p = row.cx.ctx()[task].priority; p.tag().into() })),
            &t(M::ChangePriority),
        ))
        .child(
            rx::div()
                .style_with(move |cx, s| s.opacity(if cx[hovered] || cx[focused] { 1.0 } else { 0.0 }))
                .on_focus(move |cx, on| cx[focused] = on)
                .child(Button::new("").id(Ids::Delete(id)).icon(IconName::Trash).ghost().with_size(Size::XSmall).tooltip(&t(M::Delete)).on_click(move |cx| cx[tasks].retain(|task| task.id != id))),
        )
        .into()
}
