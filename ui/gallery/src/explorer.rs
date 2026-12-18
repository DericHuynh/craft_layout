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
use craft_ui::rx::components::{Button, Switch, TabBar, Tree, TreeItem};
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
    #[text("Choose a test to see its steps.")] Choose,
    #[text("Not run yet: Run it to record its steps.")] NotRun,
    #[text("Step {0} of {1}")] StepOf(usize, usize),
    #[text("The window after step {0}")] Frame(usize),
    #[text("No window: this test checks values only.")] NoFrame,
    #[text("Passed")] Passed,
    #[text("Failed")] Failed,
    #[text("{0} actions · {1} checks · {2}")] Summary(usize, usize, String),
    #[text("Test tree")] TreeName,
}

/// The ids the explorer names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ExplorerIds { Tree, RunAll, Run, Pause, Resume, Stop, Follow, Previous, Next, Player, Frame, StepsTab, SourceTab, ReportTab, Source, Report, Count }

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
            State::Passed => (IconName::CircleCheck, rgb(0x16a34a).into()),
            State::Failed => (IconName::CircleX, rgb(0xdc2626).into()),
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
    fn within<'c>(self) -> Player<'c> where 'b: 'c {
        Player { tests: self.tests, queue: self.queue.within(), current: self.current.within(), playing: self.playing.within(), follow: self.follow.within(), selected: self.selected.within(), turn: self.turn.within() }
    }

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
                let (icon, color) = if found.is_some() { (IconName::Close, rgb(0xdc2626)) } else { (IconName::Check, rgb(0x16a34a)) };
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
            let detail = if inside.iter().any(|s| matches!(s, State::Passed | State::Failed)) { format!("{passed}/{}", inside.len()) } else { tally(inside.len()) };
            let (icon, color) = if state == State::NotRun { (IconName::Folder, colors().muted_foreground) } else { state.icon() };
            out.push(TreeItem::new(Node::Folder(path), Text::data(label)).icon_colored(icon, color).detail(Text::data(detail)).children(children));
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
fn tally(n: usize) -> String { craft_ui::strings::text(&if n == 1 { M::OneTest } else { M::Count(n) }) }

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
pub fn card<'b>(story: Story) -> rx::View<'b> {
    rx::view(move |cx| {
        let tests: &'b [&'static Test] = cx.alloc(of(story));
        explorer(cx, tests, false)
    }).into()
}

/// The Tests page: every test.
pub fn page<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    let all: Vec<&'static Test> = tests::all().iter().collect();
    let tests: &'b [&'static Test] = cx.alloc(all);
    rx::div().gap_4()
        .child(rx::div().text_3xl().font_extrabold().tracking_tight().child(rx::label(M::Tests)))
        .child(rx::div().rounded_2xl().border_1().border_color(Sides::ALL, colors().border).overflow_hidden().bg(colors().background).shadow_sm()
            .child(explorer(cx, tests, true)))
        .into()
}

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
    let bar = rx::row().items_center().justify_between().gap_3().flex_wrap().px_4().py_3().border_b_1().border_color(Sides::ALL, colors().border)
        .child(rx::div().text_sm().text_color(colors().muted_foreground).min_w(px(200.0)).max_w(px(520.0)).flex_1().child(rx::label(M::About)))
        .child(rx::row().items_center().gap_2().flex_wrap()
            .child(rx::div().id(ExplorerIds::Count).text_sm().font_semibold().child(rx::text(move |cx| {
                let states: Vec<State> = (0..count as u16).map(|i| player.state(cx, i)).collect();
                let passed = states.iter().filter(|s| **s == State::Passed).count();
                let failed = states.iter().filter(|s| **s == State::Failed).count();
                match (passed + failed, failed) {
                    (0, _) => Text::data(tally(count)),
                    (_, 0) => Text::from(M::PassedOf(passed, count)),
                    _ => Text::data(format!("{} · {}", craft_ui::strings::text(&M::PassedOf(passed, count)), craft_ui::strings::text(&M::FailedCount(failed)))),
                }
            })))
            .child(rx::row().items_center().gap_2()
                .child(Switch::new(player.follow).accessibility_label(M::Follow).id(ExplorerIds::Follow))
                .child(rx::div().text_xs().text_color(colors().muted_foreground).child(rx::label(M::Follow))))
            .child(rx::div().style_with(move |cx, s| if cx[playing] { s } else { s.hidden() })
                .child(small(M::Pause, IconName::Pause, ExplorerIds::Pause).on_click(move |cx| player.pause(cx))))
            .child(rx::div().style_with(move |cx, s| if !cx[playing] && cx[player.current].is_some() { s } else { s.hidden() })
                .child(small(M::Resume, IconName::Play, ExplorerIds::Resume).on_click(move |cx| player.resume(cx))))
            .child(rx::div().style_with(move |cx, s| if cx[player.current].is_some() { s } else { s.hidden() })
                .child(small(M::Stop, IconName::Square, ExplorerIds::Stop).on_click(move |cx| player.stop(cx))))
            .child(Button::new(M::RunAll).primary().with_size(Size::Small).icon(IconName::Play).id(ExplorerIds::RunAll)
                .on_click(move |cx| player.start(cx, (0..count as u16).collect()))));
    let tree = rx::div().id(ExplorerIds::Tree).min_w(px(260.0)).flex_1().max_h(px(560.0)).scroll_y().py_2()
        .child(Tree::new(player.selected, move |cx| items(cx, player, by_dir)).expanded(open).label(M::TreeName));
    let detail = rx::div().min_w(px(300.0)).grow(1.6).p_4().border_l_1().border_color(Sides::ALL, colors().border)
        .child(detail(cx, player));
    rx::div()
        .child(bar)
        .child(rx::row().items_start().flex_wrap().child(tree).child(detail))
}

