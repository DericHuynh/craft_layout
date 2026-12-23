//! Triage: an issue tracker, written as an app is written, that uses every
//! feature of craft_ui and craft_planes where an app would. Where
//! `tour.rs` lists features, this shows them in their place: each
//! component is the one a tracker would reach for there.
//!
//! The app alone, shared by `main.rs` (which drives it headless through a
//! working session: `cargo run --example triage` from `ui/`) and by the
//! WebGPU browser build (`wasm-demo`, `APP=triage ./build.sh`). The shared
//! app code only requires `alloc`. The browser renderer uses `std`.
//!
//! | Part | What it is | Features |
//! |---|---|---|
//! | Words | `M`, `Prio`, `Stage`, `Duty`, `German` | messages, arguments, plurals, selects, terms, parts, `ALL`, translations, `language_pack!`, `messages_for!`, `Text::spans` |
//! | Names | `#[name(..)]` | ids, groups, peers, containers, preferences, actions (`NamedAction`, `keymap`, `cx.enable`, `shortcut`, `run_action`) |
//! | Data | `Issue`, `Person`, `Tracker` | `#[derive(Model)]` (nested), `keyed`, entries, field handles, `lens`, `fields`, collection chains, transactions, effects, `which` |
//! | Queries | `Tracker::insights` | `filter`, `sort_by`, `select`, `partition`, `count`, `sum`, `distinct`, `group_by`, `window`, `first`, `map`, `join`, `rows`, `family`, `filter_map`, `project`, `derive_in_place`, `writable`, `untracked` |
//! | Server | `Server`, `Tracker::detail` | `resource`, `optimistic`, `action`, `loading`, `catch`, `task`, `enter`, `HostCell`, `Shared` |
//! | Shell | `Tracker::view` | title bar, menu bar, sidebar, resizable panes, status bar, palette, toasts, window open/close requests |
//! | Pages | `issues_page`, `board_page`, `insights_page`, `settings_page` | every component, regions (`show`, `switch`, `for_each`, `for_each_in`, virtualized, presence, `id_scope`, `portal`, `view`), styling, placement, events, environment, animation |

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use alloc::{format, vec};
use core::cell::RefCell;

use craft_ui::components::{AlertVariant, IconName, Notification};
use craft_ui::keymap;
use craft_ui::prelude::*;
use craft_ui::rx::components::*;
use craft_ui::rx::{NamedAction, Shared};
use craft_ui::tasks::sleep;
use craft_ui::rx::Model;

// --- Words -----------------------------------------------------------------------

/// Everything Triage says, in English; `GermanM` is checked against it.
#[messages]
pub enum M {
    #[text("Triage")] App,
    /// How many issues are open: a translation picks the plural form.
    #[text("{count} open")] Open { count: usize },
    /// Who holds an issue, worded by their duty (a select).
    #[text("{who} is the {duty}")] Assigned { who: String, duty: Duty },
    #[text("{count} comments")] Comments { count: usize },
    #[text("New issue")] NewIssue,
    /// With a tooltip of its own: a message part.
    #[text("Save", Tooltip = "Save the issue")] Save,
    #[text("Sync now")] Sync,
    #[text("Synced")] Synced,
    #[text("Syncing")] Syncing,
    #[text("You are offline")] Offline,
    #[text("Changes are kept and sent when you reconnect")] OfflineHint,
    #[text("Issues")] Issues,
    #[text("Board")] Board,
    #[text("Insights")] Insights,
    #[text("Settings")] Settings,
    #[text("Title")] Title,
    #[text("A title is needed")] TitleNeeded,
    #[text("Priority")] Priority,
    #[text("Estimate")] Estimate,
    #[text("{0} points")] Points(u32),
    #[text("?")] InvalidEstimate,
    #[text("+1")] Increment,
    #[text("Done")] Done,
    #[text("Assignee")] Assignee,
    #[text("Due")] Due,
    #[text("Sprint")] Sprint,
    #[text("Standup")] Standup,
    #[text("Label color")] LabelColor,
    #[text("Impact")] Impact,
    #[text("Search")] Search,
    #[text("Commands")] Commands,
    #[text("Close every issue")] CloseAll,
    #[text("Open the first issue")] OpenFirst,
    #[text("Comment")] Comment,
    #[text("Post")] Post,
    #[text("Delete")] Delete,
    #[text("Delete this issue?")] DeleteIssue,
    #[text("Issue deleted")] Deleted,
    #[text("Saved")] Saved,
    #[text("No issues match")] Empty,
    #[text("Try another search")] EmptyHint,
    #[text("Filters")] Filters,
    #[text("Advanced")] Advanced,
    #[text("Highest priority first")] HighFirst,
    #[text("Lowest priority first")] LowFirst,
    #[text("Every priority")] Everyone,
    #[text("List")] List,
    #[text("Watch")] Watch,
    #[text("Move to")] MoveTo,
    #[text("Copy link")] CopyLink,
    #[text("Edit")] Edit,
    #[text("File")] File,
    #[text("Craft")] Project,
    #[text("Engine")] Engine,
    #[text("Widgets")] Widgets,
    #[text("Points by priority")] PointsBy,
    #[text("Burndown")] Burndown,
    #[text("Scope")] Scope,
    #[text("Open issues per day")] OpenPerDay,
    #[text("Team load")] Load,
    #[text("Status flow")] Flow,
    #[text("Dark theme")] Theme,
    #[text("Compact rows")] Compact,
    #[text("Notifications")] Notifications,
    #[text("Alert volume")] Volume,
    #[text("Verification code")] Verify,
    #[text("Integrations")] Integrations,
    #[text("Repository")] Repository,
    #[text("Chat")] Chat,
    #[text("Connected")] Connected,
    #[text("Tips")] Tips,
    #[text("Open commands from anywhere")] TipCommands,
    #[text("Drag a card to change its stage")] TipDrag,
    #[text("Describe")] Describe,
    #[text("Assign")] Assign,
    #[text("Confirm")] Confirm,
    #[text("Details")] Details,
    #[text("Activity")] Activity,
    #[text("Profile")] Profile,
    #[text("Documentation")] Docs,
    #[text("Ready")] Ready,
    #[text("Drop files to attach")] Attach,
    #[text("{0} attached")] Attached(usize),
    #[text("Unsaved issue")] Unsaved,
    #[text("Pages")] Pages,
    #[text("Only mine")] Mine,
    #[text("Mark reviewed")] Reviewed,
    #[text("Service health")] Health,
    #[text("Loading")] Loading,
    #[text("Wide")] Wide,
    #[text("Narrow")] Narrow,
    #[text("Selected")] Selected,
    #[text("Help")] Help,
}

/// An issue's priority: a message enum is also a plain value.
#[messages]
pub enum Prio {
    #[text("Low")] Low,
    #[text("High")] High,
    #[text("Urgent")] Urgent,
}

/// Where an issue is on the board; `Stage::ALL` lists the columns.
#[messages]
pub enum Stage {
    #[text("To do")] Todo,
    #[text("Doing")] Doing,
    #[text("Review")] Review,
    #[text("Shipped")] Shipped,
}

/// What a person does on an issue, chosen by `select!` in a translation.
#[messages]
pub enum Duty {
    #[text("owner")] Owner,
    #[text("reviewer")] Reviewer,
}

