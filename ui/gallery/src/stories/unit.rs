//! The Component tests card: craft_ui's own `#[test]` functions for a
//! story's component (copied into the page by `build.rs`, see
//! [`crate::tests`]), run here one at a time and followed as the
//! follow-through tests are: a player shows each action's window, its
//! target ringed, and the checks after it, a step at a time.

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::prelude::*;
use craft_ui::env::{self, EnvKey};
use craft_ui::rx;
use craft_ui::script::Outcome;
use craft_ui::trace::{self, Kind, Status};
use craft_ui::components::IconName;
use super::{Ids, M, Story, live, mark, duration};
use crate::tests::{self, Test};

/// The tests of `story`'s component, as patterns over their paths
/// (`file::module::name`, `*` for any run of characters). A story with
/// none shows no card.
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
        Select => &["kit::select::*", "rx_components::a_select_*", "select_parts::*"],
        OtpInput => &["kit::otp_input::*", "kit::otp_ring::*"],
        TimeField => &["kit::time_field::*"],
        DatePicker => &["kit::date_picker::*"],
        ColorPicker => &["kit::color_picker::*"],
        List => &["kit::list::*"],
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
        Dialog => &["kit::dialog::*", "kit::overlay_layout::a_dialog_*", "rx_components::a_dialog_*", "dialog_retain_focus::*"],
        Popover => &["rx_components::a_popover_*", "overlay_options::a_popover_*"],
        Tooltip => &["rx_components::a_tooltip_*"],
        HoverCard | Sheet => &["rx_components::a_sheet_slides_from_its_edge_and_a_hover_card_waits"],
        ContextMenu => &["rx_components::a_context_menu_*"],
        CommandPalette => &["kit::command::*", "overlay_options::a_command_*"],
        Label => &["display_options::a_required_label_*", "display_options::a_disabled_label_*"],
        Field => &["form_options::a_field_*"],
        Fieldset => &["form_options::a_fieldset_*"],
        TextField => &["form_options::a_read_only_field_*", "form_options::a_growing_field_*", "textarea::*"],
        Avatar => &["display_options::an_avatar_*"],
        Kbd => &["display_options::a_key_combination_*"],
        ControlSizes => &["control_sizes::*"],
        _ => &[],
    }
}

/// The tests of `story`'s component, in file order.
pub fn of(story: Story) -> Vec<&'static Test> { tests::named(patterns(story)).collect() }

/// How a run went, as the marks show it.
fn outcome(run: Option<&trace::Test>) -> Outcome {
    match run {
        None => Outcome::Waiting,
        Some(t) if t.status == Status::Passed => Outcome::Passed,
        Some(t) => Outcome::Failed(t.message.clone().unwrap_or_default()),
    }
}

/// The last run of each test that ran, by its path: the window's, so a
/// story opened again shows how its tests went.
struct Runs;
impl EnvKey for Runs {
    const SUBTREE: bool = false;
    type Value = Rc<Vec<(String, Rc<trace::Test>)>>;
    fn default() -> Self::Value { Rc::new(Vec::new()) }
}

/// `test`'s last run, if it ran.
fn last(cx: &rx::Ctx<'_>, test: &Test) -> Option<Rc<trace::Test>> {
    let path = test.path();
    env::get(cx, Runs).iter().find(|(p, _)| *p == path).map(|(_, t)| t.clone())
}

/// The ids the card's player names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum UnitIds {
    /// The player: the window as the step shown left it.
    Player,
    /// Pauses the playback.
    Pause,
    /// Resumes it.
    Resume,
    /// Stops the run: the tests not yet run stay waiting.
    Stop,
    /// Closes the player.
    Close,
}

impl Names<kind::Id> for UnitIds {}

/// What the card's player says.
#[messages]
pub enum UnitMsg {
    #[text("Pause")] Pause,
    #[text("Resume")] Resume,
    #[text("Stop")] Stop,
    #[text("Close")] Close,
    #[text("Step {0} of {1}")] StepOf(usize, usize),
    #[text("Test {0} of {1}")] TestOf(usize, usize),
    #[text("No actions: its checks only")] ChecksOnly,
}

