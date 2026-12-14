//! The tour again, with the review's fixes that craft_ui already supports.
//! Each fix is marked `Review:` where it is made; the tests at the end
//! check them. Run `cargo test --test tour_review` from `ui/`.

use craft_ui::components::IconName;
use craft_ui::looks::{self, SelectPart};
use craft_ui::prelude::*;
use craft_ui::recipe::{Kit, Look, Recipe};
use craft_ui::rx::components::{AlertDialog, Button, Checkbox, Select, TextInput};
use craft_ui::rx::{EntryRow, Model, Row, View, id_scope, view};
use craft_ui::shortcut;

// --- Words ---------------------------------------------------------------------

#[messages]
pub enum Msg {
    #[text("Tasks")] Title,
    #[text("New task")] NewTask,
    #[text("Add")] Add,
    #[text("Open only")] OpenOnly,
    // Review (plurals): `plural!` chooses by the language's CLDR rules
    // (zero, one, two, few, many, other); see the Polish file below.
    #[text("{0} open")] Open(usize),
    #[text("Nothing to do")] Empty,
    #[text("Clear done")] ClearDone,
    #[text("Remove finished tasks?")] Confirm,
    // Review (two buttons, one name): the dialog's button says what it
    // does, so it is not a second "Clear done".
    #[text("Remove")] Remove,
    // Review (every checkbox named "Done"): each row's controls are named
    // after their task.
    #[text("Mark “{title}” done")] MarkDone { title: String },
    #[text("More for “{title}”")] More { title: String },
    #[text("Finished “{title}”")] Finished { title: String },
    #[text("By rank")] ByRank,
    #[text("By title")] ByTitle,
    #[text("Loaded {0} suggestions")] Loaded(usize),
}

craft_ui::translations! { pub German for Msg as "de" {
    Msg::Title => "Aufgaben",
    Msg::NewTask => "Neue Aufgabe",
    Msg::Add => "Hinzufügen",
    Msg::OpenOnly => "Nur offene",
    Msg::Open(n) => "{n} offen",
    Msg::Empty => "Nichts zu tun",
    Msg::ClearDone => "Erledigte entfernen",
    Msg::Confirm => "Erledigte Aufgaben entfernen?",
    Msg::Remove => "Entfernen",
    Msg::MarkDone { title: t } => "„{t}“ als erledigt markieren",
    Msg::More { title: t } => "Mehr zu „{t}“",
    Msg::Finished { title: t } => "„{t}“ erledigt",
    Msg::ByRank => "Nach Rang",
    Msg::ByTitle => "Nach Titel",
    Msg::Loaded(n) => "{n} Vorschläge geladen",
}}

// Review (plurals): Polish has `few` and `many`, chosen by its rules.
craft_ui::translations! { pub Polish for Msg as "pl" {
    Msg::Title => "Zadania",
    Msg::NewTask => "Nowe zadanie",
    Msg::Add => "Dodaj",
    Msg::OpenOnly => "Tylko otwarte",
    Msg::Open(n) => plural!(n, one: "{n} otwarte", few: "{n} otwarte", many: "{n} otwartych", other: "{n} otwartego"),
    Msg::Empty => "Nic do zrobienia",
    Msg::ClearDone => "Usuń ukończone",
    Msg::Confirm => "Usunąć ukończone zadania?",
    Msg::Remove => "Usuń",
    Msg::MarkDone { title: t } => "Oznacz „{t}” jako ukończone",
    Msg::More { title: t } => "Więcej o „{t}”",
    Msg::Finished { title: t } => "Ukończono „{t}”",
    Msg::ByRank => "Według rangi",
    Msg::ByTitle => "Według tytułu",
    Msg::Loaded(n) => "Wczytano {n}",
}}

// --- Names ------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Draft, Add, OpenOnly, Order, Count, Last, Clear, Suggestions, Compact, Task(u32), Check(u32), More(u32), Title(u32) }
impl Names<kind::Id> for Ids {}

