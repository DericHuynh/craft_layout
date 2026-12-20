//! craft_ui, every feature in one file: a project workspace, written the
//! way an app would be, then driven headless with a check for each claim.
//! For reviewing the public API: if a feature is not here, it is not part
//! of the framework (see the index below).
//!
//! Run: `cargo run --example tour` (from `ui/`). It prints "tour: every
//! check passed" or panics at the first claim that does not hold.
//!
//! | Area | Where |
//! |---|---|
//! | Words: messages, arguments, plurals, selects, terms, parts, `ALL` | `M`, `Prio`, `Duty` (`#[messages]`), `Prio::ALL` |
//! | Translations, language packs, the kit's German, foreign enums | `GermanM`, `GermanPrio`, `German` (`language_pack!`), `messages_for!` |
//! | Names: ids, groups, peers, containers, preferences, actions | `#[name(..)]` (`Ids`, `Card`, `Hint`, `Pane`, `Density`, `Act`) |
//! | Actions and keys | `Act` (`Action`, `NamedAction`), `keymap::bind/rebind`, `Element::shortcut`, `cx.enable` |
//! | State | `cx.input`, `cx.derive`, `cx.derive_in_place`, `cx.effect`, `cx.transaction`, `cx.set`, `cx.which`, `HostCell`, `Binding::split`, `lens` |
//! | Models | `Task`, `Owner` (`#[derive(Model)]`, nested `#[model]`), `cx.model`, `cx.entry`, field handles |
//! | Collections and queries | `cx.keyed`, `insert/remove/get/iter/len`, `filter`, `sort_by`, `select`, `partition`, `count`, `sum`, `distinct`, `group_by`, `window`, `first`, `map`, `join`, `rows` |
//! | Views and regions | `column/row/div/grid`, tuple `children`, `spacer`, `label`, `text`, `text_of`, `show`, `switch`, `for_each`, `for_each_in`, `id_scope`, `portal`, `view` |
//! | Styling | Tailwind names, `px`, `relative`, tokens, gradients, `.style(recipe)`, `.when(..)` with `State`, groups, peers, containers, preferences, `transition` |
//! | Placement | `At::overlay`, `At::anchored` |
//! | Events | `Click`, `Hover`, `KeyDown`, `Focus`, `FocusWithin`, `Wheel`, `Drag`/`drag_data`, `Dropped`, `Dismiss`, `Submit`, app events (`emit`, `listen`) |
//! | Environment | `env::provide/provide_rule/refine/set/get` with an app key, `Theme`/`ThemeEdit`, `Layout`, `Pref`, `Region`, `Locale`, `Looks`, `Design`, `Translation` |
//! | Components | every one in `rx::components` (see `components_page`) |
//! | Testing | `Harness`: click, type, press, hover, advance, texts, bounds, roles, `within`, accessibility, semantics, `strings::untranslated` |

use craft_ui::components::{AlertVariant, IconName, Notification};
use craft_ui::keymap;
use craft_ui::prelude::*;
use craft_ui::rx::components::*;
use craft_ui::rx::NamedAction;
use craft_ui::a11y::Role;
use craft_ui::rx::Model;

// --- Words ------------------------------------------------------------------------

/// Every word the app shows. English is here; other languages are
/// `translations!`, checked against these when they compile.
#[messages]
pub enum M {
    #[text("Workspace")] Workspace,
    /// How many tasks are open: translations choose a plural form.
    #[text("{count} open")] Open { count: usize },
    /// Who did what: `role` chooses the wording (a select).
    #[text("{who} is the {role}")] Assigned { who: String, role: Duty },
    #[text("New task")] NewTask,
    /// With a tooltip of its own: a message part.
    #[text("Save", Tooltip = "Save the workspace")] Save,
    #[text("Title")] Title,
    #[text("Priority")] Priority,
    #[text("Done")] Done,
    #[text("Tasks")] Tasks,
    #[text("Board")] Board,
    #[text("Settings")] Settings,
    #[text("Search")] Search,
    #[text("Commands")] Commands,
    #[text("Close every task")] CloseAll,
    #[text("Volume")] Volume,
    #[text("Dark theme")] Theme,
    #[text("Compact rows")] Compact,
    #[text("Pick")] Pick,
    #[text("Picked")] Picked,
    #[text("Note")] Note,
    #[text("Saved")] Saved,
    #[text("Nothing here")] Empty,
    #[text("Profile")] Profile,
    #[text("Points by priority")] Points,
    #[text("Funnel")] Funnel,
    #[text("Code")] Code,
    #[text("Due")] Due,
    #[text("Start")] Start,
    #[text("Color")] Color,
    #[text("Slides")] Slides,
    #[text("Rating")] Rate,
    #[text("Steps")] Steps,
    #[text("One")] One,
    #[text("Two")] Two,
    #[text("Three")] Three,
    #[text("More")] More,
    #[text("Delete?")] Delete,
    #[text("Filters")] Filters,
    #[text("Panel")] Panel,
    #[text("Files")] Files,
    #[text("Tree")] Tree,
    #[text("Pages")] Pages,
    #[text("Status")] Status,
    #[text("Ready")] Ready,
    #[text("Details")] Details,
    #[text("Home")] Home,
    #[text("Edit")] Edit,
    #[text("Copy")] Copy,
    #[text("Paste")] Paste,
    #[text("Hidden")] Hidden,
    #[text("Drop here")] Drop,
    #[text("{0} dropped")] Dropped(usize),
    #[text("Scrolled")] Scrolled,
    #[text("Focused")] Focused,
    #[text("Region")] Region,
    #[text("line {0}")] Line(i32),
    #[text("+")] Increment,
}

