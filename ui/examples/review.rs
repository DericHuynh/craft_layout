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
//! | Models and collections        | `Issue` (`model!`), `cx.keyed`, `cx.entry`, `cx.filter` |
//! | Views and regions             | `for_each_in`, `show(..).then(..)`                 |
//! | Styling and conditions        | Tailwind names, `.when(State::Hover, ..)`, tokens  |
//! | Components                    | `TextInput`, `Select` (one and many), `Table`, `Chart`, `Dialog`, `CommandPalette` |
//! | Keys and actions              | `Act` (`keymap::bind`), `.on(Act::NewIssue, ..)`   |
//! | Environment                   | `env::refine(env::Messages::<Msg>::KEY, German, ..)` |
//! | Organizing a feature          | `Tracker`: a `Copy` struct of handles with methods |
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
}}

craft_ui::translations! { pub GermanPrio for Prio as "de" {
    Prio::Low => "Niedrig",
    Prio::High => "Hoch",
    Prio::Urgent => "Dringend",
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
    pub struct Issue: IssueCells { pub title: String, pub prio: Prio, pub labels: Vec<Prio>, pub open: bool }
}

const PRIOS: [Prio; 3] = [Prio::Low, Prio::High, Prio::Urgent];

/// The tracker as a feature: a plain struct of handles. Every field is a
/// reference, so it is `Copy` and closures capture it whole; its state is
/// made once in `new`, its logic and views are ordinary methods.
#[derive(Clone, Copy)]
struct Tracker<'b> {
    issues: &'b Keyed<'static, u32, Issue>,
    /// The open ones, following the collection entry by entry.
    shown: &'b Selection<'b, u32, Issue>,
    open: &'b Derived<'static, usize>,
    next: &'b Input<'static, u32>,
    draft: &'b Input<'static, String>,
    prio: &'b Input<'static, Option<Prio>>,
    labels: &'b Input<'static, Vec<Prio>>,
    selected: &'b Input<'static, Option<u32>>,
    adding: &'b Input<'static, bool>,
    palette: &'b Input<'static, bool>,
}

impl<'b> Tracker<'b> {
    fn new(cx: &mut Ui<'b>) -> Self {
        let issues = cx.keyed::<u32, Issue>();
        for (id, title, prio) in [(1, "Crash on save", Prio::Urgent), (2, "Typo in menu", Prio::Low), (3, "Slow search", Prio::High)] {
            cx.insert(issues, id, Issue { title: title.into(), prio, labels: Vec::new(), open: true });
        }
        let selected = cx.input(None::<u32>);
        // An effect: runs after what it reads settles (here, keeps the
        // selection on an open issue).
        cx.effect(move |cx| cx[selected].filter(|id| cx.get(issues, id).is_some_and(|i| i.open)), move |cx, still| if cx[selected] != still { cx[selected] = still });
        Tracker {
            issues,
            shown: cx.filter(issues, |_, i| i.open),
            // A rule: recomputed when what it read changes, and only then.
            open: cx.derive(move |cx| cx.iter(issues).filter(|(_, i)| i.open).count()),
            next: cx.input(4),
            draft: cx.input(String::new()),
            prio: cx.input(Some(Prio::High)),
            labels: cx.input(Vec::new()),
            selected,
            adding: cx.input(false),
            palette: cx.input(false),
        }
    }

    /// A new issue from the dialog's fields; nothing without a title.
    /// Called from the button and from Enter in the field alike. A handler
    /// is one transaction: readers see the issue, the cleared draft and the
    /// closed dialog together.
    fn create(self, cx: &mut Ctx) {
        if cx[self.draft].trim().is_empty() { return; }
        let id = cx[self.next];
        cx[self.next] += 1;
        let title = core::mem::take(&mut cx[self.draft]);
        let prio = cx[self.prio].clone().unwrap_or(Prio::Low);
        let labels = core::mem::take(&mut cx[self.labels]);
        cx.insert(self.issues, id, Issue { title, prio, labels, open: true });
        cx[self.adding] = false;
    }

    fn close(self, cx: &mut Ctx, id: u32) {
        // An entry's cells: one field written, its readers alone run.
        let issue = cx.entry(self.issues, id);
        cx[issue.open] = false;
    }

    fn close_all(self, cx: &mut Ctx) {
        let ids: Vec<u32> = cx.iter(self.issues).map(|(&id, _)| id).collect();
        for id in ids { self.close(cx, id); }
    }

