//! craft_ui in one file, for reviewing its public API: a small issue
//! tracker. It is meant to read the way an app would be written; `main`
//! then drives it headless and checks what it claims.
//!
//! Run: `cargo run --example review` (from `ui/`).
//!
//! | Area                          | Where                                              |
//! |-------------------------------|----------------------------------------------------|
//! | Text: typed messages, no strings | `Msg` (`#[messages]`), `German` (`translations!`) |
//! | Names: enums, never strings   | `Ids`, `Act`                                       |
//! | State: cells, rules, effects  | `Tracker::new`: `cx.input`, `cx.effect`, `cx[h]`   |
//! | Models and collections        | `Issue` (`#[derive(Model)]`), `cx.keyed`, `cx.entry`, `cx.filter`, `cx.count` |
//! | Views and regions             | `for_each_in`, `show(..).then(..)`                 |
//! | Styling and conditions        | Tailwind names, `.when(State::Hover, ..)`, tokens  |
//! | Components                    | `TextInput`, `Select` (one and many), `Table` (field columns), `Chart`, `Dialog`, `CommandPalette` |
//! | Keys and actions              | `Act` (`keymap::bind`, `NamedAction`), `.on(Act::NewIssue, ..)`, `Button::of`, `Command::of` |
//! | Environment                   | `env::refine(env::Translation, German, ..)` (`language_pack!`) |
//! | Organizing a feature          | `Tracker`: a `Copy` struct of handles with methods |
//! | Testing                       | `main`: `Harness`, roles, accessibility tree       |

use craft_ui::keymap::{self, Action};
use craft_ui::rx::NamedAction;
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, Chart, Command, CommandPalette, Dialog, Select, Table, TextInput};
use craft_ui::rx::Model;

// --- Words: every visible text is a message ----------------------------------

/// What the tracker says. English is written here; other languages are
/// `translations!` checked against these at compile time.
#[messages]
pub enum Msg {
    #[text("Issues")] Title,
    /// How many are open; translations pick a plural form.
    #[text("{count} open")] Open { count: usize },
    #[text("New issue")] NewIssue,
    #[text("Title")] IssueTitle,
    #[text("Create")] Create,
    #[text("Cancel")] Cancel,
    #[text("Priority")] Priority,
    #[text("Labels")] Labels,
    #[text("Status")] Status,
    #[text("Open issues by priority")] ByPriority,
    #[text("Commands")] Commands,
    #[text("Close every issue")] CloseAll,
}

/// How urgent an issue is: a message enum doubles as a value.
#[messages]
pub enum Prio {
    #[text("Low")] Low,
    #[text("High")] High,
    #[text("Urgent")] Urgent,
}