/// A task's priority: a message enum is also a plain value.
#[messages]
pub enum Prio {
    #[text("Low")] Low,
    #[text("High")] High,
    #[text("Urgent")] Urgent,
}

/// A duty, chosen by `select!` in a translation.
#[messages]
pub enum Duty {
    #[text("owner")] Owner,
    #[text("reviewer")] Reviewer,
}

/// Another crate's enum (a backend's), shown through a message enum.
mod backend { #[derive(Clone, Copy, PartialEq, Debug)] pub enum Health { Ok, Degraded } }
#[messages] pub enum HealthMsg { #[text("Healthy")] Ok, #[text("Degraded")] Degraded }
craft_ui::messages_for! { backend::Health => HealthMsg { Ok, Degraded } }

craft_ui::translations! { pub GermanM for M as "de" {
    terms { Product: "Werkbank" }
    M::Workspace => "{-Product}",
    M::Open { count: n } => plural!(n, one: "{n} offen", other: "{n} offen"),
    M::Assigned { who: w, role: r } => select!(r, Owner: "{w} ist Besitzer", other: "{w} prüft"),
    M::NewTask => "Neue Aufgabe",
    M::Save => "Speichern" { Tooltip: "Arbeitsbereich speichern" },
    M::Title => "Titel",
    M::Priority => "Priorität",
    M::Done => "Erledigt",
    M::Tasks => "Aufgaben",
    M::Board => "Tafel",
    M::Settings => "Einstellungen",
    M::Search => "Suche",
    M::Commands => "Befehle",
    M::CloseAll => "Alle Aufgaben schließen",
    M::Volume => "Lautstärke",
    M::Theme => "Dunkles Design",
    M::Compact => "Kompakte Zeilen",
    M::Pick => "Wählen",
    M::Picked => "Gewählt",
    M::Note => "Notiz",
    M::Saved => "Gespeichert",
    M::Empty => "Nichts hier",
    M::Profile => "Profil",
    M::Points => "Punkte nach Priorität",
    M::Funnel => "Trichter",
    M::Code => "Code",
    M::Due => "Fällig",
    M::Start => "Beginn",
    M::Color => "Farbe",
    M::Slides => "Folien",
    M::Rate => "Bewertung",
    M::Steps => "Schritte",
    M::One => "Eins",
    M::Two => "Zwei",
    M::Three => "Drei",
    M::More => "Mehr",
    M::Delete => "Löschen?",
    M::Filters => "Filter",
    M::Panel => "Bereich",
    M::Files => "Dateien",
    M::Tree => "Baum",
    M::Pages => "Seiten",
    M::Status => "Status",
    M::Ready => "Bereit",
    M::Details => "Details",
    M::Home => "Start",
    M::Edit => "Bearbeiten",
    M::Copy => "Kopieren",
    M::Paste => "Einfügen",
    M::Hidden => "Verborgen",
    M::Drop => "Hier ablegen",
    M::Dropped(a0) => "{a0} abgelegt",
    M::Scrolled => "Gescrollt",
    M::Focused => "Fokussiert",
    M::Region => "Region",
    M::Line(n) => "Zeile {n}",
    M::Increment => "+",
}}

craft_ui::translations! { pub GermanPrio for Prio as "de" { Prio::Low => "Niedrig", Prio::High => "Hoch", Prio::Urgent => "Dringend" } }
craft_ui::translations! { pub GermanRole for Duty as "de" { Duty::Owner => "Besitzer", Duty::Reviewer => "Prüfer" } }
craft_ui::translations! { pub GermanHealth for HealthMsg as "de" { HealthMsg::Ok => "Gesund", HealthMsg::Degraded => "Beeinträchtigt" } }

// One language, provided together; checked when it compiles to be one
// language. The kit's own words come with it.
craft_ui::language_pack! { pub German = GermanM, GermanPrio, GermanRole, GermanHealth, craft_ui::strings::KitGerman, craft_ui::rx::components::ColorNamesGerman }

// --- Names --------------------------------------------------------------------------

// Every name is an enum value, never a string; `#[name(..)]` gives each the
// derives and the impl its kind needs.
/// Element ids, found by tests, scripts and assistive technology.
#[name(Id)]
enum Ids { Count, New, Draft, Table, Settings, Choices, Palette, Section(u8), Row(u32), Hover, Wheel, Dropzone, Probe, Scoped, Badge, Pinned, Toast, Echo, Value, Region }

/// A group: its children style themselves by its state.
#[name(Group)]
enum Card { Task }

/// A peer: a later sibling styles itself by its state.
#[name(Peer)]
enum Hint { Title }

/// A container: its children style themselves by its size.
#[name(Container)]
enum Pane { Main }

/// An app's own preference, per subtree.
#[name(Pref)]
enum Density { Compact }

/// What keys, buttons, menu items and commands do: one declaration.
#[name(Action)]
enum Act { NewTask, Commands, Save }

/// Each action names itself, so what is made from it shows its words.
impl NamedAction for Act {
    fn label(&self) -> Text { match self { Act::NewTask => M::NewTask.into(), Act::Commands => M::Commands.into(), Act::Save => M::Save.into() } }
}

/// An app event: emitted in one place, heard by a listener above.
#[derive(Clone, Debug)]
struct Picked(u32);
impl AppEvent for Picked {}

/// An app environment key: a value a subtree provides.
struct Accent;
impl env::EnvKey for Accent { type Value = &'static str; fn default() -> &'static str { "blue" } }

// --- Data ---------------------------------------------------------------------------

/// A task's owner: a model nested in another.
#[derive(Clone, PartialEq, Debug, Model)]
pub struct Owner { pub name: String, pub role: Duty }

/// A task: each field is a handle of its own, so a rule reading the
/// title does not run for a change of `done`.
#[derive(Clone, PartialEq, Debug, Model)]
pub struct Task { pub title: String, pub prio: Prio, pub points: u32, pub done: bool, #[model] pub owner: Owner }

/// A priority's place, for sorting and grouping (a message enum is not
/// ordered; `Prio::ALL` lists a fieldless one's values in order).
fn rank(p: &Prio) -> u8 { Prio::ALL.iter().position(|q| q == p).unwrap_or(0) as u8 }

fn task(title: &str, prio: Prio, points: u32, who: u32) -> Task {
    Task { title: title.into(), prio, points, done: false, owner: Owner { name: ["Ada", "Linus"][who as usize].into(), role: if who == 0 { Duty::Owner } else { Duty::Reviewer } } }
}

/// The workspace as a feature: a `Copy` struct of handles, its logic and
/// views ordinary methods.
#[derive(Clone, Copy)]
struct Workspace<'b> {
    tasks: Keyed<'b, u32, Task>,
    people: Keyed<'b, u32, &'static str>,
    open: &'b Selection<'b, u32, Task>,
    open_count: Derived<'b, usize>,
    next: Input<'b, u32>,
    draft: Input<'b, String>,
    prio: Input<'b, Option<Prio>>,
    adding: Input<'b, bool>,
    palette: Input<'b, bool>,
    selected: Input<'b, Option<u32>>,
    section: Input<'b, u8>,
    log: Input<'b, Vec<String>>,
}

impl<'b> Workspace<'b> {
    fn new(cx: &mut Ui<'b>) -> Self {
        let tasks = cx.keyed::<u32, Task>();
        for (id, t) in [(1, task("Crash on save", Prio::Urgent, 5, 0)), (2, task("Typo", Prio::Low, 1, 1)), (3, task("Slow search", Prio::High, 3, 0))] { cx.insert(tasks, id, t); }
        let people = cx.keyed::<u32, &'static str>();
        cx.insert(people, 0, "Ada");
        cx.insert(people, 1, "Linus");
        let open = cx.filter(tasks, |_, t| !t.done);
        let selected = cx.input(None::<u32>);
        // An effect: keeps the selection on an open task.
        cx.effect(move |cx| cx[selected].filter(|id| cx.get(tasks, id).is_some_and(|t| !t.done)), move |cx, still| cx.set(selected, still));
        let draft = cx.input(String::new());
        // Saving needs a title: buttons, menu items, commands and keys
        // made from `Act::Save` follow it.
        cx.enable(Act::Save, move |cx| !cx[draft].trim().is_empty());
        Workspace {
            tasks, people, open,
            open_count: cx.count(open),
            next: cx.input(4), draft, prio: cx.input(Some(Prio::High)),
            adding: cx.input(false), palette: cx.input(false), selected,
            section: cx.input(0), log: cx.input(Vec::new()),
        }
    }

