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
use crate::round;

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

    pub fn group(self) -> Group {
        match self {
            Story::Button | Story::Tabs => Group::Actions,
            Story::Switch | Story::Checkbox | Story::Slider | Story::Rating | Story::TextField => Group::Inputs,
            Story::Tag | Story::Progress | Story::Alert | Story::Avatar | Story::Kbd => Group::Display,
            Story::Stepper => Group::Navigation,
        }
    }

    pub fn title(self) -> StoryMsg {
        match self {
            Story::Button => M::Button, Story::Tabs => M::Tabs, Story::Switch => M::Switch, Story::Checkbox => M::Checkbox,
            Story::Slider => M::Slider, Story::Rating => M::Rating, Story::TextField => M::TextField, Story::Tag => M::Tag,
            Story::Progress => M::Progress, Story::Alert => M::Alert, Story::Avatar => M::Avatar, Story::Kbd => M::Kbd, Story::Stepper => M::Stepper,
        }
    }

    /// What the explorer's search matches.
    pub fn key(self) -> &'static str {
        match self {
            Story::Button => "button", Story::Tabs => "tabs", Story::Switch => "switch", Story::Checkbox => "checkbox", Story::Slider => "slider",
            Story::Rating => "rating", Story::TextField => "text field", Story::Tag => "tag", Story::Progress => "progress", Story::Alert => "alert",
            Story::Avatar => "avatar", Story::Kbd => "keyboard key kbd", Story::Stepper => "stepper",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Story::Button => IconName::Square, Story::Tabs => IconName::Folder, Story::Switch => IconName::Settings,
            Story::Checkbox => IconName::CircleCheck, Story::Slider => IconName::Filter, Story::Rating => IconName::Star,
            Story::TextField => IconName::Pencil, Story::Tag => IconName::Info, Story::Progress => IconName::Loader,
            Story::Alert => IconName::TriangleAlert, Story::Avatar => IconName::User, Story::Kbd => IconName::Keyboard, Story::Stepper => IconName::ChevronsRight,
        }
    }

    fn about(self) -> StoryMsg {
        match self {
            Story::Button => M::ButtonAbout, Story::Tabs => M::TabsAbout, Story::Switch => M::SwitchAbout, Story::Checkbox => M::CheckboxAbout,
            Story::Slider => M::SliderAbout, Story::Rating => M::RatingAbout, Story::TextField => M::TextFieldAbout, Story::Tag => M::TagAbout,
            Story::Progress => M::ProgressAbout, Story::Alert => M::AlertAbout, Story::Avatar => M::AvatarAbout, Story::Kbd => M::KbdAbout, Story::Stepper => M::StepperAbout,
        }
    }
}

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ids { Stage, Panel, Width, CodeBlock }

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
    rx::components::TextInput::new(value).label(name).into()
}

fn bool_arg<'b>(value: rx::Input<'b, bool>, name: StoryMsg) -> rx::View<'b> {
    rx::components::Switch::new(value).accessibility_label(name).into()
}

fn quoted(s: &str) -> String { format!("{s:?}") }

