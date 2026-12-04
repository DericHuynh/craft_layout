//! Triage: an issue tracker, written as an app is written, that uses every
//! feature of craft_ui and craft_reactive where an app would. Where
//! `tour.rs` lists features, this shows them in their place: each
//! component is the one a tracker would reach for there.
//!
//! Run: `cargo run --example triage` (from `ui/`). It drives the app
//! headless through a working session and prints "triage: every check
//! passed", or panics at the first step that does not hold.
//!
//! | Part | What it is | Features |
//! |---|---|---|
//! | Words | `M`, `Prio`, `Stage`, `Duty`, `German` | messages, arguments, plurals, selects, terms, parts, `ALL`, translations, `language_pack!`, `messages_for!`, `Text::spans` |
//! | Names | `names!` | ids, groups, peers, containers, preferences, actions (`NamedAction`, `keymap`, `cx.enable`, `shortcut`, `run_action`) |
//! | Data | `Issue`, `Person`, `Tracker` | `model!` (nested, fields struct), `keyed`, entries, field handles, `lens`, `write_fields`, transactions, effects, `which` |
//! | Queries | `Tracker::insights` | `filter`, `sort_by`, `select`, `partition`, `count`, `sum`, `distinct`, `group_by`, `window`, `first`, `map`, `join`, `rows`, `family`, `filter_map`, `project`, `derive_in_place`, `writable`, `untracked` |
//! | Server | `Server`, `Tracker::detail` | `resource`, `optimistic`, `action`, `loading`, `catch`, `task`, `enter`, `HostCell`, `Shared` |
//! | Shell | `shell` | title bar, menu bar, sidebar, resizable panes, status bar, palette, toasts, window open/close requests |
//! | Pages | `issues_page`, `board_page`, `insights_page`, `settings_page` | every component, regions (`show`, `switch`, `for_each`, `for_each_in`, virtualized, presence, `id_scope`, `portal`, `view`), styling, placement, events, environment, animation |

use std::cell::RefCell;
use std::rc::Rc;

use craft_ui::a11y::Role;
use craft_ui::components::{AlertVariant, IconName, Notification};
use craft_ui::keymap;
use craft_ui::prelude::*;
use craft_ui::rx::components::*;
use craft_ui::rx::{NamedAction, Shared};
use craft_ui::tasks::sleep;

// --- Words -----------------------------------------------------------------------

craft_ui::messages! {
/// Everything Triage says, in English; `GermanM` is checked against it.
pub enum M in m_views {
    App => "Triage",
    /// How many issues are open: a translation picks the plural form.
    Open { count: usize } => "{count} open",
    /// Who holds an issue, worded by their duty (a select).
    Assigned { who: String, duty: Duty } => "{who} is the {duty}",
    Comments { count: usize } => "{count} comments",
    NewIssue => "New issue",
    /// With a tooltip of its own: a message part.
    Save => "Save" { Tooltip: "Save the issue" },
    Sync => "Sync now",
    Synced => "Synced",
    Syncing => "Syncing",
    Offline => "You are offline",
    OfflineHint => "Changes are kept and sent when you reconnect",
    Issues => "Issues",
    Board => "Board",
    Insights => "Insights",
    Settings => "Settings",
    Title => "Title",
    TitleNeeded => "A title is needed",
    Priority => "Priority",
    Estimate => "Estimate",
    Done => "Done",
    Assignee => "Assignee",
    Due => "Due",
    Sprint => "Sprint",
    Standup => "Standup",
    LabelColor => "Label color",
    Impact => "Impact",
    Search => "Search",
    Commands => "Commands",
    CloseAll => "Close every issue",
    OpenFirst => "Open the first issue",
    Comment => "Comment",
    Post => "Post",
    Delete => "Delete",
    DeleteIssue => "Delete this issue?",
    Deleted => "Issue deleted",
    Saved => "Saved",
    Empty => "No issues match",
    EmptyHint => "Try another search",
    Filters => "Filters",
    Advanced => "Advanced",
    HighFirst => "Highest priority first",
    LowFirst => "Lowest priority first",
    Everyone => "Every priority",
    List => "List",
    Watch => "Watch",
    MoveTo => "Move to",
    CopyLink => "Copy link",
    Edit => "Edit",
    File => "File",
    Project => "Craft",
    Engine => "Engine",
    Widgets => "Widgets",
    PointsBy => "Points by priority",
    Burndown => "Burndown",
    Scope => "Scope",
    OpenPerDay => "Open issues per day",
    Load => "Team load",
    Flow => "Status flow",
    Theme => "Dark theme",
    Compact => "Compact rows",
    Notifications => "Notifications",
    Volume => "Alert volume",
    Verify => "Verification code",
    Integrations => "Integrations",
    Repository => "Repository",
    Chat => "Chat",
    Connected => "Connected",
    Tips => "Tips",
    TipCommands => "Open commands from anywhere",
    TipDrag => "Drag a card to change its stage",
    Describe => "Describe",
    Assign => "Assign",
    Confirm => "Confirm",
    Details => "Details",
    Activity => "Activity",
    Profile => "Profile",
    Docs => "Documentation",
    Ready => "Ready",
    Attach => "Drop files to attach",
    Attached(usize) => "{0} attached",
    Unsaved => "Unsaved issue",
    Pages => "Pages",
    Mine => "Only mine",
    Reviewed => "Mark reviewed",
    Health => "Service health",
    Loading => "Loading",
    Wide => "Wide",
    Narrow => "Narrow",
    Selected => "Selected",
    Help => "Help",
}
}

