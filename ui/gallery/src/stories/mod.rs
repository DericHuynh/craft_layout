//! The component stories, as Storybook shows them: each component alone on
//! a stage, its arguments as live controls under it, and the code that
//! builds it as the controls set it. A story rebuilds its component when
//! an argument changes (`live`), so what the stage shows is exactly what
//! the code says.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::script::{Check as C, Script, Step as ScriptStep};

mod actions;
mod display;
mod inputs;
mod navigation;

/// A story: its id is also its link's in the explorer (`Story::Button`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Story { Button, Tabs, Switch, Checkbox, Slider, Rating, TextField, Tag, Progress, Alert, Avatar, Kbd, Stepper }

impl Names<kind::Id> for Story {}

/// The explorer's groups of stories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group { Actions, Inputs, Display, Navigation }

impl Group {
    pub const ALL: [Group; 4] = [Group::Actions, Group::Inputs, Group::Display, Group::Navigation];
    pub fn title(self) -> StoryMsg {
        match self { Group::Actions => StoryMsg::Actions, Group::Inputs => StoryMsg::Inputs, Group::Display => StoryMsg::Display, Group::Navigation => StoryMsg::Navigation }
    }
}

/// What the stories say.
#[messages]
pub enum StoryMsg {
    #[text("Actions")] Actions,
    #[text("Inputs")] Inputs,
    #[text("Display")] Display,
    #[text("Navigation")] Navigation,
    #[text("Components")] Components,
    #[text("Button")] Button,
    #[text("Tabs")] Tabs,
    #[text("Switch")] Switch,
    #[text("Checkbox")] Checkbox,
    #[text("Slider")] Slider,
    #[text("Rating")] Rating,
    #[text("Text field")] TextField,
    #[text("Tag")] Tag,
    #[text("Progress")] Progress,
    #[text("Alert")] Alert,
    #[text("Avatar")] Avatar,
    #[text("Keyboard key")] Kbd,
    #[text("Stepper")] Stepper,
    #[text("A press that does something: a label, an icon, a variant for how much it matters, a size, and a busy state.")] ButtonAbout,
    #[text("One of a few views: underlined, as pills, or as a segmented control.")] TabsAbout,
    #[text("An on and off setting that takes effect at once.")] SwitchAbout,
    #[text("A yes or no that is part of a form, or a mixed state for a group.")] CheckboxAbout,
    #[text("A number in a range, dragged or stepped with the arrow keys.")] SliderAbout,
    #[text("A score out of a number of stars, chosen with a press or the arrow keys.")] RatingAbout,
    #[text("Text typed in a line, with a placeholder while it is empty.")] TextFieldAbout,
    #[text("A short label for a status or a category.")] TagAbout,
    #[text("How much of a task is done.")] ProgressAbout,
    #[text("A message that asks for attention, in the tone of what it says.")] AlertAbout,
    #[text("A person, shown by their initials.")] AvatarAbout,
    #[text("Keys to press, as the platform writes them.")] KbdAbout,
    #[text("Where a person is in a sequence of steps.")] StepperAbout,
    #[text("Controls")] Controls,
    #[text("Code")] Code,
    #[text("Test")] Test,
    #[text("Run test")] RunTest,
    #[text("Each step acts on the canvas as a person would, then checks what it shows. The same script runs in the test suite.")] TestAbout,
    #[text("Passed")] Passed,
    #[text("Failed")] Failed,
    #[text("Canvas")] Canvas,
    #[text("Full width")] FullWidth,
    #[text("Phone")] Phone,
    #[text("label")] ArgLabel,
    #[text("variant")] ArgVariant,
    #[text("size")] ArgSize,
    #[text("icon")] ArgIcon,
    #[text("loading")] ArgLoading,
    #[text("style")] ArgStyle,
    #[text("checked")] ArgChecked,
    #[text("mixed")] ArgMixed,
    #[text("value")] ArgValue,
    #[text("step")] ArgStep,
    #[text("stars")] ArgStars,
    #[text("placeholder")] ArgPlaceholder,
    #[text("title")] ArgTitle,
    #[text("name")] ArgName,
    #[text("keys")] ArgKeys,
    #[text("vertical")] ArgVertical,
    #[text("Primary")] Primary,
    #[text("Secondary")] Secondary,
    #[text("Ghost")] Ghost,
    #[text("Danger")] Danger,
    #[text("Success")] Success,
    #[text("Info")] Info,
    #[text("Warning")] Warning,
    #[text("Error")] Error,
    #[text("Small")] Small,
    #[text("Medium")] Medium,
    #[text("Large")] Large,
    #[text("Underline")] Underline,
    #[text("Pill")] Pill,
    #[text("Segmented")] Segmented,
    #[text("Overview")] Overview,
    #[text("Activity")] Activity,
    #[text("Settings")] SettingsTab,
    #[text("Cart")] Cart,
    #[text("Shipping")] Shipping,
    #[text("Payment")] Payment,
    #[text("Done")] DoneStep,
    #[text("Wi-Fi")] Wifi,
    #[text("I agree to the terms")] Agree,
    #[text("{0} of {1}")] OutOf(u32, u32),
    #[text("{0}%")] Percent(u32),
    #[text("on")] On,
    #[text("off")] Off,
}