/// How long the player shows each action: a test run on its own is
/// followed as a person would watch it; Run all goes faster.
const STEP_MS: f64 = 700.0;
const STEP_ALL_MS: f64 = 250.0;

/// Runs `test` once the click (or the player's turn) is handled: a test
/// opens windows of its own, which a handler cannot. Keeps its run.
fn run(test: &'static Test) {
    craft_ui::app::outside(
        move || (test.path(), Rc::new(test.run())),
        |(path, test)| {
            let mut runs: Vec<(String, Rc<trace::Test>)> = (*env::window(Runs)).clone();
            match runs.iter_mut().find(|(p, _)| *p == path) { Some(r) => r.1 = test, None => runs.push((path, test)) }
            env::set(Runs, Rc::new(runs));
        },
    );
}

/// `test`'s last run, outside a reactive read.
fn recorded(test: &Test) -> Option<Rc<trace::Test>> {
    let path = test.path();
    env::window(Runs).iter().find(|(p, _)| *p == path).map(|(_, t)| t.clone())
}

/// The actions of a run, each with the checks after it (before the next
/// action). Checks before the first action go with it.
fn actions(run: &trace::Test) -> Vec<(&trace::Step, Vec<&trace::Step>)> {
    let mut out: Vec<(&trace::Step, Vec<&trace::Step>)> = Vec::new();
    let mut early: Vec<&trace::Step> = Vec::new();
    for step in &run.steps {
        match &step.kind {
            Kind::Action(_) => out.push((step, core::mem::take(&mut early))),
            Kind::Check { .. } => match out.last_mut() { Some((_, checks)) => checks.push(step), None => early.push(step) },
        }
    }
    if let Some((_, checks)) = out.first_mut() { if !early.is_empty() { early.append(checks); *checks = early; } }
    out
}

/// The card's player, as the follow-through tests' strip: the tests it is
/// to run, one a turn so the page never waits on them all; the step it
/// shows; and whether it is playing.
#[derive(Clone, Copy)]
struct Player<'b> {
    tests: &'b [&'static Test],
    queue: rx::Input<'b, Vec<u16>>,
    /// The test and the action shown.
    at: rx::Input<'b, Option<(u16, u16)>>,
    playing: rx::Input<'b, bool>,
    /// Counts runs and pauses: a turn scheduled before one is dropped.
    turn: rx::Input<'b, u32>,
    step_ms: rx::Input<'b, f64>,
}

impl<'b> Player<'b> {
    fn within<'c>(self) -> Player<'c> where 'b: 'c {
        Player { tests: self.tests, queue: self.queue.within(), at: self.at.within(), playing: self.playing.within(), turn: self.turn.within(), step_ms: self.step_ms.within() }
    }

    /// Runs `which` in order, following each.
    fn start(self, cx: &mut rx::Ui<'b>, which: Vec<u16>, step_ms: f64) {
        cx[self.turn] += 1;
        cx[self.step_ms] = step_ms;
        cx[self.queue] = which;
        cx[self.playing] = true;
        self.next(cx);
    }

    /// The next test in the queue: run now, shown from its first action.
    fn next(self, cx: &mut rx::Ui<'b>) {
        if cx[self.queue].is_empty() { cx[self.playing] = false; return; }
        let i = cx[self.queue].remove(0);
        run(self.tests[i as usize]);
        cx[self.at] = Some((i, 0));
        self.later(cx);
    }

    fn later(self, cx: &mut rx::Ui<'b>) {
        let turn = cx[self.turn];
        let ms = cx[self.step_ms];
        cx.task(craft_ui::tasks::sleep(ms), move |cx, _| if cx[self.turn] == turn { self.advance(cx) });
    }

    /// The next action, or the next test after the last.
    fn advance(self, cx: &mut rx::Ui<'b>) {
        let Some((i, a)) = cx[self.at] else { return };
        let Some(run) = recorded(self.tests[i as usize]) else { return self.later(cx) };
        if (a as usize) + 1 < actions(&run).len() { cx[self.at] = Some((i, a + 1)); self.later(cx); } else { self.next(cx); }
    }