craft_ui::messages! {
/// An issue's priority: a message enum is also a plain value.
pub enum Prio in prio_views { Low => "Low", High => "High", Urgent => "Urgent" }
}

craft_ui::messages! {
/// Where an issue is on the board; `Stage::ALL` lists the columns.
pub enum Stage in stage_views { Todo => "To do", Doing => "Doing", Review => "Review", Shipped => "Shipped" }
}

craft_ui::messages! {
/// What a person does on an issue, chosen by `select!` in a translation.
pub enum Duty in duty_views { Owner => "owner", Reviewer => "reviewer" }
}

/// The status service's own enum, from another crate, shown through a
/// message enum.
mod status_api { #[derive(Clone, Copy, PartialEq, Debug)] pub enum Health { Up, Degraded } }
craft_ui::messages! { pub enum HealthMsg in health_views { Up => "Operational", Degraded => "Degraded" } }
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
craft_ui::language_pack! { pub German = GermanM, GermanPrio, GermanStage, GermanDuty, GermanHealth, craft_ui::strings::KitGerman }

// --- Names -----------------------------------------------------------------------

craft_ui::names! {
    /// Element ids: what tests, scripts and assistive technology find.
    Id: enum Ids { NewIssue, Draft, Table, Palette, Search, Card(u32), Column(u8), Comments, CommentDraft, Status, Estimate, Detail, Dropzone, Probe, Badge, Width, Log, Scoped, Value, Accent, Reviewed }
    /// A group: a card's parts style themselves by the card's hover.
    Group: enum Lift { Card }
    /// A peer: the hint after the title field follows the field's state.
    Peer: enum Hint { Title }
    /// A container: the main pane's children follow its width.
    Container: enum Pane { Main }
    /// The app's own preference, per subtree.
    Pref: enum Density { Compact }
    /// What keys, buttons, menu items and commands do: declared once.
    Action: enum Act { NewIssue, Commands, Save, Sync, Search }
}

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

craft_reactive::model! {
    /// Who holds an issue: a model nested in another.
    #[derive(Clone, PartialEq, Debug)]
    pub struct Person: PersonCells { pub name: String, pub duty: Duty }
}

craft_reactive::model! {
    /// An issue: each field a handle of its own, so a rule reading the
    /// title does not run for a change of stage. `IssueFields` lets a
    /// handler hold several fields mutably at once (`write_fields`).
    #[derive(Clone, PartialEq, Debug)]
    pub struct Issue: IssueCells, IssueFields { pub title: String, pub prio: Prio, pub stage: Stage, pub points: u32, pub done: bool, pub due: Option<craft_ui::intl::Date>, pub impact: usize, #[model] pub assignee: Person }
}

fn issue(title: &str, prio: Prio, stage: Stage, points: u32, who: u32) -> Issue {
    let assignee = Person { name: PEOPLE[who as usize].into(), duty: if who == 0 { Duty::Owner } else { Duty::Reviewer } };
    Issue { title: title.into(), prio, done: stage == Stage::Shipped, stage, points, due: None, impact: 3, assignee }
}

const PEOPLE: [&str; 2] = ["Ada", "Linus"];

/// A priority's or stage's place, for sorting and grouping.
fn rank(p: &Prio) -> u8 { Prio::ALL.iter().position(|q| q == p).unwrap_or(0) as u8 }
fn column_of(s: &Stage) -> u8 { Stage::ALL.iter().position(|q| q == s).unwrap_or(0) as u8 }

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
    issues: KeyedRef<'b, u32, Issue>,
    people: KeyedRef<'b, u32, &'static str>,
    open: SelectionRef<'b, u32, Issue>,
    open_count: DerivedRef<'b, usize>,
    next: InputRef<'b, u32>,
    draft: InputRef<'b, String>,
    draft_prio: InputRef<'b, Option<Prio>>,
    step: InputRef<'b, usize>,
    adding: InputRef<'b, bool>,
    closing: InputRef<'b, bool>,
    palette: InputRef<'b, bool>,
    deleting: InputRef<'b, bool>,
    selected: InputRef<'b, Option<u32>>,
    page: InputRef<'b, Page>,
    query: InputRef<'b, String>,
    log: InputRef<'b, Vec<String>>,
    syncing: InputRef<'b, bool>,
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
    fn create(self, cx: &mut Ctx) {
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
    fn close(self, cx: &mut Ctx, id: u32) {
        let issue = cx.entry(self.issues, id);
        cx[issue.done] = true;
    }

    /// Two fields of one issue held mutably at once: the compiler checks
    /// they are different fields, and only these two fields' readers run.
    fn mark_reviewed(self, cx: &mut Ctx, id: u32) {
        let issue = cx.entry(self.issues, id);
        cx.write_fields(issue, |mut f| {
            *f.stage = Stage::Review;
            *f.points = (*f.points).max(1);
        });
    }

    fn delete(self, cx: &mut Ctx) {
        if let Some(id) = cx[self.selected] {
            cx.remove(self.issues, &id);
            cx[self.log].push(format!("deleted #{id}"));
            self.toasts.push(cx, Notification::warning(M::Deleted));
        }
    }
}

// --- Shell: window chrome, navigation, palette ---------------------------------

/// The window: title bar, menus, a resizable sidebar beside the page, the
/// status bar; keys bound for the whole app.
fn shell<'b>(cx: &mut Ui<'b>, t: Tracker<'b>, online: HostCell<bool>, labels: &Shared<u32, &'static str>) -> View<'b> {
    let server = Server::default();
    let issues = issues_page(cx, t, server.clone(), online.clone());
    let board = board_page(cx, t);
    let insights = insights_page(cx, t, labels);
    let settings = settings_page(cx, t);
    let collapsed = cx.input(false);
    // The sidebar's width eases between its two sizes on the theme's motion
    // token (none under reduced motion).
    let width = cx.animated_with(move |cx| if cx[collapsed] { 56.0 } else { 200.0 }, || craft_ui::motion::Motion::Normal.ms());
    // Closing the window with a half-written issue asks first.
    cx.on_close_request(move |cx| if cx[t.draft].is_empty() { true } else { cx[t.closing] = true; false });
    // A link opened from outside (`triage://issue/2`) opens that issue.
    cx.on_open(move |cx, request| if let craft_ui::window::OpenRequest::Url(url) = request && let Some(id) = url.strip_prefix("triage://issue/").and_then(|n| n.parse().ok()) {
        cx[t.selected] = Some(id);
        cx[t.page] = Page::Issues;
    });
    // A handler with an id, called from the palette.
    let open_first = cx.handler(move |cx, &(): &()| {
        let first = t.open.keys(cx).first().copied();
        cx[t.selected] = first;
    });
    // A sync started from a menu, a key or the palette: work owned by the
    // shell's scope (`enter`), not by the palette that is closing.
    let this = cx.this();
    let sync = move |cx: &mut Ctx| {
        cx[t.syncing] = true;
        craft_ui::rx::enter(cx, this, move |cx| cx.task(sleep(30.0), move |cx, ()| { cx[t.syncing] = false; cx[t.log].push("synced".into()); }));
    };
    column().size_full()
        .on(Act::NewIssue, move |cx, _| cx[t.adding] = true)
        .on(Act::Commands, move |cx, _| cx[t.palette] = true)
        .on(Act::Save, move |cx, _| t.create(cx))
        .on(Act::Sync, move |cx, _| sync(cx))
        // A board card's request, heard here above it.
        .on(listen::<OpenIssue>(), move |cx, e| { cx[t.selected] = Some(e.0); cx[t.page] = Page::Issues; })
        // A key handled for this window only, ahead of the keymap.
        .shortcut(craft_ui::shortcut!("f2"), Act::NewIssue)
        .on(KeyDown, move |cx, e| if e.key == Key::F(9) { cx[t.log].push("f9".into()); })
        .children((
            TitleBar::new().child(label(M::App).font_semibold()),
            MenuBar::new()
                .menu(M::File, |m| m.action_of(Act::NewIssue).action_of(Act::Save).separator().action_of(Act::Sync))
                .menu(M::Edit, |m| m.action_of(Act::Search).action_of(Act::Commands))
                .menu(M::Help, |m| m.item(M::Docs, |_| {})),
            div().w_full().h(px(760.0)).child(Resizable::horizontal()
                .panel(ResizablePanel::new(div().style_with(move |cx, s| s.w(px(cx[width]))).child(sidebar(t, collapsed))).size(px(200.0)))
                .panel(ResizablePanel::new(div().size_full().container(Pane::Main).child(
                    switch(move |cx| cx[t.page]).case(Page::Issues, div().child(issues)).case(Page::Board, div().child(board)).case(Page::Insights, div().child(insights)).case_or_default(Page::Settings, div().child(settings)))))),
            status_bar(t, online),
            CommandPalette::new(t.palette).id(Ids::Palette).commands([
                Command::of(Act::NewIssue),
                Command::new(M::OpenFirst, move |cx| { cx.call(open_first, &()); }),
                Command::new(M::CloseAll, move |cx| {
                    let ids = t.open.keys(cx);
                    for id in ids { t.close(cx, id); }
                }),
                Command::of(Act::Sync),
            ]),
            AlertDialog::new(t.closing).title(M::Unsaved).ok_text(M::Save).on_ok(move |cx| { t.create(cx); true }),
            new_issue_dialog(t),
            toaster(t.toasts),
        ))
        .into()
}

