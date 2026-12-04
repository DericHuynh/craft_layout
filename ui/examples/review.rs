//! craft_ui in one file, for reviewing its public API: a small issue
//! tracker. It is meant to read the way an app would be written; `main`
//! then drives it headless and checks what it claims.
//!
//! Run: `cargo run --example review` (from `ui/`).
//!
//! | Area                          | Where                                              |
//! |-------------------------------|----------------------------------------------------|
//! | Text: typed messages, no strings | `Msg` (`messages!`), `German` (`translations!`) |
//! | Names: enums, never strings   | `Ids`, `Act`                                       |
//! | State: cells, rules, effects  | `app`: `cx.input`, `cx.derive`, `cx.effect`, `cx[h]` |
//! | Models and collections        | `Issue` (`model!`), `cx.keyed`, `cx.entry`, `cx.select` |
//! | Views and regions             | `for_each_in`, `show(..).then(..)`                 |
//! | Styling and conditions        | Tailwind names, `.when(State::Hover, ..)`, tokens  |
//! | Components                    | `TextInput`, `Select` (one and many), `Table`, `Chart`, `Dialog`, `CommandPalette` |
//! | Keys and actions              | `Act` (`keymap::bind`), `.on(Act::NewIssue, ..)`   |
//! | Environment                   | `env::refine(env::Messages::<Msg>::KEY, German, ..)` |
//! | Testing                       | `main`: `Harness`, roles, accessibility tree       |

use craft_ui::keymap::{self, Action};
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, Chart, Column, Command, CommandPalette, Dialog, Select, Table, TextInput};

// --- Words: every visible text is a message ----------------------------------

craft_ui::messages! {
/// What the tracker says. English is written here; other languages are
/// `translations!` checked against these at compile time.
pub enum Msg in msg_views {
    Title => "Issues",
    /// How many are open; translations pick a plural form.
    Open { count: usize } => "{count} open",
    NewIssue => "New issue",
    IssueTitle => "Title",
    Create => "Create",
    Cancel => "Cancel",
    Priority => "Priority",
    Labels => "Labels",
    Status => "Status",
    ByPriority => "Open issues by priority",
    Commands => "Commands",
    CloseAll => "Close every issue",
    /// An issue's title, which is data, shown through a message.
    Named { title: String } => "{title}",
}
}

craft_ui::messages! {
/// How urgent an issue is: a message enum doubles as a value.
pub enum Prio in prio_views { Low => "Low", High => "High", Urgent => "Urgent" }
}

craft_ui::translations! { pub German for Msg as "de" {
    terms { Tracker: "Tracker" }
    Msg::Title => "{-Tracker}",
    Msg::Open { count: n } => plural!(n, one: "{n} offen", other: "{n} offen"),
    Msg::NewIssue => "Neues Ticket",
    Msg::IssueTitle => "Titel",
    Msg::Create => "Anlegen",
    Msg::Cancel => "Abbrechen",
    Msg::Priority => "Priorität",
    Msg::Labels => "Labels",
    Msg::Status => "Status",
    Msg::ByPriority => "Offene Tickets nach Priorität",
    Msg::Commands => "Befehle",
    Msg::CloseAll => "Alle Tickets schließen",
    Msg::Named { title: t } => "{t}",
}}

// --- Names and actions --------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { New, Draft, Table, Count, Palette }
impl Names<kind::Id> for Ids {}

/// What a key can do, bound in the keymap and handled where it applies.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Act { NewIssue, Commands }
impl Action for Act {}

// --- App data -----------------------------------------------------------------

craft_reactive::model! {
    /// An issue. As a model, each field is a handle of its own: a rule that
    /// reads `issue.title` does not run again when `issue.open` changes.
    #[derive(Clone, PartialEq, Debug)]
    pub struct Issue: IssueCells { pub title: String, pub prio: Prio, pub open: bool }
}