/// Review (ids when a component appears twice): each instance mounts
/// under its own scope, so `Id::new(Board::Mine).child(Ids::Count)` and
/// the team's are different elements.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Board { Mine, Team }
impl Names<kind::Id> for Board {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Card { Row }
impl Names<kind::Group> for Card {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Cmd { ToggleOpenOnly }
impl craft_ui::keymap::Action for Cmd {}

#[derive(Clone)]
struct Finished(String);
impl AppEvent for Finished { const BUBBLES: bool = true; }

/// The room between a row's parts. Review (does the environment update?):
/// read inside a rule, it is tracked, so rows follow a provider that
/// changes (`.provide_rule` below).
struct Spacing;
impl env::EnvKey for Spacing { type Value = f32; fn default() -> f32 { 8.0 } }

// --- State -------------------------------------------------------------------------

#[derive(Model, Clone, PartialEq, Debug)]
struct Task { title: String, rank: i32, done: bool }

/// Review (select options must be messages): a plain domain enum, named
/// with `Select::labeled`. It knows nothing about UI text.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Order { Rank, Title }

/// A sort key that says what it sorts by (rather than a tuple trick).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum SortKey { Rank(i32), Title(String) }

// --- The component ------------------------------------------------------------------

pub fn tasks<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let tasks = cx.keyed::<u32, Task>();
    for (id, title) in [(1, "Write the spec"), (2, "Review the API"), (3, "Ship it")] {
        cx.insert(tasks, id, Task { title: title.into(), rank: id as i32 * 10, done: false });
    }
    let draft = cx.input(String::new());
    let next = cx.input(4u32);
    let open_only = cx.input(false);
    let order = cx.input(Some(Order::Rank));
    let confirm = cx.input(false);
    let last = cx.input(None::<String>);
    let shown = cx.filter(tasks, move |cx, t| !cx[open_only] || !t.done);
    let sorted = cx.sort_by(shown, move |cx, t| match cx[order] {
        Some(Order::Title) => SortKey::Title(t.title.clone()),
        _ => SortKey::Rank(t.rank),
    });
    let open = cx.filter(tasks, |_, t| !t.done);
    let open = cx.count(open);

    // Review (async with `'b`): a task owned by this component, cancelled
    // if it goes; `done` runs back in its scope with a writable `cx`.
    let suggestions = cx.input(None::<usize>);
    cx.task(async { ["Plan the week", "Water the plants"].len() }, move |cx, n| cx[suggestions] = Some(n));

    // Review (one vocabulary): the Tailwind names for spacing and sizes
    // throughout; `px(..)` only where a number is written out.
    let header = row().items_center().gap_3()
        .child(label(Msg::Title).text_lg().font_semibold())
        // Review (can a rule write?): a rule gets `&Ctx`, so it can read
        // cells and not write them: `text(move |cx| { cx[open_only] = true; .. })`
        // does not compile. Handlers get `&mut Ui` and write.
        .child(text(move |cx| Msg::Open(cx[open])).id(Ids::Count).text_sm().text_color(ColorToken::MutedForeground))
        .child(column().flex_1())
        .child(Select::labeled(order, |_, o: &Order| match o { Order::Rank => Msg::ByRank, Order::Title => Msg::ByTitle })
            .items([Order::Rank, Order::Title]).id(Ids::Order).w(px(140.0)));

    let add = row().gap_2()
        .child(TextInput::new(draft).placeholder(Msg::NewTask).id(Ids::Draft).flex_1())
        .child(Button::new(Msg::Add).primary().id(Ids::Add)
            .disabled(move |cx| cx[draft].trim().is_empty())
            .on_click(move |cx| {
                let id = cx[next];
                cx[next] += 1;
                let title = core::mem::take(&mut cx[draft]);
                cx.insert(tasks, id, Task { title, rank: id as i32 * 10, done: false });
            }));

