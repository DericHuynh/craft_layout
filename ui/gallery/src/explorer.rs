//! The test explorer: every test the page has (the stories' own, from
//! `tests/cases/`, and craft_ui's component tests, from `ui/tests/`), the
//! same `#[test]` functions `cargo test` runs, in a tree by directory,
//! file, module and test, and under each test that ran, its steps: each
//! part (Desktop, Phone), each step in words, its action and its checks.
//!
//! Choosing a node shows it in tabs: **Steps**, the window as the step
//! left it (its target ringed, the pointer on it) and what it checked;
//! **Source**, the test's code; **Report**, how it went, as the CTRF
//! report says it. Run and Run all follow each test a step at a time (the
//! tree's selection moves with them), or run straight through with Follow
//! off.
//!
//! A story's page shows the explorer over its own tests ([`card`]); the
//! Tests page, over all of them ([`page`]).

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::{IconName, Size};
use craft_ui::env::{self, EnvKey};
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::{Button, Empty, Switch, TabBar, Tag, Tree, TreeItem, Typography};
use craft_ui::trace::{self, Kind, Status};

use crate::stories::Story;
use crate::tests::{self, Test};

/// What the explorer says.
#[messages]
pub enum ExplorerMsg {
    #[text("Tests")] Tests,
    #[text("The same #[test] functions cargo test runs, run here in the page. Choose a test or a step to see the window it left and what it checked.")] About,
    #[text("Run all")] RunAll,
    #[text("Run")] Run,
    #[text("Pause")] Pause,
    #[text("Resume")] Resume,
    #[text("Stop")] Stop,
    #[text("Follow each step")] Follow,
    #[text("Previous step")] Previous,
    #[text("Next step")] Next,
    #[text("Steps")] Steps,
    #[text("Source")] Source,
    #[text("Report")] Report,
    #[text("{0} tests")] Count(usize),
    #[text("1 test")] OneTest,
    #[text("{0} of {1} passed")] PassedOf(usize, usize),
    #[text("{0} failed")] FailedCount(usize),
    #[text("{0} of {1} passed · {2} failed")] Results(usize, usize, usize),
    #[text("Choose a test to see its steps.")] Choose,
    #[text("Not run yet: Run it to record its steps.")] NotRun,
    #[text("Step {0} of {1}")] StepOf(usize, usize),
    #[text("The window after step {0}")] Frame(usize),
    #[text("Story test")] StoryCapture,
    #[text("Component test")] ComponentCapture,
    #[text("No image was recorded for this step.")] NoImage,
    #[text("No window: this test checks values only.")] NoFrame,
    #[text("Passed")] Passed,
    #[text("Failed")] Failed,
    #[text("{0} actions · {1} checks · {2}")] Summary(usize, usize, String),
    #[text("Test tree")] TreeName,
}

/// A story's explorer uses these ids directly. The Tests page keeps its
/// explorer mounted under `Page::Tests` while a story is open.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ExplorerIds { Tree, RunAll, Run, Pause, Resume, Stop, Follow, Previous, Next, Player, Preview, Frame, StepsTab, SourceTab, ReportTab, Source, Report, Count }

impl Names<kind::Id> for ExplorerIds {}

type M = ExplorerMsg;

/// How long the player shows each action while it follows a test.
const STEP_MS: f64 = 600.0;

/// A node of the tree: a folder (by its path), a test (its place in the
/// explorer's list), or a step of a test's last run (its place in the
/// run's steps).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Node { Folder(String), Test(u16), Step(u16, u16) }

/// The last run of each test that ran, by its path: the window's, so every
/// explorer shows how a test went, wherever it ran.
struct Runs;
impl EnvKey for Runs {
    const SUBTREE: bool = false;
    type Value = Rc<BTreeMap<String, Rc<trace::Test>>>;
    fn default() -> Self::Value { Rc::new(BTreeMap::new()) }
}