fn sidebar<'b>(t: Tracker<'b>, collapsed: InputRef<'b, bool>) -> impl IntoView<'b> {
    let item = move |page: Page, name: M, icon: IconName| SidebarItem::new(name).icon(icon).active(move |cx| cx[t.page] == page).on_click(move |cx| cx[t.page] = page);
    Sidebar::new().label(M::App)
        .group(SidebarGroup::new(M::Project)
            .child(item(Page::Issues, M::Issues, IconName::Inbox).suffix(div().id(Ids::Badge).child(Badge::new().count(move |cx| cx[t.open_count]))))
            .child(item(Page::Board, M::Board, IconName::LayoutDashboard))
            .child(item(Page::Insights, M::Insights, IconName::ChartPie))
            .child(item(Page::Settings, M::Settings, IconName::Settings)))
        .footer(Toggle::new(collapsed).icon(IconName::PanelLeft))
}

/// What the app is doing: syncing (its icon turns on the animation clock
/// while it does), online or not, the region it formats for.
fn status_bar<'b>(t: Tracker<'b>, online: HostCell<bool>) -> impl IntoView<'b> {
    StatusBar::new()
        .left(row().gap_2().items_center().children((
            // While syncing, the icon turns with the animation clock, which
            // the rule reads only while it shows.
            show(move |cx| cx[t.syncing]).then(|_| row().gap_1().children((
                craft_ui::rx::icon(IconName::Refresh).style_with(|cx, s| s.visual_rotate(((craft_ui::rx::time(cx) / 1000.0) * 360.0) as f32 % 360.0)),
                label(M::Syncing),
            )).into())
            .otherwise(move |_| {
                let online = online.clone();
                show(move |cx| online.get(cx)).then(|_| label(M::Synced).into()).otherwise(|_| label(M::Offline).text_color(ColorToken::Destructive).into()).into()
            }),
            text(move |cx| M::Open { count: cx[t.open_count] }).id(Ids::Status),
        )))
        .right(row().gap_2().children((
            text(|cx| Text::data(format!("{} · {:?} · {}", env::get(cx, env::Region).tag(), env::get(cx, env::Locale), craft_ui::intl::number(craft_ui::intl::Quantity::decimal(1234.5, 1).unwrap())))),
            Kbd::new(Text::data("⌘K")),
        )))
}