use StoryMsg as M;

impl Story {
    pub const ALL: [Story; 13] = [Story::Button, Story::Tabs, Story::Switch, Story::Checkbox, Story::Slider, Story::Rating, Story::TextField, Story::Tag, Story::Progress, Story::Alert, Story::Avatar, Story::Kbd, Story::Stepper];

    /// Everything about the story: where it is listed, what it shows, and
    /// its test.
    fn spec(self) -> &'static Spec {
        match self {
            Story::Button => &actions::BUTTON, Story::Tabs => &actions::TABS,
            Story::Switch => &inputs::SWITCH, Story::Checkbox => &inputs::CHECKBOX, Story::Slider => &inputs::SLIDER, Story::Rating => &inputs::RATING, Story::TextField => &inputs::TEXT_FIELD,
            Story::Tag => &display::TAG, Story::Progress => &display::PROGRESS, Story::Alert => &display::ALERT, Story::Avatar => &display::AVATAR, Story::Kbd => &display::KBD,
            Story::Stepper => &navigation::STEPPER,
        }
    }

    pub fn group(self) -> Group { self.spec().group }
    pub fn title(self) -> StoryMsg { self.spec().title.clone() }
    /// What the explorer's search matches.
    pub fn key(self) -> &'static str { self.spec().key }
    pub fn icon(self) -> IconName { self.spec().icon }
    fn about(self) -> StoryMsg { self.spec().about.clone() }
}

/// A story, as one of the files beside this one defines it.
struct Spec {
    group: Group,
    title: StoryMsg,
    /// What the explorer's search matches.
    key: &'static str,
    icon: IconName,
    about: StoryMsg,
    /// The canvas, its controls and its code.
    parts: for<'b> fn(&mut rx::Ui<'b>) -> Parts<'b>,
    /// The steps of its test.
    script: fn() -> Vec<ScriptStep>,
}

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ids { Stage, Panel, Width, CodeBlock, Subject, Arg(u8), Run, Steps }

impl Names<kind::Id> for Ids {}

/// A story's parts: the component, its controls (each named by its
/// argument), and the code that builds it now.
struct Parts<'b> {
    canvas: rx::View<'b>,
    controls: Vec<(StoryMsg, rx::View<'b>)>,
    code: rx::Derived<'b, String>,
}

/// The component built by `build` from the arguments `args` reads, built
/// again whenever they change.
fn live<'b, A: Ord + Clone + 'static>(args: impl Fn(&rx::Ctx<'b>) -> A + 'b, build: impl for<'a, 'c> Fn(&'a mut rx::Sub<'c, 'b>, A) -> rx::View<'c> + 'b) -> rx::View<'b> {
    rx::for_each(move |cx| [args(cx)]).key(|a: &A| a.clone()).row(move |rx::Row { cx, item, .. }| {
        let a = cx.untracked(item).clone();
        build(cx, a)
    })
}

/// A choice among `options`, as pills.
fn choice<'b>(value: rx::Input<'b, u8>, options: &[StoryMsg]) -> rx::View<'b> {
    let mut tabs = rx::components::TabBar::new(value).pill();
    for (i, option) in options.iter().enumerate() { tabs = tabs.tab(i as u8, option.clone()); }
    tabs.into()
}

fn text_arg<'b>(value: rx::Input<'b, String>, name: StoryMsg) -> rx::View<'b> {
    rx::components::TextInput::new(value).label(name).id(Ids::Arg(0)).into()
}

fn bool_arg<'b>(value: rx::Input<'b, bool>, name: StoryMsg) -> rx::View<'b> {
    rx::components::Switch::new(value).accessibility_label(name).into()
}

