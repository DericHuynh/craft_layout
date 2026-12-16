//! The Component tests card: craft_ui's own `#[test]` functions for a
//! story's component (copied into the page by `build.rs`, see
//! [`crate::tests`]), each run here and replayed a step at a time: the
//! actions it took, each with the window as it left it, and the checks
//! after.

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

/// Runs `tests` once the click is handled (a test opens windows of its
/// own, which a handler cannot), then keeps their runs.
fn run(tests: Vec<&'static Test>) {
    craft_ui::app::outside(
        move || tests.iter().map(|t| (t.path(), Rc::new(t.run()))).collect::<Vec<_>>(),
        |done| {
            let mut runs: Vec<(String, Rc<trace::Test>)> = (*env::window(Runs)).clone();
            for (path, test) in done {
                match runs.iter_mut().find(|(p, _)| *p == path) { Some(r) => r.1 = test, None => runs.push((path, test)) }
            }
            env::set(Runs, Rc::new(runs));
        },
    );
}

/// The card, or nothing when `story` has no tests of its own.
pub(super) fn card<'b>(story: Story) -> rx::View<'b> {
    rx::view(move |cx| {
        let tests = of(story);
        if tests.is_empty() { return rx::div().hidden(); }
        let tests: &'b [&'static Test] = cx.alloc(tests);
        // The test whose steps show.
        let open = cx.input(None::<u16>);
        let count = tests.len();
        let mut list = rx::div().gap_2();
        for (i, &test) in tests.iter().enumerate() {
            let n = i as u16;
            list = list.child(rx::div().id(Ids::Unit(n)).gap_1().rounded_lg().border_1().border_color(Sides::ALL, colors().border).p_2()
                .style_with(move |cx, s| match outcome(last(cx, test).as_deref()) { Outcome::Failed(_) => s.border_color(Sides::ALL, rgb(0xef4444)), _ => s })
                .child(rx::row().items_center().gap_3().px_1()
                    .child(mark(String::from("·"), move |cx| outcome(last(cx, test).as_deref())))
                    .child(rx::button().role(craft_ui::a11y::Role::Button).focusable().cursor_pointer().min_w_0().flex_1().text_left()
                        .aria_label(Text::data(test.path())).state(craft_ui::a11y::State::Expanded, move |cx| cx[open] == Some(n))
                        .on(rx::Click, move |cx, _| cx[open] = if cx[open] == Some(n) { None } else { Some(n) })
                        .child(rx::div().text_sm().font_semibold().child(rx::label(Text::data(test.name.replace('_', " ")))))
                        .child(rx::div().text_xs().font_mono().text_color(colors().muted_foreground).child(rx::label(Text::data(format!("{}:{}", test.path(), test.line))))))
                    .child(rx::div().text_xs().text_color(colors().muted_foreground).child(rx::text(move |cx| match last(cx, test) {
                        Some(t) => Text::from(M::ChecksIn(t.checks(), duration(t.duration as f64))),
                        None => Text::default(),
                    })))
                    .child(rx::components::Button::new(M::Run).ghost().with_size(craft_ui::components::Size::Small).icon(IconName::Play).id(Ids::UnitRun(n))
                        .on_click(move |cx| { run(alloc::vec![test]); cx[open] = Some(n); })))
                // Built again when it opens or runs again (a run is no value to
                // compare: its place stands for it).
                .child(live(move |cx| (cx[open] == Some(n), last(cx, test).map(|r| Rc::as_ptr(&r) as usize)), move |cx, (is_open, _)| {
                    if !is_open { return rx::div().hidden().into(); }
                    // The action whose window shows.
                    let shown = cx.input(None::<u16>);
                    steps(env::window(Runs).iter().find(|(p, _)| *p == test.path()).map(|(_, t)| t.clone()), test, n, shown).into()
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
                        .on_click(move |_| run(tests.to_vec())))))
            .child(list)
    }).into()
}

/// A test's steps as its last run took them (its code, before it ran):
/// each action, which opens the window as it left it, and each check, with
/// what was found when it failed.
fn steps<'c>(run: Option<Rc<trace::Test>>, test: &'static Test, n: u16, shown: rx::Input<'c, Option<u16>>) -> rx::Element<'c> {
    let Some(run) = run else {
        return rx::div().id(Ids::UnitCode).mt_1().p_3().rounded_md().bg(rgb(0x0f172a)).text_color(rgb(0xe2e8f0)).font_mono().text_xs().overflow_hidden()
            .child(rx::label(Text::data(String::from(test.source))));
    };
    let mut list = rx::div().gap_0p5().mt_1();
    if let Some(message) = run.message.clone() {
        list = list.child(rx::div().px_2().py_1().rounded_md().text_xs().text_color(rgb(0xb91c1c)).bg(rgb(0xfef2f2)).child(rx::label(Text::data(message))));
    }
    let mut action = 0u16;
    for step in &run.steps {
        match &step.kind {
            Kind::Action(a) => {
                let here = action;
                action += 1;
                let (scene, size, background, target) = (a.frame.clone(), a.size, a.background, a.target);
                let mut row = rx::button().id(Ids::UnitStep(n, here)).role(craft_ui::a11y::Role::Button).focusable().cursor_pointer()
                    .aria_label(Text::data(format!("{}. {}", here + 1, step.name)))
                    .flex_row().items_center().gap_2().px_2().py_1().rounded_md().text_left()
                    .style_with(move |cx, s| if cx[shown] == Some(here) { s.bg(colors().muted) } else { s })
                    .when(State::Hover, |s| s.bg(colors().muted))
                    .on(rx::Click, move |cx, _| cx[shown] = if cx[shown] == Some(here) { None } else { Some(here) })
                    .child(rx::icon(IconName::Image).size(Axes::BOTH, px(14.0)).text_color(colors().muted_foreground))
                    .child(rx::div().text_xs().font_mono().min_w_0().flex_1().child(rx::label(Text::data(step.name.clone()))));
                // What the engine did for it: the layout it cost.
                if a.work.layout > 0 {
                    row = row.child(rx::div().text_xs().flex_shrink_0().text_color(colors().muted_foreground).child(rx::label(Text::from(M::LaidOut(a.work.layout)))));
                }
                list = list.child(row);
                // The window as the action left it, its target outlined.
                list = list.child(rx::div().w_full().max_w(px(size.0)).overflow_hidden().rounded_md().border_1().border_color(Sides::ALL, colors().border)
                    .role(craft_ui::a11y::Role::Image).aria_label(Text::from(M::AfterStep(here as usize + 1)))
                    .style_with(move |cx, s| if cx[shown] == Some(here) { s.aspect_ratio(size.0 / size.1.max(1.0)) } else { s.hidden() })
                    .paint(move |_, canvas, bounds| {
                        let scale = bounds.width / size.0.max(1.0);
                        canvas.rect(bounds.x, bounds.y, bounds.width, bounds.height).fill(background);
                        canvas.scene(scene.clone(), bounds.x, bounds.y, scale);
                        if let Some(t) = target {
                            canvas.rect(bounds.x + t.x * scale, bounds.y + t.y * scale, t.width * scale, t.height * scale).stroke(rgb(0xec4899), 2.0);
                        }
                    }));
            }
            Kind::Check { found } => {
                let ok = step.status == Status::Passed;
                let mut line = rx::row().items_start().gap_2().px_2().py_0p5().text_xs()
                    .child(rx::div().w(px(14.0)).flex_shrink_0().font_semibold().text_color(if ok { rgb(0x15803d) } else { rgb(0xdc2626) })
                        .child(rx::label(Text::data(String::from(if ok { "✓" } else { "✗" })))))
                    .child(rx::div().font_mono().min_w_0().flex_1().text_color(colors().muted_foreground).child(rx::label(Text::data(step.name.clone()))));
                if let Some(found) = found {
                    line = line.child(rx::div().text_color(rgb(0xdc2626)).min_w_0().child(rx::label(Text::data(found.clone()))));
                }
                list = list.child(line);
            }
        }
    }
    list
}