    /// One transaction: readers see the new task, the cleared draft and
    /// the closed dialog together.
    fn create<'c>(self, cx: &mut Ctx<'c>) where 'b: 'c {
        if cx[self.draft].trim().is_empty() { return; }
        cx.transaction(|cx| {
            let id = cx[self.next];
            cx[self.next] += 1;
            let title = core::mem::take(&mut cx[self.draft]);
            let prio = cx[self.prio].clone().unwrap_or(Prio::Low);
            cx.insert(self.tasks, id, Task { title, prio, points: 2, done: false, owner: Owner { name: "Ada".into(), role: Duty::Owner } });
            cx[self.adding] = false;
        });
    }

    fn finish<'c>(self, cx: &mut Ctx<'c>, id: u32) where 'b: 'c {
        // An entry's field handle: one field written, its readers alone run.
        cx[&self.tasks.entry(id)].done = true;
    }

    #[view('b)]
    fn header(self) {
        row().items_center().gap_3().children((
            label(M::Workspace).text_2xl().font_bold(),
            text(move |cx| M::Open { count: cx[self.open_count] }).text_sm().text_color(ColorToken::MutedForeground).id(Ids::Count),
            spacer(),
            Button::of(Act::NewTask).primary().id(Ids::New),
            Button::of(Act::Save).outline(),
        ))
    }

    /// Queries over the tasks, each kept per changed entry.
    #[view]
    fn stats(self, cx: &mut Ui<'b>) {
        let (done, todo) = cx.partition(self.tasks, |_, t| t.done);
        let points = cx.sum(todo, |_, t| t.points);
        let prios = cx.distinct(self.tasks, |_, t| rank(&t.prio));
        let by_points = cx.sort_by(self.tasks, |_, t| core::cmp::Reverse(t.points));
        let top = cx.first(by_points, 2);
        let page = cx.input(0usize);
        let paged = cx.window(by_points, move |cx| cx[page] * 2, 2);
        let urgent = cx.select(self.tasks, |_, t| (t.prio == Prio::Urgent).then_some(t.points));
        let titles = cx.map(self.tasks, |_, t| t.title.len());
        let owners = cx.join(self.tasks, self.people, |t| if t.owner.name == "Ada" { 0 } else { 1 });
        let board = cx.group_by(self.tasks, |_, t| rank(&t.prio));
        let done_count = cx.count(done);
        column().gap_1().id(Ids::Probe).children((
            text(move |cx| Text::data(format!("points {} done {} prios {} top {:?} page {:?} urgent {} lens {} owners {}",
                cx[points], cx[done_count], cx[prios].len(), top.keys(cx), paged.keys(cx), urgent.len(cx),
                cx.iter(titles).count(), cx.iter(owners).count()))),
            column().children(Prio::ALL.map(|p| text(move |cx| Text::data(format!("{:?}: {}", p, board.len_in(cx, &rank(&p))))))),
        ))
    }

    /// A table straight over the open selection: a field column follows
    /// that field alone.
    #[view('b)]
    fn table(self) {
        div().h(px(180.0)).rounded_lg().border_1().border_color(Sides::ALL, ColorToken::Border).overflow_hidden()
            .child(Table::new(self.open).label(M::Tasks).id(Ids::Table).selected(self.selected)
                .on_activate(move |cx, id| self.finish(cx, *id))
                .column(|c| c.field(M::Title, |t| t.title).sortable().width(px(220.0)))
                .column(|c| c.text(M::Priority, |_, t| t.prio.clone()).sort_by_key(|t| rank(&t.prio)))
                .column(|c| c.view(M::Done, |_, entry| text(move |cx| Text::data(cx[entry].owner.name.clone())).into())))
    }

    #[view('b)]
    fn charts(self) {
        let counts = move |cx: &Ctx<'b>| Prio::ALL.iter().map(|p| (p.clone(), cx.iter(self.tasks).filter(|(_, t)| !t.done && t.prio == *p).map(|(_, t)| t.points as f32).sum::<f32>())).collect::<Vec<_>>();
        let series = |_: &Ctx<'b>| vec![(1u32, 3.0f32), (2, 5.0), (3, 4.0)];
        row().h(px(160.0)).gap_2().children((
            div().w(px(160.0)).h_full().child(Chart::bar(counts, |_, (p, _): &(Prio, f32)| p.clone(), |&(_, n)| n).label(M::Points)),
            // A series of (label, value) pairs needs no closures.
            div().w(px(100.0)).h_full().child(Chart::lines(series)),
            div().w(px(100.0)).h_full().child(Chart::areas(series)),
            div().w(px(100.0)).h_full().child(Chart::pie(rows(self.open), |_, t: &Task| Text::data(t.title.clone()), |t| t.points as f32).inner_radius(0.5)),
            div().w(px(80.0)).h_full().child(Chart::candlestick(|_| vec![(1u32, [1.0f32, 4.0, 0.5, 3.0])], |_, (d, _): &(u32, [f32; 4])| Text::data(d.to_string()), |&(_, ohlc)| ohlc)),
            div().w(px(100.0)).h_full().child(Chart::radars(series)),
            div().w(px(120.0)).h_full().child(Sankey::new(|_| vec![(M::One, M::Two, 3.0), (M::Two, M::Three, 2.0)], |_, m: &M| m.clone()).label(M::Funnel)),
        ))
    }

    /// A row per open task, keyed, each reading its own entry's fields.
    #[view('b)]
    fn list(self) {
        column().gap_1().child(for_each_in(self.open).row_element(move |entry| {
            let id = *entry.item.key();
            // The task's entry: its readers run when it changes.
            let t = &*entry.cx.alloc(self.tasks.within().entry(id));
            let done = &*entry.cx.alloc(lens(t, |t: &Task| &t.done, |t: &mut Task| &mut t.done));
            row()
                // Each row is a group: hovering it styles its own children.
                .id(Ids::Row(id)).group(Card::Task).px_2().rounded_md()
                // A group's hover styles its children; a preference
                // styles density.
                .when(State::group(Card::Task, State::Hover), |s| s.bg(ColorToken::Accent))
                .when(env::Pref(Density::Compact), |s| s.py_0())
                .children((
                    text_of(move |cx| &cx[t].title),
                    spacer(),
                    text(move |cx| M::Assigned { who: cx[t].owner.name.clone(), role: cx[t].owner.role.clone() }).text_xs(),
                    // A model's field binds as it is.
                    Checkbox::new(done).label(M::Done),
                ))
        }))
    }

    #[view('b)]
    fn dialog(self) {
        Dialog::new(self.adding).title(M::NewTask).on_submit(move |cx| self.create(cx))
            .content_element(move |_| column().gap_3().children((
                // A peer: the hint after the field shows while the field is
                // empty (its `Invalid` state).
                div().peer(Hint::Title).state(State::Invalid, move |cx| cx[self.draft].is_empty()).child(TextInput::new(self.draft).label(M::Title).id(Ids::Draft)),
                label(M::Note).text_xs().invisible().when(State::peer(Hint::Title, State::Invalid), |s| s.visible()),
                Select::new(self.prio).items(Prio::ALL).placeholder(M::Priority).clearable(),
            )))
            // The save action's own button: its words, its enabled rule
            // (`cx.enable` in `new`) and its handler (in `app`).
            .footer_element(|_| row().gap_2().child(Button::of(Act::Save).primary()))
    }

    #[view('b)]
    fn palette(self) {
        CommandPalette::new(self.palette).id(Ids::Palette).commands([
            Command::of(Act::NewTask),
            Command::new(M::CloseAll, move |cx| {
                let ids: Vec<u32> = cx.iter(self.tasks).map(|(&id, _)| id).collect();
                for id in ids { self.finish(cx, id); }
            }),
        ])
    }
}