fn quoted(s: &str) -> String { format!("{s:?}") }


/// A story's page: where it is, its title and what it is for, the stage
/// with the component, and the panel of its controls and code.
pub fn view<'b>(cx: &mut rx::Ui<'b>, story: Story, narrow: rx::Derived<'b, bool>, themes: crate::themes::Themes<'b>, runs: rx::Input<'b, u32>) -> rx::View<'b> {
    use rx::components::TabBar;
    let Parts { canvas, controls, code } = (story.spec().parts)(cx);
    // The stage's width: the page's, or a phone's.
    let width = cx.input(0u8);
    let panel = cx.input(0u8);
    let stage = rx::div().id(Ids::Stage)
        .rounded_2xl().border_1().border_color(Sides::ALL, colors().border).overflow_hidden().shadow_sm()
        .bg(colors().background)
        .child(rx::row().items_center().justify_between().gap_2().px_4().py_2().border_b_1().border_color(Sides::ALL, colors().border).bg(colors().muted)
            .child(rx::row().items_center().gap_2().text_xs().font_semibold().text_color(colors().muted_foreground)
                .child(rx::div().size_2p5().rounded_full().bg(rgb(0xf87171)))
                .child(rx::div().size_2p5().rounded_full().bg(rgb(0xfbbf24)))
                .child(rx::div().size_2p5().rounded_full().bg(rgb(0x34d399)))
                .child(rx::div().pl_2().child(rx::label(M::Canvas))))
            .child(rx::div().style_with(move |cx, s| if cx[narrow] { s.hidden() } else { s })
                .child(TabBar::new(width).id(Ids::Width).segmented().icon_tab(0u8, IconName::Maximize, M::FullWidth).icon_tab(1, IconName::Minimize, M::Phone))))
        // The canvas is in the components' theme; the rest, the storybook's.
        .child(themes.components(move |_| rx::row().justify_center().px_6().py_12().min_h(px(240.0))
            .bg(colors().muted)
            .child(rx::row().w_full().items_center().justify_center().p_6().rounded_xl().bg(colors().background).text_color(colors().foreground).shadow_md()
                .style_with(move |cx, s| if cx[width] == 1 && !cx[narrow] { s.max_w(px(375.0)) } else { s })
                .child(canvas))));
    let mut rows = rx::div();
    for (i, (name, control)) in controls.into_iter().enumerate() {
        rows = rows.child(rx::row().items_center().gap_4().flex_wrap().py_3().px_4()
            .style_with(move |_, s| if i > 0 { s.border_t_1().border_color(Sides::ALL, colors().border) } else { s })
            .child(rx::div().w(px(110.0)).text_sm().font_mono().text_color(colors().muted_foreground).child(rx::label(name)).flex_shrink_0())
            .child(rx::div().min_w(px(180.0)).child(control).flex_1()));
    }
    let code_block = env::provide(env::Theme, Theme::dark().into(), move |_| rx::div().id(Ids::CodeBlock).p_4().bg(rgb(0x0f172a)).text_color(rgb(0xe2e8f0)).font_mono().text_sm()
        .child(rx::text(move |cx| Text::data(cx[code].clone()))));
    let addons = rx::div().id(Ids::Panel).rounded_2xl().border_1().border_color(Sides::ALL, colors().border).overflow_hidden().bg(colors().background).shadow_sm()
        .child(rx::div().px_2().pt_1().border_b_1().border_color(Sides::ALL, colors().border)
            .child(TabBar::new(panel).tab(0u8, M::Controls).tab(1, M::Code)))
        .child(rx::div().style_with(move |cx, s| if cx[panel] == 0 { s } else { s.hidden() }).child(rows))
        .child(rx::div().style_with(move |cx, s| if cx[panel] == 1 { s } else { s.hidden() }).child(code_block));
    let test = rx::div().rounded_2xl().border_1().border_color(Sides::ALL, colors().border).overflow_hidden().bg(colors().background).shadow_sm()
        .child(rx::div().px_4().py_3().border_b_1().border_color(Sides::ALL, colors().border).text_sm().font_semibold().child(rx::label(M::Test)))
        .child(test_panel(story, runs));
    rx::div().gap_5()
        .child(rx::div().gap_2()
            .child(rx::row().items_center().gap_1p5().text_xs().font_semibold().tracking_wide().text_color(colors().muted_foreground)
                .child(rx::label(M::Components))
                .child(rx::icon(IconName::ChevronRight).size(Axes::BOTH, px(12.0)))
                .child(rx::label(story.group().title())))
            .child(rx::row().items_center().gap_3()
                .child(rx::row().size_10().rounded_xl().items_center().justify_center().bg(linear_gradient(135.0, rgb(0x6366f1), rgb(0xec4899))).shadow_md()
                    .child(rx::icon(story.icon()).size(Axes::BOTH, px(20.0)).text_color(rgb(0xffffff))))
                .child(rx::div().text_3xl().font_extrabold().tracking_tight().child(rx::label(story.title()))))
            .child(rx::div().text_base().text_color(colors().muted_foreground).child(rx::label(story.about()))))
        .child(stage)
        .child(addons)
        .child(test)
        .into()
}