/// A new issue, in three steps; Enter submits from any of them.
fn new_issue_dialog<'b>(t: Tracker<'b>) -> impl IntoView<'b> {
    Dialog::new(t.adding).title(M::NewIssue).on_submit(move |cx| t.create(cx))
        .content(move |_| column().gap_3().children((
            Stepper::new(t.step).step(Step::new(M::Describe)).step(Step::new(M::Assign)).step(Step::new(M::Confirm)),
            // A peer: the hint after the field shows while the field is
            // empty (its `Invalid` state).
            div().peer(Hint::Title).state(State::Invalid, move |cx| cx[t.draft].is_empty())
                .child(craft_ui::rx::components::Field::new(M::Title, TextInput::new(t.draft).id(Ids::Draft))),
            label(M::TitleNeeded).text_xs().text_color(ColorToken::Destructive).invisible().when(State::peer(Hint::Title, State::Invalid), |s| s.visible()),
            Select::new(t.draft_prio).items(Prio::ALL).placeholder(M::Priority).clearable(),
        )).into())
        // The save action's own button: its words, its enabled rule, its
        // handler (`.on(Act::Save, ..)` in the shell).
        .footer(|_| row().gap_2().child(Button::of(Act::Save).primary()).into())
}

// --- Issues: the list and the selected issue -----------------------------------