/// The status service's own enum, from another crate, shown through a
/// message enum.
mod status_api { #[derive(Clone, Copy, PartialEq, Debug)] pub enum Health { Up, Degraded } }
#[messages] pub enum HealthMsg { #[text("Operational")] Up, #[text("Degraded")] Degraded }
craft_ui::messages_for! { status_api::Health => HealthMsg { Up, Degraded } }

craft_ui::translations! { pub GermanM for M as "de" {
    terms { Product: "Triage" }
    M::App => "{-Product}",
    M::Open { count: n } => plural!(n, one: "{n} offen", other: "{n} offen"),
    M::Assigned { who: w, duty: d } => select!(d, Owner: "{w} ist verantwortlich", other: "{w} prüft"),
    M::Comments { count: n } => plural!(n, one: "{n} Kommentar", other: "{n} Kommentare"),
    M::NewIssue => "Neues Ticket",
    M::Save => "Speichern" { Tooltip: "Ticket speichern" },
    M::Sync => "Jetzt abgleichen",
    M::Synced => "Abgeglichen",
    M::Syncing => "Gleicht ab",
    M::Offline => "Du bist offline",
    M::OfflineHint => "Änderungen werden gesendet, sobald du wieder online bist",
    M::Issues => "Tickets",
    M::Board => "Tafel",
    M::Insights => "Auswertung",
    M::Settings => "Einstellungen",
    M::Title => "Titel",
    M::TitleNeeded => "Ein Titel fehlt",
    M::Priority => "Priorität",
    M::Estimate => "Schätzung",
    M::Points(n) => plural!(n, one: "{n} Punkt", other: "{n} Punkte"),
    M::InvalidEstimate => "?",
    M::Increment => "+1",
    M::Done => "Erledigt",
    M::Assignee => "Zuständig",
    M::Due => "Fällig",
    M::Sprint => "Sprint",
    M::Standup => "Standup",
    M::LabelColor => "Labelfarbe",
    M::Impact => "Wirkung",
    M::Search => "Suche",
    M::Commands => "Befehle",
    M::CloseAll => "Alle Tickets schließen",
    M::OpenFirst => "Erstes Ticket öffnen",
    M::Comment => "Kommentar",
    M::Post => "Senden",
    M::Delete => "Löschen",
    M::DeleteIssue => "Dieses Ticket löschen?",
    M::Deleted => "Ticket gelöscht",
    M::Saved => "Gespeichert",
    M::Empty => "Keine passenden Tickets",
    M::EmptyHint => "Versuche eine andere Suche",
    M::Filters => "Filter",
    M::Advanced => "Erweitert",
    M::HighFirst => "Höchste Priorität zuerst",
    M::LowFirst => "Niedrigste Priorität zuerst",
    M::Everyone => "Jede Priorität",
    M::List => "Liste",
    M::Watch => "Beobachten",
    M::MoveTo => "Verschieben nach",
    M::CopyLink => "Link kopieren",
    M::Edit => "Bearbeiten",
    M::File => "Datei",
    M::Project => "Craft",
    M::Engine => "Engine",
    M::Widgets => "Bausteine",
    M::PointsBy => "Punkte nach Priorität",
    M::Burndown => "Burndown",
    M::Scope => "Umfang",
    M::OpenPerDay => "Offene Tickets pro Tag",
    M::Load => "Auslastung",
    M::Flow => "Statusfluss",
    M::Theme => "Dunkles Design",
    M::Compact => "Kompakte Zeilen",
    M::Notifications => "Benachrichtigungen",
    M::Volume => "Lautstärke",
    M::Verify => "Bestätigungscode",
    M::Integrations => "Integrationen",
    M::Repository => "Repository",
    M::Chat => "Chat",
    M::Connected => "Verbunden",
    M::Tips => "Tipps",
    M::TipCommands => "Befehle von überall öffnen",
    M::TipDrag => "Ziehe eine Karte, um ihre Phase zu ändern",
    M::Describe => "Beschreiben",
    M::Assign => "Zuweisen",
    M::Confirm => "Bestätigen",
    M::Details => "Details",
    M::Activity => "Verlauf",
    M::Profile => "Profil",
    M::Docs => "Dokumentation",
    M::Ready => "Bereit",
    M::Attach => "Dateien zum Anhängen ablegen",
    M::Attached(a0) => "{a0} angehängt",
    M::Unsaved => "Ungespeichertes Ticket",
    M::Pages => "Seiten",
    M::Mine => "Nur meine",
    M::Reviewed => "Als geprüft markieren",
    M::Health => "Dienststatus",
    M::Loading => "Lädt",
    M::Wide => "Breit",
    M::Narrow => "Schmal",
    M::Selected => "Ausgewählt",
    M::Help => "Hilfe",
}}

craft_ui::translations! { pub GermanPrio for Prio as "de" { Prio::Low => "Niedrig", Prio::High => "Hoch", Prio::Urgent => "Dringend" } }
craft_ui::translations! { pub GermanStage for Stage as "de" { Stage::Todo => "Offen", Stage::Doing => "In Arbeit", Stage::Review => "Prüfung", Stage::Shipped => "Ausgeliefert" } }
craft_ui::translations! { pub GermanDuty for Duty as "de" { Duty::Owner => "verantwortlich", Duty::Reviewer => "prüfend" } }
craft_ui::translations! { pub GermanHealth for HealthMsg as "de" { HealthMsg::Up => "In Betrieb", HealthMsg::Degraded => "Eingeschränkt" } }

// One language, provided together, the kit's own words included.
craft_ui::language_pack! { pub German = GermanM, GermanPrio, GermanStage, GermanDuty, GermanHealth, craft_ui::strings::KitGerman, craft_ui::rx::components::ColorNamesGerman }

// --- Names -----------------------------------------------------------------------

/// Element ids: what tests, scripts and assistive technology find.
#[name(Id)]
pub enum Ids { NewIssue, Draft, Table, Settings, Reviewers, Palette, Search, Card(u32), Column(u8), Comments, CommentDraft, Status, Estimate, Detail, Dropzone, Probe, Badge, Width, Log, Scoped, Value, Accent, Reviewed }

/// A group: a card's parts style themselves by the card's hover.
#[name(Group)]
enum Lift { Card }

/// A peer: the hint after the title field follows the field's state.
#[name(Peer)]
enum Hint { Title }

/// A container: the main pane's children follow its width.
#[name(Container)]
enum Pane { Main }

/// The app's own preference, per subtree.
#[name(Pref)]
enum Density { Compact }

/// What keys, buttons, menu items and commands do: declared once.
#[name(Action)]
pub enum Act { NewIssue, Commands, Save, Sync, Search }

impl NamedAction for Act {
    fn label(&self) -> Text {
        match self { Act::NewIssue => M::NewIssue.into(), Act::Commands => M::Commands.into(), Act::Save => M::Save.into(), Act::Sync => M::Sync.into(), Act::Search => M::Search.into() }
    }
}

/// An app event: a board card asks the app to open its issue.
#[derive(Clone, Debug)]
struct OpenIssue(u32);
impl AppEvent for OpenIssue {}

/// The team's accent: an environment key a subtree provides.
struct Accent;
impl env::EnvKey for Accent { type Value = Rgba; fn default() -> Rgba { rgb(0x2563eb) } }

/// The page the sidebar shows.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Page { Issues, Board, Insights, Settings }

// --- Data ------------------------------------------------------------------------

/// Who holds an issue: a model nested in another.
#[derive(Clone, PartialEq, Debug, Model)]
pub struct Person { pub name: String, pub duty: Duty }

/// An issue: each field a handle of its own, so a rule reading the
/// title does not run for a change of stage.
#[derive(Clone, PartialEq, Debug, Model)]
pub struct Issue { pub title: String, pub prio: Prio, pub stage: Stage, pub points: u32, pub done: bool, pub due: Option<craft_ui::intl::Date>, pub impact: usize, #[model] pub assignee: Person }

/// An issue entry's fields, each a place of its own (a lens on the entry):
/// bound to by the detail's inputs. A write marks the entry.
type IssueEntry<'b> = craft_ui::__reactive::Entry<u32, Issue, craft_ui::rx::Brand<'b>>;
type IssueField<'a, 'b, T> = craft_ui::rx::Lens<&'a IssueEntry<'b>, fn(&Issue) -> &T, fn(&mut Issue) -> &mut T>;

#[derive(Clone, Copy)]
struct IssuePlaces<'a, 'b> {
    title: IssueField<'a, 'b, String>,
    prio: IssueField<'a, 'b, Prio>,
    stage: IssueField<'a, 'b, Stage>,
    points: IssueField<'a, 'b, u32>,
    done: IssueField<'a, 'b, bool>,
    due: IssueField<'a, 'b, Option<craft_ui::intl::Date>>,
    impact: IssueField<'a, 'b, usize>,
    assignee_name: IssueField<'a, 'b, String>,
    assignee_duty: IssueField<'a, 'b, Duty>,
}

macro_rules! field {
    ($e:expr, $($f:ident).+) => {
        craft_ui::rx::lens($e, (|i: &Issue| &i.$($f).+) as fn(&Issue) -> &_, (|i: &mut Issue| &mut i.$($f).+) as fn(&mut Issue) -> &mut _)
    };
}

fn cells<'a, 'b>(e: &'a IssueEntry<'b>) -> IssuePlaces<'a, 'b> {
    IssuePlaces {
        title: field!(e, title), prio: field!(e, prio), stage: field!(e, stage), points: field!(e, points),
        done: field!(e, done), due: field!(e, due), impact: field!(e, impact),
        assignee_name: field!(e, assignee.name), assignee_duty: field!(e, assignee.duty),
    }
}

fn issue(title: &str, prio: Prio, stage: Stage, points: u32, who: u32) -> Issue {
    let assignee = Person { name: PEOPLE[who as usize].into(), duty: if who == 0 { Duty::Owner } else { Duty::Reviewer } };
    Issue { title: title.into(), prio, done: stage == Stage::Shipped, stage, points, due: None, impact: 3, assignee }
}

const PEOPLE: [&str; 2] = ["Ada", "Linus"];

/// A priority's or stage's place, for sorting and grouping.
fn rank(p: &Prio) -> u8 { Prio::ALL.iter().position(|q| q == p).unwrap_or(0) as u8 }
pub(super) fn column_of(s: &Stage) -> u8 { Stage::ALL.iter().position(|q| q == s).unwrap_or(0) as u8 }

/// The comment service: answers after a delay, as a network does.
#[derive(Clone, Default)]
struct Server { comments: Rc<RefCell<Vec<(u32, String)>>> }

impl Server {
    async fn comments(self, issue: u32) -> Vec<String> {
        sleep(10.0).await;
        self.comments.borrow().iter().filter(|(i, _)| *i == issue).map(|(_, c)| c.clone()).collect()
    }
    async fn post(self, issue: u32, text: String) {
        sleep(20.0).await;
        self.comments.borrow_mut().push((issue, text));
    }
}

/// The tracker's state: a `Copy` struct of handles, its logic and views
/// ordinary methods.
#[derive(Clone, Copy)]
struct Tracker<'b> {
    issues: Keyed<'b, u32, Issue>,
    people: Keyed<'b, u32, &'static str>,
    open: &'b Selection<'b, u32, Issue>,
    open_count: Derived<'b, usize>,
    next: Input<'b, u32>,
    draft: Input<'b, String>,
    draft_prio: Input<'b, Option<Prio>>,
    step: Input<'b, usize>,
    adding: Input<'b, bool>,
    closing: Input<'b, bool>,
    palette: Input<'b, bool>,
    deleting: Input<'b, bool>,
    selected: Input<'b, Option<u32>>,
    page: Input<'b, Page>,
    query: Input<'b, String>,
    log: Input<'b, Vec<String>>,
    syncing: Input<'b, bool>,
    toasts: &'b Toasts<'b>,
}

impl<'b> Tracker<'b> {
    fn new(cx: &mut Ui<'b>) -> Self {
        let issues = cx.keyed::<u32, Issue>();
        for (id, i) in [
            (1, issue("Crash on save", Prio::Urgent, Stage::Doing, 5, 0)),
            (2, issue("Typo in settings", Prio::Low, Stage::Todo, 1, 1)),
            (3, issue("Slow search", Prio::High, Stage::Review, 3, 0)),
        ] { cx.insert(issues, id, i); }
        let people = cx.keyed::<u32, &'static str>();
        for (id, name) in PEOPLE.iter().enumerate() { cx.insert(people, id as u32, *name); }
        let query = cx.input(String::new());
        // The open issues matching the search, kept per changed entry.
        let open = cx.filter(issues, move |cx, i| !i.done && i.title.to_lowercase().contains(&cx[query].to_lowercase()));
        let selected = cx.input(None::<u32>);
        // An effect: the selection never rests on an issue that is gone.
        cx.effect(move |cx| cx[selected].filter(|id| cx.get(issues, id).is_some()), move |cx, still| cx.set(selected, still));
        let draft = cx.input(String::new());
        // Saving needs a title: every button, menu item, command and key
        // made from `Act::Save` follows this rule.
        cx.enable(Act::Save, move |cx| !cx[draft].trim().is_empty());
        Tracker {
            issues, people, open, query,
            open_count: cx.count(open),
            next: cx.input(4), draft, draft_prio: cx.input(Some(Prio::High)), step: cx.input(0),
            adding: cx.input(false), closing: cx.input(false), palette: cx.input(false), deleting: cx.input(false),
            selected, page: cx.input(Page::Issues), log: cx.input(Vec::new()), syncing: cx.input(false),
            toasts: Toasts::new(cx),
        }
    }