/// The test a node belongs to.
fn test_of(node: &Node) -> Option<u16> { match node { Node::Test(t) | Node::Step(t, _) => Some(*t), Node::Folder(_) => None } }

/// What is chosen, in tabs: its steps, its source, its report.
fn detail<'b>(cx: &mut rx::Ui<'b>, player: Player<'b>) -> rx::Element<'b> {
    let tab = cx.input(0u8);
    let chosen = move |cx: &rx::Ctx<'b>| cx[player.selected].as_ref().and_then(test_of);
    let tabs = TabBar::new(tab).tab(0u8, M::Steps).tab_id(ExplorerIds::StepsTab).tab(1, M::Source).tab_id(ExplorerIds::SourceTab).tab(2, M::Report).tab_id(ExplorerIds::ReportTab);
    // Built again when the choice, its run or the tab changes (a run is
    // no value to compare: its place stands for it).
    let body = crate::stories::live(
        move |cx| {
            let t = chosen(cx);
            let run = t.and_then(|t| last(cx, player.tests[t as usize])).map(|r| Rc::as_ptr(&r) as usize);
            (cx[tab], cx[player.selected].clone(), run)
        },
        move |_, (tab, selected, _)| {
            let Some(t) = selected.as_ref().and_then(test_of) else { return note(M::Choose).into() };
            let test = player.tests[t as usize];
            match tab {
                1 => code(ExplorerIds::Source, String::from(test.source)).into(),
                2 => report(test).into(),
                _ => steps(player.within(), t, match selected { Some(Node::Step(_, s)) => Some(s as usize), _ => None }).into(),
            }
        },
    );
    let head = rx::row().items_center().gap_2().flex_wrap()
        .child(rx::div().min_w_0().flex_1()
            .child(rx::div().text_base().font_semibold().child(rx::text(move |cx| match chosen(cx) { Some(t) => Text::data(player.tests[t as usize].title()), None => Text::from(M::Tests) })))
            .child(rx::div().text_xs().font_mono().text_color(colors().muted_foreground).child(rx::text(move |cx| match chosen(cx) {
                Some(t) => { let test = player.tests[t as usize]; Text::data(format!("{}/{}.rs:{} · {}", test.dir, test.file, test.line, test.path())) }
                None => Text::default(),
            }))))
        .child(rx::div().style_with(move |cx, s| if chosen(cx).is_some() { s } else { s.hidden() })
            .child(Button::new(M::Run).with_size(Size::Small).icon(IconName::Play).id(ExplorerIds::Run)
                .on_click(move |cx| if let Some(t) = cx[player.selected].as_ref().and_then(test_of) { player.start(cx, alloc::vec![t]) })));
    rx::div().gap_3().child(head).child(tabs).child(body)
}

/// A muted line.
fn note<'c>(says: M) -> rx::Element<'c> {
    rx::div().py_6().text_sm().text_color(colors().muted_foreground).child(rx::label(says))
}

/// A block of code.
fn code<'c>(id: ExplorerIds, text: String) -> rx::Element<'c> {
    rx::div().id(id).p_3().rounded_md().bg(rgb(0x0f172a)).text_color(rgb(0xe2e8f0)).font_mono().text_xs().max_h(px(520.0)).scroll_y()
        .child(rx::label(Text::data(text)))
}

