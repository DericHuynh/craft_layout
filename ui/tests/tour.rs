//! A tour of craft_ui as it stands: one small task app written the way an
//! app would be, then checked through the test host. Each section names
//! the part of the API it shows.
//!
//! Put it in `ui/tests/tour.rs` and run `cargo test --test tour` from `ui/`.

use craft_ui::keymap::{self, Action};
use craft_ui::prelude::*;
use craft_ui::rx::components::{AlertDialog, Button, Checkbox, Select, TextInput};
use craft_ui::rx::{EntryRow, Row, View};
use craft_ui::shortcut;

// --- Words: messages, never bare strings --------------------------------------

/// The app's words. A variant's English is its text; arguments are named
/// or positional and checked against the text when the app builds.
#[messages]
pub enum Msg {
    #[text("Tasks")] Title,
    #[text("New task")] NewTask,
    #[text("Add")] Add,
    #[text("Open only")] OpenOnly,
    #[text("{0} open")] Open(usize),
    #[text("Nothing to do")] Empty,
    #[text("Clear done")] ClearDone,
    #[text("Remove finished tasks?")] Confirm,
    #[text("Done")] Done,
    #[text("Finished “{title}”")] Finished { title: String },
}

// A translation: a missing message is a non-exhaustive match, so it does
// not compile.
craft_ui::translations! { pub German for Msg as "de" {
    Msg::Title => "Aufgaben",
    Msg::NewTask => "Neue Aufgabe",
    Msg::Add => "Hinzufügen",
    Msg::OpenOnly => "Nur offene",
    Msg::Open(n) => "{n} offen",
    Msg::Empty => "Nichts zu tun",
    Msg::ClearDone => "Erledigte entfernen",
    Msg::Confirm => "Erledigte Aufgaben entfernen?",
    Msg::Done => "Erledigt",
    Msg::Finished { title: t } => "„{t}“ erledigt",
}}

// --- Names: ids, groups, actions, events are enums -----------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Draft, Add, OpenOnly, Order, Count, Last, List, Empty, Clear, Task(u32), Check(u32) }
impl Names<kind::Id> for Ids {}

/// A group: a row's children style themselves on the row's hover.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Card { Row }
impl Names<kind::Group> for Card {}

/// A command with a shortcut, rebindable in the keymap.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Cmd { ToggleOpenOnly }
impl Action for Cmd {}

/// An app event: emitted by a row, heard by the list around it.
#[derive(Clone)]
struct Finished(String);
impl AppEvent for Finished { const BUBBLES: bool = true; }

// --- Environment: a value a subtree provides -----------------------------------

/// How much room rows take; any subtree can provide its own.
struct Spacing;
impl env::EnvKey for Spacing { type Value = f32; fn default() -> f32 { 8.0 } }

// --- State: cells, collections, derived values ----------------------------------

#[derive(Clone, PartialEq, Debug)]
struct Task { title: String, rank: i32, done: bool }

/// A choice shown in a select: a message type too, so each option is
/// translated.
#[messages]
pub enum Order {
    #[text("By rank")] Rank,
    #[text("By title")] Title,
}

// --- A component: a function from the scope to a view ---------------------------

pub fn tasks<'b>(cx: &mut Ui<'b>) -> View<'b> {
    // A keyed collection: a cell per task, so an edit re-runs that task's row.
    let tasks = cx.keyed::<u32, Task>();
    for (id, title) in [(1, "Write the spec"), (2, "Review the API"), (3, "Ship it")] {
        cx.insert(tasks, id, Task { title: title.into(), rank: id as i32 * 10, done: false });
    }
    // Plain cells.
    let draft = cx.input(String::new());
    let next = cx.input(4u32);
    let open_only = cx.input(false);
    let order = cx.input(Some(Order::Rank));
    let confirm = cx.input(false);
    let last = cx.input(None::<String>);
    // Queries over the collection: filtered, sorted, counted, each kept up
    // to date by the entries that changed, not by rebuilding the list.
    let shown = cx.filter(tasks, move |cx, t| !cx[open_only] || !t.done);
    let sorted = cx.sort_by(shown, move |cx, t| match cx[order] { Some(Order::Title) => (0, t.title.clone()), _ => (t.rank, String::new()) });
    let open = cx.filter(tasks, |_, t| !t.done);
    let open = cx.count(open);

    let header = row().items_center().gap_3()
        .child(label(Msg::Title).text_lg().font_semibold())
        // A rule: runs again when `open` changes; the message is
        // translated wherever it shows.
        .child(text(move |cx| Msg::Open(cx[open])).id(Ids::Count).text_sm().text_color(ColorToken::MutedForeground))
        // An item property on the child, as in CSS.
        .child(column().flex_1())
        .child(Select::new(order).id(Ids::Order).items(vec![Order::Rank, Order::Title]).w(px(110.0)));

    let add = row().gap_2()
        // Every component takes the style helpers (`flex_1` here).
        .child(TextInput::new(draft).placeholder(Msg::NewTask).id(Ids::Draft).flex_1())
        .child(Button::new(Msg::Add).primary().id(Ids::Add)
            .disabled(move |cx| cx[draft].trim().is_empty())
            .on_click(move |cx| {
                let id = cx[next];
                cx[next] += 1;
                let title = core::mem::take(&mut cx[draft]);
                cx.insert(tasks, id, Task { title, rank: id as i32 * 10, done: false });
            }));

    // One row per shown task. A view takes styles as an element does: a
    // list's style goes to each of its rows.
    let list = for_each_in(sorted).row(|EntryRow { cx, item, .. }| task_row(cx, item)).rounded_md();

    column()
        .id(Ids::List)
        // The core setters; Tailwind's names (`p_4`, `gap_3`) lower to them.
        .padding(Sides::ALL, space(4.0)).gap(Axes::BOTH, px(12.0))
        .w(px(420.0)).rounded_xl().border_1().border_color(Sides::ALL, ColorToken::Border).bg(ColorToken::Background)
        // A keymap action handled here (its shortcut is bound in the keymap).
        .on(Cmd::ToggleOpenOnly, move |cx, _| cx[open_only] = !cx[open_only])
        // An app event from any row below.
        .on(listen::<Finished>(), move |cx, e| cx[last] = Some(e.0.clone()))
        .child(header)
        .child(add)
        .child(Checkbox::new(open_only).label(Msg::OpenOnly).id(Ids::OpenOnly))
        .child(show(move |cx| cx[last].clone()).then(|Row { item, .. }| text(move |cx| Msg::Finished { title: cx[item].clone() }).id(Ids::Last).text_sm().into()))
        .child(list)
        // A branch: whichever shows takes the style given to it.
        .child(show(move |cx| cx[open] == 0)
            .then(|_| label(Msg::Empty).id(Ids::Empty).into())
            .text_color(ColorToken::MutedForeground))
        .child(Button::new(Msg::ClearDone).ghost().id(Ids::Clear).on_click(move |cx| cx[confirm] = true))
        // A dialog in the overlay layer, focus kept inside while open.
        .child(AlertDialog::new(confirm).title(Msg::Confirm).ok_text(Msg::ClearDone).danger()
            .on_ok(move |cx| {
                let done: Vec<u32> = cx.iter(tasks).filter(|(_, t)| t.done).map(|(k, _)| *k).collect();
                for id in done { cx.remove(tasks, &id); }
                true
            }))
        .into()
}

