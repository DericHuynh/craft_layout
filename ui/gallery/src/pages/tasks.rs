//! A task list: a store edited in place, a keyed list whose rows survive
//! reorders and filters, counts derived with memos, and an input that adds
//! on Enter.

use crate::ui::{caption, card, heading};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::events::Key;
use craft_ui::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Low,
    Normal,
    High,
}

impl Priority {
    fn tag<'a>(self) -> Tag<'a> {
        match self {
            Priority::Low => Tag::secondary().child("Low"),
            Priority::Normal => Tag::info().child("Normal"),
            Priority::High => Tag::danger().child("High"),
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
    [("Sketch the onboarding flow", Priority::High, false), ("Review the layout benchmarks", Priority::Normal, true), ("Write release notes", Priority::Normal, false), ("Water the plants", Priority::Low, false)]
        .into_iter()
        .zip(1..)
        .map(|((title, priority, done), id)| Task { id, title: title.into(), done, priority })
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

    fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Open => "Open",
            Filter::Done => "Done",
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

    let filters = Filter::ALL.into_iter().fold(ButtonGroup::new("filters").outline(), |group, this| group.child(Button::new(this.label()).label(this.label()).selected(move || filter.get() == this)));

    v_flex()
        .gap_6()
        .child(heading("Tasks", "A store edited in place. Rows are keyed: toggling, filtering and reordering keep each row's element and state."))
        .child(
            card()
                .child(
                    h_flex()
                        .gap_2()
                        .on_key_down(move |event| {
                            if event.is(Key::Enter) {
                                add();
                            }
                        })
                        .child(div().flex_1().child(TextInput::new("new-task", draft).placeholder("What needs doing?").label("New task")))
                        .child(Button::new("add").label("Add").icon(IconName::Plus).primary().on_click(move |_| add())),
                )
                .child(
                    h_flex()
                        .justify_between()
                        .child(filters.on_click(move |index| filter.set(Filter::ALL[index])))
                        .child(caption(move || format!("{} of {} done", done.get(), total.get()))),
                )
                .child(Separator::horizontal())
                .child(
                    show(move || shown.with(|shown| !shown.is_empty()), move |_| {
                        v_flex().gap_1().child(for_each(move || shown.get(), |task| task.id, move |_, task, _| row(tasks, task))).into_view()
                    })
                    .fallback(|_| v_flex().items_center().gap_2().py_8().child(Icon::new(IconName::Inbox).size(px(28.0)).text_color(colors().muted_foreground)).child(caption("Nothing here.")).into_view()),
                )
                .child(
                    h_flex().justify_end().child(
                        Button::new("clear")
                            .label("Clear completed")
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
fn row<'a>(tasks: &'a Store<'_, Vec<Task>>, task: &'a ReadSignal<Task>) -> View<'a> {
    let id = task.with_untracked(|task| task.id);
    let edit = move |f: fn(&mut Task)| {
        tasks.update(move |tasks| {
            if let Some(task) = tasks.iter_mut().find(|task| task.id == id) {
                f(task);
            }
        })
    };
    let done = move || task.with(|task| task.done);
    h_flex()
        .group("row")
        .gap_3()
        .px_2()
        .py_2()
        .rounded_md()
        .hover(|s| s.bg(colors().accent))
        .child(
            button()
                .id(format!("toggle-{id}"))
                .size_5()
                .rounded_md()
                .border_1()
                .flex()
                .items_center()
                .justify_center()
                .reactive(move |s| if done() { s.bg(colors().primary).border_color(colors().primary).text_color(colors().primary_foreground) } else { s.border_color(colors().border) })
                .on_click(move |_| edit(|task| task.done = !task.done))
                .child(dynamic(move || done().then(|| Icon::new(IconName::Check).size(px(12.0))))),
        )
        .child(div().flex_1().text_sm().reactive(move |s| if done() { s.line_through().text_color(colors().muted_foreground) } else { s }).child(text(move || task.with(|task| task.title.clone()))))
        .child(button().on_click(move |_| edit(|task| task.priority = task.priority.next())).child(dynamic(move || task.with(|task| task.priority).tag())).tooltip("Change priority"))
        .child(
            div()
                .opacity(0.0)
                .group_hover("row", |s| s.opacity(1.0))
                .child(Button::new(format!("delete-{id}")).icon(IconName::Trash).ghost().xsmall().tooltip("Delete").on_click(move |_| tasks.update(move |tasks| tasks.retain(|task| task.id != id)))),
        )
        .into_view()
}