/// `test`'s last run, if it ran.
fn last(cx: &rx::Ctx<'_>, test: &Test) -> Option<Rc<trace::Test>> { env::get(cx, Runs).get(&test.path()).cloned() }

/// `test`'s last run, outside a reactive read.
fn recorded(test: &Test) -> Option<Rc<trace::Test>> { env::window(Runs).get(&test.path()).cloned() }

/// Runs `test` once the click (or the player's turn) is handled: a test
/// opens windows of its own, which a handler cannot. Keeps its run.
fn run(test: &'static Test) {
    craft_ui::app::outside(
        move || (test.path(), Rc::new(test.run())),
        |(path, test)| {
            let mut runs = (*env::window(Runs)).clone();
            runs.insert(path, test);
            env::set(Runs, Rc::new(runs));
        },
    );
}

/// How a test stands: not run, queued, running, or as its last run went.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State { NotRun, Queued, Running, Passed, Failed }

impl State {
    fn of(run: Option<&trace::Test>) -> State {
        match run { None => State::NotRun, Some(t) if t.status == Status::Failed => State::Failed, Some(_) => State::Passed }
    }

    /// Its icon and that icon's color.
    fn icon(self) -> (IconName, craft_ui::style::Color) {
        let c = colors();
        match self {
            State::NotRun => (IconName::Circle, c.muted_foreground),
            State::Queued => (IconName::Clock, c.muted_foreground),
            State::Running => (IconName::Loader, c.primary),
            State::Passed => (IconName::CircleCheck, c.success),
            State::Failed => (IconName::CircleX, c.danger),
        }
    }

    /// Several tests' state as their folder shows it: failed if one did,
    /// running or queued while one is, passed when all did.
    fn of_all(states: impl Iterator<Item = State>) -> State {
        let (mut any, mut all_passed) = (false, true);
        let mut out = State::NotRun;
        for s in states {
            any = true;
            all_passed &= s == State::Passed;
            out = match (out, s) {
                (State::Failed, _) | (_, State::Failed) => State::Failed,
                (State::Running, _) | (_, State::Running) => State::Running,
                (State::Queued, _) | (_, State::Queued) => State::Queued,
                (o, _) => o,
            };
        }
        if out == State::NotRun && any && all_passed { State::Passed } else { out }
    }
}

/// How `story`'s tests stand, as the sidebar marks the story.
pub fn status(cx: &rx::Ctx<'_>, story: Story) -> State {
    State::of_all(of(story).into_iter().filter_map(|t| last(cx, t)).map(|r| State::of(Some(&r))))
}

/// The explorer's player: the tests it is to run, one a turn so the page
/// never waits on them all; whether it plays and follows each step.
#[derive(Clone, Copy)]
struct Player<'b> {
    tests: &'b [&'static Test],
    queue: rx::Input<'b, Vec<u16>>,
    /// The test it runs now.
    current: rx::Input<'b, Option<u16>>,
    playing: rx::Input<'b, bool>,
    follow: rx::Input<'b, bool>,
    /// The tree's selection: also the step the player shows.
    selected: rx::Input<'b, Option<Node>>,
    /// Counts runs and pauses: a turn scheduled before one is dropped.
    turn: rx::Input<'b, u32>,
}

impl<'b> Player<'b> {
    fn state(self, cx: &rx::Ctx<'b>, i: u16) -> State {
        if cx[self.playing] && cx[self.current] == Some(i) { return State::Running }
        if cx[self.queue].contains(&i) { return State::Queued }
        State::of(last(cx, self.tests[i as usize]).as_deref())
    }

    /// Runs `which` in order.
    fn start(self, cx: &mut rx::Ui<'b>, which: Vec<u16>) {
        cx[self.turn] += 1;
        cx[self.queue] = which;
        cx[self.playing] = true;
        self.next(cx);
    }

    /// The next test in the queue: run now, shown from its start.
    fn next(self, cx: &mut rx::Ui<'b>) {
        if cx[self.queue].is_empty() { cx[self.playing] = false; cx[self.current] = None; return; }
        let i = cx[self.queue].remove(0);
        run(self.tests[i as usize]);
        cx[self.current] = Some(i);
        if cx[self.follow] { cx[self.selected] = Some(Node::Test(i)); }
        self.later(cx);
    }

    fn later(self, cx: &mut rx::Ui<'b>) {
        let turn = cx[self.turn];
        let ms = if cx[self.follow] { STEP_MS } else { 1.0 };
        cx.task(craft_ui::tasks::sleep(ms), move |cx, _| if cx[self.turn] == turn { self.advance(cx) });
    }

    /// While following, the next action of the test running; after its
    /// last (or not following), the next test.
    fn advance(self, cx: &mut rx::Ui<'b>) {
        let Some(i) = cx[self.current] else { return };
        let Some(run) = recorded(self.tests[i as usize]) else { return self.later(cx) };
        if cx[self.follow] {
            let at = match cx[self.selected] { Some(Node::Step(t, s)) if t == i => Some(s as usize), _ => None };
            if let Some(next) = next_action(&run, at) {
                cx[self.selected] = Some(Node::Step(i, next as u16));
                return self.later(cx);
            }
        }
        self.next(cx);
    }