fn issues_page<'b>(cx: &mut Ui<'b>, t: Tracker<'b>, server: Server, online: HostCell<bool>) -> View<'b> {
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
    let narrowed = cx.filter(t.open, move |cx, i| (!cx[mine] || i.assignee.name == PEOPLE[0]) && cx[only].as_ref().is_none_or(|p| *p == i.prio));
    let sorted = cx.sort_by(narrowed, move |cx, i| if cx[high_first] { 2 - rank(&i.prio) as i8 } else { rank(&i.prio) as i8 });
    column().size_full().gap_2().p_4().children((
        Header::new().title(M::Issues).end(Button::of(Act::NewIssue).primary().id(Ids::NewIssue)),
        Breadcrumb::new().step(M::Project, move |cx| cx[t.page] = Page::Board).current(M::Issues),
        // An offline banner over the page while the host says so.
        show(move |cx| !online.get(cx)).then(|_| Alert::new(AlertVariant::Warning, M::OfflineHint).title(M::Offline).into()),
        // The toolbar's rows keep their natural widths in this subtree.
        env::provide(env::Layout, LayoutDefaults { row_items: Shrink::Equal, ..LayoutDefaults::CRAFT }, move |_| Toolbar::new().label(M::Filters)
            .child(div().w(px(220.0)).child(TextInput::new(t.query).placeholder(M::Search).id(Ids::Search).node_ref(search)))
            .child(ToolbarGroup::new(M::Edit)
                .child(Button::icon_only(IconName::ExternalLink, M::CopyLink))
                // Runs the save action as its shortcut would.
                .child(Button::icon_only(IconName::Check, M::Save).on_click(|_| craft_ui::rx::run_action(Act::Save))))
            .child(ButtonGroup::new().selected(t.page).option(Page::Issues, Button::new(M::List)).option(Page::Board, Button::new(M::Board)))
            .child(Toggle::new(mine).icon(IconName::User))
            .child(Popover::new().open(filters).trigger(Button::new(M::Filters).outline()).content(move |_| column().gap_2().children((
                RadioGroup::new(only).option(Prio::Low, Prio::Low).option(Prio::High, Prio::High).option(Prio::Urgent, Prio::Urgent),
                Button::new(M::Everyone).ghost().on_click(move |cx| cx[only] = None),
                column().children((
                    Radio::new(move |cx| cx[high_first]).label(M::HighFirst).on_click(move |cx| cx[high_first] = true),
                    Radio::new(move |cx| !cx[high_first]).label(M::LowFirst).on_click(move |cx| cx[high_first] = false),
                )),
                Collapsible::new(advanced).trigger(Button::new(M::Advanced).ghost()).content(move |_| Checkbox::new(mine).label(M::Mine).into()),
            )).into()))),
        // The table, or an empty state when nothing matches.
        show(move |cx| cx[t.open_count] > 0)
            .then(move |_| div().h(px(240.0)).rounded_lg().border_1().border_color(Sides::ALL, ColorToken::Border).overflow_hidden()
                .child(Table::new(sorted).label(M::Issues).id(Ids::Table).selected(t.selected)
                    .on_activate(move |cx, id| t.close(cx, *id))
                    // A field column follows that field alone.
                    .column(|c| c.field(M::Title, |i| i.title).sortable().width(px(220.0)))
                    .column(|c| c.text(M::Priority, |_, i| i.prio.clone()).sort_by_key(|i| rank(&i.prio)))
                    .column(|c| c.view(M::Assignee, |_, entry| text(move |cx| Text::data(cx[entry].assignee.name.clone())).into())))
                .into())
            .otherwise(|_| Empty::new().media(craft_ui::rx::icon(IconName::Inbox)).title(M::Empty).description(M::EmptyHint).into()),
        Pagination::new(page, 3).label(M::Pages),
        // The selected issue: a component per issue, keyed, so moving the
        // selection builds the new one and drops the old.
        for_each(move |cx| cx[t.selected]).key(|id| *id).row(move |Row { cx, item, .. }| {
            let id = *cx.untracked(item);
            detail(cx, t, id, server.clone())
        }),
    )).into()
}

/// One issue: its fields, its comments from the server, its menu.
fn detail<'c, 'b>(cx: &mut Sub<'c, 'b>, t: Tracker<'b>, id: u32, server: Server) -> View<'c> {
    let issue = cx.entry(t.issues, id);
    // The title as a binding of its own, through a lens on the entry.
    let title = cx.alloc(lens(issue, |i: &Issue| &i.title, |i: &mut Issue| &mut i.title));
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
                Button::new(M::Reviewed).id(Ids::Reviewed).on_click(move |cx| t.mark_reviewed(cx, id)),
                DropdownMenu::new().trigger(Button::icon_only(IconName::Ellipsis, M::Edit)).menu(move |m| m
                    .item(M::CopyLink, |_| {})
                    .submenu(M::MoveTo, move |m| Stage::ALL.iter().fold(m, |m, s| { let s = s.clone(); m.item(s.clone(), move |cx| cx[issue.stage] = s.clone()) }))
                    .separator()
                    .item(M::Delete, move |cx| cx[t.deleting] = true)),
            )),
            TabBar::new(tab).tab(0, M::Details).tab(1, M::Activity),
            switch(move |cx| cx[tab]).case(0, column().gap_2().children((
                DescriptionList::new().columns(2)
                    .item(M::Assignee, row().gap_1().children((
                        Avatar::new().name(Text::data(PEOPLE[0])),
                        HoverCard::new(text(move |cx| Text::data(cx[issue.assignee.name].clone())), move |_| text(move |cx| M::Assigned { who: cx[issue.assignee.name].clone(), duty: cx[issue.assignee.duty].clone() }).into()),
                    )), 1)
                    .item(M::Priority, text(move |cx| cx[issue.prio].clone()), 1)
                    .item(M::Due, DatePicker::new(issue.due), 2),
                craft_ui::rx::components::Field::new(M::Title, TextInput::new(title)),
                Select::new(Binding::split(move |cx| Some(cx[issue.prio].clone()), move |cx, p: Option<Prio>| if let Some(p) = p { cx[issue.prio] = p; })).items(Prio::ALL),
                NumberInput::new(issue.points).label(M::Estimate),
                TextInput::new(estimate_text).id(Ids::Estimate).label(M::Estimate),
                text(move |cx| Text::data(match cx[estimate] { Some(n) => format!("{n} points"), None => "?".into() })),
                // A model's field binds as it is.
                Checkbox::new(issue.done).label(M::Done),
                Rating::new(issue.impact).label(M::Impact),
                Link::new(M::Docs).href(craft_ui::url::Url::from_static("https://example.com/issues")),
            )).into())
            .case_or_default(1, column().gap_2().children((
                text(move |cx| match cx[count] { Some(n) => M::Comments { count: n }.into(), None => Text::from(M::Loading) }).id(Ids::Comments),
                show(move |cx| comments.loading(cx)).then(|_| spinner().into()),
                // Comments fade out as they leave (`presence`).
                div().h(px(80.0)).child(ScrollArea::new(column().child(for_each(move |cx| cx[shown].clone()).key(|c: &String| c.clone()).presence(craft_ui::motion::Motion::Normal)
                    .row(|Row { item, presence, .. }| text(move |cx| Text::data(cx[item].clone())).style_with(move |cx, s| if presence.leaving(cx) { s.opacity(0.4) } else { s }).into())))),
                // Focus marks the box as being written in.
                TextInput::new(draft).multiline(3).id(Ids::CommentDraft).label(M::Comment),
                Button::new(M::Post).on_click(post),
            )).into()),
            AlertDialog::new(t.deleting).title(M::DeleteIssue).danger().ok_text(M::Delete).on_ok(move |cx| { t.delete(cx); true }),
        ))
        .into()
}