/// The Steps tab: the window as the chosen step left it, where it is
/// among the test's actions, and the checks after it.
fn steps<'c>(player: Player<'c>, t: u16, step: Option<usize>) -> rx::Element<'c> {
    let Some(run) = recorded(player.tests[t as usize]) else { return note(M::NotRun) };
    let mut view = rx::div().id(ExplorerIds::Player).gap_3();
    if let Some(message) = run.message.clone() {
        view = view.child(rx::div().px_3().py_2().rounded_md().text_xs().text_color(rgb(0xb91c1c)).bg(rgb(0xfef2f2)).child(rx::label(Text::data(message))));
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
    let (scene, size, background, target) = (act.frame.clone(), act.size, act.background, act.target);
    let place = sections_of(&run, frame).join(" › ");
    let go = move |cx: &mut rx::Ui<'c>, to: Option<usize>| if let Some(to) = to { player.pause(cx); cx[player.selected] = Some(Node::Step(t, to as u16)); };
    let (previous, next) = (n.checked_sub(1).map(|p| actions[p]), actions.get(n + 1).copied());
    view = view
        .child(rx::row().items_center().gap_2().flex_wrap().text_xs()
            .child(rx::div().px_2().py_0p5().rounded_full().bg(colors().muted).font_semibold().flex_shrink_0().child(rx::label(M::StepOf(n + 1, actions.len()))))
            .child(rx::div().min_w_0().flex_1().child(rx::label(Text::data(place))))
            .child(Button::blank().ghost().with_size(Size::Small).icon(IconName::ChevronLeft).tooltip(M::Previous).id(ExplorerIds::Previous).on_click(move |cx| go(cx, previous)))
            .child(Button::blank().ghost().with_size(Size::Small).icon(IconName::ChevronRight).tooltip(M::Next).id(ExplorerIds::Next).on_click(move |cx| go(cx, next))))
        .child(rx::div().text_xs().font_mono().child(rx::label(Text::data(run.steps[frame].name.clone()))))
        .child(rx::div().id(ExplorerIds::Frame).w_full().max_w(px(size.0)).overflow_hidden().rounded_md().border_1().border_color(Sides::ALL, colors().border)
            .role(craft_ui::a11y::Role::Image).aria_label(Text::from(M::Frame(n + 1)))
            .aspect_ratio(size.0 / size.1.max(1.0))
            .paint(move |_, canvas, bounds| {
                let scale = bounds.width / size.0.max(1.0);
                canvas.rect(bounds.x, bounds.y, bounds.width, bounds.height).fill(background);
                canvas.scene(scene.clone(), bounds.x, bounds.y, scale);
                if let Some(t) = target {
                    let (x, y) = (bounds.x + t.x * scale, bounds.y + t.y * scale);
                    canvas.rect(x - 3.0, y - 3.0, t.width * scale + 6.0, t.height * scale + 6.0).stroke(rgb(0xec4899), 2.0);
                    // The pointer, where the action reached.
                    canvas.circle(x + t.width * scale / 2.0, y + t.height * scale / 2.0, 6.0).fill(rgb(0xec4899).with_alpha(0.55));
                }
            }));
    // The checks after this action, before the next.
    let end = next.unwrap_or(run.steps.len());
    for s in &run.steps[frame..end] { if let Kind::Check { .. } = s.kind { view = view.child(check_line(s)) } }
    view
}

/// A check: ✓ or ✗, what the test said, and what was found when it failed.
fn check_line<'c>(step: &trace::Step) -> rx::Element<'c> {
    let ok = step.status == Status::Passed;
    let mut line = rx::row().items_start().gap_2().px_2().py_0p5().text_xs()
        .child(rx::icon(if ok { IconName::Check } else { IconName::Close }).size(Axes::BOTH, px(14.0)).flex_shrink_0().text_color(if ok { rgb(0x16a34a) } else { rgb(0xdc2626) }))
        .child(rx::div().font_mono().min_w_0().flex_1().child(rx::label(Text::data(step.name.clone()))));
    if let Kind::Check { found: Some(found) } = &step.kind {
        line = line.child(rx::div().text_color(rgb(0xdc2626)).min_w_0().child(rx::label(Text::data(found.clone()))));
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
        .child(rx::row().items_center().gap_2()
            .child(rx::div().px_2().py_0p5().rounded_full().text_xs().font_semibold()
                .bg(if run.passed() { rgb(0xdcfce7) } else { rgb(0xfee2e2) }).text_color(if run.passed() { rgb(0x166534) } else { rgb(0x991b1b) })
                .child(rx::label(status)))
            .child(rx::div().text_sm().child(rx::label(M::Summary(actions, run.checks(), duration(run.duration as f64))))))
        .child(code(ExplorerIds::Report, json))
}