    fn pause(self, cx: &mut rx::Ui<'b>) { cx[self.turn] += 1; cx[self.playing] = false; }

    fn resume(self, cx: &mut rx::Ui<'b>) { cx[self.playing] = true; self.later(cx); }

    fn stop(self, cx: &mut rx::Ui<'b>) { cx[self.turn] += 1; cx[self.queue].clear(); cx[self.playing] = false; cx[self.current] = None; }
}

/// The first action after step `at` (from the start without one).
fn next_action(run: &trace::Test, at: Option<usize>) -> Option<usize> {
    let from = at.map_or(0, |a| a + 1);
    (from..run.steps.len()).find(|&i| matches!(run.steps[i].kind, Kind::Action(_)))
}

/// The action whose window step `i` shows: itself if an action; for a
/// section, the first action in it; for a check, the action before it.
fn frame_of(run: &trace::Test, i: usize) -> Option<usize> {
    match run.steps.get(i).map(|s| &s.kind) {
        Some(Kind::Action(_)) => Some(i),
        Some(Kind::Section { .. }) => next_action(run, Some(i)),
        Some(Kind::Check { .. }) => (0..i).rev().find(|&j| matches!(run.steps[j].kind, Kind::Action(_))).or_else(|| next_action(run, Some(i))),
        None => None,
    }
}

/// The sections step `i` is in, outermost first: what it is part of.
fn sections_of(run: &trace::Test, i: usize) -> Vec<&str> {
    let mut out: Vec<(u8, &str)> = Vec::new();
    for s in &run.steps[..=i.min(run.steps.len().saturating_sub(1))] {
        if let Kind::Section { level } = s.kind {
            out.retain(|(l, _)| *l < level);
            out.push((level, &s.name));
        }
    }
    out.into_iter().map(|(_, n)| n).collect()
}

/// A run's steps as tree items: a section holds the steps after it up to
/// the next of its level or an outer one; actions and checks are leaves.
fn outline(t: u16, run: &trace::Test) -> Vec<TreeItem<Node>> {
    // Open sections: their level and item.
    let mut stack: Vec<(u8, TreeItem<Node>)> = Vec::new();
    let mut top: Vec<TreeItem<Node>> = Vec::new();
    fn close(stack: &mut Vec<(u8, TreeItem<Node>)>, top: &mut Vec<TreeItem<Node>>, level: u8) {
        while stack.last().is_some_and(|(l, _)| *l >= level) {
            let (_, mut item) = stack.pop().unwrap();
            let failed = item.children.iter().any(|c| matches!(c.icon, Some((IconName::Close | IconName::CircleX, _))));
            let (icon, color) = if failed { State::Failed.icon() } else { State::Passed.icon() };
            if item.icon.is_none() { item = item.icon_colored(icon, color); }
            match stack.last_mut() { Some((_, parent)) => parent.children.push(item), None => top.push(item) }
        }
    }
    for (i, step) in run.steps.iter().enumerate() {
        let key = Node::Step(t, i as u16);
        let leaf = match &step.kind {
            Kind::Section { level } => {
                close(&mut stack, &mut top, *level);
                stack.push((*level, TreeItem::new(key, Text::data(step.name.clone()))));
                continue;
            }
            Kind::Action(_) => TreeItem::new(key, Text::data(step.name.clone())).icon(IconName::Image),
            Kind::Check { found } => {
                let (icon, color) = if found.is_some() { (IconName::Close, colors().danger) } else { (IconName::Check, colors().success) };
                TreeItem::new(key, Text::data(step.name.clone())).icon_colored(icon, color)
            }
        };
        match stack.last_mut() { Some((_, parent)) => parent.children.push(leaf), None => top.push(leaf) }
    }
    close(&mut stack, &mut top, 0);
    top
}

/// The tree over `tests`: a folder per directory (with `by_dir`), file and
/// module, each test under its last, and each test's steps under it. A
/// folder with one folder in it is shown as one (`cases/inputs.rs › select`).
fn items<'b>(cx: &rx::Ctx<'b>, player: Player<'b>, by_dir: bool) -> Vec<TreeItem<Node>> {
    #[derive(Default)]
    struct Folder { folders: BTreeMap<String, Folder>, order: Vec<String>, tests: Vec<u16> }
    let mut root = Folder::default();
    for (i, test) in player.tests.iter().enumerate() {
        let mut path: Vec<String> = Vec::new();
        if by_dir { path.push(String::from(test.dir)); }
        path.push(format!("{}.rs", test.file));
        path.extend(test.module.split("::").filter(|m| !m.is_empty()).map(String::from));
        let mut at = &mut root;
        for part in path {
            if !at.folders.contains_key(&part) { at.order.push(part.clone()); }
            at = at.folders.entry(part).or_default();
        }
        at.tests.push(i as u16);
    }
    fn build<'b>(cx: &rx::Ctx<'b>, player: Player<'b>, folder: &Folder, prefix: &str) -> (Vec<TreeItem<Node>>, Vec<State>) {
        let mut out = Vec::new();
        let mut states = Vec::new();
        for name in &folder.order {
            let mut inner = &folder.folders[name];
            let mut label = name.clone();
            // One folder and nothing else: shown as one.
            while inner.tests.is_empty() && inner.order.len() == 1 {
                let only = &inner.order[0];
                label = format!("{label} › {only}");
                inner = &inner.folders[only];
            }
            let path = format!("{prefix}/{label}");
            let (children, inside) = build(cx, player, inner, &path);
            let state = State::of_all(inside.iter().copied());
            let passed = inside.iter().filter(|s| **s == State::Passed).count();
            let detail = if inside.iter().any(|s| matches!(s, State::Passed | State::Failed)) { Text::data(format!("{passed}/{}", inside.len())) } else { tally(inside.len()).into() };
            let (icon, color) = if state == State::NotRun { (IconName::Folder, colors().muted_foreground) } else { state.icon() };
            out.push(TreeItem::new(Node::Folder(path), Text::data(label)).icon_colored(icon, color).detail(detail).children(children));
            states.extend(inside);
        }
        for &i in &folder.tests {
            let test = player.tests[i as usize];
            let state = player.state(cx, i);
            let (icon, color) = state.icon();
            let mut item = TreeItem::new(Node::Test(i), Text::data(test.title())).icon_colored(icon, color);
            if let Some(run) = last(cx, test) {
                item = item.detail(Text::data(duration(run.duration as f64))).children(outline(i, &run));
            }
            out.push(item);
            states.push(state);
        }
        (out, states)
    }
    build(cx, player, &root, "").0
}

/// How many tests: `1 test`, `3 tests`.
fn tally(n: usize) -> M { if n == 1 { M::OneTest } else { M::Count(n) } }

/// A duration as a test runner says it: `850 ms`, `2.4 s`.
fn duration(ms: f64) -> String {
    if ms < 1000.0 { format!("{} ms", ms as u32) } else { format!("{:.1} s", ms / 1000.0) }
}

/// The tests of `story`: its own (its module in `tests/cases/`), then
/// craft_ui's tests of its component.
pub fn of(story: Story) -> Vec<&'static Test> {
    let module = snake(&format!("{story:?}"));
    let own = tests::all().iter().filter(move |t| t.is_case() && t.module == module);
    own.chain(tests::named(patterns(story))).collect()
}