    /// One transaction: readers see the new issue, the cleared draft and
    /// the closed dialog together, once.
    fn create<'c>(self, cx: &mut Ctx<'c>) where 'b: 'c {
        if cx[self.draft].trim().is_empty() { return; }
        cx.transaction(|cx| {
            let id = cx[self.next];
            cx[self.next] += 1;
            let title = core::mem::take(&mut cx[self.draft]);
            let prio = cx[self.draft_prio].clone().unwrap_or(Prio::Low);
            cx.insert(self.issues, id, issue(&title, prio, Stage::Todo, 2, 0));
            cx[self.adding] = false;
            cx[self.step] = 0;
            cx[self.log].push(format!("created #{id}"));
        });
        self.toasts.push(cx, Notification::success(M::Saved));
    }

    /// An entry's field handle: one field written, its readers alone run.
    fn close<'c>(self, cx: &mut Ctx<'c>, id: u32) where 'b: 'c {
        cx[&self.issues.entry(id)].done = true;
    }

    /// Two fields of one issue held mutably at once: the compiler checks
    /// they are different fields, and only these two fields' readers run.
    fn mark_reviewed<'c>(self, cx: &mut Ctx<'c>, id: u32) where 'b: 'c {
        let issue = &mut cx[&self.issues.entry(id)];
        issue.stage = Stage::Review;
        issue.points = issue.points.max(1);
    }

    fn delete<'c>(self, cx: &mut Ctx<'c>) where 'b: 'c {
        if let Some(id) = cx[self.selected] {
            cx.remove(self.issues, &id);
            cx[self.log].push(format!("deleted #{id}"));
            self.toasts.push(cx, Notification::warning(M::Deleted));
        }
    }
}