/// A story's test: each step, done to the canvas and checked. The suite
/// runs it (`tests/stories.rs`), and the Test tab plays it live, the
/// window following each step (`craft_ui::script::follow`).
pub fn script(story: Story) -> Script {
    Script::new(story.key(), (story.spec().script)())
}

/// A step that acts on the canvas: an input in the harness's text form,
/// and what it does in words.
fn s(input: &'static str, say: &'static str) -> ScriptStep { ScriptStep::new(input, say) }

/// A step that only looks.
fn see(say: &'static str) -> ScriptStep { ScriptStep::see(say) }

/// The test card: what the test does, a button to play it live, and each
/// step with how it went.
fn test_panel<'b>(story: Story, runs: rx::Input<'b, u32>) -> rx::View<'b> {
    use rx::components::Button;
    use craft_ui::script::{self, Outcome, Playing};
    let script = script(story);
    let name = script.name;
    let mut list = rx::div().id(Ids::Steps).gap_1();
    for (i, step) in script.steps.iter().enumerate() {
        let say = step.say;
        // This step's outcome, while this story's script plays.
        let outcome = move |cx: &rx::Ctx<'b>| env::get(cx, Playing).filter(|p| p.name == name).map(|p| p.steps[i].1.clone()).unwrap_or(Outcome::Waiting);
        list = list.child(rx::row().items_center().gap_3().px_2().py_1p5().rounded_md()
            .style_with(move |cx, s| match outcome(cx) { Outcome::Running => s.bg(colors().accent), _ => s })
            .child(rx::div().size_5().rounded_full().items_center().justify_center().text_xs().font_semibold().flex_shrink_0()
                .style_with(move |cx, s| match outcome(cx) {
                    Outcome::Passed => s.bg(rgb(0x22c55e)).text_color(rgb(0xffffff)),
                    Outcome::Failed(_) => s.bg(rgb(0xef4444)).text_color(rgb(0xffffff)),
                    Outcome::Running => s.bg(colors().primary).text_color(colors().primary_foreground),
                    Outcome::Waiting => s.bg(colors().muted).text_color(colors().muted_foreground),
                })
                .child(rx::text(move |cx| Text::data(match outcome(cx) { Outcome::Passed => "✓".into(), Outcome::Failed(_) => "✗".into(), _ => format!("{}", i + 1) }))))
            .child(rx::div().gap_0p5().min_w_0().flex_1()
                .child(rx::div().text_sm().child(rx::label(Text::data(say))))
                .child(rx::div().text_xs().text_color(rgb(0xef4444)).child(rx::text(move |cx| match outcome(cx) { Outcome::Failed(why) => Text::data(why), _ => Text::default() })))));
    }
    rx::div().p_4().gap_4()
        .child(rx::row().items_center().justify_between().gap_4().flex_wrap()
            .child(rx::div().text_sm().text_color(colors().muted_foreground).max_w(px(560.0)).child(rx::label(M::TestAbout)))
            .child(rx::row().items_center().gap_3()
                .child(rx::div().text_sm().font_semibold().child(rx::text(move |cx| match env::get(cx, Playing).filter(|p| p.name == name) {
                    Some(p) if p.passed() => Text::from(M::Passed),
                    Some(p) if p.done => Text::from(M::Failed),
                    _ => Text::default(),
                })))
                .child(Button::new(M::RunTest).primary().icon(IconName::Play).id(Ids::Run).on_click(move |cx| {
                    // Afresh, as the suite opens it; then each step.
                    cx[runs] += 1;
                    script::play(script.clone());
                }))))
        .child(list)
        .into()
}