// --- Board: cards by stage -------------------------------------------------------

fn board_page<'b>(cx: &mut Ui<'b>, t: Tracker<'b>) -> View<'b> {
    let hovered = cx.input(None::<u32>);
    let attached = cx.input(0usize);
    // "Is it this card?" per card: a new hover runs two cards' rules.
    let current = cx.which(move |cx| cx[hovered]);
    let columns: Vec<View<'b>> = Stage::ALL.iter().map(|stage| {
        let stage = stage.clone();
        let cards = cx.filter(t.issues, { let stage = stage.clone(); move |_, i| i.stage == stage });
        let n = cx.count(cards);
        let col = column_of(&stage);
        column().id(Ids::Column(col)).w(px(180.0)).gap_1().p_2().rounded_lg().bg(ColorToken::Muted)
            // A card dropped here moves to this stage.
            .on(Dropped, { let stage = stage.clone(); move |cx, drop| if let craft_ui::events::DragData::Text(id) = &drop.data { if let Ok(id) = id.parse::<u32>() { let card = cx.entry(t.issues, id); cx[card.stage] = stage.clone(); } } })
            .children((
                row().children((label(stage.clone()).font_semibold(), spacer(), text(move |cx| Text::data(cx[n].to_string())))),
                for_each_in(cards).row(move |entry| {
                    let id = *entry.item.key();
                    let card = entry.cx.entry(t.issues, id);
                    ContextMenu::new().menu(move |m| m.check_item(M::Watch, move |cx| cx[card.done], move |cx| cx[card.done] = !cx[card.done]))
                        .child(column().id(Ids::Card(id)).group(Lift::Card).p_2().rounded_md().bg(ColorToken::Background)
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
    )).into()
}

// --- Insights: queries, charts, the sprint ---------------------------------------

fn insights_page<'b>(cx: &mut Ui<'b>, t: Tracker<'b>, labels: &Shared<u32, &'static str>) -> View<'b> {
    let (done, todo) = cx.partition(t.issues, |_, i| i.done);
    let points = cx.sum(todo, |_, i| i.points);
    let prios = cx.distinct(t.issues, |_, i| rank(&i.prio));
    let by_points = cx.sort_by(t.issues, |_, i| core::cmp::Reverse(i.points));
    let top = cx.first(by_points, 2);
    let day = cx.input(0usize);
    let paged = cx.window(by_points, move |cx| cx[day] * 2, 2);
    let urgent = cx.select(t.issues, |_, i| (i.prio == Prio::Urgent).then_some(i.points));
    let lengths = cx.map(t.issues, |_, i| i.title.len());
    let owners = cx.join(t.issues, t.people, |i| PEOPLE.iter().position(|p| *p == i.assignee.name).unwrap_or(0) as u32);
    let board = cx.group_by(t.issues, |_, i| column_of(&i.stage));
    let done_count = cx.count(done);
    // A value per person, made when first read and kept per key.
    let load = cx.family(move |cx, who: &u32| cx.iter(t.issues).filter(|(_, i)| !i.done && i.assignee.name == PEOPLE[*who as usize]).map(|(_, i)| i.points).sum::<u32>());
    // Per entry, kept per changed entry: the urgent titles, shouted.
    let shouted = cx.filter_map(t.issues, |_, _, i| (i.prio == Prio::Urgent).then(|| i.title.to_uppercase()));
    // A collection the rule rebuilds whole: words used in titles, counted.
    let words = cx.project(move |cx, out| {
        let mut counts = std::collections::BTreeMap::new();
        for (_, i) in cx.iter(t.issues) { for w in i.title.split_whitespace() { *counts.entry(w.to_lowercase()).or_insert(0u32) += 1; } }
        out.reconcile(counts);
    });
    // A sprint goal derived from the points, which the user may override.
    let goal = cx.writable(move |cx| cx[points] + 2);
    // A line kept in place: readers run only when it reports a change.
    let summary = cx.derive_in_place(String::new(), move |cx, out: &mut String| {
        let now = format!("{} open, {} done", cx[t.open_count], cx[done_count]);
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
    let sprint = cx.animated(move |cx| cx[done_count] as f32 / cx.len(t.issues).max(1) as f32, 300.0);
    let by_prio = move |cx: &Ctx| Prio::ALL.iter().map(|p| (p.clone(), cx.iter(t.issues).filter(|(_, i)| !i.done && i.prio == *p).map(|(_, i)| i.points as f32).sum::<f32>())).collect::<Vec<_>>();
    let burndown = move |cx: &Ctx| (0..5u32).map(|d| (d, (cx[points] as f32 - d as f32).max(0.0))).collect::<Vec<_>>();
    let by_owner = move |cx: &Ctx| (0..2u32).map(|who| (PEOPLE[who as usize], *cx.at(load, &who) as f32)).collect::<Vec<_>>();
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
                Chart::pie(rows(t.open), |_, i: &Issue| Text::data(i.title.clone()), |i| i.points as f32).inner_radius(0.5),
                Chart::candlestick(|_| vec![(1u32, [3.0f32, 4.0, 2.0, 3.0]), (2, [3.0, 3.0, 1.0, 2.0])], |_, (d, _): &(u32, [f32; 4])| Text::data(d.to_string()), |&(_, ohlc)| ohlc).label(M::OpenPerDay),
                Chart::radars(by_owner).label(M::Load),
                Sankey::new(|_| vec![(Stage::Todo, Stage::Doing, 3.0), (Stage::Doing, Stage::Review, 2.0), (Stage::Review, Stage::Shipped, 1.0)], |_, s: &Stage| s.clone()).label(M::Flow),
            )),
        // Every write appends here; thousands of lines stay cheap, only the
        // visible rows exist.
        for_each(move |cx| (0..cx[t.log].len()).collect::<Vec<_>>()).virtualized(cx, 20.0, move |row| text(move |cx| Text::data(cx[t.log].get(cx[row.item]).cloned().unwrap_or_default())).h(px(20.0)).into()).id(Ids::Log).h(px(100.0)),
        row().gap_2().children((label(M::Health), label(HealthMsg::from(status_api::Health::Up)))),
    )).into()
}

