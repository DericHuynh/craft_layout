//! Tracker: an issue tracker on craft_ui. Seven screens (dashboard, issues,
//! issue detail, board, projects, settings, and an issue window), a sidebar,
//! a top bar with search and shortcuts, dialogs and toasts.

pub mod model;
mod screens;
mod ui;

use craft_ui::keymap::{self, Action};
use craft_ui::rx::components::{Toasts, toaster};
use craft_ui::prelude::*;
use model::{Data, Route, Store, go};

/// Every id in the app.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ids {
    // Shell
    Nav(Screen), NewIssue, Search, Back, Title,
    // Dashboard
    Stat(u8), ProjectProgress(u32), MyIssue(u32), Recent(u32), Activity, Retry,
    // Issues
    Query, StatusFilter, AssigneeFilter, SortBy, IssueRow(u32), Pick(u32), BulkDone, BulkMine, Shown,
    // Detail
    DetailTitle, EditTitle, SaveTitle, DetailStatus, DetailPriority, DetailAssignee, CommentDraft, AddComment, Comment(u32), OpenWindow,
    // Board
    Column(u8), Card(u32), Left(u32), Right(u32),
    // Projects
    ProjectRow(u32), NewProject, ProjectName, ProjectKey, CreateProject, ProjectError,
    // Settings
    DarkMode, Compact, Accent(u8),
    // New issue dialog
    NewTitle, NewProjectPick, CreateIssue,
}
impl Names<kind::Id> for Ids {}

/// The screens the sidebar lists (a route without its parameters).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Screen { Dashboard, Issues, Issue, Board, Projects, Settings }

impl Screen {
    pub fn of(route: Route) -> Screen {
        match route {
            Route::Dashboard => Screen::Dashboard,
            Route::Issues => Screen::Issues,
            Route::Issue(_) => Screen::Issue,
            Route::Board => Screen::Board,
            Route::Projects => Screen::Projects,
            Route::Settings => Screen::Settings,
        }
    }
}

/// Keyboard commands.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Command { GoDashboard, GoIssues, GoBoard, NewIssue, Back }
impl Action for Command {}

/// The app's preferences.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Density { Compact }
impl Names<kind::Pref> for Density {}

/// Bind the app's keys (once per process).
pub fn bind_keys() {
    keymap::bind(Shortcut::primary(Key::Char('1')), Command::GoDashboard);
    keymap::bind(Shortcut::primary(Key::Char('2')), Command::GoIssues);
    keymap::bind(Shortcut::primary(Key::Char('3')), Command::GoBoard);
    keymap::bind(Shortcut::primary(Key::Char('n')), Command::NewIssue);
    keymap::bind(Shortcut::new(Key::Escape).alt(), Command::Back);
}

/// The whole app, in a window, over `data` (shared with the app's other
/// windows).
pub fn app(data: Data) -> impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> {
    move |cx| main_window(cx, data)
}

fn main_window<'b>(cx: &mut Ui<'b>, data: Data) -> View<'b> {
    let store = Store::new(cx, &data);
    let toasts = Toasts::new(cx);
    let creating = cx.input(false);
    row()
        .w_full()
        .h_full()
        .bg(ColorToken::Background)
        .child(ui::sidebar(cx, store))
        .item(
            column()
                .child(ui::topbar(store, creating))
                .item(screens::content(store, toasts, data), |it| it.flex_1()),
            |it| it.flex_1(),
        )
        .child(screens::new_issue::dialog(store, creating, toasts))
        .child(toaster(toasts))
        .on_action(Command::GoDashboard, move |cx| go(cx, store, Route::Dashboard))
        .on_action(Command::GoIssues, move |cx| go(cx, store, Route::Issues))
        .on_action(Command::GoBoard, move |cx| go(cx, store, Route::Board))
        .on_action(Command::NewIssue, move |cx| cx[creating] = true)
        .on_action(Command::Back, move |cx| model::back(cx, store))
        .into()
}