    fn pause(self, cx: &mut rx::Ui<'b>) { cx[self.turn] += 1; cx[self.playing] = false; }

    fn resume(self, cx: &mut rx::Ui<'b>) { cx[self.playing] = true; self.later(cx); }

    fn stop(self, cx: &mut rx::Ui<'b>) { cx[self.turn] += 1; cx[self.queue].clear(); cx[self.playing] = false; }

    /// Shows `test`'s action `a`, paused there.
    fn show(self, cx: &mut rx::Ui<'b>, test: u16, a: u16) { self.pause(cx); cx[self.at] = Some((test, a)); }
}

/// The card, or nothing when `story` has no tests of its own.
pub(super) fn card<'b>(story: Story) -> rx::View<'b> {
    rx::view(move |cx| {
        let tests = of(story);
        if tests.is_empty() { return rx::div().hidden(); }
        let tests: &'b [&'static Test] = cx.alloc(tests);
        let player = Player { tests, queue: cx.input(Vec::new()), at: cx.input(None), playing: cx.input(false), turn: cx.input(0), step_ms: cx.input(STEP_MS) };
        let at = player.at;
        // The tests whose steps show.
        let open = cx.input(Vec::<u16>::new());
        let count = tests.len();
        let mut list = rx::div().gap_2();
        for (i, &test) in tests.iter().enumerate() {
            let n = i as u16;
            let waiting = move |cx: &rx::Ctx<'b>| cx[player.queue].contains(&n);
            let current = move |cx: &rx::Ctx<'b>| cx[player.playing] && cx[at].is_some_and(|(t, _)| t == n);
            list = list.child(rx::div().id(Ids::Unit(n)).gap_1().rounded_lg().border_1().border_color(Sides::ALL, colors().border).p_2()
                .style_with(move |cx, s| match outcome(last(cx, test).as_deref()) {
                    _ if current(cx) => s.border_color(Sides::ALL, colors().ring),
                    Outcome::Failed(_) => s.border_color(Sides::ALL, rgb(0xef4444)),
                    _ => s,
                })
                .child(rx::row().items_center().gap_3().px_1()
                    .child(mark(String::from("·"), move |cx| if current(cx) { Outcome::Running } else if waiting(cx) { Outcome::Waiting } else { outcome(last(cx, test).as_deref()) }))
                    .child(rx::button().role(craft_ui::a11y::Role::Button).focusable().cursor_pointer().min_w_0().flex_1().text_left()
                        .aria_label(Text::data(test.path())).state(craft_ui::a11y::State::Expanded, move |cx| cx[open].contains(&n))
                        .on(rx::Click, move |cx, _| { let o = &mut cx[open]; if let Some(k) = o.iter().position(|&x| x == n) { o.remove(k); } else { o.push(n); } })
                        .child(rx::div().text_sm().font_semibold().child(rx::label(Text::data(test.name.replace('_', " ")))))
                        .child(rx::div().text_xs().font_mono().text_color(colors().muted_foreground).child(rx::label(Text::data(format!("{}:{}", test.path(), test.line))))))
                    .child(rx::div().text_xs().text_color(colors().muted_foreground).child(rx::text(move |cx| match last(cx, test) {
                        Some(t) => Text::from(M::ChecksIn(t.checks(), duration(t.duration as f64))),
                        None => Text::default(),
                    })))
                    .child(rx::components::Button::new(M::Run).ghost().with_size(craft_ui::components::Size::Small).icon(IconName::Play).id(Ids::UnitRun(n))
                        .on_click(move |cx| { player.start(cx, alloc::vec![n], STEP_MS); if !cx[open].contains(&n) { cx[open].push(n); } })))
                // Built again when it opens or runs again (a run is no value to
                // compare: its place stands for it).
                .child(live(move |cx| (cx[open].contains(&n), last(cx, test).map(|r| Rc::as_ptr(&r) as usize)), move |_, (is_open, _)| {
                    if !is_open { return rx::div().hidden().into(); }
                    steps(recorded(test), test, n, player.within()).into()
                })));
        }
        rx::div().p_4().gap_4()
            .child(rx::row().items_center().justify_between().gap_4().flex_wrap()
                .child(rx::div().text_sm().text_color(colors().muted_foreground).min_w(px(200.0)).max_w(px(560.0)).flex_1().child(rx::label(M::ComponentTestsAbout)))
                .child(rx::row().items_center().gap_3()
                    .child(rx::div().text_sm().font_semibold().child(rx::text(move |cx| {
                        let ran: Vec<Outcome> = tests.iter().map(|t| outcome(last(cx, t).as_deref())).collect();
                        let passed = ran.iter().filter(|o| **o == Outcome::Passed).count();
                        if ran.iter().any(|o| *o != Outcome::Waiting) { Text::from(M::PassedOf(passed, count)) } else { Text::from(M::Tests(count)) }
                    })))
                    .child(rx::components::Button::new(M::RunAll).primary().icon(IconName::Play).id(Ids::UnitRunAll)
                        .on_click(move |cx| player.start(cx, (0..count as u16).collect(), STEP_ALL_MS)))))
            .child(live(move |cx| (cx[at], cx[at].and_then(|(t, _)| last(cx, tests[t as usize]).map(|r| Rc::as_ptr(&r) as usize))), move |_, (shown, _)| match shown {
                Some((t, a)) => player_view(player.within(), t, a).into(),
                None => rx::div().hidden().into(),
            }))
            .child(list)
    }).into()
}

/// The player: which test and step, its controls, the window as the
/// action left it (its target ringed, a pointer on it), and what the test
/// checked after it.
fn player_view<'c>(player: Player<'c>, t: u16, a: u16) -> rx::Element<'c> {
    let test = player.tests[t as usize];
    let total = player.tests.len();
    let run = recorded(test);
    let small = |label: UnitMsg, icon: IconName, id: UnitIds| rx::components::Button::new(label).ghost().with_size(craft_ui::components::Size::Small).icon(icon).id(id);
    let playing = player.playing;
    let head = rx::row().items_center().gap_2().flex_wrap()
        .child(rx::div().min_w_0().flex_1()
            .child(rx::div().text_sm().font_semibold().truncate().child(rx::label(Text::data(test.name.replace('_', " ")))))
            .child(rx::div().text_xs().text_color(colors().muted_foreground).child(rx::label(UnitMsg::TestOf(t as usize + 1, total)))))
        .child(rx::div().style_with(move |cx, s| if cx[playing] { s } else { s.hidden() })
            .child(small(UnitMsg::Pause, IconName::Pause, UnitIds::Pause).on_click(move |cx| player.pause(cx))))
        .child(rx::div().style_with(move |cx, s| if cx[playing] { s.hidden() } else { s })
            .child(small(UnitMsg::Resume, IconName::Play, UnitIds::Resume).on_click(move |cx| player.resume(cx))))
        .child(small(UnitMsg::Stop, IconName::Square, UnitIds::Stop).on_click(move |cx| player.stop(cx)))
        .child(small(UnitMsg::Close, IconName::Close, UnitIds::Close).on_click(move |cx| { player.stop(cx); cx[player.at] = None; }));
    let mut view = rx::div().id(UnitIds::Player).gap_2().p_3().rounded_lg().border_1().border_color(Sides::ALL, colors().ring).bg(colors().background).child(head);
    let Some(run) = run else { return view };
    let acts = actions(&run);
    let Some((step, checks)) = acts.get(a as usize) else {
        return view.child(rx::div().text_xs().text_color(colors().muted_foreground).child(rx::label(UnitMsg::ChecksOnly)));
    };
    let Kind::Action(act) = &step.kind else { return view };
    let (scene, size, background, target) = (act.frame.clone(), act.size, act.background, act.target);
    view = view
        .child(rx::row().items_center().gap_2().text_xs()
            .child(rx::div().px_2().py_0p5().rounded_full().bg(colors().muted).font_semibold().flex_shrink_0().child(rx::label(UnitMsg::StepOf(a as usize + 1, acts.len()))))
            .child(rx::div().font_mono().min_w_0().truncate().child(rx::label(Text::data(step.name.clone())))))
        .child(rx::div().w_full().max_w(px(size.0)).overflow_hidden().rounded_md().border_1().border_color(Sides::ALL, colors().border)
            .role(craft_ui::a11y::Role::Image).aria_label(Text::from(M::AfterStep(a as usize + 1)))
            .aspect_ratio(size.0 / size.1.max(1.0))
            .paint(move |_, canvas, bounds| {
                let scale = bounds.width / size.0.max(1.0);
                canvas.rect(bounds.x, bounds.y, bounds.width, bounds.height).fill(background);
                canvas.scene(scene.clone(), bounds.x, bounds.y, scale);
                if let Some(t) = target {
                    let (x, y) = (bounds.x + t.x * scale, bounds.y + t.y * scale);
                    canvas.rect(x - 3.0, y - 3.0, t.width * scale + 6.0, t.height * scale + 6.0).stroke(rgb(0xec4899), 2.0);
                    // The pointer, where the action reached.
                    let (cx, cy) = (x + t.width * scale / 2.0, y + t.height * scale / 2.0);
                    canvas.circle(cx, cy, 6.0).fill(rgb(0xec4899).with_alpha(0.55));
                }
            }));
    for check in checks { view = view.child(check_line(check)); }
    view
}

/// A check: ✓ or ✗, what the test said, and what was found when it failed.
fn check_line<'c>(step: &trace::Step) -> rx::Element<'c> {
    let ok = step.status == Status::Passed;
    let mut line = rx::row().items_start().gap_2().px_2().py_0p5().text_xs()
        .child(rx::div().w(px(14.0)).flex_shrink_0().font_semibold().text_color(if ok { rgb(0x15803d) } else { rgb(0xdc2626) })
            .child(rx::label(Text::data(String::from(if ok { "✓" } else { "✗" })))))
        .child(rx::div().font_mono().min_w_0().flex_1().text_color(colors().muted_foreground).child(rx::label(Text::data(step.name.clone()))));
    if let Kind::Check { found: Some(found) } = &step.kind {
        line = line.child(rx::div().text_color(rgb(0xdc2626)).min_w_0().child(rx::label(Text::data(found.clone()))));
    }
    line
}

/// A test's steps as its last run took them (its code, before it ran):
/// each action, which the player shows when clicked, and each check.
fn steps<'c>(run: Option<Rc<trace::Test>>, test: &'static Test, n: u16, player: Player<'c>) -> rx::Element<'c> {
    let Some(run) = run else {
        return rx::div().id(Ids::UnitCode).mt_1().p_3().rounded_md().bg(rgb(0x0f172a)).text_color(rgb(0xe2e8f0)).font_mono().text_xs().overflow_hidden()
            .child(rx::label(Text::data(String::from(test.source))));
    };
    let mut list = rx::div().gap_0p5().mt_1();
    if let Some(message) = run.message.clone() {
        list = list.child(rx::div().px_2().py_1().rounded_md().text_xs().text_color(rgb(0xb91c1c)).bg(rgb(0xfef2f2)).child(rx::label(Text::data(message))));
    }
    let at = player.at;
    let mut action = 0u16;
    for step in &run.steps {
        match &step.kind {
            Kind::Action(a) => {
                let here = action;
                action += 1;
                let mut row = rx::button().id(Ids::UnitStep(n, here)).role(craft_ui::a11y::Role::Button).focusable().cursor_pointer()
                    .aria_label(Text::data(format!("{}. {}", here + 1, step.name)))
                    .state(State::Selected, move |cx| cx[at] == Some((n, here)))
                    .flex_row().items_center().gap_2().px_2().py_1().rounded_md().text_left()
                    .style_with(move |cx, s| if cx[at] == Some((n, here)) { s.bg(colors().muted) } else { s })
                    .when(State::Hover, |s| s.bg(colors().muted))
                    .on(rx::Click, move |cx, _| player.show(cx, n, here))
                    .child(rx::icon(IconName::Image).size(Axes::BOTH, px(14.0)).text_color(colors().muted_foreground))
                    .child(rx::div().text_xs().font_mono().min_w_0().flex_1().child(rx::label(Text::data(step.name.clone()))));
                // What the engine did for it: the layout it cost.
                if a.work.layout > 0 {
                    row = row.child(rx::div().text_xs().flex_shrink_0().text_color(colors().muted_foreground).child(rx::label(Text::from(M::LaidOut(a.work.layout)))));
                }
                list = list.child(row);
            }
            Kind::Check { .. } => list = list.child(check_line(step)),
        }
    }
    list
}