/// The tests of `story`'s component, as patterns over their paths
/// (`file::module::name`, `*` for any run of characters). A story with
/// none has only its own.
pub fn patterns(story: Story) -> &'static [&'static str] {
    use Story::*;
    match story {
        Button => &["rx_components::a_button_*"],
        Tabs => &["kit::tabs::*", "rx_components::a_tab_bar_*", "rx_components::message_and_icon_tabs_*"],
        ToggleGroup => &["rx_components::a_button_group_*"],
        Toggle => &["kit::toggle::*"],
        Clipboard => &["rx_text_input::selection_clipboard_and_undo"],
        DateField => &["kit::time_field::arabic_digits_fill_time_and_date_segments"],
        DropZone => &["kit::drop_zone::*"],
        LiveAnnouncer => &["live_announcer::*"],
        Separator => &["kit::separator::*"],
        NumberInput => &["kit::number_input::*"],
        Tag => &["kit::tag::*"],
        Skeleton => &["kit::skeleton::*"],
        Header => &["kit::header::*"],
        MenuBar => &["kit::menu_bar::*"],
        AlertDialog => &["kit::alert_dialog::*", "kit::dialog::escape_cancels_an_alert_*"],
        Menu => &["kit::menu::*", "rx_components::a_dropdown_menu_*", "rx_components::an_action_runs_from_its_menu_item_*", "overlay_options::a_destructive_*"],
        Switch => &["kit::switch::*", "rx_components::a_switch_*"],
        Checkbox => &["kit::checkbox::*", "kit::checkbox_base::*", "rx_components::a_checkbox_*"],
        Slider => &["kit::slider::*", "rx_components::a_tooltip_waits_then_shows_above_and_a_slider_moves", "form_options::a_slider_*"],
        Rating => &["kit::rating::*"],
        RadioGroup => &["kit::radio::*", "kit::radio_group::*", "form_options::radios_*"],
        Combobox => &["kit::combobox::*", "combobox::*"],
        Calendar => &["kit::calendar::*", "overlay_options::a_calendar_*"],
        SearchField => &["rx_components::a_search_field_*"],
        TokenField => &["rx_components::a_token_field_*"],
        TagGroup => &["rx_components::a_tag_group_*"],
        Select => &["kit::select::*", "rx_components::a_select_*", "select_parts::*"],
        OtpInput => &["kit::otp_input::*", "kit::otp_ring::*"],
        TimeField => &["kit::time_field::*"],
        DatePicker => &["kit::date_picker::*"],
        ColorPicker => &["kit::color_picker::*"],
        List => &["kit::list::*"],
        Listbox => &["rx_components::a_listbox_*"],
        GridList => &["rx_components::a_grid_list_*"],
        Progress => &["kit::progress_base::*", "display_options::a_progress_*"],
        Spinner => &["rx_components::a_spinner_*", "display_options::spinners_*"],
        Alert => &["kit::alert::*", "display_options::*alert*"],
        Typography => &["kit::display::*typography*", "display_options::code_and_bold_*"],
        Toast => &["kit::notification::*", "kit::overlay_layout::notifications_*", "rx_components::toasts_*", "overlay_options::*toast*"],
        Table => &["kit::table::*", "overlay_options::*table*", "overlay_options::space_checks_*", "overlay_options::a_checkbox_click_*", "overlay_options::a_growing_column_*"],
        Badge => &["rx_components::a_badge_*", "display_options::a_dot_badge_*"],
        Empty => &["kit::display::test_empty_builder", "kit::display::media_*"],
        DescriptionList => &["kit::display::description_*", "rx_components::a_description_list_*"],
        Carousel => &["kit::carousel::*"],
        Markdown => &["kit::markdown::*"],
        CodeEditor => &["kit::code_editor::*", "textarea::*"],
        DiffView => &["kit::diff_view::*"],
        Chart => &["kit::chart::*", "kit::chart_more::*"],
        Card => &["kit::display::a_card_*"],
        AspectRatio => &["kit::display::an_aspect_ratio_*", "kit::display::a_contained_child_*"],
        Collapsible => &["rx_components::a_breadcrumb_matches_the_old_one_and_a_collapsible_toggles", "form_options::a_collapsible_*"],
        Accordion => &["kit::accordion::*", "rx_components::an_accordion_*"],
        GroupBox => &["kit::display::group_box_*"],
        Toolbar => &["kit::toolbar::*"],
        Resizable => &["kit::resizable::*"],
        ScrollArea => &["kit::scrollbar::*"],
        TitleBar => &["kit::title_bar::*"],
        StatusBar => &["kit::status_bar::*"],
        Stepper => &["kit::stepper::*"],
        Breadcrumb => &["kit::navigation::breadcrumb_*", "rx_components::a_breadcrumb_*", "display_options::a_breadcrumb_*"],
        Sidebar => &["kit::sidebar::*", "overlay_options::*sidebar*", "overlay_options::a_wide_window_*", "overlay_options::a_narrow_window_*"],
        Pagination => &["kit::navigation::pages_*", "kit::navigation::keyboard_focus_*", "kit::navigation::exposes_*", "rx_components::pagination_*"],
        Link => &["kit::link::*"],
        Tree => &["kit::tree::*"],
        Settings => &["kit::settings::*"],
        Landmarks => &["kit::landmarks::*"],
        Shortcuts => &["rx_components::an_action_runs_from_its_menu_item_and_its_shortcut"],
        FocusGroup => &["kit::focus_group::*"],
        Dialog => &["kit::dialog::*", "kit::overlay_layout::a_dialog_*", "rx_components::a_dialog_*", "dialog_retain_focus::*"],
        Popover => &["rx_components::a_popover_*", "overlay_options::a_popover_*"],
        Tooltip => &["rx_components::a_tooltip_*"],
        HoverCard | Sheet => &["rx_components::a_sheet_slides_from_its_edge_and_a_hover_card_waits"],
        ContextMenu => &["rx_components::a_context_menu_*"],
        CommandPalette => &["kit::command::*", "overlay_options::a_command_*"],
        Label => &["display_options::a_required_label_*", "display_options::a_disabled_label_*"],
        Field => &["form_options::a_field_*"],
        Fieldset => &["form_options::a_fieldset_*"],
        Form => &["form_options::a_form_*"],
        TextField => &["form_options::a_read_only_field_*", "form_options::a_growing_field_*", "textarea::*"],
        Avatar => &["display_options::an_avatar_*"],
        Kbd => &["display_options::a_key_combination_*"],
        ControlSizes => &["control_sizes::*"],
    }
}