    column()
        .p_4().gap_3().w(px(460.0)).rounded_xl().border_1().border_color(Sides::ALL, ColorToken::Border).bg(ColorToken::Background)
        // Review (the shortcut test changed global state): a binding on
        // this subtree, not in the app's keymap. Nothing to reset, and two
        // tests running at once do not see each other's.
        .shortcut(shortcut!("f6"), Cmd::ToggleOpenOnly)
        .on(Cmd::ToggleOpenOnly, move |cx, _| cx[open_only] = !cx[open_only])
        .on(listen::<Finished>(), move |cx, e| cx[last] = Some(e.0.clone()))
        .child(header)
        .child(add)
        .child(Checkbox::new(open_only).label(Msg::OpenOnly).id(Ids::OpenOnly))
        .child(show(move |cx| cx[last].clone()).then(|Row { item, .. }| text(move |cx| Msg::Finished { title: cx[item].clone() }).id(Ids::Last).text_sm().into()))
        .child(show(move |cx| cx[suggestions]).then(|Row { item, .. }| text(move |cx| Msg::Loaded(cx[item])).id(Ids::Suggestions).text_xs().into()))
        // Review (a list's style silently goes to every row): nothing is
        // styled on the list here; each row styles itself.
        .child(for_each_in(sorted).row(|EntryRow { cx, item, .. }| task_row(cx, item)))
        .child(show(move |cx| cx[open] == 0).then(|_| label(Msg::Empty).into()))
        .child(Button::new(Msg::ClearDone).ghost().id(Ids::Clear).on_click(move |cx| cx[confirm] = true))
        .child(AlertDialog::new(confirm).title(Msg::Confirm).ok_text(Msg::Remove).danger()
            // `true`: close the dialog (the kit's bool; see the list of
            // what is not supported yet).
            .on_ok(move |cx| {
                let done: Vec<u32> = cx.iter(tasks).filter(|(_, t)| t.done).map(|(k, _)| *k).collect();
                for id in done { cx.remove(tasks, &id); }
                true
            }))
        .into()
}

fn task_row<'c>(cx: &mut Ui<'c>, item: &'c craft_ui::rx::Entry<'_, u32, Task>) -> View<'c> {
    let id = *item.key();
    let title = cx.untracked(item).title.clone();
    // The entry's fields, each a cell.
    let t = cx.cells(item);
    // Review (hover-only affordance): shown while the row is hovered or
    // holds focus, so Tab reaches it and shows it.
    let row_active = State::group(Card::Row, State::Hover) | State::group(Card::Row, State::FocusWithin);
    row().id(Ids::Task(id)).group(Card::Row).items_center().px_3().py_2().rounded_md()
        // The environment read in a rule: tracked, so it follows changes.
        .style_with(move |cx, s| s.gap(Axes::BOTH, px(env::get(cx, Spacing))))
        .when(State::Hover, |s| s.bg(ColorToken::Accent))
        .when(rule(move |cx| cx[t.done]), |s| s.opacity(0.6))
        // The field itself, its name following the title, and what the
        // user's ticks also do.
        .child(Checkbox::new(t.done)
            .accessibility_label_with(move |cx| Msg::MarkDone { title: cx[t.title].clone() })
            .on_change(move |cx, &done| if done { let title = cx[t.title].clone(); cx.emit(Finished(title)); })
            .id(Ids::Check(id)))
        .child(text(move |cx| Text::data(cx[t.title].clone())).id(Ids::Title(id)).flex_1())
        // Review (an invisible "⋮" read on every row): a real button, named
        // after its task, shown while the row is hovered or holds focus.
        .child(Button::icon_only(IconName::EllipsisVertical, Msg::More { title }).ghost().compact().id(Ids::More(id))
            .opacity(0.0).when(row_active, |s| s.opacity(1.0)))
        .into()
}

/// Review (styling a component's inner parts): a recipe restyles a kit
/// component's parts in a subtree. Here: the select's trigger.
struct Roomy;
impl Recipe<looks::Select> for Roomy {
    fn look(&self, part: &SelectPart, look: Look) -> Look {
        let look = Recipe::<looks::Select>::look(&Kit, part, look);
        if *part == SelectPart::Trigger { look.h(px(44.0)) } else { look }
    }
}

/// Two boards, each under its own id scope; the team's in a compact
/// spacing that follows a switch, with its select restyled.
fn app<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let compact = cx.input(false);
    column().gap_4()
        .child(Checkbox::new(compact).label(Text::data("Compact")).id(Ids::Compact))
        .child(id_scope(Board::Mine, view(tasks)))
        .child(id_scope(Board::Team, view(tasks))
            .provide_rule(Spacing, move |cx| if cx[compact] { 2.0 } else { 12.0 })
            .refine(env::Looks::<looks::Select>::KEY, Roomy))
        .into()
}

// --- Tests ---------------------------------------------------------------------------

fn mine(id: Ids) -> craft_ui::name::Id { craft_ui::name::Id::new(Board::Mine).child(id) }
fn team(id: Ids) -> craft_ui::name::Id { craft_ui::name::Id::new(Board::Team).child(id) }