fn parts<'b>(cx: &mut rx::Ui<'b>, story: Story) -> Parts<'b> {
    use rx::components::*;
    match story {
        Story::Button => {
            let label = cx.input(String::from("Save changes"));
            let variant = cx.input(0u8);
            let size = cx.input(1u8);
            let icon = cx.input(true);
            let loading = cx.input(false);
            let args = move |cx: &rx::Ctx<'b>| (cx[label].clone(), cx[variant], cx[size], cx[icon], cx[loading]);
            let canvas = live(args, |_, (label, variant, size, icon, loading)| {
                let mut b = Button::new(Text::data(label)).with_size([Size::Small, Size::Medium, Size::Large][size as usize]);
                b = match variant { 0 => b.primary(), 2 => b.ghost(), 3 => b.danger(), _ => b };
                if icon { b = b.icon(IconName::Check); }
                if loading { b = b.loading(|_| true); }
                b.into()
            });
            let code = cx.derive(move |cx| {
                let (label, variant, size, icon, loading) = args(cx);
                let mut s = format!("Button::new({})", quoted(&label));
                s += [".primary()", "", ".ghost()", ".danger()"][variant as usize];
                if size != 1 { s += [".with_size(Size::Small)", "", ".with_size(Size::Large)"][size as usize]; }
                if icon { s += "\n    .icon(IconName::Check)"; }
                if loading { s += "\n    .loading(|cx| cx[saving])"; }
                s + "\n    .on_click(move |cx| save(cx))"
            });
            Parts { canvas, code, controls: alloc::vec![
                (M::ArgLabel, text_arg(label, M::ArgLabel)),
                (M::ArgVariant, choice(variant, &[M::Primary, M::Secondary, M::Ghost, M::Danger])),
                (M::ArgSize, choice(size, &[M::Small, M::Medium, M::Large])),
                (M::ArgIcon, bool_arg(icon, M::ArgIcon)),
                (M::ArgLoading, bool_arg(loading, M::ArgLoading)),
            ] }
        }
        Story::Tabs => {
            let style = cx.input(0u8);
            let tab = cx.input(0u8);
            let canvas = live(move |cx| cx[style], move |_, style| {
                let t = TabBar::new(tab).tab(0u8, M::Overview).tab(1, M::Activity).tab(2, M::SettingsTab);
                match style { 1 => t.pill(), 2 => t.segmented(), _ => t }.into()
            });
            let code = cx.derive(move |cx| format!("TabBar::new(tab){}\n    .tab(0, \"Overview\")\n    .tab(1, \"Activity\")\n    .tab(2, \"Settings\")", ["", ".pill()", ".segmented()"][cx[style] as usize]));
            Parts { canvas, code, controls: alloc::vec![(M::ArgStyle, choice(style, &[M::Underline, M::Pill, M::Segmented]))] }
        }
        Story::Switch => {
            let on = cx.input(true);
            let canvas = rx::row().items_center().gap_3().child(Switch::new(on).accessibility_label(M::Wifi)).child(rx::div().text_sm().font_medium().child(rx::label(M::Wifi))).into();
            let code = cx.derive(move |cx| format!("let on = cx.input({});\nSwitch::new(on).accessibility_label(\"Wi-Fi\")", cx[on]));
            Parts { canvas, code, controls: alloc::vec![(M::ArgChecked, bool_arg(on, M::ArgChecked))] }
        }
        Story::Checkbox => {
            let checked = cx.input(false);
            let mixed = cx.input(false);
            let canvas = live(move |cx| cx[mixed], move |_, mixed| {
                let c = Checkbox::new(checked).label(M::Agree);
                if mixed { c.indeterminate(|_| true).into() } else { c.into() }
            });
            let code = cx.derive(move |cx| format!("let checked = cx.input({});\nCheckbox::new(checked).label(\"I agree to the terms\"){}", cx[checked], if cx[mixed] { "\n    .indeterminate(|cx| some_but_not_all(cx))" } else { "" }));
            Parts { canvas, code, controls: alloc::vec![(M::ArgChecked, bool_arg(checked, M::ArgChecked)), (M::ArgMixed, bool_arg(mixed, M::ArgMixed))] }
        }
        Story::Slider => {
            let value = cx.input(40.0f32);
            let step = cx.input(0u8);
            let canvas = rx::div().w_full().max_w(px(360.0)).gap_3()
                .child(live(move |cx| cx[step], move |_, step| Slider::new(value).range(0.0, 100.0).step([1.0, 10.0, 25.0][step as usize]).into()))
                .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::OutOf(round(cx[value]) as u32, 100))))
                .into();
            let code = cx.derive(move |cx| format!("let value = cx.input({:.0}.0);\nSlider::new(value).range(0.0, 100.0).step({}.0)", cx[value], [1, 10, 25][cx[step] as usize]));
            Parts { canvas, code, controls: alloc::vec![
                (M::ArgValue, Slider::new(value).range(0.0, 100.0).into()),
                (M::ArgStep, choice(step, &[StoryMsg::Percent(1), StoryMsg::Percent(10), StoryMsg::Percent(25)])),
            ] }
        }
        Story::Rating => {
            let value = cx.input(3usize);
            let stars = cx.input(5.0f32);
            let canvas = live(move |cx| round(cx[stars]) as u32, move |_, max| rx::div().gap_2().items_center()
                .child(Rating::new(value).max(max as usize).color(rgb(0xf59e0b)))
                .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::OutOf(cx[value] as u32, max))))
                .into());
            let code = cx.derive(move |cx| format!("let value = cx.input({});\nRating::new(value).max({}).color(rgb(0xf59e0b))", cx[value], round(cx[stars]) as u32));
            Parts { canvas, code, controls: alloc::vec![(M::ArgStars, Slider::new(stars).range(3.0, 10.0).step(1.0).into())] }
        }
        Story::TextField => {
            let value = cx.input(String::new());
            let placeholder = cx.input(String::from("you@example.com"));
            let canvas = rx::div().w_full().max_w(px(360.0)).child(live(move |cx| cx[placeholder].clone(), move |_, p| TextInput::new(value).placeholder(Text::data(p)).label(M::TextField).into())).into();
            let code = cx.derive(move |cx| format!("let email = cx.input(String::new());\nTextInput::new(email).placeholder({})", quoted(&cx[placeholder])));
            Parts { canvas, code, controls: alloc::vec![(M::ArgPlaceholder, text_arg(placeholder, M::ArgPlaceholder))] }
        }
        Story::Tag => {
            let label = cx.input(String::from("Beta"));
            let variant = cx.input(1u8);
            let args = move |cx: &rx::Ctx<'b>| (cx[label].clone(), cx[variant]);
            let canvas = live(args, |_, (label, variant)| {
                let t = Tag::new(Text::data(label));
                match variant { 0 => t.primary(), 1 => t.info(), 2 => t.success(), 3 => t.warning(), _ => t.danger() }.into()
            });
            let code = cx.derive(move |cx| { let (label, variant) = args(cx); format!("Tag::new({}){}", quoted(&label), [".primary()", ".info()", ".success()", ".warning()", ".danger()"][variant as usize]) });
            Parts { canvas, code, controls: alloc::vec![
                (M::ArgLabel, text_arg(label, M::ArgLabel)),
                (M::ArgVariant, choice(variant, &[M::Primary, M::Info, M::Success, M::Warning, M::Danger])),
            ] }
        }
        Story::Progress => {
            let value = cx.input(64.0f32);
            let canvas = rx::div().w_full().max_w(px(360.0)).gap_2()
                .child(rx::row().justify_between().text_sm().child(rx::label(M::Progress)).child(rx::div().font_semibold().child(rx::text(move |cx| M::Percent(round(cx[value]) as u32)))))
                .child(Progress::new(move |cx| Some(cx[value])))
                .into();
            let code = cx.derive(move |cx| format!("Progress::new(move |cx| cx[done]) // {:.0}", cx[value]));
            Parts { canvas, code, controls: alloc::vec![(M::ArgValue, Slider::new(value).range(0.0, 100.0).into())] }
        }
        Story::Alert => {
            let variant = cx.input(0u8);
            let title = cx.input(String::from("Heads up"));
            let args = move |cx: &rx::Ctx<'b>| (cx[variant], cx[title].clone());
            let canvas = rx::div().w_full().max_w(px(480.0)).child(live(args, |_, (variant, title)| {
                let v = [AlertVariant::Info, AlertVariant::Success, AlertVariant::Warning, AlertVariant::Error][variant as usize];
                Alert::new(v, M::AlertAbout).title(Text::data(title)).into()
            })).into();
            let code = cx.derive(move |cx| { let (variant, title) = args(cx); format!("Alert::new(AlertVariant::{}, message)\n    .title({})", ["Info", "Success", "Warning", "Error"][variant as usize], quoted(&title)) });
            Parts { canvas, code, controls: alloc::vec![
                (M::ArgVariant, choice(variant, &[M::Info, M::Success, M::Warning, M::Error])),
                (M::ArgTitle, text_arg(title, M::ArgTitle)),
            ] }
        }
        Story::Avatar => {
            let name = cx.input(String::from("Ada Lovelace"));
            let size = cx.input(2u8);
            let args = move |cx: &rx::Ctx<'b>| (cx[name].clone(), cx[size]);
            let canvas = live(args, |_, (name, size)| Avatar::new().name(Text::data(name)).with_size([Size::Small, Size::Medium, Size::Large][size as usize]).into());
            let code = cx.derive(move |cx| { let (name, size) = args(cx); format!("Avatar::new().name({}).with_size(Size::{})", quoted(&name), ["Small", "Medium", "Large"][size as usize]) });
            Parts { canvas, code, controls: alloc::vec![(M::ArgName, text_arg(name, M::ArgName)), (M::ArgSize, choice(size, &[M::Small, M::Medium, M::Large]))] }
        }
        Story::Kbd => {
            let keys = cx.input(String::from("mod-shift-p"));
            let canvas = live(move |cx| cx[keys].clone(), |_, keys| {
                let symbols = craft_ui::keymap::Shortcut::parse(&keys).map(|s| s.symbols()).unwrap_or(keys.clone());
                Kbd::new(Text::data(symbols)).into()
            });
            let code = cx.derive(move |cx| format!("Kbd::new(shortcut!({}).symbols())", quoted(&cx[keys])));
            Parts { canvas, code, controls: alloc::vec![(M::ArgKeys, text_arg(keys, M::ArgKeys))] }
        }
        Story::Stepper => {
            let current = cx.input(1usize);
            let vertical = cx.input(false);
            let canvas = rx::div().w_full().max_w(px(560.0)).child(live(move |cx| cx[vertical], move |_, vertical| {
                let s = Stepper::new(current).steps([Step::new(M::Cart), Step::new(M::Shipping), Step::new(M::Payment), Step::new(M::DoneStep)]);
                if vertical { s.vertical().into() } else { s.into() }
            })).into();
            let step = cx.input(1.0f32);
            cx.effect(move |cx| round(cx[step]) as usize, move |cx, s| cx[current] = s);
            let code = cx.derive(move |cx| format!("let current = cx.input({});\nStepper::new(current){}\n    .steps([Step::new(\"Cart\"), Step::new(\"Shipping\"),\n            Step::new(\"Payment\"), Step::new(\"Done\")])", cx[current], if cx[vertical] { ".vertical()" } else { "" }));
            Parts { canvas, code, controls: alloc::vec![(M::ArgStep, Slider::new(step).range(0.0, 3.0).step(1.0).into()), (M::ArgVertical, bool_arg(vertical, M::ArgVertical))] }
        }
    }
}

/// A story's page: where it is, its title and what it is for, the stage
/// with the component, and the panel of its controls and code.
pub fn view<'b>(cx: &mut rx::Ui<'b>, story: Story, narrow: rx::Derived<'b, bool>, themes: crate::themes::Themes<'b>) -> rx::View<'b> {
    use rx::components::TabBar;
    let Parts { canvas, controls, code } = parts(cx, story);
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
        .into()
}