/// `CamelCase` as `snake_case`.
fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() { if i > 0 { out.push('_') } out.push(c.to_ascii_lowercase()) } else { out.push(c) }
    }
    out
}

/// A story's explorer: its own tests and its component's.
#[view]
pub fn card<'b>(story: Story) {
    rx::view(move |cx| {
        let tests: &'b [&'static Test] = cx.alloc_owned(of(story));
        if tests.is_empty() {
            rx::id_scope(story, empty_count())
        } else {
            explorer(cx, tests, false).into()
        }
    })
}

/// The Tests page: every test.
#[view]
pub fn page<'b>(cx: &mut rx::Ui<'b>) {
    let all: Vec<&'static Test> = tests::all().iter().collect();
    let tests: &'b [&'static Test] = cx.alloc_owned(all);
    // The page persists when hidden, so its controls need their own ids
    // even when the current story embeds the same explorer.
    let body = if tests.is_empty() {
        empty_count().into()
    } else {
        rx::id_scope(crate::Page::Tests, explorer(cx, tests, true))
    };
    rx::div().gap_5().mobile(|s| s.gap_4())
        .child(rx::row().items_center().gap_3()
            .child(crate::icons::tile(crate::icons::GalleryIcon::Tests, 40.0))
            .child(Typography::h1(M::Tests).text_3xl().tracking_tight().font_bold().mobile(|s| s.text_2xl())))
        .child(crate::stories::surface().child(body))
}