// --- Shell: window chrome, navigation, palette ---------------------------------

impl<'b> Tracker<'b> {
    /// The window: title bar, menus, a resizable sidebar beside the page, the
    /// status bar; keys bound for the whole app.
    #[view]
    fn view(self, cx: &mut Ui<'b>, online: HostCell<bool>, labels: &Shared<u32, &'static str>) {
        let server = Server::default();
        let issues = self.issues_page(cx, server.clone(), online.clone());
        let board = self.board_page(cx);
        let insights = self.insights_page(cx, labels);
        let settings = self.settings_page(cx);
        let collapsed = cx.input(false);
        // The sidebar's width eases between its two sizes on the theme's motion
        // token (none under reduced motion).
        let width = cx.animated_with(move |cx| if cx[collapsed] { 56.0 } else { 200.0 }, || craft_ui::motion::Motion::Normal.ms());
        // Closing the window with a half-written issue asks first.
        cx.on_close_request(move |cx| if cx[self.draft].is_empty() { true } else { cx[self.closing] = true; false });
        // A link opened from outside (`triage://issue/2`) opens that issue.
        cx.on_open(move |cx, request| if let craft_ui::window::OpenRequest::Url(url) = request && let Some(id) = url.strip_prefix("triage://issue/").and_then(|n| n.parse().ok()) {
            cx[self.selected] = Some(id);
            cx[self.page] = Page::Issues;
        });
        // A handler with an id, called from the palette.
        let open_first = cx.handler(move |cx, &(): &()| {
            let first = self.open.keys(cx).first().copied();
            cx[self.selected] = first;
        });
        // A sync started from a menu, a key or the palette: work owned by the
        // shell's scope (`enter`), not by the palette that is closing.
        let this = cx.this();
        let sync = move |cx: &mut Ctx<'b>| {
            cx[self.syncing] = true;
            craft_ui::rx::enter(cx, this, move |cx| cx.task(sleep(30.0), move |cx, ()| { cx[self.syncing] = false; cx[self.log].push("synced".into()); }));
        };
        column().size_full()
            .on(Act::NewIssue, move |cx, _| cx[self.adding] = true)
            .on(Act::Commands, move |cx, _| cx[self.palette] = true)
            .on(Act::Save, move |cx, _| self.create(cx))
            .on(Act::Sync, move |cx, _| sync(cx))
            // A board card's request, heard here above it.
            .on(listen::<OpenIssue>(), move |cx, e| { cx[self.selected] = Some(e.0); cx[self.page] = Page::Issues; })
            // A key handled for this window only, ahead of the keymap.
            .shortcut(craft_ui::shortcut!("f2"), Act::NewIssue)
            .on(KeyDown, move |cx, e| if e.key == Key::F(9) { cx[self.log].push("f9".into()); })
            .children((
                TitleBar::new().child(label(M::App).font_semibold()),
                MenuBar::new()
                    .menu(M::File, |m| m.action_of(Act::NewIssue).action_of(Act::Save).separator().action_of(Act::Sync))
                    .menu(M::Edit, |m| m.action_of(Act::Search).action_of(Act::Commands))
                    .menu(M::Help, |m| m.item(M::Docs, |_| {})),
            ))
            // The panes take the height the bars leave; a page taller than its
            // pane scrolls.
            .child(div().w_full().child(Resizable::horizontal()
                .panel(ResizablePanel::new(div().h_full().style_with(move |cx, s| s.w(px(cx[width]))).child(self.sidebar(collapsed))).size(px(200.0)))
                .panel(ResizablePanel::new(ScrollArea::new(div().w_full().container(Pane::Main).child(
                    switch(move |cx| cx[self.page]).case(Page::Issues, div().child(issues)).case(Page::Board, div().child(board)).case(Page::Insights, div().child(insights)).case_or_default(Page::Settings, div().child(settings))))))).flex_1())
            .children((
                self.status_bar(online),
                CommandPalette::new(self.palette).id(Ids::Palette).commands([
                    Command::of(Act::NewIssue),
                    Command::new(M::OpenFirst, move |cx| { cx.call(open_first, &()); }),
                    Command::new(M::CloseAll, move |cx| {
                        let ids = self.open.keys(cx);
                        for id in ids { self.close(cx, id); }
                    }),
                    Command::of(Act::Sync),
                ]),
                AlertDialog::new(self.closing).title(M::Unsaved).ok_text(M::Save).on_ok(move |cx| { self.create(cx); true }),
                self.new_issue_dialog(),
                toaster(self.toasts),
            ))
    }

    #[view('b)]
    fn sidebar(self, collapsed: Input<'b, bool>) {
        let item = move |page: Page, name: M, icon: IconName| SidebarItem::new(name).icon(icon).active(move |cx| cx[self.page] == page).on_click(move |cx| cx[self.page] = page);
        Sidebar::new().label(M::App)
            .group(SidebarGroup::new(M::Project)
                .child(item(Page::Issues, M::Issues, IconName::Inbox).suffix(div().id(Ids::Badge).child(Badge::new().count(move |cx| cx[self.open_count]))))
                .child(item(Page::Board, M::Board, IconName::LayoutDashboard))
                .child(item(Page::Insights, M::Insights, IconName::ChartPie))
                .child(item(Page::Settings, M::Settings, IconName::Settings)))
            .footer(Toggle::new(collapsed).icon(IconName::PanelLeft))
    }

    /// What the app is doing: syncing (its icon turns on the animation clock
    /// while it does), online or not, the region it formats for.
    #[view('b)]
    fn status_bar(self, online: HostCell<bool>) {
        let health = online.clone();
        StatusBar::new()
            .left(row().gap_2().items_center().children((
                // While syncing, the icon turns with the animation clock, which
                // the rule reads only while it shows.
                show(move |cx| cx[self.syncing]).then_element(|_| row().gap_1().children((
                    craft_ui::rx::icon(IconName::Refresh).style_with(|cx, s| s.visual_rotate(((craft_ui::rx::time(cx) / 1000.0) * 360.0) as f32 % 360.0)),
                    label(M::Syncing),
                )))
                .otherwise(move |_| {
                    let online = online.clone();
                    show(move |cx| online.get(cx)).then_element(|_| label(M::Synced)).otherwise_element(|_| label(M::Offline).text_color(ColorToken::Destructive)).into()
                }),
                text(move |cx| M::Open { count: cx[self.open_count] }).id(Ids::Status),
            )))
            .right(row().gap_2().children((
                // The service's health, in the status service's own enum.
                label(M::Health),
                text(move |cx| HealthMsg::from(if health.get(cx) { status_api::Health::Up } else { status_api::Health::Degraded })),
                text(|cx| Text::data(format!("{} · {:?} · {}", env::get(cx, env::Region).tag(), env::get(cx, env::Locale), craft_ui::intl::number(craft_ui::intl::Quantity::decimal(1234.5, 1).unwrap())))),
                Kbd::new(Text::data("⌘K")),
            )))
    }

    /// A new issue, in three steps; Enter submits from any of them.
    #[view('b)]
    fn new_issue_dialog(self) {
        Dialog::new(self.adding).title(M::NewIssue).on_submit(move |cx| self.create(cx))
            .content_element(move |_| column().gap_3().children((
                Stepper::new(self.step).step(Step::new(M::Describe)).step(Step::new(M::Assign)).step(Step::new(M::Confirm)),
                // A peer: the hint after the field shows while the field is
                // empty (its `Invalid` state).
                div().peer(Hint::Title).state(State::Invalid, move |cx| cx[self.draft].is_empty())
                    .child(craft_ui::rx::components::Field::new(M::Title, TextInput::new(self.draft).id(Ids::Draft))),
                label(M::TitleNeeded).text_xs().text_color(ColorToken::Destructive).invisible().when(State::peer(Hint::Title, State::Invalid), |s| s.visible()),
                Select::new(self.draft_prio).items(Prio::ALL).placeholder(M::Priority).clearable(),
            )))
            // The save action's own button: its words, its enabled rule, its
            // handler (`.on(Act::Save, ..)` in the shell).
            .footer(|_| row().gap_2().child(Button::of(Act::Save).primary()).into())
    }

    // --- Issues: the list and the selected issue -----------------------------------

    #[view]
    fn issues_page(self, cx: &mut Ui<'b>, server: Server, online: HostCell<bool>) {
        let search = cx.node_ref();
        // Focus the search box once the page is laid out.
        cx.on_settled(move |cx| if let Some(el) = cx[search] { el.focus(); });
        let high_first = cx.input(true);
        let mine = cx.input(false);
        let only = cx.input(None::<Prio>);
        let page = cx.input(1usize);
        let filters = cx.input(false);
        let advanced = cx.input(false);
        // The table's rows: the open issues, narrowed by the filters, in the
        // chosen order; each step kept per changed entry.
        let narrowed = cx.filter(self.open, move |cx, i| (!cx[mine] || i.assignee.name == PEOPLE[0]) && cx[only].as_ref().is_none_or(|p| *p == i.prio));
        let sorted = cx.sort_by(narrowed, move |cx, i| if cx[high_first] { 2 - rank(&i.prio) as i8 } else { rank(&i.prio) as i8 });
        column().size_full().gap_2().p_4().children((
            Header::new().title(M::Issues).end(Button::of(Act::NewIssue).primary().id(Ids::NewIssue)),
            Breadcrumb::new().step(M::Project, move |cx| cx[self.page] = Page::Board).current(M::Issues),
            // An offline banner over the page while the host says so.
            show(move |cx| !online.get(cx)).then(|_| Alert::new(AlertVariant::Warning, M::OfflineHint).title(M::Offline).into()),
            // The toolbar's rows keep their natural widths in this subtree.
            env::provide(env::Layout, LayoutDefaults { row_items: Shrink::Equal, ..LayoutDefaults::CRAFT }, move |_| Toolbar::new().label(M::Filters)
                .child(div().w(px(220.0)).child(TextInput::new(self.query).placeholder(M::Search).id(Ids::Search).node_ref(search)))
                .child(ToolbarGroup::new(M::Edit)
                    .child(Button::icon_only(IconName::ExternalLink, M::CopyLink))
                    // Runs the save action as its shortcut would.
                    .child(Button::icon_only(IconName::Check, M::Save).on_click(|_| craft_ui::rx::run_action(Act::Save))))
                .child(ButtonGroup::new().selected(self.page).option(Page::Issues, Button::new(M::List)).option(Page::Board, Button::new(M::Board)))
                .child(Toggle::new(mine).icon(IconName::User))
                .child(Popover::new().open(filters).trigger(Button::new(M::Filters).outline()).content_element(move |_| column().gap_2().children((
                    RadioGroup::new(only).option(Prio::Low, Prio::Low).option(Prio::High, Prio::High).option(Prio::Urgent, Prio::Urgent),
                    Button::new(M::Everyone).ghost().on_click(move |cx| cx[only] = None),
                    column().children((
                        Radio::new(move |cx| cx[high_first]).label(M::HighFirst).on_click(move |cx| cx[high_first] = true),
                        Radio::new(move |cx| !cx[high_first]).label(M::LowFirst).on_click(move |cx| cx[high_first] = false),
                    )),
                    Collapsible::new(advanced).trigger(Button::new(M::Advanced).ghost()).content(move |_| Checkbox::new(mine).label(M::Mine).into()),
                ))))),
            // The table, or an empty state when nothing matches.
            show(move |cx| cx[self.open_count] > 0)
                .then_element(move |_| div().h(px(240.0)).rounded_lg().border_1().border_color(Sides::ALL, ColorToken::Border).overflow_hidden()
                    .child(Table::new(sorted).label(M::Issues).id(Ids::Table).selected(self.selected)
                        .on_activate(move |cx, id| self.close(cx, *id))
                        // A field column follows that field alone.
                        .column(|c| c.field(M::Title, |i| i.title).sortable().width(px(220.0)))
                        .column(|c| c.text(M::Priority, |_, i| i.prio.clone()).sort_by_key(|i| rank(&i.prio)))
                        .column(|c| c.view(M::Assignee, |_, entry| text(move |cx| Text::data(cx[entry].assignee.name.clone())).into()))))
                .otherwise(|_| Empty::new().media(craft_ui::rx::icon(IconName::Inbox)).title(M::Empty).description(M::EmptyHint).into()),
            Pagination::new(page, 3).label(M::Pages),
            // The selected issue: a component per issue, keyed, so moving the
            // selection builds the new one and drops the old.
            dynamic(move |cx| cx[self.selected], move |cx, id| match id {
                Some(id) => self.detail(cx, id, server.clone()),
                None => View::empty(),
            }),
        ))
    }

    /// One issue: its fields, its comments from the server, its menu.
    #[view]
    fn detail<'c>(self, cx: &mut Sub<'c, 'b>, id: u32, server: Server) {
        let issue = cells(cx.alloc(self.issues.within().entry(id)));
        // The title as a binding of its own, through a lens on the entry.
        let title = cx.alloc(issue.title);
        let tab = cx.input(0u8);
        let draft = cx.input(String::new());
        let estimate_text = cx.input(String::from("3"));
        let focused = cx.input(false);
        // Comments follow the selection: a newer fetch cancels the one in flight.
        let comments = cx.resource(|_| (), { let server = server.clone(); move |()| server.clone().comments(id) });
        // Shows a posted comment at once, until the server has it.
        let shown = cx.optimistic(move |cx| cx[comments.value].clone().unwrap_or_default());
        // A loading boundary: a placeholder before the first answer, then the
        // count, kept through later reloads.
        let count = cx.loading(move |cx| cx[comments.value].as_ref().map(|c| c.len()), |_| None);
        // An error boundary over a parse: the estimate, or none for bad text.
        let estimate = cx.catch(move |cx| cx[estimate_text].trim().parse::<u32>().map(Some), |_, _| None);
        let post = move |cx: &mut Ui<'c>| {
            let text = core::mem::take(&mut cx[draft]);
            if text.is_empty() { return; }
            let server = server.clone();
            cx.action(move |cx| {
                let mut next = cx[shown].clone();
                next.push(text.clone());
                cx.set_optimistic(shown, next);
                server.post(id, text)
            }, move |cx, ()| comments.reload(cx));
        };
        column().id(Ids::Detail).gap_2().p_2().style(card())
            // Focus anywhere inside marks the pane as the one being edited.
            .on(FocusWithin, move |cx, &on| cx[focused] = on)
            .style_with(move |cx, s| if cx[focused] { s.border_color(Sides::ALL, ColorToken::Ring) } else { s })
            .children((
                row().gap_2().items_center().children((
                    selectable_text(Text::data(format!("#{id}"))),
                    text_of(move |cx| &cx[issue.title]).font_semibold(),
                    Tag::new(M::Selected).success(),
                    spacer(),
                    Button::new(M::Reviewed).id(Ids::Reviewed).on_click(move |cx| self.mark_reviewed(cx, id)),
                    DropdownMenu::new().trigger(Button::icon_only(IconName::Ellipsis, M::Edit)).menu(move |m| m
                        .item(M::CopyLink, |_| {})
                        .submenu(M::MoveTo, move |m| Stage::ALL.iter().fold(m, |m, s| { let s = s.clone(); m.item(s.clone(), move |cx| cx[issue.stage] = s.clone()) }))
                        .separator()
                        .item(M::Delete, move |cx| cx[self.deleting] = true)),
                )),
                TabBar::new(tab).tab(0, M::Details).tab(1, M::Activity),
                switch(move |cx| cx[tab]).case(0, column().gap_2().children((
                    DescriptionList::new().columns(2)
                        .item(M::Assignee, row().gap_1().children((
                            Avatar::new().name(Text::data(PEOPLE[0])),
                            HoverCard::new(text(move |cx| Text::data(cx[issue.assignee_name].clone())), move |_| text(move |cx| M::Assigned { who: cx[issue.assignee_name].clone(), duty: cx[issue.assignee_duty].clone() }).into()),
                        )), 1)
                        .item(M::Priority, text(move |cx| cx[issue.prio].clone()), 1)
                        .item(M::Due, DatePicker::new(issue.due), 2),
                    craft_ui::rx::components::Field::new(M::Title, TextInput::new(title)),
                    Select::new(Binding::split(move |cx| Some(cx[issue.prio].clone()), move |cx, p: Option<Prio>| if let Some(p) = p { cx[issue.prio] = p; })).items(Prio::ALL),
                    NumberInput::new(issue.points).label(M::Estimate),
                    TextInput::new(estimate_text).id(Ids::Estimate).label(M::Estimate),
                    text(move |cx| cx[estimate].map_or(M::InvalidEstimate, M::Points)),
                    // A model's field binds as it is.
                    Checkbox::new(issue.done).label(M::Done),
                    Rating::new(issue.impact).label(M::Impact),
                    Link::new(M::Docs).href(craft_ui::url::Url::from_static("https://example.com/issues")),
                )).into())
                .case_or_default(1, column().gap_2().children((
                    text(move |cx| match cx[count] { Some(n) => M::Comments { count: n }.into(), None => Text::from(M::Loading) }).id(Ids::Comments),
                    show(move |cx| comments.loading(cx)).then_element(|_| spinner()),
                    // Comments fade out as they leave (`presence`).
                    div().h(px(80.0)).child(ScrollArea::new(column().child(for_each(move |cx| cx[shown].clone()).key(|c: &String| c.clone()).presence(craft_ui::motion::Motion::Normal)
                        .row_element(|Row { item, presence, .. }| text(move |cx| Text::data(cx[item].clone())).style_with(move |cx, s| if presence.leaving(cx) { s.opacity(0.4) } else { s }))))),
                    // Focus marks the box as being written in.
                    TextInput::new(draft).multiline(3).id(Ids::CommentDraft).label(M::Comment),
                    Button::new(M::Post).on_click(post),
                )).into()),
                AlertDialog::new(self.deleting).title(M::DeleteIssue).danger().ok_text(M::Delete).on_ok(move |cx| { self.delete(cx); true }),
            ))
    }

    // --- Board: cards by stage -------------------------------------------------------

    #[view]
    fn board_page(self, cx: &mut Ui<'b>) {
        let hovered = cx.input(None::<u32>);
        let attached = cx.input(0usize);
        // "Is it this card?" per card: a new hover runs two cards' rules.
        let current = cx.which(move |cx| cx[hovered]);
        let columns: Vec<View<'b>> = Stage::ALL.iter().map(|stage| {
            let stage = stage.clone();
            let cards = cx.filter(self.issues, { let stage = stage.clone(); move |_, i| i.stage == stage });
            let n = cx.count(cards);
            let col = column_of(&stage);
            column().id(Ids::Column(col)).w(px(180.0)).gap_1().p_2().rounded_lg().bg(ColorToken::Muted)
                // A card dropped here moves to this stage.
                .on(Dropped, { let stage = stage.clone(); move |cx, drop| if let craft_ui::events::DragData::Text(id) = &drop.data { if let Ok(id) = id.parse::<u32>() { cx[&self.issues.entry(id)].stage = stage.clone(); } } })
                .children((
                    row().children((label(stage.clone()).font_semibold(), spacer(), text(move |cx| Text::data(cx[n].to_string())))),
                    for_each_in(cards).row(move |entry| {
                        let id = *entry.item.key();
                        let card = cells(entry.cx.alloc(self.issues.within().entry(id)));
                        ContextMenu::new().menu(move |m| m.check_item(M::Watch, move |cx| cx[card.done], move |cx| cx[card.done] = !cx[card.done]))
                            // During a move both columns can briefly own a row for this issue.
                            .child(column().part(Ids::Card(id)).group(Lift::Card).p_2().rounded_md().bg(ColorToken::Background)
                                .focusable()
                                // A group's hover styles the card's parts; the
                                // compact preference tightens it.
                                .when(State::group(Lift::Card, State::Hover), |s| s.shadow_md())
                                .when(env::Pref(Density::Compact), |s| s.py_0())
                                .state(State::Selected, move |cx| current.is(cx, &Some(id)))
                                .when(State::Selected, |s| s.border_1().border_color(Sides::ALL, ColorToken::Ring))
                                .transition(craft_ui::motion::Props::TRANSFORM, craft_ui::motion::Motion::Fast)
                                .on(Hover, move |cx, &over| cx[hovered] = over.then_some(id))
                                .drag_data(move |_| craft_ui::events::DragData::Text(id.to_string()))
                                .on(Drag, |_, _| {})
                                .on(Focus, move |cx, &on| if on { cx[hovered] = Some(id); })
                                .on(Click, move |cx, _| cx.emit(OpenIssue(id)))
                                .children((
                                    text_of(move |cx| &cx[card.title]),
                                    row().gap_1().children((
                                        text(move |cx| cx[card.prio].clone()).text_xs(),
                                        spacer(),
                                        with_tooltip(div().child(Avatar::new().name(Text::data(PEOPLE[0]))), M::Assignee),
                                    )),
                                )))
                            .into()
                    }),
                ))
                .into()
        }).collect();
        column().p_4().gap_3().children((
            Header::new().title(M::Board),
            row().gap_2().children(columns),
            // Files dropped from the desktop attach to the board.
            div().id(Ids::Dropzone).p_3().rounded_md().border_1().border_dashed().border_color(Sides::ALL, ColorToken::Border)
                .on(Dropped, move |cx, drop| if let craft_ui::events::DragData::Files(files) = &drop.data { cx[attached] += files.len(); })
                .child(text(move |cx| if cx[attached] == 0 { Text::from(M::Attach) } else { M::Attached(cx[attached]).into() })),
            Carousel::new(cx.input(0usize)).label(M::Tips).slide(label(M::TipCommands)).slide(label(M::TipDrag)),
        ))
    }

    // --- Insights: queries, charts, the sprint ---------------------------------------

    #[view]
    fn insights_page(self, cx: &mut Ui<'b>, labels: &Shared<u32, &'static str>) {
        let (done, todo) = cx.partition(self.issues, |_, i| i.done);
        let points = cx.sum(todo, |_, i| i.points);
        let prios = cx.distinct(self.issues, |_, i| rank(&i.prio));
        let by_points = cx.sort_by(self.issues, |_, i| core::cmp::Reverse(i.points));
        let top = cx.first(by_points, 2);
        let day = cx.input(0usize);
        let paged = cx.window(by_points, move |cx| cx[day] * 2, 2);
        let urgent = cx.select(self.issues, |_, i| (i.prio == Prio::Urgent).then_some(i.points));
        let lengths = cx.map(self.issues, |_, i| i.title.len());
        let owners = cx.join(self.issues, self.people, |i| PEOPLE.iter().position(|p| *p == i.assignee.name).unwrap_or(0) as u32);
        let board = cx.group_by(self.issues, |_, i| column_of(&i.stage));
        let done_count = cx.count(done);
        // A value per person, made when first read and kept per key.
        let load = cx.family(move |cx, who: &u32| cx.iter(self.issues).filter(|(_, i)| !i.done && i.assignee.name == PEOPLE[*who as usize]).map(|(_, i)| i.points).sum::<u32>());
        // Per entry, kept per changed entry: the urgent titles, shouted.
        let shouted = self.issues.incremental_iter().filter_map(|_, _, i| (i.prio == Prio::Urgent).then(|| i.title.to_uppercase())).collect(cx);
        // A collection the rule rebuilds whole: words used in titles, counted.
        let words = cx.project(move |cx, out| {
            let mut counts = BTreeMap::new();
            for (_, i) in cx.iter(self.issues) { for w in i.title.split_whitespace() { *counts.entry(w.to_lowercase()).or_insert(0u32) += 1; } }
            out.reconcile(counts);
        });
        // A sprint goal derived from the points, which the user may override.
        let goal = cx.writable(move |cx| cx[points] + 2);
        // A line kept in place: readers run only when it reports a change.
        let summary = cx.derive_in_place(String::new(), move |cx, out: &mut String| {
            let now = format!("{} open, {} done", cx[self.open_count], cx[done_count]);
            if *out == now { return false; }
            *out = now;
            true
        });
        // The labels every window shares.
        let shared = cx.shared(labels);
        let range = cx.input(None::<DateRange>);
        let zoom = cx.input(1.0f32);
        let pressed = cx.input(None::<f32>);
        let bounds = cx.bounds_cell();
        let sprint = cx.animated(move |cx| cx[done_count] as f32 / cx.len(self.issues).max(1) as f32, 300.0);
        let by_prio = move |cx: &Ctx<'b>| Prio::ALL.iter().map(|p| (p.clone(), cx.iter(self.issues).filter(|(_, i)| !i.done && i.prio == *p).map(|(_, i)| i.points as f32).sum::<f32>())).collect::<Vec<_>>();
        let burndown = move |cx: &Ctx<'b>| (0..5u32).map(|d| (d, (cx[points] as f32 - d as f32).max(0.0))).collect::<Vec<_>>();
        let by_owner = move |cx: &Ctx<'b>| (0..2u32).map(|who| (PEOPLE[who as usize], *cx.at(load, &who) as f32)).collect::<Vec<_>>();
        column().p_4().gap_3().bounds(bounds).children((
            Header::new().title(M::Insights),
            // What the queries say, in one line a test can read.
            text(move |cx| Text::data(format!("points {} done {} prios {} top {:?} page {:?} urgent {} titles {} owners {} words {} shouted {:?} goal {} load {}/{} labels {}",
                cx[points], cx[done_count], cx[prios].len(), top.keys(cx), paged.keys(cx), urgent.len(cx), cx.iter(lengths).count(), cx.iter(owners).count(),
                cx.len(words), cx.iter(shouted).map(|(_, s)| s.clone()).collect::<Vec<_>>(), cx[goal], *cx.at(load, &0), *cx.at(load, &1), cx.len(shared)))).id(Ids::Probe),
            text(move |cx| Text::data(cx[summary].clone())),
            column().children(Stage::ALL.map(|s| text(move |cx| Text::spans([span(s.clone()).font_bold(), span(Text::data(format!(" {}", board.len_in(cx, &column_of(&s)))))])))),
            GroupBox::new().title(M::Sprint).child(column().gap_2().children((
                Progress::new(move |cx| Some(cx[sprint])).label(M::Sprint),
                NumberInput::new(goal).label(M::Scope),
                Calendar::new(range),
            ))),
            // The charts read the container's width: two across when wide.
            text(move |cx| if cx[bounds].width > 700.0 { Text::from(M::Wide) } else { Text::from(M::Narrow) }).id(Ids::Width),
            grid().grid_cols(3).gap_2().w(relative(1.0)).style_with(move |cx, s| s.h(px(320.0 * cx[zoom])))
                .when(Pane::Main.width_below(600.0), |s| s.grid_cols(1))
                // The wheel zooms the charts; a press and drag picks a span.
                .on(Wheel, move |cx, e| cx[zoom] = (cx[zoom] * if e.delta.1 < 0.0 { 1.1 } else { 0.9 }).clamp(0.5, 4.0))
                .on(MouseDown(craft_ui::events::MouseButton::Left), move |cx, e| cx[pressed] = Some(e.local.0))
                .on(MouseMove, move |cx, e| if e.pressed && cx[pressed].is_some() { cx[day] = (e.local.0 / 100.0).clamp(0.0, 1.0) as usize; })
                .on(MouseUp(craft_ui::events::MouseButton::Left), move |cx, _| cx[pressed] = None)
                .children((
                    Chart::bar(by_prio, |_, (p, _): &(Prio, f32)| p.clone(), |&(_, n)| n).label(M::PointsBy),
                    // A series of (label, value) pairs needs no closures.
                    Chart::lines(burndown).label(M::Burndown),
                    Chart::areas(burndown).label(M::Scope),
                    Chart::pie(rows(self.open), |_, i: &Issue| Text::data(i.title.clone()), |i| i.points as f32).inner_radius(0.5),
                    Chart::candlestick(|_| vec![(1u32, [3.0f32, 4.0, 2.0, 3.0]), (2, [3.0, 3.0, 1.0, 2.0])], |_, (d, _): &(u32, [f32; 4])| Text::data(d.to_string()), |&(_, ohlc)| ohlc).label(M::OpenPerDay),
                    Chart::radars(by_owner).label(M::Load),
                    Sankey::new(|_| vec![(Stage::Todo, Stage::Doing, 3.0), (Stage::Doing, Stage::Review, 2.0), (Stage::Review, Stage::Shipped, 1.0)], |_, s: &Stage| s.clone()).label(M::Flow),
                )),
            // Every write appends here; thousands of lines stay cheap, only the
            // visible rows exist.
            for_each(move |cx| (0..cx[self.log].len()).collect::<Vec<_>>()).virtualized(cx, 20.0, move |row| text(move |cx| Text::data(cx[self.log].get(cx[row.item]).cloned().unwrap_or_default())).h(px(20.0)).into()).id(Ids::Log).h(px(100.0)),
        ))
    }

    // --- Settings ----------------------------------------------------------------------

    #[view]
    fn settings_page(self, cx: &mut Ui<'b>) {
        let dark = cx.input(false);
        let compact = cx.input(false);
        let volume = cx.input(0.6f32);
        let standup = cx.input(Time::new(9, 30));
        let color = cx.input(Some(rgb(0x2563eb)));
        let code = cx.input(String::new());
        let query = cx.input(String::new());
        let sections = cx.input(vec![0u8]);
        let area = cx.input(None::<u32>);
        let reviewer = cx.input(None::<&'static str>);
        let sheet = cx.input(false);
        let anchor = cx.node_ref();
        let pinned = cx.input(false);
        // The notification switch reads and writes the volume: on is any sound.
        let notify = Binding::split(move |cx| cx[volume] > 0.0, move |cx, on| cx[volume] = if on { 0.6 } else { 0.0 });
        // A hint easing in from nothing when the page first shows.
        let hint = cx.animated_from(Some(0.0), |_| 1.0, |_| 150.0);
        // A plain model: read whole or by field.
        let me = cx.model(Person { name: "Grace".into(), duty: Duty::Owner });
        // Only what the rule tracks re-runs it: the log count is read untracked.
        let seen = cx.derive(move |cx| format!("{} ({} log lines)", cx[me.name], cx.untracked(self.log).len()));
        cx.on_cleanup(|_| {});
        let page = SettingsPage::new(M::Settings)
            .group(SettingsGroup::new().title(M::Theme)
                .item(SettingsItem::new(M::Theme, Switch::new(dark)))
                .item(SettingsItem::new(M::Compact, Switch::new(compact)).description(M::Compact)))
            .group(SettingsGroup::new().title(M::Notifications)
                .item(SettingsItem::new(M::Notifications, Switch::new(notify)))
                .item(SettingsItem::new(M::Volume, Slider::new(volume).range(0.0, 1.0).step(0.1)))
                .item(SettingsItem::new(M::Standup, TimeField::new(standup)))
                .item(SettingsItem::new(M::LabelColor, row().gap_2().children((
                    ColorPicker::new(color),
                    text(move |cx| Text::data(cx[color].map(hex_code).unwrap_or_default())),
                )))));
        // Compact rows, by the switch, for everything below.
        env::provide_rule(env::Pref(Density::Compact), move |cx| cx[compact], move |_| column().p_4().gap_3().children((
            Header::new().title(M::Settings),
            Settings::new().id(Ids::Settings).label(M::Settings).query(query).page(page),
            Accordion::new(sections)
                .section(0, M::Integrations, move |_| row().gap_2().children((label(M::Repository), Tag::new(M::Connected).success())).into())
                .section(1, M::Chat, |_| label(M::Ready).into()),
            OtpInput::new(code).length(6).label(M::Verify),
            Tree::new(area, |_| vec![TreeItem::new(1u32, M::Engine).child(TreeItem::new(2u32, M::Widgets))]),
            List::labeled(reviewer, |_, s: &&'static str| Text::data(*s)).sections(|_| vec![ListSection::new(PEOPLE)]).searchable().id(Ids::Reviewers),
        )).children((
            // A preview in the other look: the design swapped for a subtree.
            show(move |cx| cx[dark]).then(|_| env::refine(env::Design, craft_ui::design::Design::new().theme(Theme::dark), |_| div().p_2().style(card()).child(label(M::Profile))).into()),
            // A theme edit and a component's look, for a subtree.
            env::refine(env::Theme, ThemeEdit::new().radius(2.0), |_| div().w(px(16.0)).h(px(16.0)).rounded_md().bg(ColorToken::Primary)),
            env::refine(env::Looks::<craft_ui::looks::Slider>::KEY, |part: &craft_ui::looks::SliderPart, look: craft_ui::recipe::Look| match part {
                craft_ui::looks::SliderPart::Thumb => look.rounded_none(),
                _ => look,
            }, move |_| Slider::new(volume)),
            // The team accent, provided and read.
            env::provide(Accent, rgb(0x16a34a), |_| div().id(Ids::Accent).w(px(16.0)).h(px(16.0)).style_with(|cx, s| s.bg(env::get(cx, Accent)))),
        )).children((
            text(move |cx| M::Assigned { who: cx[me.name].clone(), duty: cx[me].duty.clone() }),
            text(move |cx| Text::data(cx[seen].clone())),
            label(M::Docs).style_with(move |cx, s| s.opacity(cx[hint])),
            // Ids scoped per component instance.
            id_scope(Ids::Scoped, column().child(label(M::Profile).id(Ids::Value))),
            // A component built in a scope of its own.
            view(move |cx| { let n = cx.input(0u32); Button::new(M::Increment).on_click(move |cx| cx[n] += 1) }),
            // An overlay pinned to the corner, and one anchored to a button,
            // through a portal; a press outside or Escape dismisses it.
            portal(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(linear_gradient(90.0, rgb(0x2563eb), rgb(0x22c55e))).place(At::overlay(|at| at.right(px(8.0)).top(px(8.0))))),
            Button::new(M::Help).node_ref(anchor).on_click(move |cx| cx[pinned] = true),
            show(move |cx| cx[pinned]).then(move |_| portal(div().p_2().style(card()).child(label(M::TipCommands))
                .place(At::anchored(anchor, Placement::Bottom))
                .on(Dismiss, move |cx, _| cx[pinned] = false)).into()),
            Button::new(M::Profile).on_click(move |cx| cx[sheet] = true),
            Sheet::new(sheet).title(M::Profile).content_element(move |_| row().gap_2().children((Avatar::new().name(Text::data("Grace")), text(move |cx| Text::data(cx[me.name].clone()))))),
            // Typed text, from wherever focus is inside this box.
            div().focusable().p_1().on(Typed, move |cx, typed| cx[self.log].push(format!("typed {typed}"))).child(label(M::Search)),
        )))
    }
}

/// A design system's card: a plain value, applied with `.style(..)`.
fn card() -> StyleRefinement { craft_ui::rx::style().p_3().rounded_xl().border_1().bg(ColorToken::Background) }

#[view]
pub fn app(cx: &mut Ui, online: HostCell<bool>, labels: &Shared<u32, &'static str>) {
    let t = Tracker::new(cx);
    // Work the app owns: a first sync, cancelled if the app goes.
    cx.task(sleep(5.0), move |cx, ()| cx[t.log].push("loaded".into()));
    t.view(cx, online, labels)
}

/// The app's keys, bound once by whoever runs it.
pub fn bind_keys() {
    keymap::bind(craft_ui::shortcut!("mod-n"), Act::NewIssue);
    keymap::bind(craft_ui::shortcut!("mod-k"), Act::Commands);
    keymap::bind(craft_ui::shortcut!("mod-f"), Act::Search);
    keymap::rebind(Act::Save, [craft_ui::shortcut!("mod-s")]);
}
