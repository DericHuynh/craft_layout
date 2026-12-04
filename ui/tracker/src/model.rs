//! The tracker's data: people, projects and issues, kept in collections, and
//! the app's navigation state.

use craft_ui::rx::Shared;
use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Status { Backlog, Todo, InProgress, Review, Done }

impl Status {
    pub const ALL: [Status; 5] = [Status::Backlog, Status::Todo, Status::InProgress, Status::Review, Status::Done];
    pub fn next(self) -> Option<Status> { Status::ALL.iter().position(|&s| s == self).and_then(|i| Status::ALL.get(i + 1).copied()) }
    pub fn previous(self) -> Option<Status> { Status::ALL.iter().position(|&s| s == self).and_then(|i| i.checked_sub(1)).map(|i| Status::ALL[i]) }
}

impl core::fmt::Display for Status {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self { Status::Backlog => "Backlog", Status::Todo => "Todo", Status::InProgress => "In progress", Status::Review => "In review", Status::Done => "Done" })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Priority { Urgent, High, Medium, Low }

impl Priority {
    pub const ALL: [Priority; 4] = [Priority::Urgent, Priority::High, Priority::Medium, Priority::Low];
}

/// Shown as its English name, as the tracker shows its data.
impl craft_ui::rx::ItemText for Status { fn item_text(&self) -> craft_ui::rx::Text { craft_ui::rx::Text::data(self.to_string()) } }
impl craft_ui::rx::ItemText for Priority { fn item_text(&self) -> craft_ui::rx::Text { craft_ui::rx::Text::data(self.to_string()) } }

impl core::fmt::Display for Priority {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self { Priority::Urgent => "Urgent", Priority::High => "High", Priority::Medium => "Medium", Priority::Low => "Low" })
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Person { pub name: String, pub initials: String }

#[derive(Clone, PartialEq, Debug)]
pub struct Project { pub name: String, pub key: String, pub description: String }

#[derive(Clone, PartialEq, Debug)]
pub struct Comment { pub author: u32, pub text: String }

#[derive(Clone, PartialEq, Debug)]
pub struct Issue {
    pub project: u32,
    pub title: String,
    pub description: String,
    pub status: Status,
    pub priority: Priority,
    pub assignee: Option<u32>,
    pub comments: Vec<Comment>,
    /// Minutes since the tracker's epoch, for "recent" ordering.
    pub updated: u32,
}

/// Where the app is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route { Dashboard, Issues, Issue(u32), Board, Projects, Settings }

/// The app's records, shared by every window: made once, cloned into each
/// window's app.
#[derive(Clone)]
pub struct Data {
    pub people: Shared<u32, Person>,
    pub projects: Shared<u32, Project>,
    pub issues: Shared<u32, Issue>,
}

impl Data {
    /// A deterministic starting set: 6 people, 4 projects, 240 issues.
    pub fn seeded() -> Data {
        let data = Data { people: Shared::new(), projects: Shared::new(), issues: Shared::new() };
        seed(&data);
        data
    }
}

/// A window's state: its views of the shared records and its own cells,
/// created once at its root and handed to every screen.
pub struct Store<'b> {
    pub people: &'b Keyed<'static, u32, Person>,
    pub projects: &'b Keyed<'static, u32, Project>,
    pub issues: &'b Keyed<'static, u32, Issue>,
    pub route: &'b Input<'static, Route>,
    /// Routes visited, for Back.
    pub history: &'b Input<'static, Vec<Route>>,
    /// Who is using the app.
    pub me: u32,
    pub clock: &'b Input<'static, u32>,
}

impl<'b> Store<'b> {
    pub fn new(cx: &mut Ui<'b>, data: &Data) -> &'b Store<'b> {
        let store = Store {
            people: cx.shared(&data.people),
            projects: cx.shared(&data.projects),
            issues: cx.shared(&data.issues),
            route: cx.input(Route::Dashboard),
            history: cx.input(Vec::new()),
            me: 1,
            clock: cx.input(10_000),
        };
        cx.alloc(store)
    }
}

/// Go to `route`, remembering where we were.
pub fn go(cx: &mut Ui<'_>, store: &Store<'_>, route: Route) {
    let here = cx[store.route];
    if here == route { return; }
    cx[store.history].push(here);
    cx[store.route] = route;
}

/// Back to the previous route.
pub fn back(cx: &mut Ui<'_>, store: &Store<'_>) {
    if let Some(previous) = cx[store.history].pop() { cx[store.route] = previous; }
}

/// The next free key of a collection.
pub fn next_key<V: 'static>(cx: &Ctx, keyed: &Keyed<'static, u32, V>) -> u32 {
    cx.keys(keyed).last().map_or(1, |k| k + 1)
}

const PEOPLE: [&str; 6] = ["Ada Lovelace", "Grace Hopper", "Alan Turing", "Barbara Liskov", "Edsger Dijkstra", "Katherine Johnson"];
const PROJECTS: [(&str, &str, &str); 4] = [
    ("Platform", "PLT", "Accounts, billing and the API everything else uses."),
    ("Mobile", "MOB", "The iOS and Android apps."),
    ("Web", "WEB", "The web app and the marketing site."),
    ("Data", "DAT", "Pipelines, the warehouse and reports."),
];
const VERBS: [&str; 8] = ["Fix", "Add", "Remove", "Speed up", "Document", "Test", "Redesign", "Migrate"];
const THINGS: [&str; 10] = ["login flow", "invoice export", "search index", "onboarding", "push notifications", "dark mode", "rate limiter", "audit log", "CSV import", "settings page"];

fn seed(data: &Data) {
    for (i, name) in PEOPLE.iter().enumerate() {
        let initials = name.split(' ').filter_map(|w| w.chars().next()).collect();
        data.people.insert(i as u32 + 1, Person { name: (*name).into(), initials });
    }
    for (i, (name, key, description)) in PROJECTS.iter().enumerate() {
        data.projects.insert(i as u32 + 1, Project { name: (*name).into(), key: (*key).into(), description: (*description).into() });
    }
    for id in 1..=240u32 {
        let n = id as usize;
        data.issues.insert(id, Issue {
            project: (n % 4) as u32 + 1,
            title: format!("{} {}", VERBS[n % 8], THINGS[(n * 7) % 10]),
            description: format!("Issue {id}: steps, context and acceptance criteria go here."),
            status: Status::ALL[(n * 3) % 5],
            priority: Priority::ALL[(n * 5) % 4],
            assignee: if n % 7 == 0 { None } else { Some((n % 6) as u32 + 1) },
            comments: if n % 3 == 0 { vec![Comment { author: (n % 6) as u32 + 1, text: "Looking into it.".into() }] } else { Vec::new() },
            updated: 10_000 - (n as u32 * 13) % 2_000,
        });
    }
}