/// With no embedded tests, show a standalone count. An empty tree would
/// still take Tab focus. The page owns this count and each story scopes
/// its copy under the story's name.
fn empty_count<'b>() -> rx::Element<'b> {
    rx::div().id(ExplorerIds::Count).px_5().py_3().mobile(|s| s.p_3()).child(Typography::small(tally(0)).muted())
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct ExplorerPane;
impl Names<kind::Container> for ExplorerPane {}

/// The explorer over `tests`: its bar, the tree, and the tabs of what is
/// chosen.
fn explorer<'b>(cx: &mut rx::Ui<'b>, tests: &'b [&'static Test], by_dir: bool) -> rx::Element<'b> {
    let player = Player {
        tests, queue: cx.input(Vec::new()), current: cx.input(None), playing: cx.input(false), follow: cx.input(!by_dir),
        selected: cx.input(None), turn: cx.input(0),
    };
    // The folders open: the first file's, to begin with.
    let open = cx.input(BTreeSet::<Node>::new());
    let count = tests.len();
    let small = |label: M, icon: IconName, id: ExplorerIds| Button::new(label).ghost().with_size(Size::Small).icon(icon).id(id);
    let playing = player.playing;
    let bar = rx::div().gap_3().px_5().py_4().mobile(|s| s.p_3())
        .border_b_1().border_color(Sides::ALL, colors().border)
        .child(Typography::paragraph(M::About).text_sm().leading_normal().muted().max_w(px(760.0)))
        .child(rx::row().items_center().gap_3().flex_wrap()
            .child(rx::div().id(ExplorerIds::Count).text_sm().font_semibold().child(rx::text(move |cx| {
                let mut passed = 0;
                let mut failed = 0;
                for i in 0..count as u16 {
                    match player.state(cx, i) {
                        State::Passed => passed += 1,
                        State::Failed => failed += 1,
                        _ => {}
                    }
                }
                match (passed + failed, failed) {
                    (0, _) => tally(count),
                    (_, 0) => M::PassedOf(passed, count),
                    _ => M::Results(passed, count, failed),
                }
            })))
            .child(Switch::new(player.follow).label(M::Follow).id(ExplorerIds::Follow))
            .child(rx::div().flex_1())
            .child(rx::div().style_with(move |cx, s| if cx[playing] { s } else { s.hidden() })
                .child(small(M::Pause, IconName::Pause, ExplorerIds::Pause).on_click(move |cx| player.pause(cx))))
            .child(rx::div().style_with(move |cx, s| if !cx[playing] && cx[player.current].is_some() { s } else { s.hidden() })
                .child(small(M::Resume, IconName::Play, ExplorerIds::Resume).on_click(move |cx| player.resume(cx))))
            .child(rx::div().style_with(move |cx, s| if cx[player.current].is_some() { s } else { s.hidden() })
                .child(small(M::Stop, IconName::Square, ExplorerIds::Stop).on_click(move |cx| player.stop(cx))))
            .child(Button::new(M::RunAll).primary().with_size(Size::Small).icon(IconName::Play).id(ExplorerIds::RunAll)
                .on_click(move |cx| player.start(cx, (0..count as u16).collect()))));
    // Match the actual space available after the sidebar and page
    // padding. A narrow desktop split can need the stacked view too.
    let stacked = ExplorerPane.width_below(680.0);
    let tree = rx::div().id(ExplorerIds::Tree).w(px(288.0)).flex_shrink_0()
        .max_h(px(560.0)).scroll_y().p_2().bg(colors().muted.opacity(0.35))
        .when(stacked, |s| s.w_full().max_h(px(248.0)))
        .child(Tree::new(player.selected, move |cx| items(cx, player, by_dir)).expanded(open).label(M::TreeName));
    let detail = rx::div().min_w_0().flex_1().p_5()
        .when(stacked, |s| s.w_full().flex_grow_0().flex_basis(Length::Auto).p_3().border_t_1().border_color(Sides::ALL, colors().border))
        .child(detail(cx, player));
    rx::div().container(ExplorerPane)
        .child(bar)
        .child(rx::row().when(stacked, |s| s.flex_col()).child(tree).child(detail))
}

/// The test a node belongs to.
fn test_of(node: &Node) -> Option<u16> { match node { Node::Test(t) | Node::Step(t, _) => Some(*t), Node::Folder(_) => None } }