// --- Settings ----------------------------------------------------------------------

fn settings_page<'b>(cx: &mut Ui<'b>, t: Tracker<'b>) -> View<'b> {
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
    let seen = cx.derive(move |cx| format!("{} ({} log lines)", cx[me.name], cx.untracked(t.log).len()));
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
        Settings::new().label(M::Settings).query(query).page(page),
        Accordion::new(sections)
            .section(0, M::Integrations, move |_| row().gap_2().children((label(M::Repository), Tag::new(M::Connected).success())).into())
            .section(1, M::Chat, |_| label(M::Ready).into()),
        OtpInput::new(code).length(6).label(M::Verify),
        Tree::new(area, |_| vec![TreeItem::new(1u32, M::Engine).child(TreeItem::new(2u32, M::Widgets))]),
        List::labeled(reviewer, |_, s: &&'static str| Text::data(*s)).sections(|_| vec![ListSection::new(PEOPLE)]).searchable(),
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
        view(move |cx| { let n = cx.input(0u32); Button::new(Text::data("+1")).on_click(move |cx| cx[n] += 1) }),
        // An overlay pinned to the corner, and one anchored to a button,
        // through a portal; a press outside or Escape dismisses it.
        portal(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(linear_gradient(90.0, rgb(0x2563eb), rgb(0x22c55e))).place(At::overlay(|at| at.right(px(8.0)).top(px(8.0))))),
        Button::new(M::Help).node_ref(anchor).on_click(move |cx| cx[pinned] = true),
        show(move |cx| cx[pinned]).then(move |_| portal(div().p_2().style(card()).child(label(M::TipCommands))
            .place(At::anchored(anchor, Placement::Bottom))
            .on(Dismiss, move |cx, _| cx[pinned] = false)).into()),
        Button::new(M::Profile).on_click(move |cx| cx[sheet] = true),
        Sheet::new(sheet).title(M::Profile).content(move |_| row().gap_2().children((Avatar::new().name(Text::data("Grace")), text(move |cx| Text::data(cx[me.name].clone())))).into()),
        // Typed text, from wherever focus is inside this box.
        div().focusable().p_1().on(Typed, move |cx, typed| cx[t.log].push(format!("typed {typed}"))).child(label(M::Search)),
    )))
}

/// A design system's card: a plain value, applied with `.style(..)`.
fn card() -> StyleRefinement { craft_ui::rx::style().p_3().rounded_xl().border_1().bg(ColorToken::Background) }

fn app<'b>(cx: &mut Ui<'b>, online: HostCell<bool>, labels: &Shared<u32, &'static str>) -> View<'b> {
    let t = Tracker::new(cx);
    // Work the app owns: a first sync, cancelled if the app goes.
    cx.task(sleep(5.0), move |cx, ()| cx[t.log].push("loaded".into()));
    shell(cx, t, online, labels)
}

// --- A working session, headless -------------------------------------------------