craft_ui::translations! { pub GermanMsg for Msg as "de" {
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

// One language's translations, provided together (and checked at compile
// time to be one language).
craft_ui::language_pack! { pub German = GermanMsg, GermanPrio, craft_ui::strings::KitGerman }

// --- Names and actions --------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { New, Draft, Table, Count, Palette }
impl Names<kind::Id> for Ids {}

/// What a key can do, bound in the keymap and handled where it applies.
/// It names itself, so a button or a command made from it shows its words.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Act { NewIssue, Commands }
impl Action for Act {}
impl NamedAction for Act {
    fn label(&self) -> Text { match self { Act::NewIssue => Msg::NewIssue.into(), Act::Commands => Msg::Commands.into() } }
}

// --- App data -----------------------------------------------------------------

/// An issue. As a model, each field is a handle of its own: a rule that
/// reads `issue.title` does not run again when `issue.open` changes.
#[derive(Clone, PartialEq, Debug, Model)]
pub struct Issue { pub title: String, pub prio: Prio, pub labels: Vec<Prio>, pub open: bool }

const PRIOS: [Prio; 3] = [Prio::Low, Prio::High, Prio::Urgent];

/// The tracker as a feature: a plain struct of handles. Every field is a
/// reference, so it is `Copy` and closures capture it whole; its state is
/// made once in `new`, its logic and views are ordinary methods.
#[derive(Clone, Copy)]
struct Tracker<'b> {
    issues: KeyedRef<'b, u32, Issue>,
    /// The open ones, following the collection entry by entry.
    shown: SelectionRef<'b, u32, Issue>,
    open: DerivedRef<'b, usize>,
    next: InputRef<'b, u32>,
    draft: InputRef<'b, String>,
    prio: InputRef<'b, Option<Prio>>,
    labels: InputRef<'b, Vec<Prio>>,
    selected: InputRef<'b, Option<u32>>,
    adding: InputRef<'b, bool>,
    palette: InputRef<'b, bool>,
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
        let shown = cx.filter(issues, |_, i| i.open);
        Tracker {
            issues,
            shown,
            // Kept per changed entry, not counted again on each change.
            open: cx.count(shown),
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
    /// Called from the button and from the dialog's Enter alike. A handler
    /// is one transaction: readers see the issue, the cleared draft and the
    /// closed dialog together.
    fn create<'c>(self, cx: &mut Ctx<'c>) where 'b: 'c {
        if cx[self.draft].trim().is_empty() { return; }
        let id = cx[self.next];
        cx[self.next] += 1;
        let title = core::mem::take(&mut cx[self.draft]);
        let prio = cx[self.prio].clone().unwrap_or(Prio::Low);
        let labels = core::mem::take(&mut cx[self.labels]);
        cx.insert(self.issues, id, Issue { title, prio, labels, open: true });
        cx[self.adding] = false;
    }

    fn close<'c>(self, cx: &mut Ctx<'c>, id: u32) where 'b: 'c {
        // An entry's cells: one field written, its readers alone run.
        // An entry: the readers of this issue alone run.
        let issue = self.issues.entry(id);
        cx[&issue].open = false;
    }

    fn close_all<'c>(self, cx: &mut Ctx<'c>) where 'b: 'c {
        let ids: Vec<u32> = cx.iter(self.issues).map(|(&id, _)| id).collect();
        for id in ids { self.close(cx, id); }
    }

    fn header(self) -> impl IntoView<'b> {
        row().items_center().gap_3().children((
            label(Msg::Title).text_2xl().font_bold(),
            text(move |cx| Msg::Open { count: cx[self.open] }).text_sm().text_color(ColorToken::MutedForeground).id(Ids::Count),
            spacer(),
            // Named by its action, run through it.
            Button::of(Act::NewIssue).primary().id(Ids::New),
        ))
    }

    /// The open issues, straight from the selection: rows keyed by id,
    /// each cell following its own entry, sortable columns, Enter closes.
    fn table(self) -> impl IntoView<'b> {
        div().h(px(220.0)).rounded_lg().border_1().border_color(Sides::ALL, ColorToken::Border).overflow_hidden()
            .child(Table::new(self.shown)
                .label(Msg::Title).id(Ids::Table).selected(self.selected)
                .on_activate(move |cx, id| self.close(cx, *id))
                // A field column: each cell follows that field alone.
                .column(|c| c.field(Msg::IssueTitle, |issue| issue.title).sortable().width(px(240.0)))
                .column(|c| c.text(Msg::Priority, |_, i| i.prio.clone()).sort_by_key(|i| PRIOS.iter().position(|p| *p == i.prio)).width(px(140.0))))
    }

    /// Open issues per priority, counted in one pass.
    fn chart(self) -> impl IntoView<'b> {
        let counts = move |cx: &Ctx<'b>| {
            let mut n = [0.0f32; 3];
            for (_, i) in cx.iter(self.issues).filter(|(_, i)| i.open) { n[PRIOS.iter().position(|p| *p == i.prio).unwrap_or(0)] += 1.0; }
            PRIOS.iter().cloned().zip(n).collect::<Vec<_>>()
        };
        div().h(px(180.0)).child(Chart::bar(counts, |_, (p, _): &(Prio, f32)| p.clone(), |&(_, n)| n).label(Msg::ByPriority))
    }

    /// A row per open issue, each reading its own entry's title alone.
    fn list(self) -> impl IntoView<'b> {
        column().gap_1().child(for_each_in(self.shown).row(move |row| {
            let issue = row.cx.alloc(self.issues.within().entry(*row.item.key()));
            // The user's words, read by reference: no copy at the call.
            text_of(move |cx| &cx[issue].title)
                .px_2().rounded_md().when(State::Hover, |s| s.bg(ColorToken::Accent)).into()
        }))
    }

    /// Enter in the title creates, as the Create button does.
    fn dialog(self) -> impl IntoView<'b> {
        Dialog::new(self.adding).title(Msg::NewIssue)
            .on_submit(move |cx| self.create(cx))
            .content(move |_| column().gap_3().children((
                TextInput::new(self.draft).label(Msg::IssueTitle).id(Ids::Draft),
                // Message enums are items as they are: one, or many.
                Select::new(self.prio).items(PRIOS).placeholder(Msg::Priority),
                Select::new(self.labels).items(PRIOS).clearable().placeholder(Msg::Labels),
            )).into())
            .footer(move |_| row().gap_2().children((
                Button::new(Msg::Cancel).outline().on_click(move |cx| cx[self.adding] = false),
                Button::new(Msg::Create).primary().disabled(move |cx| cx[self.draft].trim().is_empty()).on_click(move |cx| self.create(cx)),
            )).into())
    }

    /// A command palette: actions and closures, searched by name.
    fn palette(self) -> impl IntoView<'b> {
        CommandPalette::new(self.palette).id(Ids::Palette).commands([
            Command::of(Act::NewIssue),
            Command::new(Msg::CloseAll, move |cx| self.close_all(cx)),
        ])
    }

    fn view(self) -> impl IntoView<'b> {
        column().p_6().gap_4()
            // Keys bound in the keymap, handled here.
            .on(Act::NewIssue, move |cx, _| cx[self.adding] = true)
            .on(Act::Commands, move |cx, _| cx[self.palette] = true)
            .children((self.header(), self.table(), self.chart(), self.list(), self.dialog(), self.palette()))
    }
}

fn app<'b>(cx: &mut Ui<'b>) -> View<'b> { Tracker::new(cx).view().into_view() }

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
    let german = Harness::rx(900.0, 700.0, |_| env::refine(env::Translation, German, app));
    assert_eq!(german.text(Ids::Count), "3 offen");
    assert!(german.exists("Tracker"));
    assert!(german.exists("Dringend"));
    // Nothing was shown in English there, the kit's own words included
    // (leave out GermanPrio and Prio is reported, with a warning).
    assert!(craft_ui::strings::untranslated().is_empty(), "{:?}", craft_ui::strings::untranslated());
    println!("review: every check passed");
}