/// What is chosen, in tabs: its steps, its source, its report.
fn detail<'b>(cx: &mut rx::Ui<'b>, player: Player<'b>) -> rx::Element<'b> {
    let tab = cx.input(0u8);
    let chosen = move |cx: &rx::Ctx<'b>| cx[player.selected].as_ref().and_then(test_of);
    // Link each tab to its own panel, but only build the active one.
    // In particular, stepping through a run does not serialize the report.
    let body = move |index: u8| rx::show(move |cx| cx[tab] == index).then(move |_| {
        dynamic_element(
            move |cx| {
                let t = cx[player.selected].as_ref().and_then(test_of);
                let run = t.and_then(|t| last(cx, player.tests[t as usize])).map(|r| Rc::as_ptr(&r) as usize);
                (cx[player.selected].clone(), run)
            },
            move |_, (selected, _)| {
                let Some(t) = selected.as_ref().and_then(test_of) else { return note(M::Choose) };
                let test = player.tests[t as usize];
                match index {
                    1 => code(ExplorerIds::Source, String::from(test.source)),
                    2 => report(test),
                    _ => player.steps(t, match selected { Some(Node::Step(_, s)) => Some(s as usize), _ => None }),
                }.mt_3()
            },
        )
    });
    let tabs = TabBar::new(tab).wrap()
        .tab(0u8, M::Steps).tab_id(ExplorerIds::StepsTab).panel(0, body(0))
        .tab(1, M::Source).tab_id(ExplorerIds::SourceTab).panel(1, body(1))
        .tab(2, M::Report).tab_id(ExplorerIds::ReportTab).panel(2, body(2));
    let head = rx::row().items_center().gap_2().flex_wrap()
        .style_with(move |cx, s| if chosen(cx).is_some() { s } else { s.hidden() })
        .child(rx::div().min_w_0().gap_1().flex_1()
            .child(rx::div().text_base().font_semibold().child(rx::text(move |cx| match chosen(cx) { Some(t) => Text::data(player.tests[t as usize].title()), None => Text::from(M::Tests) })))
            .child(rx::div().dir(Dir::Ltr).text_xs().font_mono().text_color(colors().muted_foreground).child(rx::text(move |cx| match chosen(cx) {
                Some(t) => { let test = player.tests[t as usize]; Text::data(format!("{}/{}.rs:{} · {}", test.dir, test.file, test.line, test.path())) }
                None => Text::default(),
            }))))
        .child(Button::new(M::Run).with_size(Size::Small).icon(IconName::Play).id(ExplorerIds::Run)
            .on_click(move |cx| if let Some(t) = cx[player.selected].as_ref().and_then(test_of) { player.start(cx, alloc::vec![t]) }));
    rx::div().gap_3().child(head).child(tabs)
}

/// Guidance in a panel without a recording.
fn note<'c>(says: M) -> rx::Element<'c> {
    rx::div().child(Empty::new().description(says).py_6().px_2())
}

/// A block of code.
fn code<'c>(id: ExplorerIds, text: String) -> rx::Element<'c> {
    rx::div().id(id).dir(Dir::Ltr).min_w_0().p_4().mobile(|s| s.p_3()).rounded_lg()
        .bg(colors().muted.opacity(0.55)).text_color(colors().foreground)
        .font_mono().text_xs().leading_relaxed().max_h(px(520.0)).scroll_both()
        .child(rx::label(Text::data(text)))
}

impl<'b> Player<'b> {
    /// The Steps tab: the window as the chosen step left it, where it is
    /// among the test's actions, and the checks after it.
    fn steps(self, t: u16, step: Option<usize>) -> rx::Element<'b> {
        let Some(run) = recorded(self.tests[t as usize]) else { return note(M::NotRun) };
        let mut view = rx::div().id(ExplorerIds::Player).gap_3();
        if let Some(message) = run.message.clone() {
            view = view.child(rx::div().px_3().py_2().rounded_md().text_sm().text_color(colors().danger).bg(colors().danger.opacity(0.08)).child(rx::label(Text::data(message))));
        }
        let actions: Vec<usize> = (0..run.steps.len()).filter(|&i| matches!(run.steps[i].kind, Kind::Action(_))).collect();
        let Some(frame) = frame_of(&run, step.unwrap_or(0)).or_else(|| actions.first().copied()) else {
            // Checks only: each of them.
            view = view.child(note(M::NoFrame));
            for s in &run.steps { if let Kind::Check { .. } = s.kind { view = view.child(check_line(s)) } }
            return view;
        };
        let n = actions.iter().position(|&a| a == frame).unwrap_or(0);
        let Kind::Action(act) = &run.steps[frame].kind else { return view };
        let place = sections_of(&run, frame).join(" › ");
        let go = move |cx: &mut rx::Ui<'b>, to: Option<usize>| if let Some(to) = to { self.pause(cx); cx[self.selected] = Some(Node::Step(t, to as u16)); };
        let (previous, next) = (n.checked_sub(1).map(|p| actions[p]), actions.get(n + 1).copied());
        view = view
            .child(rx::row().items_center().gap_2().flex_wrap().text_xs()
                .child(Tag::new(M::StepOf(n + 1, actions.len())).rounded_full().flex_shrink_0())
                .child(rx::div().min_w_0().flex_1().child(rx::label(Text::data(place))))
                .child(Button::blank().ghost().with_size(Size::Small).icon(IconName::ChevronLeft).tooltip(M::Previous).id(ExplorerIds::Previous)
                    .disabled(move |_| previous.is_none()).on_click(move |cx| go(cx, previous)))
                .child(Button::blank().ghost().with_size(Size::Small).icon(IconName::ChevronRight).tooltip(M::Next).id(ExplorerIds::Next)
                    .disabled(move |_| next.is_none()).on_click(move |cx| go(cx, next))))
            .child(rx::div().text_xs().font_mono().child(rx::label(Text::data(run.steps[frame].name.clone()))))
            .child(recording(self.tests[t as usize], act, n + 1));
        // The checks after this action, before the next.
        let end = next.unwrap_or(run.steps.len());
        for s in &run.steps[frame..end] { if let Kind::Check { .. } = s.kind { view = view.child(check_line(s)) } }
        view
    }
}