#[test]
fn rows_name_their_controls_after_their_task() {
    let app = Harness::rx(700.0, 900.0, app);
    // Each checkbox and button is found by its own name, in any language.
    assert!(app.exists(Role::Checkbox.named(Msg::MarkDone { title: "Ship it".into() })));
    assert!(app.exists(Role::Button.named(Msg::More { title: "Review the API".into() })));
    assert!(app.untranslated_texts().is_empty());
}

#[test]
fn the_row_menu_shows_on_focus_as_well_as_hover() {
    let mut app = Harness::rx(700.0, 900.0, app);
    let opacity = |app: &Harness| app.computed_style(mine(Ids::More(1))).opacity;
    assert_eq!(opacity(&app), 0.0);
    app.click(mine(Ids::Check(1)));
    app.press(Key::Tab);
    assert!(app.is_focused(mine(Ids::More(1))), "Tab reaches it");
    assert_eq!(opacity(&app), 1.0, "and focus within the row shows it");
}

#[test]
fn two_boards_keep_their_own_ids_and_state() {
    let mut app = Harness::rx(700.0, 900.0, app);
    app.click(mine(Ids::Check(2)));
    assert_eq!(app.text(mine(Ids::Count)), "2 open");
    assert_eq!(app.text(team(Ids::Count)), "3 open");
}

#[test]
fn the_dialog_button_is_found_by_its_message() {
    let mut app = Harness::rx(700.0, 900.0, app);
    app.click(mine(Ids::Check(2)));
    app.click(mine(Ids::Clear));
    app.click(Role::Button.named(Msg::Remove));
    assert!(!app.exists(mine(Ids::Task(2))));
}

#[test]
fn a_subtree_shortcut_needs_no_global_keymap() {
    let mut app = Harness::rx(700.0, 900.0, app);
    app.click(mine(Ids::Check(1)));
    app.press(Key::F(6));
    assert!(!app.exists(mine(Ids::Task(1))), "open only, in this board");
    assert!(app.exists(team(Ids::Task(1))), "the other board has its own state");
}

#[test]
fn rows_follow_a_provider_that_changes() {
    let mut app = Harness::rx(700.0, 900.0, app);
    let gap = |app: &Harness| app.bounds(team(Ids::Title(1))).x - {
        let b = app.bounds(team(Ids::Check(1)));
        b.x + b.width
    };
    assert_eq!(gap(&app), 12.0);
    app.click(Ids::Compact);
    assert_eq!(gap(&app), 2.0, "existing rows took the new value");
}

#[test]
fn a_recipe_styles_a_components_part_in_a_subtree() {
    let app = Harness::rx(700.0, 900.0, app);
    assert_eq!(app.bounds(team(Ids::Order)).height, 44.0);
    assert_ne!(app.bounds(mine(Ids::Order)).height, 44.0);
}

#[test]
fn a_style_given_to_a_component_keeps_its_hover() {
    let mut app = Harness::rx(400.0, 200.0, |_| {
        column().p_4().child(Button::new(Msg::Add).id(Ids::Add).bg(rgb(0x2563eb))).into()
    });
    app.hover(Ids::Add);
    let style = app.computed_style(Ids::Add);
    assert!(style.tint.is_some(), "the kit's hover is a tint");
    assert_eq!(style.bg, Some(craft_ui::style::Background::Solid(rgb(0x2563eb).mix(craft_ui::style::Rgba::WHITE, 0.08))), "of the app's own color");
}

#[test]
fn a_task_reports_back_into_its_scope() {
    let mut app = Harness::rx(700.0, 900.0, app);
    app.advance(16.0);
    assert_eq!(app.text(mine(Ids::Suggestions)), "Loaded 2 suggestions");
}

#[test]
fn polish_chooses_few_and_many() {
    let mut app = Harness::rx(700.0, 900.0, |cx| app(cx).refine(env::Messages::<Msg>::KEY, Polish));
    assert_eq!(app.text(mine(Ids::Count)), "3 otwarte", "few");
    for title in ["Four", "Five"] {
        app.click(mine(Ids::Draft));
        app.type_text(title);
        app.click(mine(Ids::Add));
    }
    assert_eq!(app.text(mine(Ids::Count)), "5 otwartych", "many");
}