/// Every component the kit has, each in its plainest use.
#[view]
fn components_page(cx: &mut Ui) {
    let on = cx.input(false);
    let level = cx.input(0.4f32);
    let size = cx.input(Some(1u8));
    let count = cx.input(3u32);
    let code = cx.input(String::new());
    let rating = cx.input(3usize);
    let step = cx.input(1usize);
    let day = cx.input(None::<craft_ui::intl::Date>);
    let at = cx.input(craft_ui::rx::components::Time::new(9, 30));
    let color = cx.input(None::<Rgba>);
    let slide = cx.input(0usize);
    let tab = cx.input(0u8);
    let more = cx.input(false);
    let sections = cx.input(vec![0u8]);
    let page = cx.input(1usize);
    let picked = cx.input(None::<u32>);
    let chosen = cx.input(None::<&'static str>);
    let dark = cx.input(false);
    let sheet = cx.input(false);
    let confirm = cx.input(false);
    let popover = cx.input(false);
    let settings_query = cx.input(String::new());
    let toasts = Toasts::new(cx);
    column().gap_2().p_2().children((
        // Bars, buttons and toggles.
        TitleBar::new().child(label(M::Workspace)),
        Toolbar::new().label(M::Settings).child(ToolbarGroup::new(M::Edit).child(Button::icon_only(IconName::Copy, M::Copy)).child(Button::icon_only(IconName::Undo, M::Paste))),
        ButtonGroup::new().selected(size).option(Some(0u8), Button::new(M::One)).option(Some(1u8), Button::new(M::Two)),
        Toggle::new(dark).icon(IconName::Moon),
        Header::new().title(M::Workspace).end(Button::new(M::More).ghost()),
        // Display.
        row().gap_1().children((
            Label::new(M::Title), Kbd::new(Text::data("⌘K")), Separator::horizontal(),
            Tag::new(M::Ready).success(), div().id(Ids::Badge).child(Badge::new().count(move |cx| cx[count] as usize).child(label(M::Tasks))),
            Progress::new(move |cx| Some(cx[level])).label(M::Volume),
            Link::new(M::Details).href(craft_ui::url::Url::from_static("https://example.com")),
            Avatar::new().name(Text::data("Ada Lovelace")),
            spinner(), skeleton().w(px(40.0)).h(px(8.0)),
            with_tooltip(div().w(px(20.0)).h(px(20.0)).id(Ids::Hover), M::Save),
            HoverCard::new(label(M::Profile), |_| label(M::Details).into()),
        )),
        Alert::new(AlertVariant::Info, M::Saved).title(M::Status),
        Empty::new().media(craft_ui::rx::icon(IconName::Inbox)).title(M::Empty),
        GroupBox::new().title(M::Details).child(label(M::Note)),
    )).children((
        DescriptionList::new().columns(2).item(M::Title, label(M::Ready), 1).item(M::Status, label(M::Ready), 1),
        // Forms and entry.
        craft_ui::rx::components::Field::new(M::Title, TextInput::new(code).placeholder(M::Search)),
        TextInput::new(code).multiline(3),
        selectable_text(M::Note),
        Checkbox::new(on).label(M::Done),
        // A computed binding: read through one rule, written through another.
        Switch::new(Binding::split(move |cx| cx[level] > 0.5, move |cx, loud| cx[level] = if loud { 0.9 } else { 0.1 })).label(M::Volume),
        Switch::new(on).label(M::Theme),
        RadioGroup::new(size).horizontal().option(0, M::One).option(1, M::Two),
        Slider::new(level).range(0.0, 1.0).step(0.1).label(M::Volume),
        NumberInput::new(count).label(M::Steps),
        Rating::new(rating).label(M::Rate),
    )).children((
        Stepper::new(step).step(Step::new(M::One)).step(Step::new(M::Two)).step(Step::new(M::Three)),
        OtpInput::new(code).length(4).label(M::Code),
        DatePicker::new(day),
        Calendar::new(day),
        TimeField::new(at).label(M::Start),
        ColorPicker::new(color).label(M::Color),
        // Layout and navigation.
        TabBar::new(tab).tab(0, M::Tasks).tab(1, M::Board),
        Collapsible::new(more).trigger(Button::new(M::More)).content_element(|_| label(M::Hidden)),
        Accordion::new(sections).section(0, M::One, |_| label(M::Note).into()).section(1, M::Two, |_| label(M::Note).into()),
        Breadcrumb::new().step(M::Home, |_| {}).current(M::Tasks),
    )).children((
        Pagination::new(page, 5).label(M::Pages),
        Carousel::new(slide).label(M::Slides).slide(label(M::One)).slide(label(M::Two)),
        div().h(px(40.0)).child(ScrollArea::new(column().children((0..20).map(|i| label(M::Line(i)))))),
        div().h(px(40.0)).child(Resizable::horizontal().panel(ResizablePanel::new(label(M::Files)).size(px(80.0))).panel(ResizablePanel::new(label(M::Panel)))),
        List::labeled(chosen, |_, s: &&'static str| Text::data(*s)).sections(|_| vec![ListSection::new(["alpha", "beta"])]).searchable().id(Ids::Choices),
        Tree::new(picked, |_| vec![TreeItem::new(1u32, M::Files).child(TreeItem::new(2u32, M::Note))]),
        Sidebar::new().label(M::Workspace).group(SidebarGroup::new(M::Tasks).child(SidebarItem::new(M::Home).icon(IconName::Inbox))),
        Settings::new().id(Ids::Settings).label(M::Settings).query(settings_query).page(SettingsPage::new(M::Settings).group(SettingsGroup::new().title(M::Theme).item(SettingsItem::new(M::Theme, Switch::new(dark))))),
        StatusBar::new().left(label(M::Ready)).right(label(M::Status)),
        // Menus and overlays.
        MenuBar::new().menu(M::Edit, |m| m.item(M::Copy, |_| {}).action_of(Act::Save)),
    )).children((
        DropdownMenu::new().trigger(Button::new(M::More)).menu(|m| m.item(M::Copy, |_| {}).separator().submenu(M::More, |m| m.item(M::Paste, |_| {}))),
        ContextMenu::new().child(div().w(px(20.0)).h(px(20.0))).menu(|m| m.check_item(M::Theme, move |cx| cx[dark], move |cx| cx[dark] = !cx[dark])),
        Popover::new().open(popover).trigger(Button::new(M::Details)).content_element(|_| label(M::Note)),
        Sheet::new(sheet).title(M::Filters),
        AlertDialog::new(confirm).title(M::Delete).danger(),
        Button::new(M::Save).id(Ids::Toast).on_click(move |cx| { toasts.push(cx, Notification::success(M::Saved)); }),
        toaster(toasts),
    ))
}

impl<'b> Workspace<'b> {
    /// Events, regions, placement and environment, each in a small piece.
    #[view]
    fn mechanics(self, cx: &mut Ui<'b>) {
        let hovered = cx.input(false);
        let wheel = cx.input(false);
        let focused = cx.input(false);
        let dropped = cx.input(0usize);
        let heard = cx.input(None::<u32>);
        // A cell edited in place: the readers run only when it reports a change.
        let echo = cx.derive_in_place(String::new(), move |cx, out: &mut String| {
            let now = format!("{} open", cx[self.open_count]);
            if *out == now { return false; }
            *out = now;
            true
        });
        // A which: rows ask "is it me?", and a new choice runs two rows.
        let current = cx.which(move |cx| cx[self.section]);
        // A lens: a cell's field as a binding of its own.
        let first = &*cx.alloc(self.tasks.entry(1));
        let title = cx.alloc(lens(first, |t: &Task| &t.title, |t: &mut Task| &mut t.title));
        column().gap_1().on(listen::<Picked>(), move |cx, e| cx[heard] = Some(e.0)).children((
            // Pointer, wheel and focus events.
            div().w(px(40.0)).h(px(20.0)).on(Hover, move |cx, &over| cx[hovered] = over).when(State::Hover, |s| s.bg(ColorToken::Muted)),
            div().id(Ids::Wheel).w(px(40.0)).h(px(20.0)).on(Wheel, move |cx, _| cx[wheel] = true),
            row().on(FocusWithin, move |cx, &on| cx[focused] = on).child(TextInput::new(title).label(M::Title)),
            // Drag and drop.
            div().w(px(40.0)).h(px(20.0)).drag_data(|_| craft_ui::events::DragData::Files(vec!["/tmp/a".into()])),
            div().id(Ids::Dropzone).w(px(40.0)).h(px(20.0)).child(label(M::Drop)).on(Dropped, move |cx, _| cx[dropped] += 1),
            // An app event, emitted below and heard above.
            Button::new(M::Pick).on_click(|cx| cx.emit(Picked(7))),
            text(move |cx| Text::data(format!("heard {:?} hovered {} wheel {} focused {} dropped {} echo {}", cx[heard], cx[hovered], cx[wheel], cx[focused], cx[dropped], cx[echo]))).id(Ids::Echo),
        )).children((
            // Regions: a branch, a switch, a computed list with keys.
            show(move |cx| cx[self.open_count] > 0).then_element(|_| label(M::Tasks)).otherwise_element(|_| label(M::Empty)),
            switch(move |cx| cx[self.section]).case(0, label(M::Tasks)).case(1, label(M::Board)).case_or_default(2, label(M::Settings)),
            row().children([0u8, 1, 2].map(move |s| Button::new(Text::data(s.to_string())).id(Ids::Section(s)).selected(move |cx| current.is(cx, &s)).on_click(move |cx| cx[self.section] = s))),
            for_each(move |cx| cx[self.log].clone()).key(|s: &String| s.clone()).row_element(|row| text(move |cx| Text::data(cx[row.item].clone()))),
            // Ids scoped per instance, and an overlay through a portal.
            id_scope(Ids::Scoped, column().child(label(M::Note).id(Ids::Value))),
            portal(div().id(Ids::Pinned).w(px(8.0)).h(px(8.0)).bg(ColorToken::Primary).place(At::overlay(|at| at.right(px(4.0)).top(px(4.0))))),
            // Environment: an app key provided to a subtree; a preference per
            // subtree; a theme edit; layout rules; the region; a design.
            env::provide(Accent, "green", |_| text(|cx| Text::data(env::get(cx, Accent))).id(Ids::Region)),
            env::provide(env::Pref(Density::Compact), true, move |_| text(|cx| Text::data(format!("compact {}", env::get(cx, env::Pref(Density::Compact)))))),
        )).children((
            env::refine(env::Theme, ThemeEdit::new().radius(2.0), |_| div().w(px(10.0)).h(px(10.0)).rounded_md().bg(ColorToken::Primary)),
            env::provide(env::Layout, LayoutDefaults { row_items: Shrink::Equal, ..LayoutDefaults::CRAFT }, |_| row().child(label(M::One)).child(label(M::Two))),
            env::refine(env::Design, craft_ui::design::Design::new().theme(Theme::dark), |_| label(M::Profile)),
            text(|_| Text::data(craft_ui::intl::number(craft_ui::intl::Quantity::decimal(1234.5, 1).unwrap()))),
            label(HealthMsg::from(backend::Health::Degraded)),
            // A reusable style, a gradient, a container query, a transition.
            div().style(card()).container(Pane::Main).child(div().h(px(10.0)).when(Pane::Main.width_below(200.0), |s| s.h(px(20.0)))),
            div().w(px(40.0)).h(px(10.0)).bg(linear_gradient(90.0, rgb(0x2563eb), rgb(0x22c55e))),
        )).children((
            div().w(px(10.0)).h(px(10.0)).transition(craft_ui::motion::Props::TRANSFORM, craft_ui::motion::Motion::Slow),
        ))
    }

    /// The rest: host cells, a plain model, collection edits, components
    /// built in a view, grids, anchored overlays, focus/drag/dismiss events,
    /// rules provided to a subtree, the region, the tool locales, looks.
    #[view]
    fn more(self, cx: &mut Ui<'b>, online: HostCell<bool>) {
        let profile = cx.model(Owner { name: "Grace".into(), role: Duty::Owner });
        let anchor = cx.input(None);
        let open = cx.input(true);
        let level = cx.input(0.5f32);
        let focus = cx.input(false);
        let dragged = cx.input(0u32);
        let dismissed = cx.input(false);
        column().gap_1().children((
            // A value the host sets from outside the graph (a network state).
            text(move |cx| Text::data(format!("online {}", online.get(cx)))),
            // A plain model: whole or by field.
            text(move |cx| M::Assigned { who: cx[profile.name].clone(), role: cx[profile].role.clone() }),
            // Collection edits from a handler: remove, length.
            Button::new(M::Delete).on_click(move |cx| { cx.remove(self.tasks, &3); let n = cx.len(self.tasks); cx[self.log].push(format!("{n} left")); }),
            // A component built in its own scope.
            view(move |cx| { let n = cx.input(1u32); Button::new(M::Increment).on_click(move |cx| cx[n] += 1) }),
            // A grid, and a size relative to the parent.
            grid().grid_cols(2).gap_1().w(relative(0.5)).children((label(M::One), label(M::Two), label(M::Three))),
            // An overlay anchored to another element.
            div().w(px(20.0)).h(px(20.0)).node_ref(anchor),
            show(move |cx| cx[open]).then(move |_| portal(div().w(px(30.0)).h(px(10.0)).bg(ColorToken::Popover)
                .place(At::anchored(anchor, Placement::Bottom))
                // A press outside it or Escape: its dismissal.
                .on(Dismiss, move |cx, _| { cx[open] = false; cx[dismissed] = true; })).into()),
            // Focus and drag events.
            div().focusable().w(px(20.0)).h(px(20.0)).child(label(M::Focused)).on(Focus, move |cx, &on| cx[focus] = on).on(Drag, move |cx, _| cx[dragged] += 1),
            // A preference following a rule, for this subtree.
            env::provide_rule(env::Pref(Density::Compact), move |cx| cx[level] > 0.3, |_| text(|cx| Text::data(format!("rule compact {}", env::get(cx, env::Pref(Density::Compact)))))),
            // The region and the tool locale, read.
            text(|cx| Text::data(format!("region {} locale {:?}", env::get(cx, env::Region).tag(), env::get(cx, env::Locale)))),
            // A look: a component's parts restyled for this subtree.
            env::refine(env::Looks::<craft_ui::looks::Slider>::KEY, |part: &craft_ui::looks::SliderPart, look: craft_ui::recipe::Look| match part {
                craft_ui::looks::SliderPart::Thumb => look.rounded_none(),
                _ => look,
            }, move |_| Slider::new(level)),
            text(move |cx| Text::data(format!("focus {} dragged {} dismissed {}", cx[focus], cx[dragged], cx[dismissed]))),
        ))
    }

    #[view]
    fn view(self, cx: &mut Ui<'b>, online: HostCell<bool>) {
        let stats = self.stats(cx);
        let parts = components_page(cx);
        let mech = self.mechanics(cx);
        let rest = self.more(cx, online);
        column().p_4().gap_3()
            // Keys bound in the keymap, handled here; a key bound for this
            // subtree only, ahead of the keymap.
            .on(Act::NewTask, move |cx, _| cx[self.adding] = true)
            .on(Act::Commands, move |cx, _| cx[self.palette] = true)
            .on(Act::Save, move |cx, _| self.create(cx))
            .shortcut(craft_ui::shortcut!("f2"), Act::NewTask)
            .on(KeyDown, move |cx, e| if e.key == Key::F(9) { cx[self.log].push("f9".into()); })
            .children((self.header(), stats, self.table(), self.charts(), self.list(), self.dialog(), self.palette(), mech, rest, parts))
    }
}

/// A design system's card: a plain value, applied with `.style(..)`.
fn card() -> StyleRefinement { craft_ui::rx::style().p_2().rounded_xl().border_1().bg(ColorToken::Background) }

#[view]
fn app(cx: &mut Ui) { app_with(cx, HostCell::new(true)) }

#[view]
fn app_with(cx: &mut Ui, online: HostCell<bool>) {
    Workspace::new(cx).view(cx, online)
}

// --- Checked, headless --------------------------------------------------------------

fn main() {
    keymap::bind(craft_ui::shortcut!("mod-n"), Act::NewTask);
    keymap::bind(craft_ui::shortcut!("mod-k"), Act::Commands);
    keymap::rebind(Act::Save, [craft_ui::shortcut!("mod-s")]);
    env::set(env::ReducedMotion, true);
    let online = HostCell::new(true);
    let host = online.clone();
    let mut ui = Harness::rx(1200.0, 2600.0, move |cx| app_with(cx, host));
    assert_eq!(ui.text(Ids::Count), "3 open");
    assert!(ui.exists(Id::new(Ids::Settings).child(Part::Search)));
    assert!(ui.exists(Id::new(Ids::Choices).child(Part::Search)));
    assert!(ui.text(Ids::Probe).starts_with("points 9 done 0 prios 3 top [1, 3] page [1, 3] urgent 1 lens 3 owners 3"), "{}", ui.text(Ids::Probe));

    // A new task through the dialog: Enter submits, the save action is
    // disabled until there is a title.
    ui.click(Ids::New);
    let save = |ui: &Harness| ui.accessibility().into_iter().find(|n| n.role == Role::Button && n.name == "Save").map(|n| n.disabled);
    assert_eq!(save(&ui), Some(true));
    ui.click(Ids::Draft);
    ui.type_text("Dark mode");
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Count), "4 open");
    assert!(ui.exists("Dark mode"));

    // Enter on a selected row finishes that task through its entry.
    // "Typo" is in the table, the list and a chart: `within` picks the table's.
    ui.within(Ids::Table).click("Typo");
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Count), "3 open");

    // A key bound for the subtree applies while focus is inside it.
    ui.within(Ids::Table).click("Slow search");
    ui.press(Key::F(2));
    assert!(ui.exists(Role::Dialog.named(M::NewTask)), "F2, bound in the subtree, opened the dialog");
    ui.press(Key::Escape);
    ui.advance(1000.0);
    ui.press(Key::F(9));
    assert!(ui.exists("f9"), "the keyed list shows what the handler pushed");

    // The palette by its shortcut, a command by its name.
    ui.press_with(Key::Char('k'), Modifiers { control: true, ..Modifiers::default() });
    ui.type_text("close every");
    ui.press(Key::Enter);
    assert_eq!(ui.text(Ids::Count), "0 open");

    // Events: an app event heard above, a wheel, a drop.
    ui.click(Role::Button.named(M::Pick));
    assert!(ui.text(Ids::Echo).contains("heard Some(7)"), "{}", ui.text(Ids::Echo));
    ui.click(Ids::Section(1));
    assert!(ui.exists("Board"), "the switch shows section 1");
    ui.click(Ids::Toast);
    assert!(ui.exists("Saved"), "a toast");
    assert_eq!(ui.text(Ids::Region), "green", "an app key provided to a subtree");
    assert!(ui.exists("Grace is the owner") && ui.exists("rule compact true") && ui.exists("online true"));
    online.set(false);
    assert!(ui.exists("online false"), "a host cell set from outside the graph");
    ui.press(Key::Escape);
    assert!(ui.texts().iter().any(|t| t.ends_with("dismissed true")), "Escape dismissed the anchored overlay: {:?}", ui.texts());
    // A scoped id is the scope's key, then the id inside it.
    assert_eq!(ui.text(craft_ui::name::Id::new(Ids::Scoped).child(Ids::Value)), "Note", "ids scoped under their component");
    assert!(ui.semantics::<M>().find(|n| matches!(n.label, craft_ui::a11y::Label::Message(M::Tasks))).is_some(), "the semantic tree names elements by message");

    // The same app in German: the environment changes, not the code;
    // nothing is left in English, the kit's words included.
    craft_ui::strings::clear_untranslated();
    let german = Harness::rx(1200.0, 2600.0, |_| env::refine(env::Translation, German, app));
    assert_eq!(german.text(Ids::Count), "3 offen");
    assert!(german.exists("Werkbank") && german.exists("Dringend") && german.exists("Ada ist Besitzer") && german.exists("Beeinträchtigt"));
    assert!(craft_ui::strings::untranslated().is_empty(), "{:?}", craft_ui::strings::untranslated());
    let warnings = craft_ui::debug::take_warnings();
    assert!(!warnings.iter().any(|w| w.starts_with("duplicate id ")), "{warnings:?}");
    println!("tour: every check passed");
}