/// One task. `item` is the task's own cell: `cx[item]` reads it, and in a
/// handler `cx[item].done = true` writes it.
fn task_row<'c>(cx: &mut Ui<'c>, item: &'c craft_ui::rx::Entry<'_, u32, Task>) -> View<'c> {
    let id = *item.key();
    let gap = env::get(cx, Spacing);
    row().id(Ids::Task(id)).group(Card::Row).items_center().gap(Axes::BOTH, px(gap)).px_3().py_2()
        // Conditions: the element's state, a group's, a cell's.
        .when(State::Hover, |s| s.bg(ColorToken::Accent))
        .when(rule(move |cx| cx[item].done), |s| s.opacity(0.6))
        .child(Checkbox::new(Binding::split(move |cx| cx[item].done, move |cx, done| {
                cx[item].done = done;
                if done { let title = cx[item].title.clone(); cx.emit(Finished(title)); }
            }))
            .accessibility_label(Msg::Done)
            .id(Ids::Check(id)))
        .child(text(move |cx| Text::data(cx[item].title.clone())).flex_1())
        // Shown while the row is hovered: a group condition.
        .child(label(Text::data("⋮")).opacity(0.0).when(State::group(Card::Row, State::Hover), |s| s.opacity(1.0)))
        .into()
}

/// The app: a subtree that provides its own spacing.
fn app<'b>(_: &mut Ui<'b>) -> View<'b> {
    env::provide(Spacing, 6.0, tasks)
}

// --- Checked through the test host --------------------------------------------------

#[test]
fn adds_finishes_filters_and_clears() {
    let mut app = Harness::rx(600.0, 500.0, app);
    assert_eq!(app.text(Ids::Count), "3 open");

    // Typing enables the button; clicking adds a row.
    app.click(Ids::Draft);
    app.type_text("Write the tour");
    app.click(Ids::Add);
    assert_eq!(app.text(Ids::Count), "4 open");
    assert!(app.exists(Ids::Task(4)));

    // Finishing a task: its cell changes, the count follows, and the row's
    // event reaches the list.
    app.click(Ids::Check(2));
    assert_eq!(app.text(Ids::Count), "3 open");
    assert_eq!(app.text(Ids::Last), "Finished “Review the API”");

    // Open only: the finished row leaves the list.
    app.click(Ids::OpenOnly);
    assert!(!app.exists(Ids::Task(2)));
    app.click(Ids::OpenOnly);
    assert!(app.exists(Ids::Task(2)));

    // Clear done, through the dialog.
    app.click(Ids::Clear);
    app.click(craft_ui::a11y::Role::Button.labeled("Clear done"));
    assert!(!app.exists(Ids::Task(2)));
    assert_eq!(app.text(Ids::Count), "3 open");
}

#[test]
fn styles_reach_rows_and_components() {
    let app = Harness::rx(600.0, 500.0, app);
    // The input grows into the row (`flex_1` on a component).
    assert!(app.bounds(Ids::Draft).width > 200.0);
    // Nothing on screen is English written in place.
    assert!(app.untranslated_texts().is_empty());
}

#[test]
fn shows_in_german() {
    let app = Harness::rx(600.0, 500.0, |_| env::refine(env::Messages::<Msg>::KEY, German, app));
    assert_eq!(app.text(Ids::Count), "3 offen");
}

#[test]
fn a_shortcut_runs_an_action() {
    keymap::bind(shortcut!("f6"), Cmd::ToggleOpenOnly);
    let mut app = Harness::rx(600.0, 500.0, app);
    app.click(Ids::Check(1));
    // Focus is in the list, so the action reaches its handler.
    app.press(Key::F(6));
    assert!(!app.exists(Ids::Task(1)), "open only: the finished task is not listed");
    keymap::reset();
}