fn main() {
    keymap::bind(craft_ui::shortcut!("mod-n"), Act::NewIssue);
    keymap::bind(craft_ui::shortcut!("mod-k"), Act::Commands);
    keymap::bind(craft_ui::shortcut!("mod-f"), Act::Search);
    keymap::rebind(Act::Save, [craft_ui::shortcut!("mod-s")]);
    env::set(env::ReducedMotion, true);
    let online = HostCell::new(true);
    let labels = Shared::new();
    labels.insert(1, "bug");
    let (host, shared) = (online.clone(), labels.clone());
    let mut ui = Harness::rx(1400.0, 1000.0, move |cx| app(cx, host.clone(), &shared));
    assert_eq!(ui.text(Ids::Status), "3 open");

    // A new issue: the save action is disabled until it has a title; Enter
    // submits the dialog.
    ui.click(Ids::NewIssue);
    let save = |ui: &Harness| ui.accessibility().into_iter().find(|n| n.role == Role::Button && n.name == "Save").map(|n| n.disabled);
    assert_eq!(save(&ui), Some(true));
    ui.click(Ids::Draft);
    ui.type_text("Dark mode");
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Status), "4 open");
    assert!(ui.exists("Saved"), "a toast");

    // Search narrows the table; clearing it brings the rows back.
    ui.click(Ids::Search);
    ui.type_text("slow");
    assert_eq!(ui.text(Ids::Status), "1 open");
    for _ in 0..4 { ui.press(Key::Backspace); }
    assert_eq!(ui.text(Ids::Status), "4 open");

    // Selecting a row opens its detail; Enter on it closes the issue.
    ui.within(Ids::Table).click("Typo in settings");
    assert!(ui.exists(Ids::Detail));
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Status), "3 open");

    // Two fields written together, from one handler.
    ui.within(Ids::Table).click("Crash on save");
    ui.click(Ids::Reviewed);

    // Comments: the count loads from the server, a post shows at once and
    // stays when the server's answer lands.
    ui.click(Role::Tab.named(M::Activity));
    assert_eq!(ui.text(Ids::Comments), "Loading");
    ui.advance(10.0);
    assert_eq!(ui.text(Ids::Comments), "0 comments");
    ui.click(Ids::CommentDraft);
    ui.type_text("Reproduced");
    ui.click(Role::Button.named(M::Post));
    assert!(ui.exists("Reproduced"), "shown before the server has it");
    ui.advance(40.0);
    assert!(ui.exists("Reproduced"));
    assert_eq!(ui.text(Ids::Comments), "1 comments");

    // The palette by its shortcut; a command by its name.
    ui.press_with(Key::Char('k'), Modifiers { control: true, ..Modifiers::default() });
    ui.type_text("close every");
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Status), "0 open");
    assert!(ui.exists("No issues match"), "the empty state");

    // A sync from the palette: the status bar says so until it lands.
    ui.press_with(Key::Char('k'), Modifiers { control: true, ..Modifiers::default() });
    ui.type_text("sync");
    ui.press(Key::Enter);
    assert!(ui.exists("Syncing"));
    ui.advance(30.0);
    assert!(!ui.exists("Syncing") && ui.exists("Synced"));

    // The board: a card's click asks the app, through an app event, to
    // open its issue.
    ui.click(Role::Button.named(M::Board));
    ui.click(Ids::Card(1));
    assert!(ui.exists(Ids::Detail), "the board card opened its issue");

    // Insights: every query in one line.
    ui.click(Role::Button.named(M::Insights));
    let probe = ui.text(Ids::Probe);
    assert!(probe.starts_with("points 0 done 4 prios 3 top [1, 3] page [1, 3] urgent 1 titles 4 owners 4 words 10 shouted [\"CRASH ON SAVE\"] goal 2 load 0/0 labels 1"), "{probe}");
    assert!(ui.exists("Review 2"), "two fields written together moved the crash into review: {:?}", ui.texts());
    labels.insert(2, "ux");
    assert!(ui.text(Ids::Probe).ends_with("labels 2"), "a shared collection, written from outside");

    // The host's network state, set from outside the graph.
    online.set(false);
    assert!(ui.exists("You are offline"));

    // Settings: an app key provided to a subtree; scoped ids.
    ui.click(Role::Button.named(M::Settings));
    assert!(ui.exists("Grace is the owner"));
    assert_eq!(ui.text(craft_ui::name::Id::new(Ids::Scoped).child(Ids::Value)), "Profile");
    assert!(ui.semantics::<M>().find(|n| matches!(n.label, craft_ui::a11y::Label::Message(M::Settings))).is_some(), "the semantic tree names elements by message");

    // A link from outside opens an issue; F9, handled by the window, logs.
    craft_ui::window::open(craft_ui::window::OpenRequest::Url("triage://issue/3".into()));
    ui.advance(1.0);
    assert!(ui.exists(Ids::Detail));
    ui.press(Key::F(9));

    // The same app in German: the environment changes, not the code, and
    // nothing is left in English, the kit's words included.
    craft_ui::strings::clear_untranslated();
    let shared = labels.clone();
    let german = Harness::rx(1400.0, 1000.0, move |_| env::refine(env::Translation, German, { let shared = shared.clone(); move |cx| app(cx, HostCell::new(true), &shared) }));
    assert_eq!(german.text(Ids::Status), "3 offen");
    assert!(german.exists("Tickets") && german.exists("Dringend"));
    assert!(craft_ui::strings::untranslated().is_empty(), "{:?}", craft_ui::strings::untranslated());
    println!("triage: every check passed");
}