/// Replays the recorded window as an image. A Rust component test may
/// intentionally mount a single control flush with the window edge or
/// assert the exact light-theme colors. Keep those pixels and coordinates
/// intact. Give isolated fixtures a matching inset outside the recording.
fn recording<'b>(test: &Test, action: &trace::Action, step: usize) -> rx::Element<'b> {
    let (width, height) = action.size;
    let story = test.is_case();
    let kind = if story { M::StoryCapture } else { M::ComponentCapture };
    let dimensions = Text::data(format!("{} × {}", width as u32, height as u32));
    let bar = rx::row().items_center().flex_wrap().gap_2().px_3().py_2()
        .border_b_1().border_color(Sides::ALL, colors().border)
        .child(rx::icon(IconName::Image).size_4().text_color(colors().primary))
        .child(Typography::small(kind).font_semibold())
        .child(rx::div().flex_1())
        .child(rx::div().dir(Dir::Ltr).font_mono().text_xs().text_color(colors().muted_foreground)
            .child(rx::label(dimensions)));
    let preview = crate::stories::surface().id(ExplorerIds::Preview).child(bar);
    if action.frame.ops.is_empty() {
        // The recorder also withholds protected text. Do not synthesize
        // a substitute image or draw a target over an empty window.
        return preview.child(note(M::NoImage));
    }

    let scene = action.frame.clone();
    let target = action.target;
    let frame = rx::div().id(ExplorerIds::Frame).w_full().overflow_hidden()
        .role(craft_ui::a11y::Role::Image).aria_label(Text::from(M::Frame(step)))
        .aspect_ratio(width.max(1.0) / height.max(1.0))
        .paint(move |cx, canvas, bounds| {
            let scale = (bounds.width / width.max(1.0)).min(bounds.height / height.max(1.0));
            let x = bounds.x + (bounds.width - width * scale) * 0.5;
            let y = bounds.y + (bounds.height - height * scale) * 0.5;
            canvas.scene(scene.clone(), x, y, scale);
            if let Some(t) = target {
                let ring = colors().ring.resolve(&env::get(cx, env::Theme));
                let (x, y) = (x + t.x * scale, y + t.y * scale);
                canvas.rect(x - 3.0, y - 3.0, t.width * scale + 6.0, t.height * scale + 6.0).stroke(ring, 2.0);
                canvas.circle(x + t.width * scale / 2.0, y + t.height * scale / 2.0, 6.0).fill(ring.with_alpha(0.55));
            }
        });
    let inset = if story { 0.0 } else { 12.0 };
    let window = rx::div().w_full().max_w(px(width + 2.0 * inset)).p(px(inset))
        .rounded_md().overflow_hidden().shadow_sm().bg(action.background).child(frame);
    preview.child(rx::div().items_center().bg(colors().muted)
        .p_4().mobile(|s| s.p_2()).child(window))
}

/// A check: ✓ or ✗, what the test said, and what was found when it failed.
fn check_line<'c>(step: &trace::Step) -> rx::Element<'c> {
    let ok = step.status == Status::Passed;
    let mut line = rx::row().items_start().gap_2().px_2().py_0p5().text_xs()
        .child(rx::icon(if ok { IconName::Check } else { IconName::Close }).size(Axes::BOTH, px(14.0)).flex_shrink_0().text_color(if ok { colors().success } else { colors().danger }))
        .child(rx::div().font_mono().min_w_0().flex_1().child(rx::label(Text::data(step.name.clone()))));
    if let Kind::Check { found: Some(found) } = &step.kind {
        line = line.child(rx::div().text_color(colors().danger).min_w_0().child(rx::label(Text::data(found.clone()))));
    }
    line
}

/// The Report tab: how the test went, and its CTRF report.
fn report<'c>(test: &'static Test) -> rx::Element<'c> {
    let Some(run) = recorded(test) else { return note(M::NotRun) };
    let actions = run.actions().count();
    let status = if run.passed() { M::Passed } else { M::Failed };
    let json = trace::Report::new(alloc::vec![(*run).clone()]).to_json();
    rx::div().gap_3()
        .child(rx::row().items_center().gap_2().flex_wrap()
            .child(if run.passed() { Tag::new(status).success() } else { Tag::new(status).danger() })
            .child(rx::div().text_sm().min_w_0().child(rx::label(M::Summary(actions, run.checks(), duration(run.duration as f64))))))
        .child(code(ExplorerIds::Report, json))
}