/// The tracker.
fn app<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let issues = cx.keyed::<u32, Issue>();
    for (id, title, prio) in [(1, "Crash on save", Prio::Urgent), (2, "Typo in menu", Prio::Low), (3, "Slow search", Prio::High)] {
        cx.insert(issues, id, Issue { title: title.into(), prio, open: true });
    }
    let next = cx.input(4u32);
    // A rule: recomputed when what it read changes, and only then.
    let open = cx.derive(move |cx| cx.iter(issues).filter(|(_, i)| i.open).count());
    // The open ones by id, following the collection per entry.
    let shown = cx.select(issues, |_, i| i.open.then_some(()));
    let (adding, palette) = (cx.input(false), cx.input(false));
    let (draft, prio, labels) = (cx.input(String::new()), cx.input(Some(Prio::High)), cx.input(Vec::<Prio>::new()));
    let selected = cx.input(None::<u32>);
    // An effect: runs after what it reads settles (here, keeps a selection
    // pointing at an open issue).
    cx.effect(move |cx| cx[selected].filter(|id| cx.get(issues, id).is_some_and(|i| i.open)), move |cx, still| if cx[selected] != still { cx[selected] = still });

    // What Create does; a plain context, so any scope's handler can call it.
    let create = move |cx: &mut Ctx| {
        let id = cx[next];
        cx[next] += 1;
        let title = core::mem::take(&mut cx[draft]);
        let prio = cx[prio].clone().unwrap_or(Prio::Low);
        cx.insert(issues, id, Issue { title, prio, open: true });
        cx[adding] = false;
    };

    column().p_6().gap_4()
        // Keys bound in the keymap, handled here.
        .on(Act::NewIssue, move |cx, _| cx[adding] = true)
        .on(Act::Commands, move |cx, _| cx[palette] = true)
        .child(row().items_center().gap_3()
            .child(div().text_2xl().font_bold().child(label(Msg::Title)))
            .child(div().text_sm().text_color(ColorToken::MutedForeground).id(Ids::Count).child(text(move |cx| Msg::Open { count: cx[open] })))
            .item(div(), |it| it.flex_1())
            .child(Button::new(Msg::NewIssue).primary().id(Ids::New).on_click(move |cx| cx[adding] = true)))
        // A table of the open issues: rows keyed by id, sortable columns.
        .child(div().h(px(220.0)).rounded_lg().border_1().border_color(Sides::ALL, ColorToken::Border).overflow_hidden()
            .child(Table::new(move |cx| cx.iter(issues).filter(|(_, i)| i.open).map(|(&id, i)| (id, i.clone())).collect::<Vec<_>>(), |(id, _): &(u32, Issue)| *id)
                .label(Msg::Title).id(Ids::Table).selected(selected).on_activate(move |cx, (id, _)| {
                    // An entry's cells: one field written, its readers alone run.
                    let issue = cx.entry(issues, *id);
                    cx[issue.open] = false;
                })
                .column(Column::new(Msg::IssueTitle, |_, (_, i): &(u32, Issue)| Msg::Named { title: i.title.clone() }).sort_by_key(|(_, i): &(u32, Issue)| i.title.clone()).width(240.0))
                .column(Column::new(Msg::Priority, |_, (_, i): &(u32, Issue)| i.prio.clone()).sort_by_key(|(_, i): &(u32, Issue)| i.prio.clone() as u8).width(140.0))))
        // A chart that follows the collection.
        .child(div().h(px(180.0)).child(Chart::bar(move |cx| [Prio::Low, Prio::High, Prio::Urgent].map(|p| {
            let n = cx.iter(issues).filter(|(_, i)| i.open && i.prio == p).count() as f32;
            (p, n)
        }).to_vec(), |_, (p, _): &(Prio, f32)| p.clone(), |&(_, n)| n).label(Msg::ByPriority)))
        // A row per open issue, each reading its own entry's title.
        .child(column().gap_1().child(for_each_in(shown).row(move |row| {
            let issue = row.cx.entry(issues, *row.item.key());
            div().px_2().rounded_md().when(State::Hover, |s| s.bg(ColorToken::Accent))
                .child(text(move |cx| Msg::Named { title: cx[issue.title].clone() })).into()
        })))
        // A dialog shown while `adding` holds.
        .child(Dialog::new(adding).title(Msg::NewIssue).content(move |_| column().gap_3()
            .child(TextInput::new(draft).label(Msg::IssueTitle).id(Ids::Draft).on_submit(move |cx| create(cx)))
            .child(Select::labeled(prio, |_, p: &Prio| p.clone()).items([Prio::Low, Prio::High, Prio::Urgent]).placeholder(Msg::Priority))
            .child(Select::labeled(labels, |_, p: &Prio| p.clone()).items([Prio::Low, Prio::High, Prio::Urgent]).cleanable().placeholder(Msg::Labels))
            .into())
            .footer(move |_| row().gap_2()
                .child(Button::new(Msg::Cancel).outline().on_click(move |cx| cx[adding] = false))
                .child(Button::new(Msg::Create).primary().disabled(move |cx| cx[draft].trim().is_empty()).on_click(move |cx| create(cx))).into()))
        // A command palette: actions and closures, searched by name.
        .child(CommandPalette::new(palette).id(Ids::Palette).commands([
            Command::action(Msg::NewIssue, Act::NewIssue),
            Command::new(Msg::CloseAll, move |cx| {
                let ids: Vec<u32> = cx.iter(issues).map(|(&id, _)| id).collect();
                for id in ids { let issue = cx.entry(issues, id); cx[issue.open] = false; }
            }),
        ]))
        .into()
}

// --- Checked, headless --------------------------------------------------------

fn main() {
    keymap::bind(craft_ui::shortcut!("mod-n"), Act::NewIssue);
    keymap::bind(craft_ui::shortcut!("mod-k"), Act::Commands);
    let mut ui = Harness::rx(900.0, 700.0, app);
    assert_eq!(ui.text(Ids::Count), "3 open");

    // A new issue through the dialog, found by role and message.
    ui.click(Ids::New);
    ui.click(Ids::Draft);
    ui.type_text("Dark mode");
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Count), "4 open");
    assert!(ui.exists("Dark mode"));

    // Enter on a selected row closes that issue through its entry.
    ui.click("Typo in menu");
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Count), "3 open");

    // The palette, by its shortcut; a command by typing its name.
    ui.click(Ids::Count);
    ui.press_with(Key::Char('k'), Modifiers { control: true, ..Modifiers::default() });
    ui.type_text("close every");
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Count), "0 open");

    // The same app in German: the environment, not the code, changes.
    let german = Harness::rx(900.0, 700.0, |_| env::refine(env::Messages::<Msg>::KEY, German, app));
    assert_eq!(german.text(Ids::Count), "3 offen");
    assert!(german.exists("Tracker"));
    println!("review: every check passed");
}