    fn header(self) -> View<'b> {
        row().items_center().gap_3()
            .child(label(Msg::Title).text_2xl().font_bold())
            .child(text(move |cx| Msg::Open { count: cx[self.open] }).text_sm().text_color(ColorToken::MutedForeground).id(Ids::Count))
            .child(spacer())
            .child(Button::new(Msg::NewIssue).primary().id(Ids::New).action(Act::NewIssue))
            .into()
    }

    /// The open issues, straight from the selection: rows keyed by id,
    /// each cell following its own entry, sortable columns, Enter closes.
    fn table(self) -> View<'b> {
        div().h(px(220.0)).rounded_lg().border_1().border_color(Sides::ALL, ColorToken::Border).overflow_hidden()
            .child(Table::new(self.shown)
                .label(Msg::Title).id(Ids::Table).selected(self.selected)
                .on_activate(move |cx, id| self.close(cx, *id))
                // User data is shown as data, not through a message.
                .column(Column::new(Msg::IssueTitle, |_, i: &Issue| Text::data(i.title.clone())).sort_by_key(|i: &Issue| i.title.clone()).width(px(240.0)))
                .column(Column::new(Msg::Priority, |_, i: &Issue| i.prio.clone()).sort_by_key(|i: &Issue| PRIOS.iter().position(|p| *p == i.prio)).width(px(140.0))))
            .into()
    }

    /// Open issues per priority, counted in one pass.
    fn chart(self) -> View<'b> {
        let counts = move |cx: &Ctx| {
            let mut n = [0.0f32; 3];
            for (_, i) in cx.iter(self.issues).filter(|(_, i)| i.open) { n[PRIOS.iter().position(|p| *p == i.prio).unwrap_or(0)] += 1.0; }
            PRIOS.iter().cloned().zip(n).collect::<Vec<_>>()
        };
        div().h(px(180.0)).child(Chart::bar(counts, |_, (p, _): &(Prio, f32)| p.clone(), |&(_, n)| n).label(Msg::ByPriority)).into()
    }

    /// A row per open issue, each reading its own entry's title alone.
    fn list(self) -> View<'b> {
        column().gap_1().child(for_each_in(self.shown).row(move |row| {
            let issue = row.cx.entry(self.issues, *row.item.key());
            text(move |cx| Text::data(cx[issue.title].clone()))
                .px_2().rounded_md().when(State::Hover, |s| s.bg(ColorToken::Accent)).into()
        })).into()
    }

    fn dialog(self) -> View<'b> {
        Dialog::new(self.adding).title(Msg::NewIssue)
            .content(move |_| column().gap_3()
                .child(TextInput::new(self.draft).label(Msg::IssueTitle).id(Ids::Draft).on_submit(move |cx| self.create(cx)))
                .child(Select::labeled(self.prio, |_, p: &Prio| p.clone()).items(PRIOS).placeholder(Msg::Priority))
                .child(Select::labeled(self.labels, |_, p: &Prio| p.clone()).items(PRIOS).clearable().placeholder(Msg::Labels))
                .into())
            .footer(move |_| row().gap_2()
                .child(Button::new(Msg::Cancel).outline().on_click(move |cx| cx[self.adding] = false))
                .child(Button::new(Msg::Create).primary().disabled(move |cx| cx[self.draft].trim().is_empty()).on_click(move |cx| self.create(cx)))
                .into())
            .into()
    }

    /// A command palette: actions and closures, searched by name.
    fn palette(self) -> View<'b> {
        CommandPalette::new(self.palette).id(Ids::Palette).commands([
            Command::action(Msg::NewIssue, Act::NewIssue),
            Command::new(Msg::CloseAll, move |cx| self.close_all(cx)),
        ]).into()
    }

    fn view(self) -> View<'b> {
        column().p_6().gap_4()
            // Keys bound in the keymap, handled here.
            .on(Act::NewIssue, move |cx, _| cx[self.adding] = true)
            .on(Act::Commands, move |cx, _| cx[self.palette] = true)
            .child(self.header())
            .child(self.table())
            .child(self.chart())
            .child(self.list())
            .child(self.dialog())
            .child(self.palette())
            .into()
    }
}

fn app<'b>(cx: &mut Ui<'b>) -> View<'b> { Tracker::new(cx).view() }

// --- Checked, headless --------------------------------------------------------

fn main() {
    keymap::bind(craft_ui::shortcut!("mod-n"), Act::NewIssue);
    keymap::bind(craft_ui::shortcut!("mod-k"), Act::Commands);
    let mut ui = Harness::rx(900.0, 700.0, app);
    assert_eq!(ui.text(Ids::Count), "3 open");

    // Enter in an empty title creates nothing (the button is disabled too).
    ui.click(Ids::New);
    ui.click(Ids::Draft);
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Count), "3 open");

    // A new issue through the dialog.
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
    // Each message enum is refined with its own translation.
    let german = Harness::rx(900.0, 700.0, |_| env::refine(env::Messages::<Msg>::KEY, German, |_| env::refine(env::Messages::<Prio>::KEY, GermanPrio, app)));
    assert_eq!(german.text(Ids::Count), "3 offen");
    assert!(german.exists("Tracker"));
    assert!(german.exists("Dringend"));
    // None of the app's message types was shown in English there (leave
    // out GermanPrio and Prio is reported, with a warning).
    assert!(craft_ui::strings::untranslated().iter().all(|u| !u.is::<Msg>() && !u.is::<Prio>()), "{:?}", craft_ui::strings::untranslated());
    println!("review: every check passed");
}
