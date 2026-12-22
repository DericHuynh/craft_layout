//! A task list: a store edited in place, a keyed list whose rows survive
//! reorders and filters, counts derived with memos, and an input that adds
//! on Enter.

use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::{IconName, Size};
use craft_ui::events::Key;
use craft_ui::prelude::*;
use craft_ui::rx;

#[cfg(all(feature = "rule-reload", debug_assertions, target_os = "linux"))]
#[path = "task_rules.rs"]
mod task_rules;

#[cfg(all(feature = "rule-reload", debug_assertions, target_os = "linux"))]
mod live {
    use super::task_rules;
    use craft_ui::hot::{Rule, Watcher};

    pub(super) static COUNT: Rule = Rule::new(
        "gallery.tasks.count", 1, "count", ["done", "present"], task_rules::count,
    );
    pub(super) static UPPERCASE: Rule = Rule::new(
        "gallery.tasks.uppercase", 1, "uppercase", ["_bytes", "_rows"], task_rules::uppercase,
    );

    /// Watch a trusted local copy of the Tasks rules for the gallery.
    ///
    /// # Safety
    /// Follow the source, compiler and lifetime requirements of
    /// [Watcher::start]. The rules must be pure and panic-free.
    pub unsafe fn watch_rules(path: &std::path::Path) -> Result<Watcher, String> {
        // SAFETY: the caller upholds the trusted native source contract.
        unsafe {
            Watcher::start(path, include_str!("task_rules.rs"), &[&COUNT, &UPPERCASE])
        }
    }
}

#[cfg(all(feature = "rule-reload", debug_assertions, target_os = "linux"))]
pub use live::watch_rules;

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
        let (label, tint, text) = match self {
            Priority::Low => (M::Low, colors().muted_foreground, colors().muted_foreground),
            Priority::Normal => (M::Normal, colors().info, colors().foreground),
            Priority::High => (M::High, colors().danger, colors().danger),
        };
        Tag::new(label)
            .bg(tint.opacity(0.10))
            .border_color(Sides::ALL, tint.opacity(0.25))
            .text_color(text)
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
    use rx::components::{Button, ButtonGroup, Progress, Separator, TextInput};
    let draft = cx.input(String::new());
    let filter = cx.input(Filter::All);
    let shown = cx.derive(move |cx| cx[tasks].iter().filter(|task| cx[filter].keeps(task)).cloned().collect::<Vec<Task>>());
    #[cfg(all(feature = "rule-reload", debug_assertions, target_os = "linux"))]
    let uppercase = cx.rule(&live::UPPERCASE);
    #[cfg(all(feature = "rule-reload", debug_assertions, target_os = "linux"))]
    let done = {
        let count = cx.rule(&live::COUNT);
        cx.derive(move |cx| {
            let count = &cx[count];
            cx[tasks].chunks(64).map(|block| {
                let bits = block.iter().enumerate().fold(0, |bits, (i, task)| {
                    bits | ((task.done as u64) << i)
                });
                let present = u64::MAX >> (64 - block.len());
                count.call(bits, present) as usize
            }).sum::<usize>()
        })
    };
    #[cfg(not(all(feature = "rule-reload", debug_assertions, target_os = "linux")))]
    let done = cx.derive(move |cx| cx[tasks].iter().filter(|task| task.done).count());
    // Shared by the Add button and Enter in the field.
    let add = move |cx: &mut rx::Ctx<'b>| {
        let title = String::from(cx[draft].trim());
        #[cfg(all(feature = "rule-reload", debug_assertions, target_os = "linux"))]
        let title = if cx[uppercase].call(title.len() as u64, cx[tasks].len() as u64) != 0 {
            title.to_uppercase()
        } else {
            title
        };
        if title.is_empty() {
            return;
        }
        let id = cx[tasks].iter().map(|task| task.id).max().unwrap_or(0) + 1;
        cx[tasks].push(Task { id, title: TaskTitle::User(title), done: false, priority: Priority::Normal });
        cx[draft] = String::new();
    };
    let filters = Filter::ALL.into_iter().fold(
        ButtonGroup::new().id(Ids::Filters).outline().selected(filter),
        |group, this| group.option(this, Button::new(this.label()).px_2()),
    );
    let completion = rx::row().id(Ids::Progress).items_center().gap_3()
        .child(Progress::fraction(move |cx| Some(cx[done] as f32 / cx[tasks].len().max(1) as f32))
            .label(M::Title)
            .value_text(move |cx| M::DoneOf(cx[done], cx[tasks].len()))
            .w(px(80.0)).h(px(6.0)))
        .child(caption(rx::text(move |cx| M::DoneOf(cx[done], cx[tasks].len()))));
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
                        .child(rx::div().min_w_0().flex_1()
                            .child(TextInput::new(draft).id(Ids::NewTask).placeholder(M::WhatNeedsDoing).label(M::NewTask).with_size(Size::Large)))
                        .child(Button::new(M::Add).id(Ids::Add).icon(IconName::Plus).primary().with_size(Size::Large).on_click(move |cx| add(cx))),
                )
                .child(
                    rx::row().id(Ids::FilterRow).items_center().flex_wrap().gap_2()
                        .justify_between()
                        .child(filters)
                        .child(completion),
                )
                .child(Separator::horizontal())
                .child(rx::show(move |cx| cx[shown].is_empty()).then_element(|_| {
                    rx::div().items_center().gap_2().py_8().child(rx::icon(IconName::Inbox).size(Axes::BOTH, px(28.0)).text_color(colors().muted_foreground)).child(caption(rx::label(M::NothingHere)))
                }))
                .child(list)
                .child(Separator::horizontal())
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
    use rx::components::{Button, Checkbox};
    let id = cx[task].id;
    let done = move |cx: &rx::Ctx<'c>| cx[task].done;
    let checked = Binding::split(done, move |cx, checked| {
        if let Some(task) = cx[tasks].iter_mut().find(|task| task.id == id) {
            task.done = checked;
        }
    });
    rx::row().items_center()
        .gap_2()
        .px_1()
        .py_2()
        .rounded_md()
        .hover(|s| s.bg(colors().list_hover))
        .child(
            rx::div().min_w_0().flex_1()
                .style_with(move |cx, s| if done(cx) { s.line_through().text_color(colors().muted_foreground) } else { s.font_medium() })
                .child(Checkbox::new(checked).id(Ids::Toggle(id)).min_h(px(32.0))
                    .label_with(move |cx| cx[task].title.text())),
        )
        .child(rx::components::with_tooltip(
            rx::button().aria_label(M::ChangePriority).min_h(px(32.0)).justify_center()
                .on(Click, move |cx, _| {
                    if let Some(task) = cx[tasks].iter_mut().find(|task| task.id == id) {
                        task.priority = task.priority.next();
                    }
                })
                .child(dynamic(move |cx| cx[task].priority, |_, priority| priority.tag().into())),
            M::ChangePriority,
        ))
        .child(
            Button::icon_only(IconName::Trash, M::Delete).id(Ids::Delete(id)).ghost()
                .text_color(colors().muted_foreground)
                .hover(|s| s.bg(colors().danger.opacity(0.10)).text_color(colors().danger))
                .on_click(move |cx| cx[tasks].retain(|task| task.id != id)),
        )
}
