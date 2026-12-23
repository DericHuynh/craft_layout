//! The inputs stories.

use crate::icons::GalleryIcon;
use alloc::format;
use alloc::string::String;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::IconName;
use crate::round;
use super::{Spec, Group, Parts, ArgControl, Ids, Arg, M, choice, text_arg, bool_arg, quoted};


pub(super) const SWITCH: Spec = Spec {
    group: Group::Inputs, title: M::Switch, name: "Switch", key: "switch", icon: GalleryIcon::Switch, about: M::SwitchAbout,
    parts: switch,
};

fn switch<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let on = cx.input(true);
    let states = States::new(cx);
    let canvas = rx::row().items_start().gap_3()
        .child(dynamic(move |cx| states.get(cx), move |_, st| states.apply(Switch::new(on).accessibility_label(M::Wifi).id(Ids::Subject), st, M::WifiHint).into()))
        .child(rx::div().text_sm().font_medium().child(rx::label(M::Wifi)));
    let canvas = super::in_form(cx, canvas);
    let code = cx.derive(move |cx| format!("let on = cx.input({});\nSwitch::new(on).accessibility_label(\"Wi-Fi\"){}", cx[on], states.code(cx, "Uses more battery.")));
    Parts { canvas, code, controls: { let mut c = alloc::vec![bool_arg(on, Arg::Checked)]; c.extend(states.controls()); c } }
}

/// A choice control's read-only, required, invalid and described states,
/// as story controls.
#[derive(Clone, Copy)]
struct States<'b> { read_only: rx::Input<'b, bool>, required: rx::Input<'b, bool>, invalid: rx::Input<'b, bool>, described: rx::Input<'b, bool> }

impl<'b> States<'b> {
    fn new(cx: &mut rx::Ui<'b>) -> Self { States { read_only: cx.input(false), required: cx.input(false), invalid: cx.input(false), described: cx.input(false) } }
    fn get(self, cx: &rx::Ctx<'b>) -> (bool, bool, bool) { (cx[self.read_only], cx[self.required], cx[self.described]) }
    fn controls(self) -> alloc::vec::Vec<ArgControl<'b>> {
        alloc::vec![bool_arg(self.read_only, Arg::ReadOnly), bool_arg(self.required, Arg::Required), bool_arg(self.invalid, Arg::Invalid), bool_arg(self.described, Arg::Description)]
    }
    fn code(self, cx: &rx::Ctx<'b>, hint: &str) -> String {
        let mut out = String::new();
        if cx[self.read_only] { out.push_str("\n    .read_only(|_| true)"); }
        if cx[self.required] { out.push_str("\n    .required()"); }
        if cx[self.invalid] { out.push_str("\n    .invalid(|_| true)"); }
        if cx[self.described] { out.push_str(&format!("\n    .description(\"{hint}\")")); }
        out
    }
}

trait Choosing<'b>: Sized {
    fn read_only(self, f: impl Fn(&rx::Ctx<'b>) -> bool + 'b) -> Self;
    fn required(self) -> Self;
    fn invalid(self, f: impl Fn(&rx::Ctx<'b>) -> bool + 'b) -> Self;
    fn described(self, m: M) -> Self;
}
impl<'b> Choosing<'b> for Switch<'b> {
    fn read_only(self, f: impl Fn(&rx::Ctx<'b>) -> bool + 'b) -> Self { Switch::read_only(self, f) }
    fn required(self) -> Self { Switch::required(self) }
    fn invalid(self, f: impl Fn(&rx::Ctx<'b>) -> bool + 'b) -> Self { Switch::invalid(self, f) }
    fn described(self, m: M) -> Self { craft_ui::rx::components::Described::description(self, m) }
}
impl<'b> Choosing<'b> for Checkbox<'b> {
    fn read_only(self, f: impl Fn(&rx::Ctx<'b>) -> bool + 'b) -> Self { Checkbox::read_only(self, f) }
    fn required(self) -> Self { Checkbox::required(self) }
    fn invalid(self, f: impl Fn(&rx::Ctx<'b>) -> bool + 'b) -> Self { Checkbox::invalid(self, f) }
    fn described(self, m: M) -> Self { craft_ui::rx::components::Described::description(self, m) }
}
impl<'b> Choosing<'b> for RadioGroup<'b, u8> {
    fn read_only(self, f: impl Fn(&rx::Ctx<'b>) -> bool + 'b) -> Self { RadioGroup::read_only(self, f) }
    fn required(self) -> Self { RadioGroup::required(self) }
    fn invalid(self, f: impl Fn(&rx::Ctx<'b>) -> bool + 'b) -> Self { RadioGroup::invalid(self, f) }
    fn described(self, m: M) -> Self { craft_ui::rx::components::Described::description(self, m) }
}

impl<'b> States<'b> {
    fn apply<'c, C: Choosing<'c>>(self, c: C, (read_only, required, described): (bool, bool, bool), hint: M) -> C where 'b: 'c {
        let (fixed, wrong) = (self.read_only, self.invalid);
        let c = if read_only { c.read_only(move |cx| cx[fixed]) } else { c };
        let c = if required { c.required() } else { c };
        let c = c.invalid(move |cx| cx[wrong]);
        if described { c.described(hint) } else { c }
    }
}

pub(super) const CHECKBOX: Spec = Spec {
    group: Group::Inputs, title: M::Checkbox, name: "Checkbox", key: "checkbox", icon: GalleryIcon::Checkbox, about: M::CheckboxAbout,
    parts: checkbox,
};

fn checkbox<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let checked = cx.input(false);
    let mixed = cx.input(false);
    let states = States::new(cx);
    let canvas = dynamic(move |cx| (cx[mixed], states.get(cx)), move |_, (mixed, st)| {
        let c = states.apply(Checkbox::new(checked).label(M::Agree).id(Ids::Subject), st, M::AgreeHint);
        if mixed { c.indeterminate(|_| true).into() } else { c.into() }
    });
    let canvas = super::in_form(cx, canvas);
    let code = cx.derive(move |cx| format!("let checked = cx.input({});\nCheckbox::new(checked).label(\"I agree to the terms\"){}{}", cx[checked], if cx[mixed] { "\n    .indeterminate(|cx| some_but_not_all(cx))" } else { "" }, states.code(cx, "You can read them any time.")));
    Parts { canvas, code, controls: { let mut c = alloc::vec![bool_arg(checked, Arg::Checked).when(move |cx| !cx[mixed]), bool_arg(mixed, Arg::Mixed)]; c.extend(states.controls()); c } }
}

pub(super) const SLIDER: Spec = Spec {
    group: Group::Inputs, title: M::Slider, name: "Slider", key: "slider", icon: GalleryIcon::Slider, about: M::SliderAbout,
    parts: slider,
};

#[messages]
pub enum SliderSample {
    #[text("Volume and ranges")] Default,
    #[text("Visible thumb label")] Visible,
    #[text("Explicit thumb labels")] Explicit,
    #[text("Formatted currency")] Currency,
    #[text("Editable value")] Editable,
    #[text("Slider form")] Form,
    #[text("Editable percentage")] Percentage,
    #[text("Editable range")] EditableRange,
    #[text("Opacity")] Opacity,
    #[text("Committed {0} times")] Committed(u64),
    #[text("Last commit: {0}%")] LastCommit(u32),
    #[text("Minimum")] Minimum,
    #[text("Maximum")] Maximum,
    #[text("Price")] Price,
    #[text("Example")] Example,
    #[text("Disable slider")] DisableSlider,
    #[text("Disable thumb")] DisableThumb,
    #[text("Reset volume")] ResetVolume,
    #[text("volume={0}")] SubmittedVolume(u64),
    #[text("Set price to 100")] SetPrice,
    #[text("Set price above the range")] SetAbove,
    #[text("Set price below the range")] SetBelow,
}

fn slider<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let value = cx.input(40.0f32);
    let step = cx.input(0u8);
    let shown = cx.input(false);
    let vertical = cx.input(false);
    let labelled = cx.input(false);
    let thumbs = cx.input(0u8);
    let sample = cx.input(0u8);
    let single = cx.input([50.0]);
    let paired = cx.input([50.0, 70.0]);
    let price = cx.input(50.0);
    let editing_volume = cx.input(25.0);
    let independent = cx.input(5.0);
    let disable_slider = cx.input(false);
    let disable_thumb = cx.input(false);
    let form_volume = cx.input(25.0);
    let form_disabled = cx.input(false);
    let submitted = cx.input(None::<u64>);
    let opacity = cx.input(0.3f32);
    let committed = cx.input(0u64);
    let last_commit = cx.input(0.3f32);
    let edit_range = cx.input([20.0, 60.0]);
    let range_disabled = cx.input(false);
    let pair = cx.input([25.0, 75.0]);
    let triple = cx.input([25.0, 50.0, 75.0]);
    let canvas = rx::div().w_full().max_w(px(360.0)).gap_3()
        .child(dynamic(move |cx| (cx[step], cx[shown], cx[vertical], cx[labelled], cx[thumbs], cx[sample]), move |cx, (step, shown, vertical, labelled, thumbs, sample)| {
            let step = [1.0, 10.0, 25.0][step as usize];
            let orientation = if vertical { craft_ui::a11y::Orientation::Vertical } else { craft_ui::a11y::Orientation::Horizontal };
            if sample == 1 {
                return RangeSlider::new(single, [SliderSample::Minimum]).range(10.0, 200.0).step(2.0)
                    .label(M::Volume).label_thumbs_by_group().visible_thumb_labels().id(Ids::Subject).into();
            }
            if sample == 2 {
                return RangeSlider::new(paired, [SliderSample::Minimum, SliderSample::Maximum]).range(10.0, 200.0).step(2.0)
                    .label(M::Volume).label_thumbs_by_group().id(Ids::Subject).into();
            }
            if sample == 3 {
                return rx::column().gap_2()
                    .child(Slider::new(price).range(10.0, 200.0).step(10.0).label(SliderSample::Price).id(Ids::Subject)
                        .format_value(|value| Text::data(format!("${value:.2}"))).show_value())
                    .child(Button::new(SliderSample::SetPrice).outline().on_click(move |cx| cx[price] = 100.0))
                    .child(Button::new(SliderSample::SetAbove).outline().on_click(move |cx| cx[price] = 500.0))
                    .child(Button::new(SliderSample::SetBelow).outline().on_click(move |cx| cx[price] = 7.0))
                    .into();
            }
            if sample == 4 {
                let label = cx.node_ref();
                return rx::column().gap_2()
                    .child(rx::div().role(Role::Text).node_ref(label).child(rx::label(M::Volume)))
                    .child(Slider::new(editing_volume).labelled_by_ref(label).value_input().id(Ids::Subject)
                        .disabled(move |cx| cx[disable_slider]).thumb_disabled(move |cx| cx[disable_thumb]))
                    .child(NumberInput::new(independent).label(SliderSample::Example).fraction_digits(0).id(Ids::Beside))
                    .child(rx::row().gap_2().flex_wrap()
                        .child(Button::new(SliderSample::DisableSlider).outline().selected(move |cx| cx[disable_slider])
                            .on_click(move |cx| cx[disable_slider] = !cx[disable_slider]))
                        .child(Button::new(SliderSample::DisableThumb).outline().selected(move |cx| cx[disable_thumb])
                            .on_click(move |cx| cx[disable_thumb] = !cx[disable_thumb])))
                    .into();
            }
            if sample == 5 {
                return rx::column().gap_2().child(Form::new()
                    .child(Slider::new(form_volume).accessibility_label(M::Volume).value_input().id(Ids::Subject)
                        .disabled(move |cx| cx[form_disabled]))
                    .child(rx::row().gap_2()
                        .child(Button::new(M::SubmitForm).submit())
                        .child(Button::new(SliderSample::ResetVolume).outline().on_click(move |cx| cx[form_volume] = 25.0)))
                    .on_submit(move |cx| cx[submitted] = Some(cx[form_volume] as u64)))
                    .child(rx::div().id(Ids::Value).child(rx::text(move |cx| {
                        cx[submitted].map(|value| Text::from(SliderSample::SubmittedVolume(value))).unwrap_or_default()
                    })))
                    .child(Button::new(SliderSample::DisableSlider).outline().selected(move |cx| cx[form_disabled])
                        .on_click(move |cx| cx[form_disabled] = !cx[form_disabled]))
                    .into();
            }
            if sample == 6 {
                return rx::column().gap_2()
                    .child(Slider::new(opacity).range(0.0, 1.0).step(0.01).visible_label(SliderSample::Opacity)
                        .percentage_value_input().id(Ids::Subject).on_change_end(move |cx, value| {
                            cx[last_commit] = value;
                            cx[committed] += 1;
                        }))
                    .child(rx::div().id(Ids::Count).child(rx::text(move |cx| SliderSample::Committed(cx[committed]))))
                    .child(rx::div().id(Ids::Value).child(rx::text(move |cx| SliderSample::LastCommit(round(cx[last_commit] * 100.0) as u32))))
                    .into();
            }
            if sample == 7 {
                return rx::column().gap_2()
                    .child(RangeSlider::new(edit_range, [SliderSample::Minimum, SliderSample::Maximum])
                        .label(SliderSample::Price).value_inputs().id(Ids::Subject).disabled(move |cx| cx[range_disabled]))
                    .child(Button::new(SliderSample::DisableSlider).outline().selected(move |cx| cx[range_disabled])
                        .on_click(move |cx| cx[range_disabled] = !cx[range_disabled]))
                    .into();
            }
            if thumbs != 0 {
                let range: rx::View<'_> = if thumbs == 1 {
                    let slider = RangeSlider::new(pair, [M::MinVolume, M::MaxVolume]).step(step).orientation(orientation).label(M::Volume).id(Ids::Subject);
                    if shown { slider.show_value().into() } else { slider.into() }
                } else {
                    let slider = RangeSlider::new(triple, [M::MinVolume, M::MidVolume, M::MaxVolume]).step(step).orientation(orientation).label(M::Volume).id(Ids::Subject);
                    if shown { slider.show_value().into() } else { slider.into() }
                };
                return rx::column().gap_2().child(range)
                    .child(rx::row().gap_2()
                        .child(Button::new(M::StackLow).outline().on_click(move |cx| { cx[pair] = [25.0; 2]; cx[triple] = [25.0; 3]; }))
                        .child(Button::new(M::StackHigh).outline().on_click(move |cx| { cx[pair] = [75.0; 2]; cx[triple] = [75.0; 3]; })))
                    .into();
            }
            let slider = Slider::new(value).range(0.0, 100.0).step(step).orientation(orientation).id(Ids::Subject);
            let slider = if shown { slider.show_value() } else { slider };
            if labelled { slider.visible_label(M::Volume).into() } else { slider.label(M::Volume).into() }
        }))
        .child(rx::show(move |cx| cx[thumbs] == 0 && cx[sample] == 0).then(move |_| rx::div().text_sm().text_color(colors().muted_foreground)
            .child(rx::text(move |cx| M::OutOf(round(cx[value]) as u32, 100))).into()))
        .into();
    let code = cx.derive(move |cx| {
        match cx[sample] {
            1 => return String::from("RangeSlider::new(value, [\"Minimum\"])\n    .range(10.0, 200.0).step(2.0).label(\"Volume\")\n    .label_thumbs_by_group().visible_thumb_labels()"),
            2 => return String::from("RangeSlider::new(values, [\"Minimum\", \"Maximum\"])\n    .range(10.0, 200.0).step(2.0).label(\"Volume\")\n    .label_thumbs_by_group()"),
            3 => return String::from("Slider::new(price).range(10.0, 200.0).step(10.0).label(\"Price\")\n    .format_value(|value| Text::data(format!(\"${value:.2}\")))\n    .show_value()\nButton::new(\"Set price to 100\").outline().on_click(move |cx| cx[price] = 100.0)"),
            4 => return String::from("Slider::new(volume).labelled_by_ref(label).value_input()\n    .disabled(move |cx| cx[disable_slider]).thumb_disabled(move |cx| cx[disable_thumb])\nNumberInput::new(example).label(\"Example\").fraction_digits(0)"),
            5 => return String::from("Form::new()\n    .child(Slider::new(volume).accessibility_label(\"Volume\").value_input()\n        .disabled(move |cx| cx[disable_slider]))\n    .child(Button::new(\"Submit\").submit())\n    .child(Button::new(\"Reset volume\").outline().on_click(move |cx| cx[volume] = 25.0))\n    .on_submit(move |cx| cx[submitted] = Some(cx[volume]))"),
            6 => return String::from("Slider::new(opacity).range(0.0, 1.0).step(0.01)\n    .visible_label(\"Opacity\").percentage_value_input().on_change_end(changed)"),
            7 => return String::from("RangeSlider::new(price, [\"Minimum\", \"Maximum\"])\n    .label(\"Price\").value_inputs()\n    .disabled(move |cx| cx[disable_slider])"),
            _ => {}
        }
        let step = [1, 10, 25][cx[step] as usize];
        let orientation = if cx[vertical] { ".orientation(Orientation::Vertical)" } else { "" };
        let output = if cx[shown] { ".show_value()" } else { "" };
        let label = if cx[labelled] { ".visible_label(\"Volume\")" } else { ".label(\"Volume\")" };
        match cx[thumbs] {
            1 => format!("RangeSlider::new(values, [\"Minimum volume\", \"Maximum volume\"])\n    .step({step}.0).label(\"Volume\"){orientation}{output}"),
            2 => format!("RangeSlider::new(values, [\"Minimum volume\", \"Middle volume\", \"Maximum volume\"])\n    .step({step}.0).label(\"Volume\"){orientation}{output}"),
            _ => format!("let value = cx.input({:.0}.0);\nSlider::new(value).range(0.0, 100.0).step({step}.0){output}{orientation}{label}", cx[value]),
        }
    });
    let plain = move |cx: &rx::Ctx<'b>| cx[sample] == 0;
    let single = move |cx: &rx::Ctx<'b>| cx[sample] == 0 && cx[thumbs] == 0;
    Parts { canvas, code, controls: alloc::vec![
        choice(sample, Arg::Sample, &[SliderSample::Default, SliderSample::Visible, SliderSample::Explicit, SliderSample::Currency, SliderSample::Editable, SliderSample::Form, SliderSample::Percentage, SliderSample::EditableRange]),
        ArgControl::new(Arg::Value, Slider::new(value).range(0.0, 100.0).label(Arg::Value.label()).id(Arg::Value)).when(single),
        choice(step, Arg::Step, &[M::Percent(1), M::Percent(10), M::Percent(25)]).when(plain),
        bool_arg(shown, Arg::ShowValue).when(plain),
        bool_arg(vertical, Arg::Vertical).when(plain),
        bool_arg(labelled, Arg::Label).when(single),
        choice(thumbs, Arg::Range, &[M::OneThumb, M::TwoThumbs, M::ThreeThumbs]).when(plain),
    ] }
}

pub(super) const RATING: Spec = Spec {
    group: Group::Inputs, title: M::Rating, name: "Rating", key: "rating", icon: GalleryIcon::Rating, about: M::RatingAbout,
    parts: rating,
};

fn rating<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let value = cx.input(3usize);
    let stars = cx.input(5.0f32);
    let canvas = dynamic_element(move |cx| round(cx[stars]) as u32, move |_, max| rx::div().gap_2().items_center()
        .child(Rating::new(value).max(max as usize).color(rgb(0xf59e0b)).label(M::YourRating).id(Ids::Subject))
        .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::OutOf(cx[value] as u32, max)))));
    let code = cx.derive(move |cx| format!("let value = cx.input({});\nRating::new(value).max({}).color(rgb(0xf59e0b))\n    .label(\"Your rating\")", cx[value], round(cx[stars]) as u32));
    Parts { canvas, code, controls: alloc::vec![ArgControl::new(Arg::Stars, Slider::new(stars).range(3.0, 10.0).step(1.0).label(Arg::Stars.label()).id(Arg::Stars))] }
}

pub(super) const TEXT_FIELD: Spec = Spec {
    group: Group::Inputs, title: M::TextField, name: "Text field", key: "text field text input textarea multiline", icon: GalleryIcon::TextField, about: M::TextFieldAbout,
    parts: text_field,
};

fn text_input_preset<'b>(value: rx::Input<'b, String>, read_only: rx::Input<'b, bool>, label: M) -> TextInput<'b> {
    TextInput::new(value).label(label).id(Ids::Subject).read_only_with(move |cx| cx[read_only])
}

fn text_field<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let value = cx.input(String::new());
    let placeholder = cx.input(String::from("you@example.com"));
    // Read-only by a rule: the same field locks and unlocks, keeping its
    // text and caret, with no rebuild.
    let read_only = cx.input(false);
    let affixes = cx.input(false);
    // A text area: the same field, several lines tall.
    let multiline = cx.input(false);
    let tab_types = cx.input(false);
    let labelled = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[placeholder].clone(), cx[affixes], cx[multiline], cx[tab_types], cx[labelled]);
    let canvas = rx::div().w_full().max_w(px(360.0)).gap_2().child(dynamic(args, move |_, (p, affixes, multiline, tab_types, labelled)| {
        let mut field = text_input_preset(value.within(), read_only.within(), M::TextField).placeholder(Text::data(p));
        if labelled { field = field.labelled_by(Ids::Value); }
        if affixes { field = field.prefix(rx::icon(IconName::Mail)).suffix(Text::data(".com")); }
        if multiline { field = field.multiline(4); }
        if tab_types { field = field.tab_types(); }
        let head = rx::div().id(Ids::Value).text_sm().font_semibold().child(rx::label(M::Billing));
        if labelled { rx::column().gap_2().child(head).child(field).into() } else { field.into() }
    })).into();
    let code = cx.derive(move |cx| {
        let (p, affixes, multiline, tab_types, labelled) = args(cx);
        format!("let email = cx.input(String::new());\nlet locked = cx.input({});\nTextInput::new(email).label(\"Text field\").placeholder({})\n    .read_only_with(move |cx| cx[locked]){}{}{}{}", cx[read_only], quoted(&p), if affixes { "\n    .prefix(icon(IconName::Mail))\n    .suffix(Text::data(\".com\"))" } else { "" },
            if multiline { "\n    .multiline(4)" } else { "" }, if tab_types { "\n    .tab_types()" } else { "" }, if labelled { "\n    .labelled_by(Section::Billing)" } else { "" })
    });
    Parts { canvas, code, controls: alloc::vec![text_arg(placeholder, Arg::Placeholder), bool_arg(read_only, Arg::ReadOnly), bool_arg(affixes, Arg::Affixes), bool_arg(multiline, Arg::Multiline), bool_arg(tab_types, Arg::TabTypes).when(move |cx| cx[multiline]), bool_arg(labelled, Arg::LabelledBy)] }
}

pub(super) const COMBOBOX: Spec = Spec {
    group: Group::Inputs, title: M::Combobox, name: "Combobox", key: "combobox autocomplete search filter", icon: GalleryIcon::Combobox, about: M::ComboboxAbout,
    parts: combobox,
};

const LANGUAGES: [&str; 6] = ["Rust", "Ruby", "Python", "Go", "Haskell", "TypeScript"];

#[messages]
pub enum ComboboxSample {
    #[text("Item {0}")] Item(usize),
    #[text("Changes: {0}")] Changes(u64),
    #[text("Languages")] Languages,
    #[text("Grouped options")] Groups,
    #[text("In a dialog")] Dialog,
    #[text("Required in a form")] Form,
    #[text("In scrolling content")] Scrolling,
    #[text("Windowed options")] Windowed,
    #[text("Awaiting initial results")] Pending,
    #[text("Replacing results")] Replacing,
    #[text("Action options")] Actions,
    #[text("Multiple choices")] Multiple,
    #[text("Preselected choices")] Preselected,
    #[text("Controlled choices")] Controlled,
    #[text("Required multiple choices")] RequiredMultiple,
    #[text("Visible label")] Labelled,
    #[text("Choose a language")] ChooseLanguage,
    #[text("Load a language")] LoadLanguage,
    #[text("Loaded: {0}")] Loaded(usize),
    #[text("Ran action: {0}")] Ran(String),
    #[text("Actions run: {0}")] ActionsRun(u64),
    #[text("No action yet")] NoAction,
    #[text("Requested: {0}")] Requested(String),
}

fn combobox<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let languages = cx.input(LANGUAGES.map(String::from).to_vec());
    let chosen = cx.input(None::<String>);
    let (placeholder, placeholder_text) = cx.translated_draft(M::PickLanguage);
    // 0: put back, 1: keep, 2: create.
    let mode = cx.input(0u8);
    let disabled = cx.input(false);
    let remote = cx.input(false);
    let (empty, read_only) = (cx.input(false), cx.input(false));
    let sample = cx.input(0u8);
    use ComboboxSample as S;
    let examples = [S::Languages, S::Groups, S::Dialog, S::Form, S::Scrolling, S::Windowed, S::Pending, S::Replacing, S::Actions,
        S::Multiple, S::Preselected, S::Controlled, S::RequiredMultiple, S::Labelled];
    let mut tabs = TabBar::new(sample).pill().wrap().id(Arg::Sample);
    for (index, label) in examples.into_iter().enumerate() { tabs = tabs.tab(index as u8, label); }
    let canvas = rx::div().w_full().max_w(px(320.0)).gap_3()
        .child(dynamic(move |cx| (cx[placeholder_text].words(), cx[mode], cx[remote], cx[empty], cx[read_only], cx[sample]), move |cx, (_, mode, remote, empty, read_only, sample)| {
            if sample > 0 { return combobox_sample(cx, sample, disabled.within(), read_only); }
            let c = Combobox::labeled(chosen, |_, s: &String| Text::data(s.clone())).items_with(move |cx| cx[languages].clone())
                .placeholder(cx.untracked(placeholder_text).clone()).accessibility_label(M::Language).id(Ids::Subject).w_full();
            // Loaded as you type: the field's text is the query, each answer
            // a moment later, a newer query refusing an older one's.
            let c = if remote {
                let text = cx.input(String::new());
                let found = cx.async_items(move |cx| cx[text].clone(), |q: String, _: Option<u8>| async move {
                    craft_ui::tasks::sleep(300.0).await;
                    rx::Page::last(LANGUAGES.iter().filter(|l| l.to_lowercase().contains(&q.to_lowercase())).map(|l| String::from(*l)).collect())
                });
                c.text(text).load(found)
            } else { c };
            let c = if empty { c.allows_empty() } else { c };
            let c = if read_only { c.read_only() } else { c };
            let c = match mode { 1 => c.keep_unmatched_text(), 2 => c.on_create(move |cx, name| { cx[languages].push(name.clone()); cx[chosen] = Some(name); }), _ => c };
            c.disabled(move |cx| cx[disabled]).into()
        }))
        .child(rx::show(move |cx| cx[sample] == 0).then(move |_| {
            rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground)
                .child(rx::text(move |cx| match &cx[chosen] { Some(name) => M::Chosen(name.clone()), None => M::NothingChosen })).into()
        }))
        .into();
    let code = cx.derive(move |cx| {
        let label = "\n    .accessibility_label(\"Language\")";
        let states = format!("{}{}", if cx[disabled] { "\n    .disabled(|_| true)" } else { "" }, if cx[read_only] { "\n    .read_only()" } else { "" });
        let inside = |code: String| code.replace('\n', "\n    ");
        let form = |field: String, count: &str| format!("Form::new().on_submit(move |cx| cx[{count}] += 1)\n    .child({})\n    .child(Button::new(\"Submit\").submit())", inside(field));
        match cx[sample] {
            1 => return format!("Combobox::new(choice){label}\n    .sections(|_| vec![\n        ListSection::titled(\"Fruit\", [\"Apple\", \"Banana\"]),\n        ListSection::titled(\"Vegetables\", [\"Cabbage\", \"Broccoli\"]),\n    ]){states}"),
            2 => return format!("Dialog::new(open).title(\"Choose a language\").content(|_| {}.into())", inside(format!("Combobox::new(language).items(LANGUAGES){label}{states}"))),
            3 => return form(format!("Combobox::new(language).items(LANGUAGES){label}\n    .required(){states}"), "submitted"),
            4 => return format!("column().scroll_y().child({})", inside(format!("Combobox::new(language).items(LANGUAGES){label}{states}"))),
            5 => return format!("Combobox::labeled(choice, |_, item| Sample::Item(*item))\n    .items(0..50).disabled_items(|item| *item < 20)\n    .virtualized(px(116.0), px(30.0)){label}{states}"),
            6 | 7 => return format!("let results = cx.input({});\nCombobox::new(language).text(query)\n    .items_with(move |cx| cx[results].clone()){label}{states}", if cx[sample] == 6 { "vec![]" } else { "vec![\"Rust\"]" }),
            8 => return format!("Combobox::new(animal).text(query)\n    .items_with(move |cx| animals_and_create(&cx[query]))\n    .on_item_action(|item| item.starts_with(\"Create \"), run_create){label}{states}"),
            9 | 10 => return format!("let animals = cx.input({});\nCombobox::labeled(animals, |_, item| animal(*item))\n    .items(0..3).text(query).keep_unmatched_text(){label}{states}", if cx[sample] == 9 { "vec![]" } else { "vec![0, 1]" }),
            11 => return format!("let animals = Binding::split(\n    move |cx| cx[chosen].clone(),\n    move |cx, asked| cx[requested] = asked,\n);\nCombobox::labeled(animals, |_, item| animal(*item))\n    .items(0..3).text(query).keep_unmatched_text(){label}{states}"),
            12 => return form(format!("Combobox::labeled(animals, |_, item| animal(*item))\n    .items(0..3).text(query).keep_unmatched_text(){label}\n    .required(){states}"), "submitted"),
            13 => return format!("Combobox::new(language).items(LANGUAGES).caption(\"Language\"){states}"),
            _ => {}
        }
        let rule = match cx[mode] { 1 => "\n    .keep_unmatched_text()", 2 => "\n    .on_create(|cx, name| add(cx, name))", _ => "" };
        let items = if cx[remote] { "\n    .text(text)\n    .load(cx.async_items(|cx| cx[text].clone(), |query, _| search(query)))" } else { ".items(LANGUAGES)" };
        let empty = if cx[empty] { "\n    .allows_empty()" } else { "" };
        format!("let language = cx.input(None::<String>);\nCombobox::new(language){items}\n    .placeholder({}){label}{rule}{empty}{states}", quoted(&cx[placeholder]))
    });
    let plain = move |cx: &rx::Ctx<'b>| cx[sample] == 0;
    // While the field takes typing.
    let typed = move |cx: &rx::Ctx<'b>| plain(cx) && !cx[read_only];
    Parts { canvas, code, controls: alloc::vec![ArgControl::new(Arg::Sample, tabs), text_arg(placeholder, Arg::Placeholder).when(plain), choice(mode, Arg::Unmatched, &[M::PutBack, M::KeepText, M::CreateIt]).when(typed), bool_arg(disabled, Arg::Disabled), bool_arg(remote, Arg::Async).when(typed), bool_arg(empty, Arg::AllowsEmpty).when(typed), bool_arg(read_only, Arg::ReadOnly)] }
}

/// Disabled while `off`, and read only when `read_only`, as the story says.
fn combobox_states<'b, T: Clone + PartialEq + 'static, V: rx::components::Choice<Item = T>>(
    combo: Combobox<'b, T, V>, off: rx::Input<'b, bool>, read_only: bool,
) -> Combobox<'b, T, V> {
    let combo = combo.disabled(move |cx| cx[off]);
    if read_only { combo.read_only() } else { combo }
}

fn combobox_sample<'b>(cx: &mut rx::Ui<'b>, sample: u8, off: rx::Input<'b, bool>, read_only: bool) -> rx::View<'b> {
    use ComboboxSample as S;
    if sample == 13 {
        let language = cx.input(None::<&'static str>);
        return combobox_states(Combobox::labeled(language, |_, language| Text::data(*language)), off, read_only)
            .items(LANGUAGES).caption(M::Language).w_full().into();
    }
    if sample >= 9 { return combobox_multiple(cx, sample, off, read_only); }
    if sample == 5 {
        let choice = cx.input(None::<usize>);
        return combobox_states(Combobox::labeled(choice, |_, item: &usize| S::Item(*item)), off, read_only)
            .items(0..50).disabled_items(|item| *item < 20).virtualized(px(116.0), px(30.0))
            .accessibility_label(M::Language).id(Ids::Subject).w_full().into();
    }
    if sample == 2 {
        let open = cx.input(false);
        return rx::column().items_start()
            .child(Button::new(S::ChooseLanguage).on_click(move |cx| cx[open] = true))
            .child(Dialog::new(open).title(S::ChooseLanguage).content(move |cx| {
                let language = cx.input(None::<&'static str>);
                let combo = combobox_states(Combobox::labeled(language, |_, language| Text::data(*language)), off.within(), read_only)
                    .items(LANGUAGES).accessibility_label(M::Language).id(Ids::Subject).w_full();
                super::in_form(cx, combo).into()
            })).into();
    }
    let language = cx.input(None::<String>);
    let combo = combobox_states(Combobox::labeled(language, |_, language: &String| Text::data(language.clone())), off, read_only)
        .accessibility_label(M::Language).id(Ids::Subject).w_full();
    match sample {
        1 => combo.sections(|_| alloc::vec![
            ListSection::titled(M::Fruit, [String::from("Apple"), String::from("Banana")]),
            ListSection::titled(M::Vegetables, [String::from("Cabbage"), String::from("Broccoli")]),
        ]).into(),
        3 => {
            let submitted = cx.input(0u64);
            Form::new().on_submit(move |cx| cx[submitted] += 1)
                .child(combo.items(LANGUAGES.map(String::from)).placeholder(Text::default()).required())
                .child(Button::new(M::SubmitForm).submit())
                .child(rx::div().id(Ids::Count).child(rx::text(move |cx| M::Submitted(cx[submitted])))).into()
        }
        4 => {
            // Both scroll containers can move while the field still has focus.
            let options = ["Rust with tools for building reliable software on a wide variety of devices", "Ruby"];
            rx::column().h(px(224.0)).scroll_y().gap_2()
                .child(rx::div().id(Ids::Beside).h(px(20.0)).flex_shrink_0().w_full())
                .child(rx::column().id(Ids::Scroller).h(px(116.0)).flex_shrink_0().scroll_y()
                    .child(combo.items(options.map(String::from)))
                    .child(rx::div().h(px(240.0)).flex_shrink_0()))
                .child(rx::div().h(px(260.0)).flex_shrink_0()).into()
        }
        6 | 7 => {
            let query = cx.input(String::new());
            let results = cx.input(if sample == 6 { alloc::vec![] } else { alloc::vec![String::from("Rust")] });
            cx.effect(move |cx| cx[query].clone(), move |cx, query| {
                if query.is_empty() { return; }
                cx[results].clear();
                cx.task(async { craft_ui::tasks::sleep(1500.0).await; }, move |cx, ()| {
                    cx[results] = alloc::vec![String::from("Rust")];
                });
            });
            let elsewhere = cx.input(String::new());
            rx::column().gap_2()
                .child(combo.text(query).items_with(move |cx| cx[results].clone()))
                .child(TextInput::new(elsewhere).label(S::LoadLanguage).id(Ids::Control))
                .child(rx::div().id(Ids::Count).child(rx::text(move |cx| S::Loaded(cx[results].len())))).into()
        }
        8 => {
            let query = cx.input(String::new());
            let ran = cx.input(None::<String>);
            let action_count = cx.input(0u64);
            rx::column().gap_2()
                .child(combo.text(query).items_with(move |cx| {
                    let mut items = alloc::vec![String::from("Cat"), String::from("Dog")];
                    if !cx[query].is_empty() { items.push(format!("Create {}", cx[query])); }
                    items
                }).on_item_action(|item| item.starts_with("Create "), move |cx, item| {
                    cx[ran] = Some(item.clone());
                    cx[action_count] += 1;
                }))
                .child(rx::div().id(Ids::Count).child(rx::text(move |cx| cx[ran].clone().map_or(S::NoAction, S::Ran))))
                .child(rx::div().id(Ids::Inner).child(rx::text(move |cx| S::ActionsRun(cx[action_count]))))
                .child(rx::div().id(Ids::Group).child(rx::text(move |cx| cx[language].clone().map_or(M::NothingChosen, M::Chosen)))).into()
        }
        _ => combo.items(LANGUAGES.map(String::from)).into(),
    }
}

fn combobox_multiple<'b>(cx: &mut rx::Ui<'b>, sample: u8, off: rx::Input<'b, bool>, read_only: bool) -> rx::View<'b> {
    use ComboboxSample as S;
    let choices = cx.input(if sample == 10 || sample == 11 { alloc::vec![0u16, 1] } else { alloc::vec![] });
    let requested = cx.input(alloc::vec![]);
    let changes = cx.input(0u64);
    let submitted = cx.input(0u64);
    let query = cx.input(String::new());
    let binding = if sample == 11 {
        Binding::split(move |cx| cx[choices].clone(), move |cx, value| { cx[requested] = value; cx[changes] += 1; })
    } else {
        choices.into_binding().on_change(move |cx, _| cx[changes] += 1)
    };
    let combo = combobox_states(Combobox::labeled(binding, |_, item: &u16| animal(*item)), off, read_only)
        .items(0..3).text(query).keep_unmatched_text()
        .accessibility_label(M::Language).id(Ids::Subject).w_full();
    let field: rx::View<'b> = if sample == 12 {
        Form::new().on_submit(move |cx| cx[submitted] += 1).child(combo.placeholder(Text::default()).required())
            .child(Button::new(M::SubmitForm).submit())
            .child(rx::div().id(Ids::Inner).child(rx::text(move |cx| M::Submitted(cx[submitted])))).into()
    } else { combo.into() };
    let names = |ids: &[u16]| ids.iter().copied().map(animal_name).collect::<alloc::vec::Vec<_>>().join(", ");
    rx::column().gap_2().child(field)
        .child(rx::div().id(Ids::Control).child(rx::text(move |cx| Text::data(cx[query].clone()))))
        .child(rx::div().id(Ids::Group).child(rx::text(move |cx| if cx[choices].is_empty() {
            M::NothingChosen
        } else { M::Chosen(names(&cx[choices])) })))
        .child(rx::div().id(Ids::Beside).child(rx::text(move |cx| S::Requested(names(&cx[requested])))))
        .child(rx::div().id(Ids::Count).child(rx::text(move |cx| S::Changes(cx[changes])))).into()
}

pub(super) const LABEL: Spec = Spec {
    group: Group::Inputs, title: M::LabelStory, name: "Label", key: "label caption required", icon: GalleryIcon::Label, about: M::LabelAbout,
    parts: label,
};

fn label<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (text, display_text) = cx.translated_draft(M::Email);
    let required = cx.input(true);
    let disabled = cx.input(false);
    // Built again when the text or the mark changes: the field with it,
    // as the label names its own control.
    let canvas = dynamic(move |cx| (cx[display_text].words(), cx[required]), move |cx, (_, required)| {
        let email = cx.input(String::new());
        let field = cx.node_ref();
        let label = Label::new(cx.untracked(display_text).clone()).for_control(field).disabled(move |cx| cx[disabled]);
        rx::div().w_full().max_w(px(320.0)).gap_2()
            .child(rx::div().id(Ids::Subject).child(if required { label.required() } else { label }))
            .child(TextInput::new(email).node_ref(field).label(M::Email).id(Ids::Value).disabled(move |cx| cx[disabled]))
            .into()
    });
    let code = cx.derive(move |cx| format!(
        "let field = cx.node_ref();\nLabel::new({}){}{}\n    .for_control(field);\nTextInput::new(email).node_ref(field).label(\"Email\"){}",
        quoted(&cx[text]), if cx[required] { ".required()" } else { "" }, if cx[disabled] { ".disabled(|_| true)" } else { "" }, if cx[disabled] { ".disabled(|_| true)" } else { "" },
    ));
    Parts { canvas, code, controls: alloc::vec![text_arg(text, Arg::Text), bool_arg(required, Arg::Required), bool_arg(disabled, Arg::Disabled)] }
}

pub(super) const FIELD: Spec = Spec {
    group: Group::Inputs, title: M::FieldStory, name: "Field", key: "field form label error required", icon: GalleryIcon::Field, about: M::FieldAbout,
    parts: field,
};

fn field<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let name = cx.input(String::new());
    let (required, check, beside) = (cx.input(true), cx.input(true), cx.input(false));
    let args = move |cx: &rx::Ctx<'b>| (cx[required], cx[check], cx[beside]);
    let canvas = rx::div().w_full().max_w(px(440.0)).child(dynamic(args, move |_, (required, check, beside)| {
        let mut field = Field::labelled(M::DisplayName).control(TextInput::new(name).id(Ids::Subject)).description(M::ShownToOthers);
        if required { field = field.required(); }
        if check { field = field.error(move |cx| cx[name].trim().is_empty().then_some(M::SayAName)); }
        if beside { field = field.beside(); }
        field.into()
    })).into();
    let code = cx.derive(move |cx| {
        let (required, check, beside) = args(cx);
        let mut s = String::from("Field::labelled(\"Display name\").control(TextInput::new(name))\n    .description(\"Shown to the people you work with.\")");
        if required { s += "\n    .required()"; }
        if check { s += "\n    .error(move |cx| cx[name].trim().is_empty()\n        .then_some(\"Say what to call you\"))"; }
        if beside { s += "\n    .beside()"; }
        s
    });
    Parts { canvas, code, controls: alloc::vec![bool_arg(required, Arg::Required), bool_arg(check, Arg::Error), bool_arg(beside, Arg::Beside)] }
}

pub(super) const RADIO_GROUP: Spec = Spec {
    group: Group::Inputs, title: M::RadioGroupStory, name: "Radio group", key: "radio group choice option", icon: GalleryIcon::RadioGroup, about: M::RadioGroupAbout,
    parts: radio_group,
};

fn radio_group<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let plan = cx.input(Some(0u8));
    let (blocked, horizontal, rtl) = (cx.input(true), cx.input(false), cx.input(false));
    let states = States::new(cx);
    let canvas = rx::div().gap_3()
        .child(dynamic(move |cx| (cx[blocked], cx[horizontal], cx[rtl], states.get(cx)), move |_, (blocked, horizontal, rtl, st)| {
            let group = RadioGroup::new(plan).option(0, M::Free).option(1, M::TeamPlan).option(2, M::Enterprise).id(Ids::Subject)
                .disabled_options(move |&v| blocked && v == 1);
            let group = states.apply(group, st, M::PlanHint);
            super::directed(rtl, if horizontal { group.horizontal().into() } else { group.into() })
        }))
        .child(rx::div().text_sm().text_color(colors().muted_foreground).id(Ids::Value).child(rx::text(move |cx| match cx[plan] {
            Some(v) => M::Chosen(craft_ui::strings::text(&[M::Free, M::TeamPlan, M::Enterprise][v as usize])),
            None => M::NothingChosen,
        })));
    let canvas = super::in_form(cx, canvas);
    let code = cx.derive(move |cx| super::directed_code(cx[rtl], format!("RadioGroup::new(plan)\n    .option(Plan::Free, \"Free\")\n    .option(Plan::Team, \"Team\")\n    .option(Plan::Enterprise, \"Enterprise\"){}{}",
        if cx[blocked] { "\n    .disabled_options(|p| *p == Plan::Team)" } else { "" }, if cx[horizontal] { "\n    .horizontal()" } else { "" }) + &states.code(cx, "You can change plans later.")));
    Parts { canvas, code, controls: { let mut c = alloc::vec![bool_arg(blocked, Arg::Disabled), bool_arg(horizontal, Arg::Horizontal), bool_arg(rtl, Arg::Rtl)]; c.extend(states.controls()); c } }
}

pub(super) const FIELDSET: Spec = Spec {
    group: Group::Inputs, title: M::FieldsetStory, name: "Fieldset", key: "fieldset group legend form", icon: GalleryIcon::Fieldset, about: M::FieldsetAbout,
    parts: fieldset,
};

fn fieldset<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (email, sms) = (cx.input(true), cx.input(false));
    let (disabled, read_only, required) = (cx.input(false), cx.input(false), cx.input(false));
    let canvas = rx::div().w_full().max_w(px(420.0)).id(Ids::Subject).child(dynamic(move |cx| cx[required], move |_, required| {
        let set = Fieldset::new(M::Notifications).description(M::WhereWeReach);
        let set = if required { set.required() } else { set };
        set
            .error(move |cx| (!cx[email] && !cx[sms]).then_some(M::ChooseOne))
            .disabled(move |cx| cx[disabled])
            .read_only(move |cx| cx[read_only])
            .child(Checkbox::new(email).label(M::EmailChannel))
            .child(Checkbox::new(sms).label(M::TextMessage)).into()
    })).into();
    let code = cx.derive(move |cx| format!("Fieldset::new(\"Notifications\")\n    .description(\"Where we reach you about your account.\")\n    .error(move |cx| (!cx[email] && !cx[sms])\n        .then_some(\"Choose at least one\"))\n    .disabled(|_| {})\n    .read_only(|_| {}){}\n    .child(Checkbox::new(email).label(\"Email\"))\n    .child(Checkbox::new(sms).label(\"Text message\"))", cx[disabled], cx[read_only], if cx[required] { "\n    .required()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(disabled, Arg::Disabled), bool_arg(read_only, Arg::ReadOnly), bool_arg(required, Arg::Required)] }
}

pub(super) const FORM: Spec = Spec {
    group: Group::Inputs, title: M::FormStory, name: "Form", key: "form submit validation error native aria server", icon: GalleryIcon::Form, about: M::FormAbout,
    parts: form,
};

fn form<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::env::ValidationBehavior::{Aria, Native};
    let (name, terms, plan, email, phone) = (cx.input(String::new()), cx.input(false), cx.input(None::<u8>), cx.input(false), cx.input(false));
    // The name the server last turned down, and how many submits ran.
    let (taken, sent) = (cx.input(None::<String>), cx.input(0u64));
    let (mode, group_mode, box_mode) = (cx.input(0u8), cx.input(0u8), cx.input(0u8));
    let inherit = |m: u8| [None, Some(Native), Some(Aria)][m as usize];
    let args = move |cx: &rx::Ctx<'b>| (cx[mode], cx[group_mode], cx[box_mode]);
    let canvas = rx::column().gap_3().w_full().max_w(px(440.0)).child(dynamic(args, move |_, (mode, group_mode, box_mode)| {
        let mut email_box = Checkbox::new(email).label(M::EmailChannel);
        if let Some(v) = inherit(box_mode) { email_box = email_box.validation(v); }
        let mut contact = Fieldset::new(M::ContactBy).required()
            .error(move |cx| (!cx[email] && !cx[phone]).then_some(M::ReachOne))
            .child(email_box)
            .child(Checkbox::new(phone).label(M::TextMessage).description(M::OnlyUrgent));
        if let Some(v) = inherit(group_mode) { contact = contact.validation(v); }
        Form::new().validation(if mode == 0 { Native } else { Aria })
            .errors(move |cx| match &cx[taken] { Some(t) if *t == cx[name] => alloc::vec![(Ids::Control, rx::Text::from(M::NameTaken))], _ => alloc::vec![] })
            .on_submit(move |cx| {
                cx[sent] += 1;
                if cx[name] == "admin" { cx[taken] = Some(cx[name].clone()); }
            })
            .child(Field::new(M::Username, TextInput::new(name).id(Ids::Subject)).id(Ids::Control).required().description(M::UsernameHint)
                .error(move |cx| cx[name].trim().is_empty().then_some(M::EnterUsername)))
            .child(Checkbox::new(terms).label(M::AcceptTerms).required())
            .child(Field::control(M::PlanField, RadioGroup::new(plan).option(0, M::Free).option(1, M::TeamPlan).option(2, M::Enterprise).required().id(Ids::Group)
                // Its last option can't be chosen: validation holds.
                .disabled_options(|&p| p == 2)))
            .child(contact)
            .child(Button::new(M::SubmitForm).primary().submit())
            .into()
    }))
        .child(rx::div().id(Ids::Count).text_xs().text_color(colors().muted_foreground).child(rx::text(move |cx| M::Submitted(cx[sent]))))
        .into();
    let code = cx.derive(move |cx| {
        let name = |m: u8| ["", "Native", "Aria"][m as usize];
        let (mode, group_mode, box_mode) = args(cx);
        format!("Form::new()\n    .validation(ValidationBehavior::{})\n    .errors(move |cx| server_errors(cx))\n    .on_submit(save)\n    .child(Field::new(\"Username\", TextInput::new(name)).id(UsernameField)\n        .required().description(\"Shown on your profile.\")\n        .error(move |cx| cx[name].trim().is_empty().then_some(\"Enter a username.\")))\n    .child(Checkbox::new(terms).label(\"I accept the terms\").required())\n    .child(Field::control(\"Plan\", RadioGroup::new(plan)\n        .option(0, \"Free\").option(1, \"Team\").option(2, \"Enterprise\")\n        .required().disabled_options(|&p| p == 2)))\n    .child(Fieldset::new(\"Contact\").required(){}\n        .error(move |cx| (!cx[email] && !cx[phone])\n            .then_some(\"Choose at least one way to reach you.\"))\n        .child(Checkbox::new(email).label(\"Email\"){})\n        .child(Checkbox::new(phone).label(\"Text message\")\n            .description(\"Only when something is urgent.\")))\n    .child(Button::new(\"Submit\").primary().submit())",
            if mode == 0 { "Native" } else { "Aria" },
            if group_mode == 0 { String::new() } else { format!("\n        .validation(ValidationBehavior::{})", name(group_mode)) },
            if box_mode == 0 { String::new() } else { format!(".validation(ValidationBehavior::{})", name(box_mode)) })
    });
    Parts { canvas, code, controls: alloc::vec![
        choice(mode, Arg::Validation, &[M::NativeMode, M::AriaMode]),
        choice(group_mode, Arg::GroupValidation, &[M::GroupInherits, M::GroupNative, M::GroupAria]),
        choice(box_mode, Arg::BoxValidation, &[M::BoxInherits, M::BoxNative, M::BoxAria]),
    ] }
}

pub(super) const CALENDAR: Spec = Spec {
    group: Group::Inputs, title: M::CalendarStory, name: "Calendar", key: "calendar date picker month day", icon: GalleryIcon::Calendar, about: M::CalendarAbout,
    parts: calendar,
};

#[messages]
pub enum CalendarSample {
    #[text("Maximum date")] Maximum,
    #[text("Minimum date")] Minimum,
    #[text("Both date bounds")] Both,
    #[text("Cross-year bounds")] CrossYear,
    #[text("Calendar references")] References,
    #[text("Retail calendar")] Retail,
    #[text("Retail year 2023")] RetailYear,
    #[text("Retail quarter")] RetailQuarter,
    #[text("Retail appointment")] RetailAppointment,
    #[text("Berlin calendar")] Berlin,
    #[text("New York calendar")] NewYork,
    #[text("Zoned appointment")] ZonedAppointment,
    #[text("Date-only appointment")] DateOnlyAppointment,
    #[text("Use Berlin time")] UseBerlin,
    #[text("Use New York time")] UseNewYork,
    #[text("Use default time zone")] UseDefaultZone,
    #[text("Booking schedule")] Booking,
    #[text("Choose a day for your visit.")] Description,
    #[text("Use the calendar to pick an appointment.")] DefaultDescription,
    #[text("Booking guidelines")] Details,
    #[text("Allow at least 24 hours before an appointment.")] Rules,
    #[text("Hide calendar references")] Hide,
}
/// A 4–5–4 week retail calendar. Each fiscal year starts on the Sunday on
/// or before February 4. A 53-week year adds a week to the final period.
struct RetailCalendar;

impl RetailCalendar {
    fn start(year: i32) -> craft_ui::intl::Date {
        let anchor = craft_ui::intl::Date::new(year, 2, 4).expect("February 4");
        anchor.add_days(-i32::from((anchor.weekday() + 1) % 7))
    }

    fn period_start(year: i32, period: i32) -> craft_ui::intl::Date {
        let weeks = period.div_euclid(3) * 13 + [0, 4, 9][period.rem_euclid(3) as usize];
        Self::start(year).add_days(weeks * 7)
    }

    fn period(day: craft_ui::intl::Date, year: i32) -> i32 {
        (0..12).rev().find(|&period| day >= Self::period_start(year, period)).expect("day in fiscal year")
    }
}

impl craft_ui::rx::components::CalendarSystem for RetailCalendar {
    fn first_of_month(&self, day: craft_ui::intl::Date) -> craft_ui::intl::Date {
        let year = self.year(day);
        Self::period_start(year, Self::period(day, year))
    }

    fn first_of_year(&self, day: craft_ui::intl::Date) -> craft_ui::intl::Date { Self::start(self.year(day)) }

    fn year(&self, day: craft_ui::intl::Date) -> i32 {
        let year = day.year();
        if day < Self::start(year) { year - 1 } else { year }
    }

    fn months_in_year(&self, _: craft_ui::intl::Date) -> u8 { 12 }

    fn add_months(&self, day: craft_ui::intl::Date, months: i32) -> craft_ui::intl::Date {
        let year = self.year(day);
        let period = Self::period(day, year);
        let index = i64::from(year) * 12 + i64::from(period) + i64::from(months);
        let to_year = index.div_euclid(12) as i32;
        let to_period = index.rem_euclid(12) as i32;
        let from = Self::period_start(year, period);
        let to = Self::period_start(to_year, to_period);
        let next = if to_period == 11 { Self::start(to_year + 1) } else { Self::period_start(to_year, to_period + 1) };
        to.add_days(day.days_since(from).min(next.days_since(to) - 1) as i32)
    }

    fn add_years(&self, day: craft_ui::intl::Date, years: i32) -> craft_ui::intl::Date { self.add_months(day, years * 12) }

    fn format_part(&self, day: craft_ui::intl::Date, part: craft_ui::intl::DatePart) -> String {
        use craft_ui::intl::{Date, DatePart, date_part};
        let fiscal_year = self.year(day);
        let feb = Date::new(fiscal_year, 2, 1).expect("February 1");
        let nominal = match part {
            DatePart::Weekday => day,
            _ => feb.add_months(Self::period(day, fiscal_year)),
        };
        date_part(nominal, part)
    }
}

fn calendar_states<'b, V: DateValue>(calendar: Calendar<'b, V>, disabled: rx::Input<'b, bool>, invalid: bool) -> Calendar<'b, V> {
    let calendar = calendar.disabled(move |cx| cx[disabled]);
    if invalid { calendar.error(M::InvalidValue) } else { calendar }
}

/// A calendar of `value` in `zone`. Only the calendar is rebuilt as
/// `invalid` changes, so the selection it marks is kept.
fn zoned_states<'b, V: DateValue>(value: rx::Input<'b, V>, now: craft_ui::intl::ZonedDateTime, zone: rx::Input<'b, Option<craft_ui::intl::TimeZone>>, disabled: rx::Input<'b, bool>, invalid: rx::Input<'b, bool>) -> rx::View<'b> {
    dynamic(move |cx| cx[invalid], move |_, invalid| {
        let now = now.clone();
        let (value, zone, disabled) = (value.within(), zone.within(), disabled.within());
        let calendar = Calendar::new(value).now_with(move |_| now.clone()).time_zone_with(move |cx| cx[zone].clone());
        calendar_states(calendar, disabled, invalid).id(Ids::Control).into()
    }).into()
}

fn zoned_calendar<'b>(cx: &mut rx::Ui<'b>, sample: u8, range: bool, disabled: rx::Input<'b, bool>, invalid: rx::Input<'b, bool>) -> rx::View<'b> {
    use craft_ui::intl::{Date, TimeZone, ZonedDateTime};
    use craft_ui::rx::components::DateValue;
    let berlin = TimeZone::parse("Europe/Berlin").expect("Berlin time zone");
    let new_york = TimeZone::parse("America/New_York").expect("New York time zone");
    // 23:30 UTC on December 10, 2026 is December 11 in Berlin and Tokyo.
    // It is still December 10 in New York and Los Angeles.
    let local = if sample == 16 { "America/Los_Angeles" } else { "Asia/Tokyo" };
    let local = TimeZone::parse(local).expect("mock host time zone");
    let instant = ZonedDateTime::from_unix_seconds(1796945400, &local).expect("a December instant");
    let zone = cx.input(match sample {
        13 => Some(berlin.clone()),
        14 => Some(new_york.clone()),
        _ => None,
    });
    let date = Date::new(2026, 12, 25).expect("December 25, 2026");
    let clock = instant;
    let (calendar, picked): (rx::View<'b>, rx::View<'b>) = if sample == 15 {
        let value = cx.input(ZonedDateTime::at(date, 9, 0, 0, &new_york));
        (zoned_states(value, clock, zone, disabled, invalid),
            rx::text(move |cx| cx[value].written().map_or(M::NothingPicked, M::Picked)).into())
    } else if range {
        let value = cx.input(None::<DateRange>);
        (zoned_states(value, clock, zone, disabled, invalid),
            rx::text(move |cx| cx[value].written().map_or(M::NothingPicked, M::Picked)).into())
    } else {
        let value = cx.input((sample == 16).then_some(date));
        (zoned_states(value, clock, zone, disabled, invalid),
            rx::text(move |cx| cx[value].written().map_or(M::NothingPicked, M::Picked)).into())
    };
    rx::column().w_full().gap_2().items_start()
        .child(rx::row().w_full().flex_wrap().gap_1()
            .child(Button::new(CalendarSample::UseDefaultZone).outline().on_click(move |cx| cx[zone] = None))
            .child(Button::new(CalendarSample::UseBerlin).outline().on_click(move |cx| cx[zone] = Some(berlin.clone())))
            .child(Button::new(CalendarSample::UseNewYork).outline().on_click(move |cx| cx[zone] = Some(new_york.clone()))))
        .child(calendar).child(picked).into()
}

fn calendar<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::intl::{Date, DatePart, Weekday};
    // A fixed today, so its tests hold on any day.
    let today = Date::new(2026, 9, 17).unwrap_or_else(|| unreachable!("a date"));
    let sunday = cx.input(0u8);
    let value = cx.input(None::<Date>);
    let days = cx.input(None::<DateRange>);
    // A selection in one sample must not override the opening date of another.
    let samples: [_; 9] = core::array::from_fn(|_| cx.input(None::<Date>));
    let separate = cx.input(alloc::vec::Vec::<Date>::new());
    let selected = Date::new(2020, 2, 3).expect("February 3, 2020");
    let initial_day = cx.input(Some(selected));
    let initial_range = cx.input(Some(DateRange { start: selected, end: Some(selected.add_days(7)) }));
    let (range, disabled, invalid) = (cx.input(false), cx.input(false), cx.input(false));
    let range_value = move |layout| if layout > 1 { initial_range } else { days };
    let single_value = move |example: u8, layout| match example {
        4..=12 => samples[usize::from(example - 4)],
        _ if layout > 1 => initial_day,
        _ => value,
    };
    let many = cx.input(false);
    let (duration, example) = (cx.input(0u8), cx.input(0u8));
    // How many months, and where the selected one opens: the first
    // example's alone, the others say so themselves.
    let arranged = cx.input(0u8);
    let layout = move |cx: &rx::Ctx<'b>| if cx[example] == 0 { cx[arranged] } else { 0 };
    // The month shown, kept here: the calendar turns it, and so does the
    // app's Today button.
    let shown = cx.input(today);
    let june = cx.input(Date::new(2019, 6, 5).expect("June 5, 2019"));
    let april = cx.input(Date::new(2026, 4, 1).expect("April 1, 2026"));
    // The limited range is a range whatever the others are.
    let ranged = move |cx: &rx::Ctx<'b>| cx[range] || cx[example] == 3;
    let several = move |cx: &rx::Ctx<'b>| cx[many] && cx[example] != 3;
    let showing = move |cx: &rx::Ctx<'b>| [shown, june, april, shown].get(usize::from(cx[example])).copied().unwrap_or(shown);
    let durations = [CalendarDuration::Month, CalendarDuration::Days(2), CalendarDuration::Days(3), CalendarDuration::Weeks(1), CalendarDuration::Weeks(2)];
    let turns = cx.input(0usize);
    let marks_invalid = invalid;
    let canvas = rx::column().gap_3().w_full().max_w(px(280.0)).items_start()
        .child(dynamic(move |cx| match cx[example] {
            // These samples own their zone, selection or references: only a
            // setting they use may rebuild them. They follow Invalid inside.
            example @ 13.. => (0, example != 15 && cx[range], false, example, false, 0),
            8 => (0, false, false, 8, false, 0),
            example => (cx[sunday], ranged(cx), cx[invalid], example, several(cx), layout(cx)),
        }, move |cx, (sunday, range, invalid, example, many, layout)| {
            let first = if sunday == 1 { Weekday::Sunday } else { Weekday::Monday };
            if example >= 13 { return zoned_calendar(cx, example, range, disabled.within(), marks_invalid.within()); }
            let value = single_value(example, layout);
            let days = range_value(layout);
            if example >= 9 {
                let (year, period, offset, count) = match example {
                    9 => (2022, 0, 0, 1),
                    10 => (2023, 0, 13, 1),
                    11 => (2023, 6, 13, 3),
                    _ => (2022, 0, 4, 1),
                };
                return calendar_states(Calendar::new(value), disabled, invalid).calendar_system(RetailCalendar).today(today)
                    .month(RetailCalendar::period_start(year, period).add_days(offset))
                    .first_day_of_week(Weekday::Sunday).visible_months(count).id(Ids::Control).into();
            }
            if example == 8 {
                let label = cx.node_ref();
                let described = cx.node_ref();
                let details = cx.node_ref();
                let visible = cx.input(true);
                return rx::column().gap_2()
                    .child(rx::show(move |cx| cx[visible]).then_element(move |_| rx::div().role(Role::Text)
                        .node_ref(label).child(rx::label(CalendarSample::Booking))))
                    .child(rx::show(move |cx| cx[visible]).then_element(move |_| rx::div().role(Role::Text)
                        .node_ref(described).child(rx::label(CalendarSample::Description))))
                    .child(dynamic(move |cx| cx[marks_invalid], move |_, invalid| calendar_states(Calendar::new(value.within()), disabled.within(), invalid)
                        .today(today).id(Ids::Control).label(M::CalendarAppointmentDate)
                        .description(CalendarSample::DefaultDescription).labelled_by_ref(label.within())
                        .described_by_ref(described.within()).details_ref(details.within()).into()))
                    .child(rx::show(move |cx| cx[visible]).then_element(move |_| rx::column().role(Role::Group)
                        .node_ref(details).aria_label(CalendarSample::Details)
                        .child(rx::div().role(Role::Heading(2)).child(rx::label(CalendarSample::Details)))
                        .child(rx::label(CalendarSample::Rules))))
                    .child(rx::show(move |cx| cx[visible]).then(move |_| Button::new(CalendarSample::Hide).outline()
                        .on_click(move |cx| cx[visible] = false).into())).into();
            }
            if example >= 4 {
                let maximum = Date::new(2026, 6, 30).expect("June 30, 2026");
                let minimum = Date::new(2020, 6, 30).expect("June 30, 2020");
                let calendar = calendar_states(Calendar::new(value), disabled, invalid).today(today).first_day_of_week(first).id(Ids::Control);
                return match example {
                    4 => calendar.month(maximum).max_date(maximum).into(),
                    5 => calendar.month(minimum).min_date(minimum).into(),
                    6 => calendar.month(maximum).min_date(minimum).max_date(maximum).into(),
                    _ => calendar.month(Date::new(2025, 2, 1).expect("February 1, 2025"))
                        .min_date(Date::new(2024, 8, 3).expect("August 3, 2024"))
                        .max_date(Date::new(2025, 2, 3).expect("February 3, 2025")).into(),
                };
            }
            if layout == 1 {
                let april = Date::new(2026, 4, 1).expect("April 1, 2026");
                return if range {
                    calendar_states(Calendar::new(days), disabled, invalid).month(april).today(today).visible_months(2).label(M::CalendarTripDates).into()
                } else {
                    calendar_states(Calendar::new(value), disabled, invalid).month(april).today(today).visible_months(2).label(M::CalendarAppointmentDate).into()
                };
            }
            if layout > 1 {
                let alignment = match layout {
                    2 => CalendarSelectionAlignment::Start,
                    3 => CalendarSelectionAlignment::Center,
                    _ => CalendarSelectionAlignment::End,
                };
                return if range {
                    calendar_states(Calendar::new(days), disabled, invalid).today(today).visible_months(3).selection_alignment(alignment).into()
                } else {
                    calendar_states(Calendar::new(value), disabled, invalid).today(today).visible_months(3).selection_alignment(alignment).into()
                };
            }
            let shown = [shown, june, april, shown][usize::from(example)];
            if many {
                let mut calendar = Calendar::new(separate).today(today).first_day_of_week(first).visible_month(shown)
                    .visible_duration_with(move |cx| durations[usize::from(cx[duration])])
                    .disabled(move |cx| cx[disabled]).on_month_change(move |cx, _| cx[turns] += 1);
                if invalid { calendar = calendar.error(M::InvalidValue); }
                calendar.into()
            } else if range {
                let mut calendar = Calendar::new(days).today(today).first_day_of_week(first).visible_month(shown)
                    .visible_duration_with(move |cx| durations[usize::from(cx[duration])])
                    .disabled(move |cx| cx[disabled]).on_month_change(move |cx, _| cx[turns] += 1);
                if example == 3 { calendar = calendar.unavailable_range_end(|start, end| end.days_since(start).abs() > 7); }
                if invalid { calendar = calendar.error(M::InvalidValue); }
                calendar.into()
            } else {
                let mut calendar = Calendar::new(value).today(today).first_day_of_week(first).visible_month(shown)
                    .visible_duration_with(move |cx| durations[usize::from(cx[duration])])
                    .disabled(move |cx| cx[disabled]).disabled_dates(|day| day.day() == 15)
                    .on_month_change(move |cx, _| cx[turns] += 1);
                if invalid { calendar = calendar.error(M::InvalidValue); }
                calendar.into()
            }
        }))
        .child(rx::div().id(Ids::Subject).text_sm()
            .style_with(move |cx, s| if cx[example] >= 13 { s.hidden() } else { s })
            .child(rx::text(move |cx| {
            use craft_ui::rx::components::DateValue;
            let picked = if cx[example] < 4 && layout(cx) == 0 && several(cx) { cx[separate].written() }
                else if cx[example] < 4 && ranged(cx) { cx[range_value(layout(cx))].written() }
                else { cx[single_value(cx[example], layout(cx))].written() };
            picked.map_or(M::NothingPicked, M::Picked)
        })))
        .child(rx::row().w_full().flex_wrap().gap_2().items_center()
            .style_with(move |cx, s| if cx[example] >= 4 { s.hidden() } else { s })
            .child(rx::show(move |cx| layout(cx) == 0).then(move |_| Button::new(M::TodayButton).outline()
                .with_size(craft_ui::components::Size::Small).on_click(move |cx| {
                    let shown = [shown.within(), june.within(), april.within(), shown.within()]
                        .get(usize::from(cx[example.within()])).copied().unwrap_or(shown.within());
                    cx[shown] = today;
                }).into()))
            .child(rx::show(move |cx| ranged(cx) && (layout(cx) != 0 || !several(cx))).then(move |_| Button::new(M::ResetDates).outline()
                .with_size(craft_ui::components::Size::Small).on_click(move |cx| {
                    let turned = cx[example.within()] == 0 && cx[arranged.within()] > 1;
                    let selected = if turned { initial_range.within() } else { days.within() };
                    cx[selected] = None;
                }).into()))
            .child(rx::div().id(Ids::Value).min_w_0().flex_1().text_sm().text_color(colors().muted_foreground)
                .style_with(move |cx, s| if layout(cx) == 0 { s } else { s.hidden() })
                .child(rx::text(move |cx| M::MonthShown(craft_ui::intl::date_part(cx[showing(cx)], DatePart::MonthYear), cx[turns])))))
        .into();
    let code = cx.derive(move |cx| {
        let (example, layout) = (cx[example], layout(cx));
        let states = format!("{}{}", if cx[disabled] { "\n    .disabled(|_| true)" } else { "" }, if cx[invalid] { "\n    .error(\"Enter a valid value.\")" } else { "" });
        let first = if cx[sunday] == 1 { "Sunday" } else { "Monday" };
        let bounded = |month: &str, bounds: &str| format!("Calendar::new(day).today(today)\n    .month(Date::new({month})?)\n    .first_day_of_week(Weekday::{first}){bounds}{states}");
        let retail = |month: &str, count: &str| format!("Calendar::new(day).calendar_system(RetailCalendar).today(today)\n    .month(Date::new({month})?)\n    .first_day_of_week(Weekday::Sunday){count}{states}");
        let picks_range = ranged(cx) && !(4..13).contains(&example) && example != 15;
        let empty = if picks_range { "let days = cx.input(None::<DateRange>);" } else { "let day = cx.input(None::<Date>);" };
        match example {
            4 => return bounded("2026, 6, 30", "\n    .max_date(Date::new(2026, 6, 30)?)"),
            5 => return bounded("2020, 6, 30", "\n    .min_date(Date::new(2020, 6, 30)?)"),
            6 => return bounded("2026, 6, 30", "\n    .min_date(Date::new(2020, 6, 30)?)\n    .max_date(Date::new(2026, 6, 30)?)"),
            7 => return bounded("2025, 2, 1", "\n    .min_date(Date::new(2024, 8, 3)?)\n    .max_date(Date::new(2025, 2, 3)?)"),
            8 => return format!("Calendar::new(day).today(today).label(\"Appointment date\")\n    .description(\"Use the calendar to pick an appointment.\")\n    .labelled_by_ref(heading).described_by_ref(help).details_ref(guidelines){states}"),
            9 => return retail("2022, 1, 30", ""),
            10 => return retail("2023, 2, 11", ""),
            11 => return retail("2023, 8, 12", ".visible_months(3)"),
            12 => return retail("2022, 2, 3", ""),
            13.. => {
                let value = match example {
                    15 => "let day = cx.input(ZonedDateTime::at(Date::new(2026, 12, 25)?, 9, 0, 0, &new_york));",
                    16 if !picks_range => "let day = cx.input(Some(Date::new(2026, 12, 25)?));",
                    _ => empty,
                };
                let zone = match example { 13 => "Some(TimeZone::parse(\"Europe/Berlin\")?)", 14 => "Some(TimeZone::parse(\"America/New_York\")?)", _ => "None::<TimeZone>" };
                return format!("{value}\nlet zone = cx.input({zone});\nCalendar::new({})\n    .now_with(move |_| now.clone())\n    .time_zone_with(move |cx| cx[zone].clone()){states}", if picks_range { "days" } else { "day" });
            }
            _ => {}
        }
        let picked = if picks_range { "days" } else { "day" };
        if layout == 1 {
            return format!("{empty}\nCalendar::new({picked}).today(today)\n    .month(Date::new(2026, 4, 1)?).visible_months(2)\n    .label(\"{}\"){states}", if picks_range { "Trip dates" } else { "Appointment date" });
        }
        if layout > 1 {
            let value = if picks_range { "let start = Date::new(2020, 2, 3)?;\nlet days = cx.input(Some(DateRange { start, end: Some(start.add_days(7)) }));" } else { "let day = cx.input(Some(Date::new(2020, 2, 3)?));" };
            return format!("{value}\nCalendar::new({picked}).today(today)\n    .visible_months(3)\n    .selection_alignment(CalendarSelectionAlignment::{}){states}", ["Start", "Center", "End"][usize::from(layout - 2)]);
        }
        let (value, picked) = if several(cx) { ("let days = cx.input(Vec::<Date>::new());", "days") } else { (empty, picked) };
        let rule = if several(cx) || picks_range && example != 3 { "" } else if picks_range { "\n    .unavailable_range_end(|start, end| end.days_since(start).abs() > 7)" } else { "\n    .disabled_dates(|day| day.day() == 15)" };
        format!(
            "{value}\nlet month = cx.input({});\nCalendar::new({picked})\n    .today(Date::new(2026, 9, 17)?)\n    .first_day_of_week(Weekday::{first})\n    .visible_month(month)\n    .visible_duration(CalendarDuration::{:?}){rule}\n    .on_month_change(|cx, first| …){states}",
            match example { 1 => "Date::new(2019, 6, 5)?", 2 => "Date::new(2026, 4, 1)?", _ => "today" },
            durations[usize::from(cx[duration])],
        )
    });
    // Several calendars have the month, the weeks or the value of their own.
    let turned = move |cx: &rx::Ctx<'b>| cx[example] < 4 && layout(cx) == 0;
    Parts { canvas, code, controls: alloc::vec![
        choice(example, Arg::Sample, &[M::CalendarSeptember.into(), M::CalendarJune.into(), M::CalendarApril.into(),
            M::CalendarLimitedRange.into(), CalendarSample::Maximum.into(), CalendarSample::Minimum.into(),
            CalendarSample::Both.into(), CalendarSample::CrossYear.into(), CalendarSample::References.into(),
            CalendarSample::Retail.into(), CalendarSample::RetailYear.into(), CalendarSample::RetailQuarter.into(),
            CalendarSample::RetailAppointment.into(), CalendarSample::Berlin.into(), CalendarSample::NewYork.into(),
            CalendarSample::ZonedAppointment.into(), CalendarSample::DateOnlyAppointment.into()] as &[Text]),
        choice(arranged, Arg::GridLayout, &[M::CalendarSingleMonth, M::CalendarNamedMonths, M::CalendarSelectedFirst, M::CalendarSelectedCenter, M::CalendarSelectedLast]).when(move |cx| cx[example] == 0),
        // Two or three days are of no week.
        choice(sunday, Arg::FirstDay, &[M::WeekFromMonday, M::WeekFromSunday]).when(move |cx| cx[example] < 8 && layout(cx) == 0 && !(turned(cx) && matches!(cx[duration], 1 | 2))),
        choice(duration, Arg::Kind, &[M::CalendarMonth, M::CalendarTwoDays, M::CalendarThreeDays, M::CalendarOneWeek, M::CalendarTwoWeeks]).when(turned),
        bool_arg(range, Arg::Range).when(move |cx| match cx[example] { 0..=2 => layout(cx) != 0 || !cx[many], example => matches!(example, 13 | 14 | 16) }),
        bool_arg(many, Arg::PickMany).when(move |cx| turned(cx) && cx[example] != 3), bool_arg(disabled, Arg::Disabled), bool_arg(invalid, Arg::Invalid)] }
}

pub(super) const TOKEN_FIELD: Spec = Spec {
    group: Group::Inputs, title: M::TokenFieldStory, name: "Token field", key: "token field mention tag chip text", icon: GalleryIcon::TokenField, about: M::TokenFieldAbout,
    parts: token_field,
};

/// The token field's samples: a mention in a sentence, two side by side,
/// Hebrew around a token, nothing.
fn token_sample(at: u8) -> alloc::vec::Vec<Segment> {
    match at {
        0 => alloc::vec![Segment::text("Ask "), Segment::token("@ada"), Segment::text(" to review")],
        1 => alloc::vec![Segment::token("@ada"), Segment::token("@grace"), Segment::text(" review")],
        2 => alloc::vec![Segment::text("שלום "), Segment::token("@ada"), Segment::text(" עולם")],
        _ => alloc::vec![],
    }
}

/// Mentions: `@` and what follows it, up to a space typed after it.
fn mentions(text: &str) -> alloc::vec::Vec<(usize, usize)> {
    let mut out = alloc::vec::Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find('@').map(|i| i + from) {
        let end = text[at..].find(char::is_whitespace).map(|i| i + at);
        match end { Some(end) if end > at + 1 => { out.push((at, end)); from = end; } Some(end) => from = end, None => break }
    }
    out
}

/// A comma closes the current tag, excluding its surrounding spaces.
fn comma_tags(text: &str) -> alloc::vec::Vec<(usize, usize)> {
    let mut start = 0;
    let mut tags = alloc::vec::Vec::new();
    for part in text.split_inclusive(',') {
        if let Some(tag) = part.strip_suffix(',') {
            let trimmed = tag.trim();
            if !trimmed.is_empty() {
                let from = start + tag.len() - tag.trim_start().len();
                tags.push((from, from + trimmed.len()));
            }
        }
        start += part.len();
    }
    tags
}

fn token_field<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let sample = cx.input(0u8);
    let value = cx.input(token_sample(0));
    let (multiline, read_only, disabled, keys) = (cx.input(false), cx.input(false), cx.input(false), cx.input(0u8));
    let other = cx.input(String::new());
    cx.effect(move |cx| cx[sample], move |cx, at| { let v = token_sample(at); if cx[value] != v { cx[value] = v; } });
    let args = move |cx: &rx::Ctx<'b>| (cx[multiline] && cx[sample] != 4, cx[disabled], cx[keys], cx[sample] == 4);
    let canvas = rx::div().w_full().max_w(px(420.0)).gap_3()
        .child(dynamic(args, move |cx, (multiline, off, keys, wrapping_tags)| {
            let field = cx.node_ref();
            let label = if wrapping_tags { M::TagsLabel } else { M::MessageLabel };
            let mut f = TokenField::new(value).label(label.clone()).id(Ids::Subject).read_only_with(move |cx| cx[read_only])
                .with_input(move |input| {
                    let input = input.node_ref(field);
                    if wrapping_tags { input.grows_to(12) } else { input }
                });
            f = if wrapping_tags { f.tokenize(comma_tags) } else { f.description(M::MentionHint).placeholder(M::WriteMessage).tokenize(mentions) };
            if multiline { f = f.multiline(3); }
            if off { f = f.disabled(|_| true); }
            if keys > 0 { f = f.mac_keys(keys == 1); }
            let field_view: rx::View<'_> = if wrapping_tags {
                rx::div().w(px(125.0)).h(px(60.0)).scroll_y().id(Ids::Scroller).child(f).into()
            } else { f.into() };
            rx::div().flex_col().gap_3()
                .child(rx::div().id(Ids::Control).child(Label::new(label).for_control(field)))
                .child(field_view).into()
        }))
        .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| Text::data(cx[value].iter().map(|s| match s {
            Segment::Text(t) => t.clone(),
            Segment::Token(t) => format!("[{t}]"),
        }).collect::<String>()))))
        .child(TextInput::new(other).label(M::OtherField).id(Ids::Count).on_change(move |cx, t| cx[value] = alloc::vec![Segment::text(t.clone())]))
        .into();
    let code = cx.derive(move |cx| {
        let states = format!("{}{}{}", if cx[read_only] { "\n    .read_only_with(|_| true)" } else { "" }, if cx[disabled] { "\n    .disabled(|_| true)" } else { "" },
            ["", "\n    .mac_keys(true)", "\n    .mac_keys(false)"][cx[keys] as usize]);
        if cx[sample] == 4 {
            return format!("let tags = cx.input(Vec::<Segment>::new());\ndiv().w(px(125.0)).h(px(60.0)).scroll_y().child({})", format!("TokenField::new(tags).label(\"Tags\").tokenize(comma_tags)\n    .with_input(|input| input.grows_to(12)){states}").replace('\n', "\n    "));
        }
        let sample = token_sample(cx[sample]).iter().map(|s| match s {
            Segment::Text(t) => format!("Segment::text({t:?})"),
            Segment::Token(t) => format!("Segment::token({t:?})"),
        }).collect::<alloc::vec::Vec<_>>().join(", ");
        let mut s = format!("let message = cx.input(vec![{sample}]);\nTokenField::new(message).label(\"Message\")\n    .description(\"Type @ and a name, then a space.\")\n    .placeholder(\"Write a message; @ mentions someone\")\n    .tokenize(mentions)");
        if cx[multiline] { s += "\n    .multiline(3)"; }
        s + &states
    });
    Parts { canvas, code, controls: alloc::vec![
        choice(sample, Arg::Sample, &[M::SampleMention, M::SampleAdjacent, M::SampleHebrew, M::SampleEmpty, M::SampleWrappingTags]),
        bool_arg(multiline, Arg::Multiline).when(move |cx| cx[sample] != 4), bool_arg(read_only, Arg::ReadOnly), bool_arg(disabled, Arg::Disabled),
        choice(keys, Arg::KeysOf, &[M::PlatformKeys, M::MacKeys, M::WindowsKeys]),
    ] }
}

pub(super) const SEARCH_FIELD: Spec = Spec {
    group: Group::Inputs, title: M::SearchFieldStory, name: "Search field", key: "search field searchbox query clear text input", icon: GalleryIcon::SearchField, about: M::SearchFieldAbout,
    parts: search_field,
};

fn search_field<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let query = cx.input(String::new());
    let cleared = cx.input(0usize);
    let searched = cx.input(String::new());
    let read_only = cx.input(false);
    let required = cx.input(false);
    let submitted = cx.input(0u64);
    let canvas = rx::div().w_full().max_w(px(360.0)).gap_3()
        .child(dynamic(move |cx| cx[required], move |_, required| {
            let input = text_input_preset(query.within(), read_only.within(), M::FindContact).search()
                .on_clear(move |cx| cx[cleared] += 1);
            if required {
                Form::new().child(input.required())
                    .child(Button::new(M::SubmitForm).submit())
                    .child(rx::div().id(Ids::Group).child(rx::text(move |cx| M::Submitted(cx[submitted]))))
                    .on_submit(move |cx| cx[submitted] += 1)
                    .into()
            } else {
                input.placeholder(M::NameOrEmail)
                    .on_submit(move |cx| { let q = cx[query].clone(); cx[searched] = q; })
                    .into()
            }
        }))
        .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::ClearedTimes(cx[cleared]))))
        .child(rx::div().id(Ids::Count).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::SearchedFor(cx[searched].clone()))))
        .into();
    let code = cx.derive(move |cx| {
        let input = format!("TextInput::new(query).search()\n    .label(\"Find a contact\")\n    .on_clear(|cx| cx[cleared] += 1){}", if cx[read_only] { "\n    .read_only()" } else { "" });
        let input = if cx[required] {
            format!("Form::new()\n    .child({}\n        .required())\n    .child(Button::new(\"Submit\").submit())\n    .on_submit(|cx| save(cx))", input.replace('\n', "\n    "))
        } else {
            format!("{input}\n    .placeholder(\"Name or email\")\n    .on_submit(|cx| search(cx))")
        };
        format!("let query = cx.input(String::new());\n{input}")
    });
    Parts { canvas, code, controls: alloc::vec![bool_arg(read_only, Arg::ReadOnly), bool_arg(required, Arg::Required)] }
}

pub(super) const SELECT: Spec = Spec {
    group: Group::Inputs, title: M::SelectStory, name: "Select", key: "select dropdown picker options", icon: GalleryIcon::Select, about: M::SelectAbout,
    parts: select,
};

fn select<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let chosen = cx.input(None::<String>);
    let several = cx.input(alloc::vec::Vec::<String>::new());
    let (searchable, clearable, disabled, many) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let (empty, allows_empty, closing, auto_focus) = (cx.input(false), cx.input(false), cx.input(0u8), cx.input(false));
    let (required, submitted) = (cx.input(false), cx.input(0u64));
    let isolate = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| (cx[searchable], cx[clearable], cx[disabled], cx[many], cx[empty], cx[allows_empty], cx[closing], cx[auto_focus], cx[required], cx[isolate]);
    let canvas = rx::div().w_full().max_w(px(320.0)).gap_3()
        .child(dynamic(args, move |cx, (search, clear, off, many, empty, allow, closing, auto, required, isolate)| {
            let trigger = cx.node_ref();
            let items: alloc::vec::Vec<String> = if empty { alloc::vec![] } else { LANGUAGES.map(String::from).to_vec() };
            let label = rx::div().id(Ids::Control).child(Label::new(M::Language).for_control(trigger));
            macro_rules! dress { ($s:expr) => {{
                let s = $s.items(items).placeholder(M::PickLanguage).accessibility_label(M::Language).searchable(search).id(Ids::Subject).node_ref(trigger).w_full();
                let s = if clear { s.clearable() } else { s };
                let s = if allow { s.allows_empty() } else { s };
                let s = match closing { 1 => s.close_on_select(false), 2 => s.close_on_select(true), _ => s };
                let s = if auto { s.auto_focus() } else { s };
                let s = if required { s.required() } else { s };
                let s = if isolate { s.isolate_accessibility() } else { s };
                if off { s.disabled(|_| true).into_view() } else { s.into_view() }
            }}; }
            let select = if many { dress!(Select::labeled(several, |_, s: &String| Text::data(s.clone()))) } else { dress!(Select::labeled(chosen, |_, s: &String| Text::data(s.clone()))) };
            let field = rx::div().flex_col().gap_1p5().child(label).child(select);
            if required {
                Form::new().child(field)
                    .child(rx::row().gap_2().child(Button::new(M::SubmitForm).submit())
                        .child(Button::new(craft_ui::strings::KitMessage::Clear).outline().on_click(move |cx| {
                            cx[chosen] = None;
                            cx[several].clear();
                        })))
                    .child(rx::div().id(Ids::Count).child(rx::text(move |cx| M::Submitted(cx[submitted]))))
                    .on_submit(move |cx| cx[submitted] += 1)
                    .into()
            } else {
                field.into()
            }
        }))
        .child(rx::show(move |cx| cx[isolate]).then(|_| Button::new(M::SelectLanguageHelp).outline().into()))
        .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground)
            .child(rx::text(move |cx| if cx[many] {
                if cx[several].is_empty() { M::NothingChosen } else { M::Chosen(cx[several].join(", ")) }
            } else {
                match &cx[chosen] { Some(name) => M::Chosen(name.clone()), None => M::NothingChosen }
            })))
        .into();
    let code = cx.derive(move |cx| {
        let mut s = String::from(if cx[many] { "let languages = cx.input(Vec::<String>::new());\nSelect::new(languages)" } else { "let language = cx.input(None::<String>);\nSelect::new(language)" });
        s += if cx[empty] { ".items(Vec::<String>::new())" } else { ".items(LANGUAGES)" };
        s += "\n    .placeholder(\"Pick a language\").accessibility_label(\"Language\")";
        if cx[searchable] { s += "\n    .searchable(true)"; }
        if cx[clearable] { s += "\n    .clearable()"; }
        if cx[allows_empty] { s += "\n    .allows_empty()"; }
        s += ["", "\n    .close_on_select(false)", "\n    .close_on_select(true)"][cx[closing] as usize];
        if cx[auto_focus] { s += "\n    .auto_focus()"; }
        if cx[disabled] { s += "\n    .disabled(|_| true)"; }
        if cx[required] { s += "\n    .required()"; }
        if cx[isolate] { s += "\n    .isolate_accessibility()"; }
        if cx[required] {
            let (made, select) = s.split_once('\n').expect("the value's line");
            s = format!("{made}\nForm::new()\n    .child({})\n    .child(Button::new(\"Submit\").submit())\n    .on_submit(|cx| save(cx))", select.replace('\n', "\n    "));
        }
        s
    });
    Parts { canvas, code, controls: alloc::vec![
        // Without rows there is nothing to search, choose or clear.
        bool_arg(searchable, Arg::Searchable).when(move |cx| !cx[empty]), bool_arg(clearable, Arg::Clearable).when(move |cx| !cx[empty]), bool_arg(disabled, Arg::Disabled), bool_arg(many, Arg::PickMany),
        bool_arg(empty, Arg::Empty), bool_arg(allows_empty, Arg::AllowsEmpty).when(move |cx| cx[empty] || cx[searchable]),
        choice(closing, Arg::Closing, &[M::ClosingUsual, M::ClosingStays, M::ClosingCloses]).when(move |cx| !cx[empty]), bool_arg(auto_focus, Arg::AutoFocus), bool_arg(required, Arg::Required), bool_arg(isolate, Arg::IsolateAccessibility),
    ] }
}

// Open each formatting demo on the example matching the gallery language.
// All other regions remain selectable, including in the English test suite.
fn initial_locale(regions: &[&str]) -> u8 {
    let region = craft_ui::intl::region().tag();
    let primary = region.split('-').next();
    regions.iter().position(|r| r.split('-').next() == primary).unwrap_or(0) as u8
}

/// `code` in the region the story's language control says.
fn regional_code(region: &str, code: &str) -> String {
    format!("env::provide(env::Region, language!({region:?}), |_|\n    {}\n)", code.replace('\n', "\n    "))
}

pub(super) const NUMBER_INPUT: Spec = Spec {
    group: Group::Inputs, title: M::NumberInputStory, name: "Number input", key: "number numeric amount decimal", icon: GalleryIcon::NumberInput, about: M::NumberInputAbout,
    parts: number_input,
};

#[messages]
pub enum NumberSample {
    #[text("Decimal")] Decimal,
    #[text("Empty field")] Empty,
    #[text("Localized digits")] Localized,
    #[text("Percent unit")] PercentUnit,
    #[text("Percentage")] Percentage,
    #[text("Currency")] Currency,
    #[text("Arabic days")] ArabicDays,
    #[text("Range validation")] Validate,
    #[text("Spoken units")] Spoken,
    #[text("Sindhi")] Sindhi,
    #[text("Urdu with Arabic digits")] Urdu,
    #[text("Punjabi with Arabic digits")] Punjabi,
    #[text("Persian (Iran)")] Persian,
    #[text("Set to 42")] Set42,
    #[text("Set to 200")] Set200,
    #[text("Set to 1,024")] Set1024,
    #[text("Set to 2")] Set2,
}

fn number_input<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::intl::{Language, PluralCategory, Quantity, plural};
    let amount = cx.input(Some(12.5f64));
    let empty = cx.input(None::<f64>);
    let regional = cx.input(Some(1234.5f64));
    let percent_unit = cx.input(Some(1.0f64));
    let percent = cx.input(Some(0.05f64));
    let days = cx.input(Some(0.0f64));
    let width = cx.input(Some(20.0f64));
    let units = cx.input(Some(-2.0f64));
    let submissions = cx.input(0u64);
    let regions = ["en-US", "de-DE", "sd", "ur-u-nu-arab", "pa-u-nu-arab", "fr-FR", "fa-IR", "es-ES", "ar-EG"];
    let own = initial_locale(&regions);
    let (sample, region, digits) = (cx.input(0u8), cx.input(own), cx.input(1u8));
    let (stepping, readonly, grouping, invalid, disabled) = (cx.input(false), cx.input(false), cx.input(true), cx.input(false), cx.input(false));
    // The others' amounts are too small to have a thousand, and so is the
    // first while it stays below a hundred or takes no typing.
    let grouped = move |cx: &rx::Ctx<'b>| matches!(cx[sample], 2 | 5) || cx[sample] == 0 && !cx[stepping] && !cx[readonly];
    let values = [amount, empty, regional, percent_unit, percent, regional, days, width, units];
    let canvas = rx::div().w_full().max_w(px(240.0)).gap_3()
        .child(dynamic(move |cx| (cx[sample], cx[region], cx[digits], cx[stepping], cx[grouping]), move |_, (sample, region, digits, stepping, grouping)| {
            let locale = regions[region as usize];
            let locale = if sample == 6 { "ar-AE" } else { locale };
            let region = Language::parse(locale).expect("the story supplies valid regions");
            let unit_region = region.clone();
            craft_ui::env::provide(craft_ui::env::Region, region, move |_| -> rx::View<'_> {
                let value = values[sample as usize];
                let number = NumberInput::new(value).label(M::Amount).id(Ids::Subject)
                    .read_only_with(move |cx| cx[readonly]).disabled(move |cx| cx[disabled])
                    .error(move |cx| cx[invalid].then(|| M::InvalidValue.into()));
                if sample == 1 { return number.into(); }
                let number = number.fraction_digits([0, 2][digits as usize]).grouping(grouping).placeholder(M::Amount);
                match sample {
                    2 => number.stepper(0.0, 10_000_000_000_000.0, 0.1).into(),
                    3 => number.stepper(1.0, 99.0, 1.0).fraction_digits(0).number_affixes("", "%").into(),
                    4 => number.fraction_digits(0).percentage().into(),
                    5 => number.stepper(0.0, 10_000_000_000_000.0, 0.01).fraction_digits(2).number_affixes("$", "").into(),
                    6 => number.stepper(0.0, 90.0, 1.0).fraction_digits(0).format_value(move |value, digits| {
                        match plural(&unit_region, Quantity::decimal(value, 0).expect("the stepper's values are finite")) {
                            PluralCategory::One => String::from("يوم"),
                            PluralCategory::Two => String::from("يومان"),
                            PluralCategory::Few => format!("{digits} أيام"),
                            _ => format!("{digits} يوم"),
                        }
                    }).into(),
                    7 => Form::new().child(number.stepper(10.0, 50.0, 10.0).fraction_digits(0).required().validate_step())
                        .child(Button::new(M::SubmitForm).submit())
                        .on_submit(move |cx| cx[submissions] += 1).into(),
                    8 => number.stepper(-10.0, 10.0, 1.0).fraction_digits(0)
                        .format_value_text(|value| format!("{value} items")).into(),
                    _ if stepping => number.stepper(0.0, 100.0, 0.5).into(),
                    _ => number.into(),
                }
            })
        }))
        .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground)
            .child(rx::text(move |cx| cx[values[cx[sample] as usize]].map_or(M::NothingChosen, |value| M::Chosen(format!("{value}"))))))
        .child(rx::show(move |cx| matches!(cx[sample], 2 | 5)).then(move |_| rx::row().gap_2().flex_wrap()
            .child(Button::new(NumberSample::Set42).outline().on_click(move |cx| cx[regional] = Some(42.0)))
            .child(Button::new(NumberSample::Set200).outline().on_click(move |cx| cx[regional] = Some(200.0)))
            .child(Button::new(NumberSample::Set1024).outline().on_click(move |cx| cx[regional] = Some(1024.0))).into()))
        .child(rx::show(move |cx| cx[sample] == 7).then(move |_| rx::div().id(Ids::Count)
            .child(rx::text(move |cx| M::Submitted(cx[submissions]))).into()))
        .child(rx::show(move |cx| cx[sample] == 8).then(move |_| Button::new(NumberSample::Set2).outline()
            .on_click(move |cx| cx[units] = Some(2.0)).into()))
        .into();
    let code = cx.derive(move |cx| {
        let digits = [0, 2][cx[digits] as usize];
        let configuration = match cx[sample] {
            1 => String::new(),
            2 => format!("\n    .stepper(0.0, 10_000_000_000_000.0, 0.1).fraction_digits({digits})"),
            3 => String::from("\n    .stepper(1.0, 99.0, 1.0).fraction_digits(0)\n    .number_affixes(\"\", \"%\")"),
            4 => String::from("\n    .fraction_digits(0).percentage()"),
            5 => String::from("\n    .stepper(0.0, 10_000_000_000_000.0, 0.01).fraction_digits(2)\n    .number_affixes(\"$\", \"\")"),
            6 => String::from("\n    .stepper(0.0, 90.0, 1.0).fraction_digits(0)\n    .format_value(|value, digits| arabic_days(value, digits))"),
            7 => String::from("\n    .stepper(10.0, 50.0, 10.0).fraction_digits(0)\n    .required().validate_step()"),
            8 => String::from("\n    .stepper(-10.0, 10.0, 1.0).fraction_digits(0)\n    .format_value_text(|value| format!(\"{value} items\"))"),
            _ if cx[stepping] => format!("\n    .stepper(0.0, 100.0, 0.5).fraction_digits({digits})"),
            _ => format!("\n    .fraction_digits({digits})"),
        };
        let mut number = format!("NumberInput::new({}).label(\"Amount\"){configuration}", if cx[sample] == 1 { "cx.input(None::<f64>)" } else { "amount" });
        if cx[sample] != 1 { number += "\n    .placeholder(\"Amount\")"; }
        if !cx[grouping] && grouped(cx) { number += "\n    .grouping(false)"; }
        if cx[readonly] { number += "\n    .read_only_with(|_| true)"; }
        if cx[disabled] { number += "\n    .disabled(|_| true)"; }
        if cx[invalid] { number += "\n    .error(|_| Some(\"Enter a valid value.\".into()))"; }
        if cx[sample] == 7 { number = format!("Form::new()\n    .child({})\n    .child(Button::new(\"Submit\").submit())\n    .on_submit(|cx| save(cx))", number.replace('\n', "\n    ")); }
        if cx[sample] == 6 { regional_code("ar-AE", &number) }
        else if cx[region] != own { regional_code(regions[cx[region] as usize], &number) }
        else { number }
    });
    Parts { canvas, code, controls: alloc::vec![
        choice(sample, Arg::Sample, &[NumberSample::Decimal, NumberSample::Empty, NumberSample::Localized, NumberSample::PercentUnit,
            NumberSample::Percentage, NumberSample::Currency, NumberSample::ArabicDays, NumberSample::Validate, NumberSample::Spoken]),
        choice(region, Arg::Language, &[M::DateEnglish.into(), M::DateGerman.into(), NumberSample::Sindhi.into(),
            NumberSample::Urdu.into(), NumberSample::Punjabi.into(), M::DateFrench.into(), NumberSample::Persian.into(), M::DateSpanish.into(), M::DateArabic.into()] as &[Text]).when(move |cx| cx[sample] != 6),
        choice(digits, Arg::Digits, &[M::NoDecimals, M::TwoDecimals]).when(move |cx| matches!(cx[sample], 0 | 2)), bool_arg(stepping, Arg::Step).when(move |cx| cx[sample] == 0),
        bool_arg(readonly, Arg::ReadOnly), bool_arg(grouping, Arg::Multiple).when(grouped), bool_arg(invalid, Arg::Invalid), bool_arg(disabled, Arg::Disabled),
    ] }
}

pub(super) const OTP_INPUT: Spec = Spec {
    group: Group::Inputs, title: M::OtpStory, name: "One-time code", key: "otp one-time code verification pin", icon: GalleryIcon::OtpInput, about: M::OtpAbout,
    parts: otp_input,
};

fn otp_input<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let code = cx.input(String::new());
    let (length, masked) = (cx.input(0u8), cx.input(false));
    let canvas = rx::div().gap_3()
        .child(dynamic(move |cx| (cx[length], cx[masked]), move |_, (length, masked)| {
            let o = OtpInput::new(code).length([4, 6][length as usize]).label(M::VerifyCode).id(Ids::Subject);
            if masked { o.masked().into() } else { o.into() }
        }))
        .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::Chosen(cx[code].clone()))))
        .into();
    let code = cx.derive(move |cx| format!("OtpInput::new(code).length({}).label(\"Verification code\"){}", [4, 6][cx[length] as usize], if cx[masked] { ".masked()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![choice(length, Arg::Length, &[M::Four, M::Six]), bool_arg(masked, Arg::Masked)] }
}

pub(super) const TIME_FIELD: Spec = Spec {
    group: Group::Inputs, title: M::TimeFieldStory, name: "Time field", key: "time clock hour minute", icon: GalleryIcon::TimeField, about: M::TimeFieldAbout,
    parts: time_field,
};

#[messages]
pub enum TimeLocaleMsg {
    #[text("Use Hebrew as the system language")] UseHebrew,
    #[text("Use Portuguese as the system language")] UsePortuguese,
    #[text("Local time")] LocalTime,
}

craft_ui::translations! { pub LocaleFrench for TimeLocaleMsg as "fr-FR" {
    TimeLocaleMsg::UseHebrew => "Utiliser l’hébreu comme langue du système",
    TimeLocaleMsg::UsePortuguese => "Utiliser le portugais comme langue du système",
    TimeLocaleMsg::LocalTime => "Heure locale",
}}

fn locale_time<'b>(cx: &mut rx::Ui<'b>, label: impl Into<Text>, status: Ids) -> rx::View<'b> {
    let time = cx.input(Time::new(9, 30));
    let field = cx.bounds_cell();
    let readout = cx.bounds_cell();
    rx::row().gap_2().items_center()
        .child(rx::div().bounds(field).child(TimeField::new(time).label(label)))
        .child(rx::div().w(px(90.0)).bounds(readout).child(rx::text(move |cx| {
            let tag = craft_ui::env::get(cx, craft_ui::env::Region).tag();
            let direction = if cx[field].x > cx[readout].x { "rtl" } else { "ltr" };
            Text::data(format!("{tag} {direction}"))
        }).id(status))).into()
}

fn locale_preview<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use craft_ui::{env, language};
    let region = env::window(env::Region);
    let layout = env::window(env::Layout);
    env::set_system_language(language!("en-US"));
    cx.on_cleanup(move |_| {
        env::set(env::Region, region);
        env::set(env::Layout, layout);
    });
    rx::column().gap_2()
        .child(Button::new(TimeLocaleMsg::UseHebrew).outline().on_click(|_| env::set_system_language(language!("he-IL"))))
        .child(Button::new(TimeLocaleMsg::UsePortuguese).outline().on_click(|_| env::set_system_language(language!("pt-PT"))))
        .child(locale_time(cx, M::StartTime, Ids::Group))
        .child(env::provide(env::Region, language!("fr-FR"), move |_| {
            env::refine(env::Messages::<TimeLocaleMsg>::KEY, LocaleFrench, move |cx| {
                locale_time(cx, TimeLocaleMsg::LocalTime, Ids::Inner)
            })
        })).into()
}

fn time_field<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let time = cx.input(None::<Time>);
    let (precision, cycle) = (cx.input(0u8), cx.input(1u8));
    let (readonly, disabled, invalid, required) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let languages = ["en-US", "fr-FR", "de-DE", "ar-EG", "zh-TW", "ja-JP", "ko-KR", "es-ES"];
    let own = initial_locale(&languages);
    let locale = cx.input(own);
    let canvas = rx::div().w_full().max_w(px(240.0)).gap_3()
        .child(dynamic(move |cx| (cx[precision], cx[cycle], cx[required], cx[locale]), move |cx, (precision, cycle, required, locale)| {
            if usize::from(locale) == languages.len() { return locale_preview(cx); }
            let region = craft_ui::intl::Language::parse(languages[usize::from(locale)]).expect("the story supplies valid regions");
            craft_ui::env::provide(craft_ui::env::Region, region, move |_| {
                let t = TimeField::new(time).precision([TimePrecision::Minute, TimePrecision::Second][precision as usize])
                    .hour_cycle([HourCycle::H12, HourCycle::H24][cycle as usize]).label(M::StartTime).id(Ids::Subject)
                    .read_only_with(move |cx| cx[readonly]).disabled(move |cx| cx[disabled])
                    .error(move |cx| cx[invalid].then(|| M::InvalidValue.into()));
                if required { t.required() } else { t }
            })
        }))
        .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| match cx[time] {
            Some(t) => M::Chosen(format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second)),
            None => M::NothingChosen,
        })))
        .child(Button::new(M::SetMidnight).outline().on_click(move |cx| cx[time] = Time::new(0, 0)))
        .into();
    let previews = move |cx: &rx::Ctx<'b>| usize::from(cx[locale]) == languages.len();
    let code = cx.derive(move |cx| {
        if previews(cx) {
            return String::from("Button::new(\"Use Hebrew as the system language\").outline()\n    .on_click(|_| env::set_system_language(language!(\"he-IL\")))\nTimeField::new(start).label(\"Start time\")\nenv::provide(env::Region, language!(\"fr-FR\"), |_|\n    TimeField::new(local).label(\"Local time\")\n)");
        }
        let mut field = format!("TimeField::new(start).label(\"Start time\")\n    .precision(TimePrecision::{})\n    .hour_cycle(HourCycle::{})", ["Minute", "Second"][cx[precision] as usize], ["H12", "H24"][cx[cycle] as usize]);
        if cx[readonly] { field += "\n    .read_only_with(|_| true)"; }
        if cx[disabled] { field += "\n    .disabled(|_| true)"; }
        if cx[invalid] { field += "\n    .error(|_| Some(\"Enter a valid value.\".into()))"; }
        if cx[required] { field += "\n    .required()"; }
        if cx[locale] == own { field } else { regional_code(languages[usize::from(cx[locale])], &field) }
    });
    let shown = move |cx: &rx::Ctx<'b>| !previews(cx);
    Parts { canvas, code, controls: alloc::vec![
        choice(locale, Arg::Language, &[M::DateEnglish, M::DateFrench, M::DateGerman, M::DateArabic, M::TimeChinese, M::DateJapanese, M::TimeKorean, M::DateSpanish, M::TimeLocalePreview]),
        choice(precision, Arg::Precision, &[M::Minutes, M::Seconds]).when(shown), choice(cycle, Arg::Cycle, &[M::Clock12, M::Clock24]).when(shown),
        bool_arg(readonly, Arg::ReadOnly).when(shown), bool_arg(disabled, Arg::Disabled).when(shown), bool_arg(invalid, Arg::Invalid).when(shown), bool_arg(required, Arg::Required).when(shown),
    ] }
}

pub(super) const DATE_FIELD: Spec = Spec {
    group: Group::Inputs, title: M::DateFieldStory, name: "Date field", key: "date field day month year typed", icon: GalleryIcon::DateField, about: M::DateFieldAbout,
    parts: date_field,
};

#[messages]
pub enum ZonedDateCopy {
    #[text("Date only")] Date,
    #[text("Month across a clock change")] Month,
    #[text("Day across a clock change")] Day,
    #[text("Departure")] Departure,
    #[text("Keep departure")] Keep,
}

fn date_field<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::intl::{Date, DateStyle, Language};
    let date = cx.input(None::<Date>);
    let zoned = cx.input(0u8);
    let (required, readonly, disabled, controlled) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let languages = ["en-US", "fr-FR", "de-DE", "ja-JP", "ar-EG", "th-TH", "es-ES"];
    let own = initial_locale(&languages);
    let (locale, submissions) = (cx.input(own), cx.input(0usize));
    let sample = Date::new(2024, 12, 31);
    // Mount exactly one sample. Both expose the same field and value IDs.
    let canvas = dynamic(move |cx| cx[zoned], move |cx, variant| {
        if variant != 0 {
            let zone = craft_ui::intl::TimeZone::parse("Europe/Lisbon").expect("the story uses a known zone");
            let (day, minute) = if variant == 1 { (14, 44) } else { (24, 33) };
            let date = Date::new(2026, 10, day).unwrap();
            let reference = craft_ui::intl::ZonedDateTime::at(date, 9, minute, 0, &zone).unwrap();
            let picked = cx.input(Some(reference.clone()));
            return rx::column().gap_3().items_start()
                .child(DateField::zoned(picked, reference).label(ZonedDateCopy::Departure).id(Ids::Subject)
                    .disabled(move |cx| cx[disabled]).read_only_with(move |cx| cx[readonly]))
                .child(rx::div().id(Ids::Value).child(rx::text(move |cx| {
                    Text::data(cx[picked].as_ref().map_or_else(String::new, |value| format!("{value}")))
                })))
                .child(Button::new(ZonedDateCopy::Keep).outline()).into();
        }
        let field = dynamic(move |cx| (cx[locale], cx[required], cx[controlled]), move |_, (locale, required, controlled)| {
            let region = Language::parse(languages[usize::from(locale)]).expect("the story supplies valid regions");
            craft_ui::env::provide(craft_ui::env::Region, region, move |_| {
                let mut field = DateField::new(date).label(M::BirthDate).id(Ids::Subject)
                    .disabled(move |cx| cx[disabled]).read_only_with(move |cx| cx[readonly]);
                if required { field = field.required(); }
                if controlled { field = field.invalid(|_| false); }
                field
            })
        });
        rx::column().gap_3().items_start()
            .child(Button::new(M::SetExampleDate).outline().on_click(move |cx| cx[date] = sample))
            .child(Form::new().on_submit(move |cx| cx[submissions] += 1).child(field)
                .child(Button::new(M::SubmitForm).submit()))
            .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| {
                cx[date].map_or(M::NothingPicked, |date| M::Picked(craft_ui::intl::date(date, DateStyle::Medium)))
            })))
            .child(rx::div().id(Ids::Count).text_sm().child(rx::text(move |cx| M::DateSubmissions(cx[submissions]))))
            .into()
    }).into();
    let code = cx.derive(move |cx| {
        let states = format!("{}{}", if cx[readonly] { "\n    .read_only_with(|_| true)" } else { "" }, if cx[disabled] { "\n    .disabled(|_| true)" } else { "" });
        if cx[zoned] != 0 {
            let (day, minute) = if cx[zoned] == 1 { (14, 44) } else { (24, 33) };
            return format!("let day = Date::new(2026, 10, {day})?;\nlet reference = ZonedDateTime::at(day, 9, {minute}, 0, &lisbon)?;\nlet departure = cx.input(Some(reference.clone()));\nDateField::zoned(departure, reference).label(\"Departure\"){states}");
        }
        let field = format!("DateField::new(date).label(\"Birth date\"){}{}{states}",
            if cx[required] { "\n    .required()" } else { "" },
            if cx[controlled] { "\n    .invalid(|_| false)" } else { "" },
        );
        let form = format!("Form::new()\n    .child({})\n    .child(Button::new(\"Submit\").submit())\n    .on_submit(|cx| save(cx))", field.replace('\n', "\n    "));
        if cx[locale] == own { form } else { regional_code(languages[usize::from(cx[locale])], &form) }
    });
    let dated = move |cx: &rx::Ctx<'b>| cx[zoned] == 0;
    Parts { canvas, code, controls: alloc::vec![
        choice(zoned, Arg::Sample, &[ZonedDateCopy::Date, ZonedDateCopy::Month, ZonedDateCopy::Day]),
        bool_arg(required, Arg::Required).when(dated), bool_arg(readonly, Arg::ReadOnly), bool_arg(disabled, Arg::Disabled),
        // Off by the app, whatever the form finds missing.
        bool_arg(controlled, Arg::Invalid).when(move |cx| dated(cx) && cx[required]),
        choice(locale, Arg::Language, &[M::DateEnglish, M::DateFrench, M::DateGerman, M::DateJapanese, M::DateArabic, M::DateThai, M::DateSpanish]).when(dated),
    ] }
}

pub(super) const DATE_PICKER: Spec = Spec {
    group: Group::Inputs, title: M::DatePickerStory, name: "Date picker", key: "date picker calendar range", icon: GalleryIcon::DatePicker, about: M::DatePickerAbout,
    parts: date_picker,
};

fn date_picker<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::intl::Date;
    let september = Date::new(2026, 9, 1).unwrap_or_else(|| unreachable!("a date"));
    let (day, days) = (cx.input(None::<Date>), cx.input(None::<DateRange>));
    let date_times = cx.input(DateTimeRange::default());
    let with_time = cx.input(false);
    let (range, close) = (cx.input(false), cx.input(true));
    let (editable, required, disabled) = (cx.input(false), cx.input(false), cx.input(false));
    let submissions = cx.input(0usize);
    let canvas = rx::div().w_full().max_w(px(320.0))
        .child(dynamic(move |cx| (cx[range], cx[close], cx[editable], cx[required], cx[with_time]), move |_, (range, close, editable, required, with_time)| {
            if with_time {
                let january = Date::new(2023, 1, 10).expect("a date");
                let mut picker = DatePicker::new(date_times).editable().month(january).close_on_select(close)
                    .time_precision(TimePrecision::Second)
                    .label(M::CalendarTripDates).disabled(move |cx| cx[disabled]).id(Ids::Subject);
                if required { picker = picker.required(); }
                let clock = |time: Option<Time>| time.map(|time| format!("{:02}:{:02}:{:02}", time.hour, time.minute, time.second));
                return rx::column().gap_2().items_start().child(picker)
                    .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| {
                        cx[date_times].dates.written().map_or(M::NothingPicked, M::Picked)
                    })))
                    .child(rx::div().id(Ids::Control).text_sm().child(rx::text(move |cx| {
                        let DateTimeRange { start_time, end_time, .. } = cx[date_times];
                        let unset = || Text::from(M::TimeNotSet).into_words();
                        M::PickerTimes(clock(start_time).unwrap_or_else(unset), clock(end_time).unwrap_or_else(unset))
                    }))).into();
            }
            let control: rx::View<'_> = if range {
                let mut picker = DatePicker::new(days).month(september).close_on_select(close)
                    .label(M::CalendarTripDates).disabled(move |cx| cx[disabled]).id(Ids::Subject);
                if editable { picker = picker.editable(); }
                if required { picker = picker.required(); }
                picker.into()
            } else {
                let mut picker = DatePicker::new(day).month(september).close_on_select(close)
                    .label(M::BirthDate).disabled(move |cx| cx[disabled]).id(Ids::Subject);
                if editable { picker = picker.editable(); }
                if required { picker = picker.required(); }
                picker.into()
            };
            if !editable && !required { return control; }
            rx::column().gap_2().items_start()
                .child(Form::new().on_submit(move |cx| cx[submissions] += 1).child(control)
                    .child(Button::new(M::SubmitForm).submit()))
                .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| {
                    let selected = if range { cx[days].written() } else { cx[day].written() };
                    selected.map_or(M::NothingPicked, M::Picked)
                })))
                .child(rx::div().id(Ids::Count).text_sm().child(rx::text(move |cx| M::DateSubmissions(cx[submissions]))))
                .into()
        }))
        .into();
    let code = cx.derive(move |cx| {
        let rest = format!("{}{}{}", if cx[close] { "" } else { "\n    .close_on_select(false)" }, if cx[required] { "\n    .required()" } else { "" }, if cx[disabled] { "\n    .disabled(|_| true)" } else { "" });
        if cx[with_time] {
            return format!("let stay = cx.input(DateTimeRange::default());\nDatePicker::new(stay).label(\"Trip dates\").editable()\n    .month(Date::new(2023, 1, 10)?)\n    .time_precision(TimePrecision::Second){rest}");
        }
        let (name, of, label) = if cx[range] { ("stay", "DateRange", "Trip dates") } else { ("day", "Date", "Birth date") };
        let picker = format!("DatePicker::new({name}).label({label:?})\n    .month(Date::new(2026, 9, 1)?){}{rest}", if cx[editable] { "\n    .editable()" } else { "" });
        let picker = if cx[editable] || cx[required] { format!("Form::new()\n    .child({})\n    .child(Button::new(\"Submit\").submit())\n    .on_submit(|cx| save(cx))", picker.replace('\n', "\n    ")) } else { picker };
        format!("let {name} = cx.input(None::<{of}>);\n{picker}")
    });
    let dated = move |cx: &rx::Ctx<'b>| !cx[with_time];
    Parts { canvas, code, controls: alloc::vec![bool_arg(with_time, Arg::DateAndTime), bool_arg(range, Arg::Range).when(dated), bool_arg(close, Arg::CloseOnSelect),
        bool_arg(editable, Arg::LiveEdit).when(dated), bool_arg(required, Arg::Required), bool_arg(disabled, Arg::Disabled)] }
}

pub(super) const COLOR_PICKER: Spec = Spec {
    group: Group::Inputs, title: M::ColorPickerStory, name: "Color picker", key: "color colour picker hex palette", icon: GalleryIcon::ColorPicker, about: M::ColorPickerAbout,
    parts: color_picker,
};

fn color_picker<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::style::Hsla;
    const RED: Hsla = Hsla { h: 0.0, s: 1.0, l: 0.5, a: 1.0 };
    let color = cx.input(Some(craft_ui::style::rgb(0xff0000)));
    let hue = cx.input(RED);
    let axes = cx.input(RED);
    let hex_field = cx.input(None::<Hsla>);
    let hue_field = cx.input(Some(Hsla::from(craft_ui::style::rgb(0xaabbcc))));
    let changes = cx.input(0u64);
    let submitted = cx.input(0u64);
    let vertical = cx.input(false);
    let (kind, disabled, required, read_only, invalid) = (cx.input(0u8), cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let (named, custom, labelled_by, preselected, german) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false), cx.input(0u8));
    let canvas = dynamic(move |cx| (cx[kind], cx[required], cx[named], cx[custom], cx[labelled_by], cx[preselected], cx[german], cx[vertical]),
        move |cx, (kind, required, named, custom, labelled_by, preselected, german, vertical)| {
        if kind == 0 {
            return rx::column().gap_3().items_start()
                .child(ColorPicker::new(color).id(Ids::Subject).disabled(move |cx| cx[disabled]))
                .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| match cx[color] {
                    Some(c) => M::Chosen(hex_code(c)),
                    None => M::NothingChosen,
                }))).into();
        }
        if kind == 4 {
            let mut swatch = ColorSwatch::new(craft_ui::style::rgb(0xff0000)).id(Ids::Subject);
            if named { swatch = swatch.label(M::SwatchBackground); }
            if custom { swatch = swatch.color_name(M::SwatchFireTruckRed); }
            let mut root = rx::column().gap_2().items_start();
            if labelled_by {
                let heading = cx.node_ref();
                root = root.child(rx::div().role(craft_ui::a11y::Role::Text).node_ref(heading).child(rx::label(M::SwatchBackground)));
                swatch = swatch.labelled_by_ref(heading);
            }
            let swatch = if german == 1 {
                craft_ui::env::refine(craft_ui::env::messages(), ColorNamesGerman, move |_| swatch)
            } else { swatch.into() };
            return root.child(swatch).into();
        }
        if kind == 5 {
            let colors = [0xff0000, 0x00ff00, 0x00ffff, 0x0000ff].map(craft_ui::style::rgb);
            let selected = cx.input(preselected.then_some(colors[2]));
            let heading = cx.node_ref();
            let mut root = rx::column().gap_3().items_start().child(Button::new(L::ClearSelection).outline().on_click(move |cx| cx[selected] = None));
            let mut picker = ColorSwatchPicker::new(selected, colors).id(Ids::Subject).on_change(move |cx, _| cx[changes] += 1);
            if named { picker = picker.label(M::AvailableColors); }
            if labelled_by {
                root = root.child(rx::div().role(craft_ui::a11y::Role::Text).node_ref(heading).child(rx::label(M::AvailableColors)));
                picker = picker.labelled_by_ref(heading);
            }
            return root.child(picker)
                .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| cx[selected].map_or(M::NothingChosen, |color| M::Chosen(hex_code(color))))))
                .child(rx::div().id(Ids::Count).text_sm().child(rx::text(move |cx| M::ColorChangeCount(cx[changes])))).into();
        }
        if kind == 6 || kind == 7 {
            let control: rx::View<'_> = if kind == 6 {
                rx::div().size_32()
                    .child(ColorArea::new(axes, ColorChannel::Red, ColorChannel::Green).id(Ids::Subject)
                        .disabled(move |cx| cx[disabled]).on_change(move |cx, _| cx[changes] += 1))
                    .child(rx::div().id(Ids::Beside).size_1().pointer_events_none()
                        .place(rx::At::overlay(|at| at.left(relative(0.5)).top(relative(0.5)).translate_center_x().translate_center_y())))
                    .into()
            } else {
                let orientation = if vertical { craft_ui::a11y::Orientation::Vertical } else { craft_ui::a11y::Orientation::Horizontal };
                ColorSlider::new(axes, ColorChannel::Red).orientation(orientation).id(Ids::Subject)
                    .disabled(move |cx| cx[disabled]).on_change(move |cx, _| cx[changes] += 1)
                    .w(px(128.0)).into()
            };
            return rx::column().gap_3().items_start()
                .child(Button::new(M::ResetColor).outline().on_click(move |cx| { cx[axes] = RED; cx[changes] = 0; }))
                .child(control)
                .child(Button::new(M::SetSampleColor).outline().on_click(move |cx| cx[axes] = Hsla::from(craft_ui::style::rgb(0x0000ff))))
                .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| M::Chosen(hex_code(cx[axes].into())))))
                .child(rx::div().id(Ids::Count).text_sm().child(rx::text(move |cx| M::ColorChangeCount(cx[changes])))).into();
        }
        if kind >= 2 {
            let value = if kind == 2 { hex_field } else { hue_field };
            let mut field = ColorField::new(value).id(Ids::Subject)
                .disabled(move |cx| cx[disabled]).read_only_with(move |cx| cx[read_only])
                .invalid(move |cx| cx[invalid]).on_change(move |cx, _| cx[changes] += 1);
            if kind == 3 { field = field.channel(ColorChannel::Hue); }
            if required { field = field.required(); }
            return rx::column().gap_3().items_start()
                .child(Button::new(M::SetSampleColor).outline().on_click(move |cx| {
                    let sample = if kind == 2 { 0xff88a0 } else { 0xaabbcc };
                    cx[value] = Some(Hsla::from(craft_ui::style::rgb(sample)));
                }))
                .child(Form::new().child(field).child(Button::new(M::SubmitForm).submit()).on_submit(move |cx| cx[submitted] += 1))
                .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| cx[value].map_or(M::NothingChosen, |color| M::Chosen(hex_code(color.into()))))))
                .child(rx::div().id(Ids::Count).text_sm().child(rx::text(move |cx| M::ColorChangeCount(cx[changes]))))
                .child(rx::div().id(Ids::Control).text_sm().child(rx::text(move |cx| M::Submitted(cx[submitted])))).into();
        }
        let marker = |id, (x, y)| rx::div().id(id).size_1().pointer_events_none()
            .place(rx::At::overlay(move |at| at.left(relative(x)).top(relative(y)).translate_center_x().translate_center_y()));
        let wheel = ColorWheel::new(hue).id(Ids::Subject).disabled(move |cx| cx[disabled])
            .on_change(move |cx, _| cx[changes] += 1);
        rx::column().gap_3().items_start()
            .child(Button::new(M::ResetColorWheel).outline().on_click(move |cx| { cx[hue] = RED; cx[changes] = 0; }))
            .child(rx::div().size_32().child(wheel)
                .child(marker(Ids::Control, (0.50, 0.90)))
                .child(marker(Ids::Beside, (0.10, 0.50)))
                .child(marker(Ids::Heading, (0.50, 0.10))))
            .child(Button::new(M::RotateHue).outline().on_click(move |cx| { cx[hue].h = (cx[hue].h + 90.0) % 360.0; }))
            .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| M::Chosen(hex_code(cx[hue].into())))))
            .child(rx::div().id(Ids::Count).text_sm().child(rx::text(move |cx| M::ColorChangeCount(cx[changes])))).into()
    });
    let code = cx.derive(move |cx| {
        let disabled = if cx[disabled] { "\n    .disabled(|_| true)" } else { "" };
        let counted = "\n    .on_change(|cx, _| cx[changes] += 1)";
        let heading = if cx[labelled_by] { "\n    .labelled_by_ref(heading)" } else { "" };
        match cx[kind] {
            0 => format!("let color = cx.input(Some(rgb(0xff0000)));\nColorPicker::new(color){disabled}"),
            1 => format!("ColorWheel::new(hue){disabled}{counted}"),
            4 => {
                let swatch = format!("ColorSwatch::new(rgb(0xff0000)){}{}{heading}", if cx[named] { "\n    .label(\"Background\")" } else { "" },
                    if cx[custom] { "\n    .color_name(\"Fire truck red\")" } else { "" });
                if cx[german] == 1 { format!("env::refine(env::messages(), ColorNamesGerman, |_|\n    {}\n)", swatch.replace('\n', "\n    ")) } else { swatch }
            }
            5 => format!("let selected = cx.input({});\nColorSwatchPicker::new(selected, colors){}{heading}{counted}", if cx[preselected] { "Some(colors[2])" } else { "None::<Rgba>" },
                if cx[named] { "\n    .label(\"Available colors\")" } else { "" }),
            6 => format!("ColorArea::new(color, ColorChannel::Red, ColorChannel::Green){disabled}{counted}"),
            7 => format!("ColorSlider::new(color, ColorChannel::Red){}{disabled}{counted}\n    .w(px(128.0))", if cx[vertical] { "\n    .orientation(Orientation::Vertical)" } else { "" }),
            kind => format!("Form::new()\n    .child(ColorField::new(color){}{}{}{}{}{})\n    .child(Button::new(\"Submit\").submit())\n    .on_submit(|cx| save(cx))",
                if kind == 3 { "\n        .channel(ColorChannel::Hue)" } else { "" },
                if disabled.is_empty() { "" } else { "\n        .disabled(|_| true)" },
                if cx[required] { "\n        .required()" } else { "" },
                if cx[read_only] { "\n        .read_only_with(|_| true)" } else { "" },
                if cx[invalid] { "\n        .invalid(|_| true)" } else { "" },
                "\n        .on_change(|cx, _| cx[changes] += 1)"),
        }
    });
    let of = move |kinds: &'static [u8]| move |cx: &rx::Ctx<'b>| kinds.contains(&cx[kind]);
    Parts { canvas, code, controls: alloc::vec![
        choice(kind, Arg::Kind, &[M::ColorPickerExample, M::ColorWheelExample, M::ColorFieldExample, M::ColorChannelExample, M::ColorSwatchExample, M::ColorSwatchPickerExample, M::ColorAreaExample, M::ColorSliderExample]),
        bool_arg(disabled, Arg::Disabled).when(of(&[0, 1, 2, 3, 6, 7])),
        bool_arg(required, Arg::Required).when(of(&[2, 3])), bool_arg(read_only, Arg::ReadOnly).when(of(&[2, 3])), bool_arg(invalid, Arg::Invalid).when(of(&[2, 3])),
        bool_arg(named, Arg::Label).when(of(&[4, 5])), bool_arg(custom, Arg::Name).when(of(&[4])), bool_arg(labelled_by, Arg::LabelledBy).when(of(&[4, 5])), bool_arg(preselected, Arg::Preselected).when(of(&[5])),
        choice(german, Arg::Language, &[M::DateEnglish, M::DateGerman]).when(of(&[4])), bool_arg(vertical, Arg::Vertical).when(of(&[7])),
    ] }
}

pub(super) const LIST: Spec = Spec {
    group: Group::Inputs, title: M::ListStory, name: "List", key: "list listbox sections search choose", icon: GalleryIcon::List, about: M::ListAbout,
    parts: list,
};

/// The list's items, by section.
const PRODUCE: [M; 5] = [M::Apple, M::Banana, M::Cherry, M::Carrot, M::Pea];

fn list<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let selected = cx.input(None::<u8>);
    let confirmed = cx.input(None::<u8>);
    let searchable = cx.input(true);
    // Several checked: the items, kept here.
    let several = cx.input(false);
    let checked = cx.input(alloc::vec::Vec::<u8>::new());
    // The order the items show in, which a drag changes; each section
    // shows its own in that order.
    let drag = cx.input(false);
    let order = cx.input(alloc::vec![0u8, 1, 2, 3, 4]);
    let canvas = rx::column().gap_3().w_full().max_w(px(320.0))
        .child(dynamic(move |cx| (cx[searchable], cx[several], cx[drag]), move |_, (searchable, several, drag)| {
            let mut list = List::labeled(selected, |_, i: &u8| PRODUCE[*i as usize].clone()).label(M::Produce)
                .sections(move |cx| alloc::vec![
                    ListSection::titled(M::Fruit, cx[order].iter().copied().filter(|i| *i < 3).collect::<alloc::vec::Vec<_>>()),
                    ListSection::titled(M::Vegetables, cx[order].iter().copied().filter(|i| *i >= 3).collect::<alloc::vec::Vec<_>>()),
                ])
                .disabled_items(|_, i| *i == 2)
                .on_confirm(move |cx, i| cx[confirmed] = Some(*i))
                .id(Ids::Subject).h(px(260.0));
            if searchable { list = list.searchable(); }
            if several { list = list.checked_items(checked); }
            if drag { list = list.on_reorder(move |cx, e| { let next = e.apply(&cx[order]); cx[order] = next; }); }
            list.into()
        }))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| match cx[confirmed] { Some(i) => PRODUCE[i as usize].clone(), None => M::NothingConfirmed })))
        .child(rx::div().id(Ids::Count).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::CheckedCount(cx[checked].len()))))
        .into();
    let code = cx.derive(move |cx| format!("List::labeled(selected, |_, i| name(i)).label(\"Produce\")\n    .sections({})\n    .disabled_items(|_, i| *i == 2){}{}{}\n    .on_confirm(|cx, i| cx[confirmed] = Some(*i))",
        if cx[drag] { "|cx| vec![\n        ListSection::titled(\"Fruit\", in_order(&cx[order], 0..3)),\n        ListSection::titled(\"Vegetables\", in_order(&cx[order], 3..5)),\n    ]" }
        else { "|_| vec![\n        ListSection::titled(\"Fruit\", [0, 1, 2]),\n        ListSection::titled(\"Vegetables\", [3, 4]),\n    ]" },
        if cx[searchable] { "\n    .searchable()" } else { "" }, if cx[several] { "\n    .checked_items(checked)" } else { "" },
        if cx[drag] { "\n    .on_reorder(|cx, e| cx[order] = e.apply(&cx[order]))" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(searchable, Arg::Searchable), bool_arg(several, Arg::Checkboxes), bool_arg(drag, Arg::Reorder)] }
}

pub(super) const LISTBOX: Spec = Spec {
    group: Group::Inputs, title: M::ListboxStory, name: "Listbox", key: "listbox options select multiple typeahead", icon: GalleryIcon::Listbox, about: M::ListboxAbout,
    parts: listbox,
};

/// What the listbox story says.
#[messages]
pub enum ListboxMsg {
    #[text("Favorite animal")] FavoriteAnimal,
    #[text("Cat")] Cat,
    #[text("Dog")] Dog,
    #[text("Kangaroo")] Kangaroo,
    #[text("Panda")] Panda,
    #[text("Snake")] Snake,
    #[text("Animal {0}")] AnimalNumber(usize),
    #[text("No animals")] NoAnimals,
    #[text("Clear selection")] ClearSelection,
    #[text("Select Dog and Kangaroo")] SelectTwo,
    #[text("Select all animals")] SelectAll,
    #[text("Selected: all")] SelectedAll,
    #[text("Load next animals")] LoadNext,
    #[text("Remove first animal")] RemoveFirst,
    #[text("Remove all loaded animals")] RemoveLoaded,
    #[text("Selected: {0}")] SelectedCount(usize),
    #[text("No action yet")] NoAction,
    #[text("More animals")] MoreAnimals,
    #[text("Drops: {0}")] DropCount(usize),
    #[text("Find an animal")] FindAnimal,
    #[text("Animal option: {0}")] AnimalOption(String),
    #[text("Default timing")] DefaultTiming,
    #[text("On pointer down")] PointerDown,
    #[text("On pointer up")] PointerUp,
    #[text("Search with independent option focus")] SearchRoving,
    #[text("Search without automatic highlighting")] SearchNoHighlight,
    #[text("Search using external results")] SearchRemote,
    #[text("Mammals")] Mammals,
    #[text("Other animals")] Others,
    #[text("Open animal chooser")] OpenChooser,
    #[text("Choose an animal")] Chooser,
    #[text("Move focus on selection")] MoveFocusOnSelection,
    #[text("Selection trigger")] SelectionTrigger,
    #[text("Trigger presses: {0}")] TriggerPresses(usize),
    #[text("Assistive touch drag")] AssistiveTouch,
    #[text("Assistive touch drag with row actions")] AssistiveTouchActions,
    #[text("Drop touch selection")] TouchDropSelection,
    #[text("Drag starts: {0}. Items: {1}")] TouchDragSelection(usize, usize),
    #[text("Drops: {0}. Items: {1}")] TouchDropped(usize, String),
    #[text("Moves: {0}. Items: {1}")] TouchMoved(usize, String),
    #[text("Nothing dropped")] TouchNothingDropped,
    #[text("Actions: {0}. Last: {1}")] TouchActions(usize, String),
}

/// The listbox's animals, by key; a long list numbers the rest.
const ANIMALS: [L; 5] = [L::Cat, L::Dog, L::Kangaroo, L::Panda, L::Snake];
use ListboxMsg as L;

/// The animal of key `i`.
fn animal(i: u16) -> L { ANIMALS.get(i as usize).cloned().unwrap_or(L::AnimalNumber(i as usize + 1)) }

fn animal_url<'b>(i: &u16) -> Option<craft_ui::url::Url<'b>> {
    use craft_ui::url::Url;
    match i {
        0 => Some(Url::from_static("https://example.com/cat")),
        1 => Some(Url::from_static("https://example.com/dog")),
        _ => None,
    }
}

/// What a drop between two options does to `order`: the dragged move there.
fn reorder<'b>(order: rx::Input<'b, alloc::vec::Vec<u16>>) -> impl Fn(&mut rx::Ui<'b>, &rx::drag::Reorder<u16>) + 'b {
    move |cx, e| { let next = e.apply(&cx[order]); cx[order] = next; }
}

/// What a drop from the other list does to `order`: what came goes where
/// it was dropped.
fn insert<'b>(order: rx::Input<'b, alloc::vec::Vec<u16>>) -> impl Fn(&mut rx::Ui<'b>, &rx::drag::Insert<u16>) + 'b {
    move |cx, e| {
        let mut next: alloc::vec::Vec<u16> = cx[order].iter().copied().filter(|k| !e.items.keys.contains(k)).collect();
        let after = e.target.position() == Some(craft_ui::rx::collection::DropPosition::After);
        let at = e.target.key().and_then(|k| next.iter().position(|x| x == k)).map_or(next.len(), |i| if after { i + 1 } else { i });
        for (n, k) in e.items.keys.iter().enumerate() { next.insert(at + n, *k); }
        cx[order] = next;
    }
}

/// What a move to the other list does to `order`: what left goes.
fn ended<'b>(order: rx::Input<'b, alloc::vec::Vec<u16>>) -> impl Fn(&mut rx::Ui<'b>, &rx::drag::DragEnd<u16>) + 'b {
    move |cx, e| if !e.internal && e.operation == craft_ui::rx::collection::DropOperation::Move {
        let next: alloc::vec::Vec<u16> = cx[order].iter().copied().filter(|k| !e.keys.contains(k)).collect();
        cx[order] = next;
    }
}

/// A separate source and a listbox whose drop targets vary by sample.
fn listbox_drop_targets<'b>(cx: &mut rx::Ui<'b>, sample: u8) -> rx::View<'b> {
    let drops = cx.input(0usize);
    let landed = cx.input(None::<u16>);
    let source = Listbox::labeled(|_, i: &u16| animal(*i)).label(L::FavoriteAnimal).items([0]).mode(craft_ui::rx::collection::Mode::None)
        .drag_and_drop(rx::drag::DragAndDrop::new().draggable(|_, _| true));
    let mut target = Listbox::labeled(|_, i: &u16| animal(*i)).label(L::MoreAnimals).id(Ids::Subject);
    if sample != 5 { target = target.items(1..if sample == 9 { 201 } else if sample >= 10 { 4 } else { 7 }); }
    if sample >= 10 {
        target = target.mode(craft_ui::rx::collection::Mode::Multiple);
    }
    if (6..=8).contains(&sample) { target = target.page_size(2); }
    if matches!(sample, 4 | 5 | 6) {
        target = target.on_root_drop(move |cx, _| cx[drops] += 1);
    }
    if matches!(sample, 6 | 9 | 10) { target = target.on_insert(move |cx, _| cx[drops] += 1); }
    if sample == 9 { target = target.virtualized(32.0).h(px(200.0)); }
    if matches!(sample, 3 | 7 | 8 | 11) {
        target = target.drag_and_drop(rx::drag::DragAndDrop::new()
            .item_droppable(move |_, &key| match sample {
                7 => key != 2 && key != 5,
                8 => key != 1 && key != 6,
                _ => true,
            })
            .on_item_drop(move |cx, e| { cx[drops] += 1; cx[landed] = Some(e.key); }));
    }
    if sample == 5 {
        let loaded = cx.async_items(|_| (), |_: (), _: Option<u16>| async move {
            craft_ui::tasks::sleep(10_000.0).await;
            rx::Page::last(alloc::vec![1])
        });
        target = target.load(loaded).virtualized(32.0).h(px(80.0));
    }
    rx::column().w_full().gap_2().child(source).child(target)
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| L::DropCount(cx[drops]))))
        .child(rx::div().id(Ids::Count).text_sm().child(rx::text(move |cx| cx[landed].map_or(L::NoAction, animal))))
        .into()
}

/// Drop targets for a list or grid, with the receiving item and edge reported.
fn positioned_drops<'b>(cx: &mut rx::Ui<'b>, columns: Option<usize>, horizontal: bool, rtl: bool, empty: u8, windowed: bool) -> rx::View<'b> {
    use craft_ui::a11y::Orientation;
    use craft_ui::rx::collection::{DropPosition, DropTarget, Mode};
    let outcome = cx.input(None::<DropTarget<u16>>);
    let source = Listbox::labeled(|_, key: &u16| animal(*key)).label(L::FavoriteAnimal).items([0]).mode(Mode::None)
        .drag_and_drop(rx::drag::DragAndDrop::new().draggable(|_, _| true));
    let drop = rx::drag::DragAndDrop::new()
        .on_insert(move |cx, event| cx[outcome] = Some(event.target.clone()))
        .on_item_drop(move |cx, event| cx[outcome] = Some(DropTarget::on(event.key)))
        .on_root_drop(move |cx, _| cx[outcome] = Some(DropTarget::Root));
    let items = 1..if empty > 0 { 1 } else if windowed { 32 } else { 5 };
    let orientation = if horizontal { Orientation::Horizontal } else { Orientation::Vertical };
    let target: rx::View<'b> = if let Some(columns) = columns {
        let grid = without_rows(GridList::labeled(|_, key: &u16| animal(*key)).label(L::MoreAnimals), empty).id(Ids::Subject)
            .items(items.collect()).grid_layout(columns).orientation(orientation).rtl(rtl)
            .drag_and_drop(drop).mode(Mode::None).h(px(160.0));
        if windowed { grid.virtualized(36.0).into() } else { grid.into() }
    } else {
        let list = Listbox::labeled(|_, key: &u16| animal(*key)).label(L::MoreAnimals).id(Ids::Subject)
            .items(items).orientation(orientation).rtl(rtl).drag_and_drop(drop).mode(Mode::None).h(px(120.0));
        if windowed { list.virtualized(36.0).into() } else { list.into() }
    };
    let sample = rx::column().gap_3().w_full().child(source).child(target)
        .child(rx::div().id(Ids::DropTarget).child(rx::text(move |cx| match cx[outcome].as_ref() {
            Some(DropTarget::Item(key, DropPosition::Before)) => G::DroppedBefore(animal_name(*key)),
            Some(DropTarget::Item(key, DropPosition::After)) => G::DroppedAfter(animal_name(*key)),
            Some(DropTarget::Item(key, DropPosition::On)) => G::DragResult(animal_name(*key), animal_name(0)),
            Some(DropTarget::Root) => G::DroppedOnCollection,
            None => G::NoDrop,
        })))
        .into();
    super::directed(rtl, sample)
}

/// What `list` shows while it has no rows: a message, or controls.
fn without_rows<'b>(list: GridList<'b, u16>, empty: u8) -> GridList<'b, u16> {
    match empty {
        1 => list.empty(L::NoAnimals),
        2 => list.empty_view(move |cx| rx::column().gap_2().p_2()
            .child(Button::new(G::AddAnimal).outline())
            .child(Button::new(G::ImportAnimals).outline())
            .child(TextInput::new(cx.input(String::from("hello"))).label(G::SearchAnimals))
            .into()),
        _ => list,
    }
}

/// The code of [`without_rows`].
fn without_rows_code(empty: u8) -> &'static str {
    match empty { 1 => "\n    .empty(\"No animals\")", 2 => "\n    .empty_view(|_| add_or_import())", _ => "" }
}

/// The code of [`positioned_drops`]: a list's, or a grid's `columns` across.
fn positioned_code(of: &str, columns: &str, horizontal: bool, rtl: bool, empty: bool, windowed: bool) -> String {
    let code = format!("{of}::labeled(|_, i| animal(*i))\n    .label(\"More animals\")\n    .items({}){columns}\n    .orientation(Orientation::{}){}\n    .mode(Mode::None)\n    .drag_and_drop(DragAndDrop::new()\n        .on_insert(insert_between)\n        .on_item_drop(drop_on_item)\n        .on_root_drop(drop_on_all)){}",
        match (of, if empty { 1 } else if windowed { 32 } else { 5 }) { ("GridList", end) => format!("(1..{end}).collect()"), (_, end) => format!("1..{end}") },
        if horizontal { "Horizontal" } else { "Vertical" }, if rtl { ".rtl(true)" } else { "" }, if windowed { "\n    .virtualized(36.0)" } else { "" });
    super::directed_code(rtl, code)
}

/// The code of [`listbox_drop_targets`].
fn drop_target_code(sample: u8) -> String {
    let mut code = String::from("Listbox::labeled(|_, i| animal(*i))\n    .label(\"Favorite animal\")\n    .items([0]).mode(Mode::None)\n    .drag_and_drop(DragAndDrop::new().draggable(|_, _| true))\nListbox::labeled(|_, i| animal(*i))\n    .label(\"More animals\")");
    code += match sample { 5 => "\n    .load(loaded).virtualized(32.0)", 9 => "\n    .items(1..201).virtualized(32.0)", 10.. => "\n    .items(1..4).mode(Mode::Multiple)", 6..=8 => "\n    .items(1..7).page_size(2)", _ => "\n    .items(1..7)" };
    if matches!(sample, 4 | 5 | 6) { code += "\n    .on_root_drop(|cx, _| cx[drops] += 1)"; }
    if matches!(sample, 6 | 9 | 10) { code += "\n    .on_insert(|cx, _| cx[drops] += 1)"; }
    if matches!(sample, 3 | 7 | 8 | 11) {
        code += "\n    .drag_and_drop(DragAndDrop::new()";
        code += match sample { 7 => "\n        .item_droppable(|_, i| *i != 2 && *i != 5)", 8 => "\n        .item_droppable(|_, i| *i != 1 && *i != 6)", _ => "" };
        code += "\n        .on_item_drop(|cx, e| cx[landed] = Some(e.key)))";
    }
    code
}

fn listbox_data<'b>(cx: &mut rx::Ui<'b>, pages: bool, search: bool) -> rx::View<'b> {
    use craft_ui::rx::collection::{Mode, Picked};
    let picked = cx.input(Picked::<u16>::none());
    let order = cx.input(alloc::vec![0u16, 1, 2]);
    let query = cx.input(String::from(if search { "dog" } else { "" }));
    let loaded = (pages || search).then(|| cx.async_items(move |cx| cx[query].clone(), move |query, cursor: Option<u16>| async move {
        craft_ui::tasks::sleep(1800.0).await;
        if search {
            let items = ["cat", "dog", "kangaroo", "panda", "snake"].into_iter().enumerate()
                .filter_map(|(key, animal)| animal.contains(&query).then_some(key as u16)).collect();
            rx::Page::last(items)
        } else if cursor.is_some() {
            rx::Page::last(alloc::vec![2, 4])
        } else {
            rx::Page::more(alloc::vec![0, 1], 2)
        }
    }));
    let mut list = Listbox::labeled(|_, key: &u16| animal(*key)).label(L::FavoriteAnimal)
        .sections(move |cx| alloc::vec![ListSection::new(loaded.map_or(&cx[order], |source| source.get(cx)).clone())])
        .mode(Mode::Multiple).selection(picked).empty(L::NoAnimals).id(Ids::Subject);
    if let Some(loaded) = loaded { list = list.loading(move |cx| loaded.is_loading(cx)); }
    if search {
        list = list.search(query).autocomplete().matching(|_, _, _| true).placeholder(L::FindAnimal);
    }
    let mut sample = rx::column().w_full().gap_2().items_start()
        .child(Button::new(L::SelectAll).outline().on_click(move |cx| cx[picked] = Picked::All))
        .child(list)
        .child(rx::text(move |cx| match &cx[picked] {
            Picked::All => L::SelectedAll,
            Picked::Keys(keys) => L::SelectedCount(keys.len()),
        }).id(Ids::Value));
    if let Some(loaded) = loaded {
        if !search {
            sample = sample
                .child(Button::new(L::RemoveLoaded).outline().disabled(move |cx| loaded.get(cx).is_empty())
                    .on_click(move |cx| cx[loaded.items].clear()))
                .child(Button::new(L::LoadNext).outline().disabled(move |cx| loaded.is_loading(cx) || !loaded.has_more(cx))
                    .on_click(move |cx| loaded.load_more(cx)));
        }
    } else {
        sample = sample.child(Button::new(L::RemoveFirst).outline().disabled(move |cx| cx[order].is_empty())
            .on_click(move |cx| { cx[order].remove(0); }));
    }
    sample.into()
}

fn listbox_assistive_touch<'b>(cx: &mut rx::Ui<'b>, actions: bool) -> rx::View<'b> {
    use craft_ui::rx::collection::{Behavior, DropOperation, Mode, Picked};
    let picked = cx.input(Picked::<u16>::none());
    let action = cx.input(None::<(usize, u16)>);
    let starts = cx.input((0usize, 0usize));
    let received = cx.input(None::<(usize, String)>);
    let moved = cx.input(None::<(usize, String)>);
    let drag = rx::drag::DragAndDrop::new().draggable(|_, _| true)
        .on_drag_start(move |cx, keys| cx[starts] = (cx[starts].0 + 1, keys.len()))
        .on_drag_end(move |cx, event| {
            if event.operation == DropOperation::Move && !event.internal {
                let names = event.keys.iter().map(|key| Text::from(animal(*key)).words()).collect::<alloc::vec::Vec<_>>().join(", ");
                cx[moved] = Some((cx[moved].as_ref().map_or(1, |(n, _)| n + 1), names));
            }
        });
    let mut source = Listbox::labeled(|_, key: &u16| animal(*key)).label(L::FavoriteAnimal)
        .items(0..3).mode(Mode::Multiple).selection(picked).drag_and_drop(drag);
    if actions {
        source = source.behavior(Behavior::Replace).on_action(move |cx, key| {
            cx[action] = Some((cx[action].map_or(1, |(n, _)| n + 1), *key));
        });
    }
    let sample = rx::column().gap_2().items_start().child(source)
        .child(DropZone::new(L::TouchDropSelection).on_drop(move |cx, event| {
            cx[received] = Some((cx[received].as_ref().map_or(1, |(n, _)| n + 1), event.items.texts.join(", ")));
        }))
        .child(rx::text(move |cx| L::TouchDragSelection(cx[starts].0, cx[starts].1)).id(Ids::Count))
        .child(rx::text(move |cx| match &cx[received] {
            Some((n, names)) => L::TouchDropped(*n, names.clone()),
            None => L::TouchNothingDropped,
        }).id(Ids::Value))
        .child(rx::text(move |cx| match &cx[moved] {
            Some((n, names)) => L::TouchMoved(*n, names.clone()),
            None => L::TouchNothingDropped,
        }).id(Ids::Inner))
        .child(rx::text(move |cx| match cx[action] {
            Some((count, key)) => L::TouchActions(count, Text::from(animal(key)).words()),
            None => L::NoAction,
        }).id(Ids::Beside));
    rx::View::from(sample)
        .provide_rule(craft_ui::env::Pref(craft_ui::condition::Pref::CoarsePointer), |_| true)
        .provide_rule(craft_ui::env::AssistiveTouchDrag, |_| true)
}

fn listbox<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::a11y::Orientation;
    use craft_ui::rx::collection::{Behavior, Escape, Mode, Picked};
    let (mode, replace, horizontal, keys, keep, actions, empty, long) = (cx.input(2u8), cx.input(false), cx.input(false), cx.input(0u8), cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let (preselected, drag, pages, layout, search) = (cx.input(false), cx.input(0u8), cx.input(false), cx.input(false), cx.input(0u8));
    let (rtl, refuses_drop) = (cx.input(false), cx.input(false));
    let (named, auto_focus, timing) = (cx.input(false), cx.input(false), cx.input(0u8));
    let (all, grouped) = (cx.input(false), cx.input(false));
    let (dialog, links) = (cx.input(false), cx.input(false));
    let (separator, focus_on_select, removable) = (cx.input(false), cx.input(false), cx.input(false));
    // Several controls each show a listbox of its own, the first of them.
    #[derive(Clone, Copy, PartialEq)]
    enum Shown { Data, Touch, Positioned, Targets, Trigger, Dialog, Options }
    let shown = move |cx: &rx::Ctx<'b>| match cx[drag] {
        _ if cx[removable] => Shown::Data,
        13.. => Shown::Touch,
        12 => Shown::Positioned,
        3.. => Shown::Targets,
        _ if cx[focus_on_select] => Shown::Trigger,
        _ if cx[dialog] => Shown::Dialog,
        _ => Shown::Options,
    };
    let args = move |cx: &rx::Ctx<'b>| (cx[mode], cx[replace], cx[horizontal], cx[keys], cx[keep], cx[actions], cx[empty], (cx[long], cx[preselected], cx[drag], cx[pages], cx[layout], cx[search], cx[rtl], cx[refuses_drop]), (cx[named], cx[auto_focus], cx[timing], cx[all], cx[grouped] && !cx[empty], cx[dialog], cx[links], cx[separator] && !cx[empty], cx[focus_on_select], cx[removable]));
    let canvas = rx::column().gap_3().w_full().max_w(px(320.0))
        .child(dynamic(args, move |cx, (mode, replace, horizontal, keys, keep, actions, empty, (long, preselected, drag, pages, layout, search, rtl, refuses_drop), (named, auto_focus, timing, all, grouped, dialog, links, separator, focus_on_select, removable))| {
            if removable { return listbox_data(cx, pages, search != 0); }
            if drag >= 13 { return listbox_assistive_touch(cx, drag == 14); }
            if drag == 12 { return positioned_drops(cx, None, horizontal, rtl, u8::from(empty), long); }
            if drag >= 3 { return listbox_drop_targets(cx, drag); }
            if focus_on_select {
                let trigger = cx.node_ref();
                let presses = cx.input(0usize);
                let picked = cx.input(None::<u16>).into_binding().on_change(move |cx, _| {
                    if let Some(el) = cx[trigger] { el.focus(); }
                });
                return rx::column()
                    .child(rx::button().node_ref(trigger).child(rx::label(L::SelectionTrigger)).on(rx::Click, move |cx, _| cx[presses] += 1))
                    .child(Listbox::labeled(|_, i: &u16| animal(*i)).label(L::FavoriteAnimal).items(0..3).selection(picked).mac_keys(true))
                    .child(rx::div().id(Ids::Count).child(rx::text(move |cx| L::TriggerPresses(cx[presses])))).into();
            }
            if dialog {
                let show = cx.input(false);
                let chooser = Dialog::new(show).title(L::Chooser).not_closable().keyboard(true).content_element(move |cx| {
                    let picked = cx.input(if preselected { [0u16].into_iter().collect() } else { Picked::<u16>::none() });
                    let mut list = Listbox::labeled(|_, i: &u16| animal(*i)).items(0..3).label(L::FavoriteAnimal)
                        .selection(picked).mode([Mode::None, Mode::Single, Mode::Multiple][mode as usize]);
                    if keep { list = list.escape(Escape::Keep); }
                    if search != 0 { list = list.search(cx.input(String::new())).autocomplete().placeholder(L::FindAnimal); }
                    rx::column().child(list).child(rx::div().id(Ids::Value).child(rx::text(move |cx| match &cx[picked] {
                        Picked::All => L::SelectedAll,
                        Picked::Keys(keys) => L::SelectedCount(keys.len()),
                    })))
                });
                return rx::column().child(Button::new(L::OpenChooser).on_click(move |cx| cx[show] = true)).child(chooser).into();
            }
            let picked = cx.input(if all { Picked::All } else if preselected { [1u16, 2].into_iter().collect() } else { Picked::<u16>::none() });
            let acted = cx.input(None::<u16>);
            let count: u16 = if empty { 0 } else if links { 2 } else if long { 200 } else { 5 };
            // The order the options show in, which a drag changes; with two
            // lists the first three animals here, the others in the second.
            let order = cx.input(if drag == 2 { alloc::vec![0u16, 1, 2] } else { (0..count).collect() });
            let others = cx.input(alloc::vec![3u16, 4]);
            let mut list = Listbox::labeled(|_, i: &u16| animal(*i)).label(L::FavoriteAnimal)
                .sections(move |cx| {
                    if !grouped && !separator { return alloc::vec![ListSection::new(cx[order].clone())]; }
                    let (mammals, others): (alloc::vec::Vec<_>, alloc::vec::Vec<_>) = cx[order].iter().copied().partition(|i| *i < 4);
                    if grouped {
                        alloc::vec![ListSection::titled(L::Mammals, mammals), ListSection::titled(L::Others, others)]
                    } else {
                        alloc::vec![ListSection::new(mammals), ListSection::new(others)]
                    }
                })
                .selection(picked)
                .mode([Mode::None, Mode::Single, Mode::Multiple][mode as usize])
                .disabled(|_, i| *i == 3)
                .empty(L::NoAnimals)
                .id(Ids::Subject);
            if named { list = list.option_label(|_, i| L::AnimalOption(Text::from(animal(*i)).words()).into()); }
            if links { list = list.option_href(animal_url); }
            if separator { list = list.separate_sections(); }
            if auto_focus { list = list.focus(craft_ui::rx::components::Focus::Virtual).auto_focus(AutoFocus::Selected); }
            if timing != 0 { list = list.select_on_press_up(timing == 2); }
            if replace { list = list.behavior(Behavior::Replace); }
            if horizontal { list = list.orientation(Orientation::Horizontal); }
            if rtl { list = list.rtl(true); }
            if layout { list = list.grid_layout(2); }
            if keys > 0 { list = list.mac_keys(keys == 1); }
            if keep { list = list.escape(Escape::Keep); }
            if actions { list = list.on_action(move |cx, i| cx[acted] = Some(*i)); }
            if search > 0 {
                // A search field over the options (an autocomplete): it keeps
                // focus while the arrows move the highlight.
                let query = cx.input(String::from(if search == 2 { "a" } else { "" }));
                list = list.search(query).autocomplete().placeholder(L::FindAnimal);
                if search == 3 { list = list.focus(craft_ui::rx::components::Focus::Roving); }
                if search == 4 { list = list.highlight_first_match(false); }
                if search == 5 {
                    let source = cx.resource(move |cx| cx[query].clone(), |query| async move {
                        craft_ui::tasks::sleep(120.0).await;
                        if query.is_empty() { alloc::vec![0, 1, 2, 3, 4] } else { alloc::vec![2, 4] }
                    });
                    list = list.sections(move |cx| alloc::vec![ListSection::new(cx[source.value].clone().unwrap_or_default())])
                        .matching(|_, _, _| true).loading(move |cx| cx[source.pending]);
                }
            }
            if long || pages { list = list.virtualized(32.0).h(px(200.0)); }
            if pages {
                // Twenty animals a page, each page a moment after it is asked for.
                let loaded = cx.async_items(|_| (), |_: (), from: Option<u16>| async move {
                    craft_ui::tasks::sleep(600.0).await;
                    let from = from.unwrap_or(0);
                    let page: alloc::vec::Vec<u16> = (from..from + 20).collect();
                    if from + 20 >= 100 { rx::Page::last(page) } else { rx::Page::more(page, from + 20) }
                });
                list = list.load(loaded);
            }
            if drag > 0 {
                // A drop between two options puts what was dragged there; a
                // drop from the other list takes it out of that one.
                list = list.on_reorder(reorder(order));
                if drag == 2 {
                    list = list.on_insert(insert(order)).on_drag_end(ended(order));
                    let second = Listbox::labeled(|_, i: &u16| animal(*i)).label(L::MoreAnimals).id(Ids::Control)
                        .sections(move |cx| alloc::vec![ListSection::new(cx[others].clone())])
                        .on_reorder(reorder(others)).on_insert(insert(others)).on_drag_end(ended(others));
                    let mut lists = rx::column().gap_2().w_full().child(list);
                    if refuses_drop {
                        let unavailable = Listbox::labeled(|_, _: &u16| L::NoAnimals).label(L::NoAnimals).empty(L::NoAnimals)
                            .drag_and_drop(rx::drag::DragAndDrop::new().on_root_drop(|_, _| {})
                                .preferred_operation(craft_ui::rx::collection::DropOperation::Cancel));
                        lists = lists.child(unavailable);
                    }
                    return super::directed(rtl, lists.child(second).into());
                }
            }
            let sample = rx::column().gap_2().w_full()
                .child(if all {
                    Button::new(L::SelectAll).outline().on_click(move |cx| cx[picked] = Picked::All)
                } else if preselected {
                    Button::new(L::SelectTwo).outline().on_click(move |cx| cx[picked] = [1u16, 2].into_iter().collect())
                } else {
                    Button::new(L::ClearSelection).outline().on_click(move |cx| cx[picked] = Picked::none())
                })
                .child(list)
                .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| match &cx[picked] {
                    Picked::All => L::SelectedAll,
                    Picked::Keys(k) => L::SelectedCount(k.len()),
                })))
                .child(rx::div().id(Ids::Count).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| match cx[acted] { Some(i) => animal(i), None => L::NoAction })))
                .into();
            super::directed(rtl, sample)
        }))
        .into();
    let code = cx.derive(move |cx| {
        let animals = "Listbox::labeled(|_, i| animal(*i))\n    .label(\"Favorite animal\")";
        let mode = ["\n    .mode(Mode::None)", "\n    .mode(Mode::Single)", ""][cx[mode] as usize];
        let query = "let query = cx.input(String::new());\n";
        match shown(cx) {
            Shown::Data => {
                let (search, load) = (cx[search] != 0, cx[pages] || cx[search] != 0);
                return format!("{}{}{animals}\n    .sections(move |cx| vec![ListSection::new({})])\n    .selection(picked).mode(Mode::Multiple)\n    .empty(\"No animals\"){}{}",
                    if search { "let query = cx.input(String::from(\"dog\"));\n" } else { "" },
                    if search { "let loaded = cx.async_items(|cx| cx[query].clone(), |query, _| find(query));\n" } else if load { "let loaded = cx.async_items(|_| (), |_, from| load_page(from));\n" } else { "" },
                    if load { "loaded.get(cx).clone()" } else { "cx[order].clone()" },
                    if load { "\n    .loading(move |cx| loaded.is_loading(cx))" } else { "" },
                    if search { "\n    .search(query).autocomplete().matching(|_, _, _| true)\n    .placeholder(\"Find an animal\")" } else { "" });
            }
            Shown::Touch => return format!("{animals}\n    .items(0..3).mode(Mode::Multiple).selection(picked)\n    .drag_and_drop(DragAndDrop::new().draggable(|_, _| true)\n        .on_drag_start(count_start).on_drag_end(count_move)){}\nDropZone::new(\"Drop touch selection\").on_drop(receive)",
                if cx[drag] == 14 { "\n    .behavior(Behavior::Replace)\n    .on_action(|cx, i| cx[acted] = Some(*i))" } else { "" }),
            Shown::Positioned => return positioned_code("Listbox", "", cx[horizontal], cx[rtl], cx[empty], cx[long]),
            Shown::Targets => return drop_target_code(cx[drag]),
            Shown::Trigger => return format!("let picked = cx.input(None::<u16>).into_binding().on_change(move |cx, _| {{\n    if let Some(el) = cx[trigger] {{ el.focus(); }}\n}});\n{animals}\n    .items(0..3).selection(picked).mac_keys(true)"),
            Shown::Dialog => {
                let list = format!("{animals}\n    .items(0..3).selection(picked){mode}{}{}", if cx[keep] { "\n    .escape(Escape::Keep)" } else { "" },
                    if cx[search] != 0 { "\n    .search(query).autocomplete().placeholder(\"Find an animal\")" } else { "" });
                return format!("let picked = cx.input({});\n{}Dialog::new(open).title(\"Choose an animal\").not_closable().keyboard(true)\n    .content_element(|_| column().child({}))", if cx[preselected] { "Picked::from_iter([0])" } else { "Picked::none()" },
                    if cx[search] != 0 { query } else { "" }, list.replace('\n', "\n        "));
            }
            Shown::Options => {}
        }
        let mut code = String::from(if cx[all] { "let picked = cx.input(Picked::All);\n" } else if cx[preselected] { "let picked = cx.input(Picked::from_iter([1, 2]));\n" } else { "let picked = cx.input(Picked::none());\n" });
        if cx[search] > 0 { code += if cx[search] == 2 { "let query = cx.input(String::from(\"a\")); // starting \"a\"\n" } else { query }; }
        code += animals;
        // A drag changes the order the options show in.
        let (some, mammals, others) = if cx[drag] > 0 { ("cx[order].clone()", "mammals(&cx[order])", "others(&cx[order])") } else { ("0..5", "0..4", "[4]") };
        code += &if cx[pages] { String::from("\n    .load(cx.async_items(|_| (), |_, from| load_page(from)))") }
            else if cx[search] == 5 { String::from("\n    .sections(move |cx| vec![ListSection::new(results(cx))])\n    .matching(|_, _, _| true).loading(move |cx| cx[source.pending])") }
            else if cx[empty] { String::from("\n    .items([])") }
            else if cx[grouped] { format!("\n    .sections(|cx| vec![\n        ListSection::titled(\"Mammals\", {mammals}),\n        ListSection::titled(\"Other animals\", {others}),\n    ])") }
            else if cx[separator] { format!("\n    .sections(|cx| vec![ListSection::new({mammals}), ListSection::new({others})])") }
            else if cx[drag] > 0 { format!("\n    .sections(|cx| vec![ListSection::new({some})])") }
            else { format!("\n    .items(0..{})", if cx[links] { 2 } else if cx[long] { 200 } else { 5 }) };
        code += "\n    .selection(picked)";
        if cx[named] { code += "\n    .option_label(|_, i| Msg::AnimalOption(Text::from(animal(*i)).words()).into())"; }
        if cx[links] { code += "\n    .option_href(animal_url)"; }
        if cx[separator] && !cx[empty] { code += "\n    .separate_sections()"; }
        if cx[auto_focus] { code += "\n    .focus(Focus::Virtual).auto_focus(AutoFocus::Selected)"; }
        code += ["", "\n    .select_on_press_up(false)", "\n    .select_on_press_up(true)"][cx[timing] as usize];
        code += mode;
        code += "\n    .disabled(|_, i| *i == 3)\n    .empty(\"No animals\")";
        if cx[replace] { code += "\n    .behavior(Behavior::Replace)"; }
        if cx[horizontal] { code += "\n    .orientation(Orientation::Horizontal)"; }
        if cx[rtl] { code += "\n    .rtl(true)"; }
        if cx[layout] { code += "\n    .grid_layout(2)"; }
        code += ["", "\n    .mac_keys(true)", "\n    .mac_keys(false)"][cx[keys] as usize];
        if cx[keep] { code += "\n    .escape(Escape::Keep)"; }
        if cx[search] > 0 { code += "\n    .search(query).autocomplete().placeholder(\"Find an animal\")"; }
        code += ["", "", "", "\n    .focus(Focus::Roving)", "\n    .highlight_first_match(false)", ""][cx[search] as usize];
        if cx[actions] { code += "\n    .on_action(|cx, i| cx[acted] = Some(*i))"; }
        if cx[long] || cx[pages] { code += "\n    .virtualized(32.0).h(px(200.0))"; }
        if cx[drag] > 0 { code += "\n    .on_reorder(|cx, e| cx[order] = e.apply(&cx[order]))"; }
        if cx[drag] == 2 {
            let between = "\n    .on_insert(insert(order))\n    .on_drag_end(remove_moved(order))";
            code += between;
            if cx[refuses_drop] { code += "\nListbox::labeled(|_, _| \"No animals\").label(\"No animals\").empty(\"No animals\")\n    .drag_and_drop(DragAndDrop::new().on_root_drop(|_, _| {})\n        .preferred_operation(DropOperation::Cancel))"; }
            code += "\nListbox::labeled(|_, i| animal(*i)).label(\"More animals\")\n    .sections(|cx| vec![ListSection::new(cx[others].clone())])\n    .on_reorder(|cx, e| cx[others] = e.apply(&cx[others]))";
            code += &between.replace("order", "others");
        }
        super::directed_code(cx[rtl], code)
    });
    let options = move |cx: &rx::Ctx<'b>| shown(cx) == Shown::Options;
    let placed = move |cx: &rx::Ctx<'b>| matches!(shown(cx), Shown::Options | Shown::Positioned);
    let chosen = move |cx: &rx::Ctx<'b>| matches!(shown(cx), Shown::Options | Shown::Dialog);
    let picks = move |cx: &rx::Ctx<'b>| options(cx) && cx[mode] != 0;
    // The options the story lists itself, not a page or a search's answer.
    let listed = move |cx: &rx::Ctx<'b>| options(cx) && !cx[pages] && cx[search] != 5;
    Parts { canvas, code, controls: alloc::vec![
        choice(drag, Arg::Drag, &[Text::from(M::DragOff), M::DragReorder.into(), M::DragTwoLists.into(), M::DropOnOptions.into(), M::DropOnList.into(),
            M::DropOnLoadingList.into(), M::DropPageTargets.into(), M::DropPageUnavailable.into(), M::DropPageUnavailableEnds.into(), M::DropScrollLongList.into(),
            M::DropAfterSelection.into(), M::DropOnSelection.into(), M::DropByPosition.into(), L::AssistiveTouch.into(), L::AssistiveTouchActions.into()]).when(move |cx| !cx[removable] && !cx[focus_on_select] && !cx[dialog]),
        bool_arg(refuses_drop, Arg::Disabled).when(move |cx| options(cx) && cx[drag] == 2),
        bool_arg(removable, Arg::Removable),
        ArgControl::new(Arg::Action, Switch::new(focus_on_select).label(L::MoveFocusOnSelection).id(Arg::Action)).when(move |cx| !cx[removable] && cx[drag] < 3),
        bool_arg(dialog, Arg::Contain).when(move |cx| !cx[removable] && cx[drag] < 3 && !cx[focus_on_select]),
        choice(mode, Arg::SelectionMode, &[M::ModeNone, M::ModeSingle, M::ModeMultiple]).when(chosen),
        bool_arg(replace, Arg::Replace).when(picks),
        bool_arg(horizontal, Arg::Horizontal).when(placed),
        bool_arg(rtl, Arg::Rtl).when(placed),
        choice(keys, Arg::KeysOf, &[M::PlatformKeys, M::MacKeys, M::WindowsKeys]).when(options),
        bool_arg(keep, Arg::EscapeKeeps).when(move |cx| chosen(cx) && cx[mode] != 0),
        bool_arg(actions, Arg::Actions).when(options),
        bool_arg(empty, Arg::Empty).when(move |cx| listed(cx) || shown(cx) == Shown::Positioned),
        bool_arg(long, Arg::Long).when(move |cx| placed(cx) && !cx[pages]),
        bool_arg(preselected, Arg::Preselected).when(move |cx| options(cx) && !cx[all] || shown(cx) == Shown::Dialog),
        bool_arg(pages, Arg::InPages).when(move |cx| options(cx) || shown(cx) == Shown::Data && cx[search] == 0),
        bool_arg(layout, Arg::GridLayout).when(options),
        ArgControl::new(Arg::Searchable, TabBar::new(search).pill().wrap().id(Arg::Searchable)
            .tab(0, M::SearchNone).tab(1, M::SearchField).tab(2, M::SearchStarted)
            .tab(3, L::SearchRoving).tab(4, L::SearchNoHighlight).tab(5, L::SearchRemote)).when(move |cx| chosen(cx) || shown(cx) == Shown::Data),
        bool_arg(named, Arg::Label).when(options),
        bool_arg(auto_focus, Arg::AutoFocus).when(options),
        ArgControl::new(Arg::OnRelease, TabBar::new(timing).pill().wrap().id(Arg::OnRelease)
            .tab(0, L::DefaultTiming).tab(1, L::PointerDown).tab(2, L::PointerUp)).when(move |cx| picks(cx) && cx[drag] == 0 && !cx[links]),
        bool_arg(all, Arg::Checked).when(options),
        bool_arg(grouped, Arg::Sections).when(move |cx| listed(cx) && !cx[empty]),
        bool_arg(links, Arg::Links).when(options),
        // Between two sections, which the two links are not.
        bool_arg(separator, Arg::Separator).when(move |cx| listed(cx) && !cx[empty] && !cx[links] && cx[drag] != 2),
    ] }
}

pub(super) const GRID_LIST: Spec = Spec {
    group: Group::Inputs, title: M::GridListStory, name: "GridList", key: "grid list rows controls select checkboxes", icon: GalleryIcon::GridList, about: M::GridListAbout,
    parts: grid_list,
};

/// What the grid list story says.
#[messages]
pub enum GridListMsg {
    #[text("Animals")] Animals,
    #[text("About {0}")] About(String),
    #[text("Kangaroo notes")] Notes,
    #[text("Shown: {0}")] Shown(String),
    #[text("Nothing shown yet")] NothingShown,
    #[text("Mammals")] Mammals,
    #[text("Others")] Others,
    #[text("Add an animal")] AddAnimal,
    #[text("Import animals")] ImportAnimals,
    #[text("Search animals")] SearchAnimals,
    #[text("Select Dog")] SelectDog,
    #[text("Leave focus alone")] KeepFocus,
    #[text("Focus the grid")] FocusGrid,
    #[text("Focus the first row")] FocusFirstRow,
    #[text("Focus the last row")] FocusLastRow,
    #[text("Escape reached the page")] EscapeReachedPage,
    #[text("Open animals dialog")] OpenDialog,
    #[text("Animals dialog")] AnimalsDialog,
    #[text("Animal tags")] Tags,
    #[text("Tag {0}")] NumberedTag(u64),
    #[text("Removed tag {0}")] RemovedTag(u64),
    #[text("Pick a name")] GridCombo,
    #[text("Format an animal")] Toolbar,
    #[text("Animal notes")] PlainField,
    #[text("Drag with the row")] DragRow,
    #[text("Drag with the handle")] DragHandle,
    #[text("Drop on another grid's row")] DragToRow,
    #[text("Drop on another grid")] DragToGrid,
    #[text("Customize drop indicators")] CustomIndicators,
    #[text("Custom insertion marker")] CustomInsertionMarker,
    #[text("Customize the drag preview")] CustomPreview,
    #[text("Preview of {0}")] PreviewOf(String),
    #[text("Cat picture")] CatPicture,
    #[text("Drag {0}")] DragAnimal(String),
    #[text("Drag starts: {0}")] DragStarts(u64),
    #[text("Drag ends: {0}")] DragEnds(u64),
    #[text("Order: {0}")] DragOrder(String),
    #[text("Keep all rows selected")] PreserveSelection,
    #[text("Dropped on {0}: {1}")] DragResult(String, String),
    #[text("Dropped before {0}")] DroppedBefore(String),
    #[text("Dropped after {0}")] DroppedAfter(String),
    #[text("Dropped on the collection")] DroppedOnCollection,
    #[text("Nothing dropped yet")] NoDrop,
    #[text("Reordered within a section")] ReorderedSection,
    #[text("Moved between sections")] MovedSection,
    #[text("Drag grid items with a screen reader")] AssistiveDrag,
    #[text("Drop between grid rows with a screen reader")] AssistiveInsertion,
    #[text("Note to drag")] AssistiveNote,
    #[text("Grid drop source")] AssistiveSource,
    #[text("Destination grid")] AssistiveGrid,
    #[text("Drop calls: {0}. {1}")] AssistiveDropReport(usize, String),
    #[text("Collect dragged animals")] AssistiveDestination,
    #[text("Started dragging: {0}")] DragStartedItems(String),
    #[text("Moved out of the grid: {0}")] DragEndedItems(String),
    #[text("Collected {0} in both formats: {1}")] DragCollectedFormats(String, String),
}
use GridListMsg as G;

/// The animal of key `i`, as words in a message.
fn animal_name(i: u16) -> String { craft_ui::strings::text(&animal(i)) }

fn grid_cat_picture<'b>() -> rx::View<'b> {
    rx::view(|cx| {
        let image = craft_ui::image::add(2, 2, alloc::vec![97, 70, 45, 255, 178, 144, 110, 255, 178, 144, 110, 255, 97, 70, 45, 255]);
        cx.on_cleanup(move |_| craft_ui::image::remove(image));
        rx::div().image(image).size_6().rounded_md().aria_label(G::CatPicture)
    })
}

fn grid_list<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::a11y::Orientation;
    use craft_ui::rx::collection::{Behavior, Escape, Mode, Picked};
    let (mode, replace, checks, tabs, focusing, layout, horizontal, rtl) = (cx.input(2u8), cx.input(false), cx.input(false), cx.input(false), cx.input(0u8), cx.input(false), cx.input(false), cx.input(false));
    let (keep, actions, empty, long, sections, pages) = (cx.input(false), cx.input(false), cx.input(0u8), cx.input(false), cx.input(false), cx.input(false));
    let on_release = cx.input(false);
    let (autofocus, all, required) = (cx.input(0u8), cx.input(false), cx.input(false));
    let (links, dialog, tags, composites) = (cx.input(false), cx.input(false), cx.input(false), cx.input(false));
    let (drag, drag_disabled) = (cx.input(0u8), cx.input(false));
    let opened = cx.input(false);
    let args = move |cx: &rx::Ctx<'b>| ((cx[mode], cx[replace], cx[checks], cx[tabs], cx[focusing], cx[layout], cx[horizontal], cx[rtl]),
        (cx[keep], cx[actions], cx[empty], cx[long], cx[sections], cx[pages], cx[on_release]),
        (cx[autofocus], cx[all], cx[required], cx[links], cx[dialog], cx[tags], cx[composites], cx[drag], cx[drag_disabled]));
    let canvas = rx::column().gap_3().w_full().max_w(px(420.0))
        .child(dynamic(args, move |cx, ((mode, replace, checks, tabs, focusing, layout, horizontal, rtl), (keep, actions, empty, long, sections, pages, on_release),
            (autofocus, all, required, links, dialog, tags, composites, drag, drag_disabled))| {
            if drag == 7 { return positioned_drops(cx, Some(if layout { 2 } else { 1 }), horizontal, rtl, empty, long); }
            if drag == 8 { return grid_assistive_drag(cx); }
            if drag == 9 { return grid_assistive_insertion(cx); }
            if drag != 0 { return grid_list_drag(cx, drag, horizontal, sections, all, long, drag_disabled, actions); }
            if dialog {
                return rx::column().child(Button::new(G::OpenDialog).on_click(move |cx| cx[opened] = true))
                    .child(Dialog::new(opened).title(G::AnimalsDialog).content_element(move |cx| {
                        let search = cx.input(String::new());
                        let picked = cx.input(Picked::<u16>::none());
                        rx::column().gap_2()
                            .child(TextInput::new(search).label(G::SearchAnimals))
                            .child(GridList::labeled(|_, i: &u16| animal(*i)).label(G::Animals)
                                .items(alloc::vec![0, 1, 2]).selection(picked).mode(Mode::Multiple).checkboxes())
                    })).into();
            }
            let picked = cx.input(if all { Picked::All } else if required { [0u16].into_iter().collect() } else { Picked::none() });
            let escaped = cx.input(false);
            let removed_tag = cx.input(None::<u8>);
            let acted = cx.input(None::<u16>);
            let shown = cx.input(None::<u16>);
            let notes = cx.input(String::new());
            let count: u16 = if empty > 0 { 0 } else if long { 200 } else { 5 };
            let mut list = GridList::labeled(|_, i: &u16| animal(*i)).label(G::Animals)
                .selection(picked)
                .mode([Mode::None, Mode::Single, Mode::Multiple][mode as usize])
                .disabled(move |_, i| !all && *i == 3)
                .row(move |row| {
                    let i = row.key;
                    if tags && i == 0 {
                        let mut group = TagGroup::labeled(|_| alloc::vec![1u8, 2, 3], |_, key| G::NumberedTag(u64::from(*key))).label(G::Tags);
                        if tabs { group = group.on_remove(move |cx, keys| cx[removed_tag] = keys.first().copied()); }
                        return group.into();
                    }
                    if composites {
                        return match i {
                            0 => Combobox::labeled(row.cx.input(None::<&'static str>), |_, name| Text::data(*name))
                                .items(["Ada", "Grace"]).accessibility_label(G::GridCombo).into(),
                            1 => Toolbar::new().label(G::Toolbar).child(Button::new(M::Bold)).child(Button::new(M::Italic)).into(),
                            2 => TextInput::new(notes).label(G::PlainField).into(),
                            _ => rx::label(animal(i)).into(),
                        };
                    }
                    let name = animal_name(i);
                    let mut line = rx::row().flex_1().items_center().gap_2()
                        .child(rx::div().flex_1().text_no_wrap().child(rx::label(animal(i))))
                        .child(Button::new(G::About(name)).ghost().on_click(move |cx| cx[shown] = Some(i)));
                    if i == 0 && actions { line = line.child(grid_cat_picture()); }
                    if i == 2 { line = line.child(TextInput::new(notes).placeholder(G::Notes).label(G::Notes).w(px(120.0))); }
                    line.into()
                })
                .id(Ids::Subject);
            list = if sections {
                list.sections(move |_| alloc::vec![ListSection::titled(G::Mammals, (0..count).filter(|i| *i != 4)), ListSection::titled(G::Others, (0..count).filter(|i| *i == 4))])
            } else {
                list.items((0..count).collect())
            };
            if replace { list = list.behavior(Behavior::Replace); }
            if required { list = list.disallow_empty(); }
            if links {
                list = list.row_href(|which| match which {
                    0 => Some(craft_ui::url::Url::from_static("https://example.com/cat")),
                    1 => Some(craft_ui::url::Url::from_static("https://example.com/dog")),
                    _ => None,
                });
            }
            list = match autofocus {
                1 => list.auto_focus_root(),
                2 => list.auto_focus(AutoFocus::First),
                3 => list.auto_focus(AutoFocus::Last),
                _ => list,
            };
            if checks { list = list.checkboxes(); }
            if tabs { list = list.tab_keys(); }
            if focusing > 0 { list = list.child_focus(); }
            if focusing == 2 { list = list.arrows_from_controls(); }
            if layout { list = list.grid_layout(2); }
            if horizontal { list = list.orientation(Orientation::Horizontal); }
            if rtl { list = list.rtl(true); }
            if keep { list = list.escape(Escape::Keep); }
            if on_release { list = list.select_on_press_up(); }
            if actions { list = list.on_action(move |cx, i| cx[acted] = Some(*i)); }
            list = without_rows(list, empty);
            if long || pages { list = list.virtualized(40.0).h(px(240.0)); }
            if pages {
                // Twenty animals a page, each page a second and a half after it is asked for.
                let loaded = cx.async_items(|_| (), |_: (), from: Option<u16>| async move {
                    craft_ui::tasks::sleep(if from.is_none() { 1500.0 } else { 3000.0 }).await;
                    let from = from.unwrap_or(0);
                    let page: alloc::vec::Vec<u16> = (from..from + 20).collect();
                    if from + 20 >= 100 { rx::Page::last(page) } else { rx::Page::more(page, from + 20) }
                });
                list = list.loading(move |cx| loaded.is_loading(cx)).on_load_more(move |cx| loaded.load_more(cx)).sections(move |cx| alloc::vec![ListSection::new(loaded.get(cx).clone())]);
            }
            let list = if rtl { super::directed(true, list.into_view()) } else { list.into_view() };
            rx::column().gap_2().w_full()
                .on(rx::KeyDown, move |cx, event| {
                    if event.is(craft_ui::events::Key::Escape) { cx[escaped] = true; }
                })
                .child(Button::new(L::ClearSelection).outline().on_click(move |cx| if !required { cx[picked] = Picked::none(); }))
                .child(list)
                .child(Button::new(G::SelectDog).outline().on_click(move |cx| cx[picked] = [1u16].into_iter().collect()))
                .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| match &cx[picked] {
                    Picked::All => L::SelectedAll,
                    Picked::Keys(k) => L::SelectedCount(k.len()),
                })))
                .child(rx::div().id(Ids::Count).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| match cx[acted] { Some(i) => animal(i), None => L::NoAction })))
                .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| match cx[shown] { Some(i) => G::Shown(animal_name(i)), None => G::NothingShown })))
                .child(rx::show(move |cx| required && cx[escaped]).then(|_| rx::label(G::EscapeReachedPage).into()))
                .child(rx::show(move |cx| cx[removed_tag].is_some()).then(move |_| rx::text(move |cx|
                    G::RemovedTag(u64::from(cx[removed_tag].unwrap_or_default()))).into()))
                .into()
        }))
        .into();
    let code = cx.derive(move |cx| {
        match cx[drag] {
            0 => {}
            7 => return positioned_code("GridList", &format!("\n    .grid_layout({}){}", if cx[layout] { 2 } else { 1 }, without_rows_code(cx[empty])), cx[horizontal], cx[rtl], cx[empty] != 0, cx[long]),
            8 => return String::from("GridList::labeled(|_, i| animal(*i))\n    .label(\"Animals\")\n    .sections(|cx| vec![ListSection::new(cx[items].clone())])\n    .selection(picked).mode(Mode::Multiple)\n    .row(|row| row_with_its_handle(row))\n    .drag_and_drop(DragAndDrop::new().allowed_operations(Operations::MOVE)\n        .drag_items(|_, keys| as_text_and_folders(keys))\n        .on_drag_start(note_start).on_drag_end(remove_moved))\nDropZone::new(\"Collect dragged animals\").on_drop(collect)"),
            9 => return String::from("GridList::labeled(|_, row| Text::data(row.clone()))\n    .label(\"Destination grid\")\n    .sections(|cx| vec![ListSection::new(cx[rows].clone())])\n    .selection(picked).mode(Mode::Multiple)\n    .drag_and_drop(DragAndDrop::new().accept_text()\n        .item_droppable(|_, row| row != \"Two\")\n        .on_root_drop(append).on_insert(insert_between))"),
            drag => return grid_drag_code(drag, cx[horizontal], cx[sections], cx[all], cx[long], cx[drag_disabled], cx[actions]),
        }
        if cx[dialog] { return String::from("Dialog::new(open).title(\"Animals dialog\").content_element(|cx| column()\n    .child(TextInput::new(search).label(\"Search animals\"))\n    .child(GridList::labeled(|_, i| animal(*i)).label(\"Animals\")\n        .items(vec![0, 1, 2]).selection(picked)\n        .mode(Mode::Multiple).checkboxes()))"); }
        let mut code = format!("let picked = cx.input({});\nGridList::labeled(|_, i| animal(*i))\n    .label(\"Animals\")", if cx[all] { "Picked::All" } else if cx[required] { "Picked::from_iter([0])" } else { "Picked::none()" });
        let end = if cx[empty] > 0 { 0 } else if cx[long] { 200 } else { 5 };
        code += &if cx[pages] { String::from("\n    .sections(|cx| vec![ListSection::new(loaded.get(cx).clone())])\n    .loading(|cx| loaded.is_loading(cx))\n    .on_load_more(|cx| loaded.load_more(cx))") }
            else if cx[sections] { format!("\n    .sections(|_| vec![\n        ListSection::titled(\"Mammals\", (0..{end}).filter(|i| *i != 4)),\n        ListSection::titled(\"Others\", (0..{end}).filter(|i| *i == 4)),\n    ])") }
            else { format!("\n    .items((0..{end}).collect())") };
        code += "\n    .selection(picked)";
        code += ["\n    .mode(Mode::None)", "\n    .mode(Mode::Single)", ""][cx[mode] as usize];
        if !cx[all] { code += "\n    .disabled(|_, i| *i == 3)"; }
        code += match (cx[tags], cx[composites]) {
            (false, false) => "\n    .row(|row| name_and_about_button(row))",
            (true, false) => "\n    .row(|row| if row.key == 0 { animal_tags() } else { name_and_about_button(row) })",
            (false, true) => "\n    .row(|row| combobox_toolbar_or_field(row))",
            (true, true) => "\n    .row(|row| if row.key == 0 { animal_tags() } else { combobox_toolbar_or_field(row) })",
        };
        if cx[replace] { code += "\n    .behavior(Behavior::Replace)"; }
        if cx[required] { code += "\n    .disallow_empty()"; }
        if cx[links] { code += "\n    .row_href(|i| destination(i))"; }
        code += ["", "\n    .auto_focus_root()", "\n    .auto_focus(AutoFocus::First)", "\n    .auto_focus(AutoFocus::Last)"][cx[autofocus] as usize];
        if cx[checks] { code += "\n    .checkboxes()"; }
        if cx[tabs] { code += "\n    .tab_keys()"; }
        if cx[focusing] > 0 { code += "\n    .child_focus()"; }
        if cx[focusing] == 2 { code += "\n    .arrows_from_controls()"; }
        if cx[layout] { code += "\n    .grid_layout(2)"; }
        if cx[horizontal] { code += "\n    .orientation(Orientation::Horizontal)"; }
        if cx[rtl] { code += "\n    .rtl(true)"; }
        if cx[keep] { code += "\n    .escape(Escape::Keep)"; }
        if cx[on_release] { code += "\n    .select_on_press_up()"; }
        if cx[actions] { code += "\n    .on_action(|cx, i| cx[acted] = Some(*i))"; }
        code += without_rows_code(cx[empty]);
        if cx[long] || cx[pages] { code += "\n    .virtualized(40.0).h(px(240.0))"; }
        super::directed_code(cx[rtl], code)
    });
    let grid = move |cx: &rx::Ctx<'b>| cx[drag] == 0 && !cx[dialog];
    // While it has rows: pages bring their own, after what is shown without.
    let rows = move |cx: &rx::Ctx<'b>| grid(cx) && (cx[pages] || cx[empty] == 0);
    let picks = move |cx: &rx::Ctx<'b>| rows(cx) && cx[mode] != 0;
    let dragged = move |cx: &rx::Ctx<'b>| matches!(cx[drag], 1..=6);
    let placed = move |cx: &rx::Ctx<'b>| cx[drag] == 7;
    Parts { canvas, code, controls: alloc::vec![
        ArgControl::new(Arg::Drag, TabBar::new(drag).pill().wrap().id(Arg::Drag).tab(0, M::DragOff)
            .tab(1, G::DragRow).tab(2, G::DragHandle).tab(3, G::DragToRow).tab(4, G::DragToGrid)
            .tab(5, G::CustomIndicators).tab(6, G::CustomPreview).tab(7, M::DropByPosition)
            .tab(8, G::AssistiveDrag).tab(9, G::AssistiveInsertion)),
        bool_arg(drag_disabled, Arg::Disabled).when(dragged),
        bool_arg(dialog, Arg::Contain).when(move |cx| cx[drag] == 0),
        choice(mode, Arg::SelectionMode, &[M::ModeNone, M::ModeSingle, M::ModeMultiple]).when(rows),
        bool_arg(replace, Arg::Replace).when(picks),
        bool_arg(checks, Arg::Checkboxes).when(picks),
        // A grid's and a horizontal list's rows have these keys as they are.
        bool_arg(tabs, Arg::TabKeys).when(move |cx| rows(cx) && !cx[layout] && !cx[horizontal]),
        choice(focusing, Arg::ChildFocus, &[M::FocusRows, M::FocusControls, M::FocusControlsArrows]).when(rows),
        bool_arg(layout, Arg::GridLayout).when(move |cx| rows(cx) || placed(cx)),
        bool_arg(horizontal, Arg::Horizontal).when(move |cx| grid(cx) || dragged(cx) || placed(cx)),
        bool_arg(rtl, Arg::Rtl).when(move |cx| grid(cx) || placed(cx)),
        bool_arg(keep, Arg::EscapeKeeps).when(move |cx| picks(cx) && !cx[required]),
        bool_arg(actions, Arg::Actions).when(move |cx| rows(cx) || dragged(cx)),
        choice(empty, Arg::Empty, &[M::EmptyOff, M::EmptyText, M::EmptyControls]).when(move |cx| grid(cx) || placed(cx)),
        bool_arg(long, Arg::Long).when(move |cx| cx[drag] < 8 && !(cx[drag] == 0 && (cx[dialog] || cx[pages]))),
        bool_arg(sections, Arg::Sections).when(move |cx| rows(cx) && !cx[pages] || dragged(cx)),
        bool_arg(pages, Arg::InPages).when(grid),
        bool_arg(on_release, Arg::OnRelease).when(picks),
        bool_arg(all, Arg::Preselected).when(move |cx| grid(cx) || dragged(cx)),
        bool_arg(required, Arg::Required).when(grid),
        bool_arg(links, Arg::Links).when(rows),
        bool_arg(tags, Arg::RowControls).when(rows),
        bool_arg(composites, Arg::Combo).when(rows),
        ArgControl::new(Arg::AutoFocus, TabBar::new(autofocus).pill().wrap().id(Arg::AutoFocus)
            .tab(0, G::KeepFocus).tab(1, G::FocusGrid).tab(2, G::FocusFirstRow).tab(3, G::FocusLastRow)).when(rows),
    ] }
}

/// The code of [`grid_list_drag`].
fn grid_drag_code(drag: u8, horizontal: bool, sections: bool, all: bool, long: bool, disabled: bool, actions: bool) -> String {
    let mut code = format!("let picked = cx.input({});\nlet order = cx.input(Vec::from_iter(0..{}));\nGridList::labeled(|_, i| animal(*i))\n    .label(\"Animals\")", if all { "Picked::All" } else { "Picked::none()" }, if long { 24 } else if sections { 5 } else { 3 });
    code += if sections { "\n    .sections(|cx| vec![\n        ListSection::titled(\"Mammals\", mammals(&cx[order])),\n        ListSection::titled(\"Others\", others(&cx[order])),\n    ])" } else { "\n    .sections(|cx| vec![ListSection::new(cx[order].clone())])" };
    code += "\n    .selection(picked).mode(Mode::Multiple)";
    if disabled { code += "\n    .disabled(|_, i| *i == 1)"; }
    code += "\n    .row(|row| row_with_its_handle(row))\n    .drag_and_drop(DragAndDrop::new()";
    if matches!(drag, 2 | 6) { code += "\n        .pointer_from_handle()"; }
    if drag == 5 { code += "\n        .render_drop_indicator(|_, _| label(\"Custom insertion marker\").into())"; }
    if drag == 6 { code += "\n        .render_drag_preview(|_, keys| label(preview_of(keys)).into())"; }
    if !matches!(drag, 3 | 4) {
        code += "\n        .on_reorder(|cx, e| cx[order] = e.apply(&cx[order]))";
        if sections { code += "\n        .on_move(|cx, e| move_to_section(cx, e))"; }
    }
    code += "\n        .on_drag_start(|cx, _| cx[starts] += 1)\n        .on_drag_end(|cx, _| cx[ends] += 1))";
    if horizontal { code += "\n    .orientation(Orientation::Horizontal)"; }
    if long { code += "\n    .virtualized(36.0).h(px(140.0))"; }
    if actions { code += "\n    .on_action(|cx, i| cx[acted] = Some(*i))"; }
    if drag >= 3 {
        code += "\nGridList::labeled(|_, i| animal(*i)).label(\"More animals\")\n    .items(vec![3, 4]).mode(Mode::None)";
        code += if drag == 3 { "\n    .drag_and_drop(DragAndDrop::new()\n        .on_item_drop(|cx, e| cx[dropped] = Some((name_of(e.key), e.items.texts.join(\", \")))))" } else { "\n    .drag_and_drop(DragAndDrop::new()\n        .on_root_drop(|cx, e| cx[dropped] = Some((\"the grid\".into(), e.items.texts.join(\", \")))))" };
    }
    code
}

fn grid_assistive_insertion<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use rx::collection::{DropPosition, Mode, Operations, Picked};
    let rows = cx.input(["One", "Two", "Three"].map(String::from).to_vec());
    let selected = cx.input(Picked::<String>::none());
    let drops = cx.input(0usize);
    let reported = cx.input(String::new());
    let source = Listbox::labeled(|_, _: &u8| G::AssistiveNote).label(G::AssistiveSource).mode(Mode::None).items([0])
        .drag_and_drop(rx::drag::DragAndDrop::new().allowed_operations(Operations::MOVE)
            .drag_items(|_, _| alloc::vec![rx::drag::DragItem::text("text/plain", "hello world")]));
    let destination = GridList::labeled(|_, key: &String| Text::data(key.clone())).label(G::AssistiveGrid)
        .mode(Mode::Multiple).selection(selected).sections(move |cx| alloc::vec![ListSection::new(cx[rows].clone())])
        .drag_and_drop(rx::drag::DragAndDrop::new().accept_text().item_droppable(|_, key: &String| key != "Two")
            .on_root_drop(move |cx, drop| {
                cx[drops] += 1;
                cx[rows].extend(drop.items.texts.iter().cloned());
            })
            .on_insert(move |cx, drop| {
                let Some(key) = drop.target.key() else { return; };
                let Some(place) = cx[rows].iter().position(|row| row == key) else { return; };
                let Some(position) = drop.target.position() else { return; };
                let at = place + usize::from(position == DropPosition::After);
                let formats = drop.items.data.iter().flat_map(rx::drag::DragItem::formats)
                    .map(|(media_type, text)| format!("{media_type}: {text}")).collect::<alloc::vec::Vec<_>>().join(", ");
                cx[drops] += 1;
                cx[reported] = format!("{:?} {position:?} {key} ({formats})", drop.operation);
                cx[rows].splice(at..at, drop.items.texts.iter().cloned());
            }));
    rx::column().gap_2().w_full().child(source).child(destination)
        .child(rx::div().id(Ids::DropTarget).child(rx::text(move |cx| {
            if cx[drops] == 0 { G::NoDrop } else { G::AssistiveDropReport(cx[drops], cx[reported].clone()) }
        }))).into()
}

fn grid_assistive_drag<'b>(cx: &mut rx::Ui<'b>) -> rx::View<'b> {
    use rx::collection::{DropOperation, Mode, Operations, Picked};
    let items = cx.input(alloc::vec![0u16, 1, 2]);
    let selection = cx.input(Picked::<u16>::none());
    let started = cx.input(String::new());
    let ended = cx.input(String::new());
    let received = cx.input(None::<(String, String)>);
    let join = |keys: &[u16]| keys.iter().copied().map(animal_name).collect::<alloc::vec::Vec<_>>().join(", ");
    let source = GridList::labeled(|_, key: &u16| animal(*key)).label(G::Animals)
        .mode(Mode::Multiple).selection(selection).sections(move |cx| alloc::vec![ListSection::new(cx[items].clone())])
        .row(|row| rx::row().items_center().gap_1()
            .child(row.states().drag_handle(G::DragAnimal(animal_name(row.key))).expect("drag handle configured"))
            .child(rx::label(animal(row.key))).into())
        .drag_and_drop(rx::drag::DragAndDrop::new().allowed_operations(Operations::MOVE)
            .drag_items(|_, keys| keys.iter().map(|key| rx::drag::DragItem::text("text/plain", animal_name(*key))
                .with_text("folder", animal_name(*key))).collect())
            .on_drag_start(move |cx, keys| cx[started] = join(keys))
            .on_drag_end(move |cx, drag| if drag.operation == DropOperation::Move && !drag.internal {
                cx[ended] = join(&drag.keys);
                cx[items].retain(|key| !drag.keys.contains(key));
            }));
    rx::column().w_full().gap_2().child(source)
        .child(DropZone::new(G::AssistiveDestination).on_drop(move |cx, drop| {
            let folders = drop.items.data.iter().filter_map(|item| item.get_text("folder")).collect::<alloc::vec::Vec<_>>().join(", ");
            cx[received] = Some((drop.items.texts.join(", "), folders));
        }))
        .child(rx::div().id(Ids::Count).child(rx::text(move |cx| G::DragStartedItems(cx[started].clone()))))
        .child(rx::div().id(Ids::Group).child(rx::text(move |cx| G::DragEndedItems(cx[ended].clone()))))
        .child(rx::div().id(Ids::DropTarget).child(rx::text(move |cx| match &cx[received] {
            Some((text, folders)) => G::DragCollectedFormats(text.clone(), folders.clone()),
            None => G::NoDrop,
        })))
        .into()
}

fn grid_list_drag<'b>(cx: &mut rx::Ui<'b>, drag: u8, horizontal: bool, sections: bool, all: bool, long: bool, disabled: bool, actions: bool) -> rx::View<'b> {
    use craft_ui::rx::collection::{Mode, Picked};
    use craft_ui::rx::collection::dnd::reorder as move_items;

    let order = cx.input((0u16..if long { 24 } else if sections { 5 } else { 3 }).collect::<alloc::vec::Vec<_>>());
    let others = cx.input(alloc::vec![3u16, 4]);
    let picked = cx.input(if all { Picked::All } else { Picked::none() });
    let starts = cx.input(0u64);
    let ends = cx.input(0u64);
    let acted = cx.input(None::<u16>);
    let dropped = cx.input(None::<(String, String)>);
    let section_changed = cx.input(None::<bool>);
    let mut source = rx::drag::DragAndDrop::new()
        .on_drag_start(move |cx, _| cx[starts] += 1).on_drag_end(move |cx, _| cx[ends] += 1);
    if drag == 2 || drag == 6 { source = source.pointer_from_handle(); }
    if drag == 5 { source = source.render_drop_indicator(|_, _| rx::label(G::CustomInsertionMarker).into()); }
    if drag == 6 {
        source = source.render_drag_preview(|_, keys| {
            rx::label(G::PreviewOf(keys.iter().copied().map(animal_name).collect::<alloc::vec::Vec<_>>().join(", "))).into()
        });
    }
    if drag <= 2 || drag >= 5 {
        source = source.on_reorder(move |cx, event| {
            cx[order] = event.apply(&cx[order]);
            if sections { cx[section_changed] = Some(false); }
        });
        if sections {
            source = source.on_move(move |cx, event| {
                let next = move_items(&cx[order], &event.keys, &event.target);
                if let Some(anchor) = event.target.key() {
                    let mut keys: alloc::vec::Vec<_> = cx[others].iter().copied().filter(|key| !event.keys.contains(key)).collect();
                    if cx[others].contains(anchor) { keys.extend(event.keys.iter().copied()); }
                    cx[others] = keys;
                }
                cx[order] = next;
                cx[section_changed] = Some(true);
            });
        }
    }
    let mut list = GridList::labeled(|_, key: &u16| animal(*key)).label(G::Animals).id(Ids::Subject)
        .selection(picked).mode(Mode::Multiple).disabled(move |_, key| disabled && *key == 1)
        .sections(move |cx| {
            if !sections { return alloc::vec![ListSection::new(cx[order].clone())]; }
            let (mammals, others): (alloc::vec::Vec<_>, alloc::vec::Vec<_>) = cx[order].iter().copied().partition(|key| !cx[others].contains(key));
            alloc::vec![ListSection::titled(G::Mammals, mammals), ListSection::titled(G::Others, others)]
        })
        .row(move |row| {
            let key = row.key;
            let mut content = rx::row().items_center().gap_1();
            if drag == 6 {
                content = content.flex_1().child(rx::div().flex_1().child(rx::label(animal(key))));
            }
            if let Some(handle) = row.states().drag_handle(G::DragAnimal(animal_name(key))) {
                content = content.child(handle);
            }
            if key == 0 && actions { content = content.child(grid_cat_picture()); }
            if drag == 6 { content.into() } else { content.child(rx::label(animal(key))).into() }
        }).drag_and_drop(source);
    if horizontal { list = list.orientation(craft_ui::a11y::Orientation::Horizontal); }
    if long { list = list.virtualized(36.0).h(px(140.0)); }
    if actions { list = list.on_action(move |cx, key| cx[acted] = Some(*key)); }
    let mut stage = rx::column().gap_2().w_full()
        .child(if all { Button::new(G::PreserveSelection) } else { Button::new(L::ClearSelection).on_click(move |cx| cx[picked] = Picked::none()) })
        .child(list);
    if drag >= 3 {
        let target = if drag == 3 {
            rx::drag::DragAndDrop::new().on_item_drop(move |cx, event| {
                cx[dropped] = Some((animal_name(event.key), event.items.texts.join(", ")));
            })
        } else {
            rx::drag::DragAndDrop::new().on_root_drop(move |cx, event: &rx::drag::RootDrop<u16>| {
                cx[dropped] = Some((String::from("the grid"), event.items.texts.join(", ")));
            })
        };
        stage = stage.child(GridList::labeled(|_, key: &u16| animal(*key)).label(L::MoreAnimals)
            .items(alloc::vec![3, 4]).mode(Mode::None).drag_and_drop(target));
    }
    stage
        .child(rx::div().id(Ids::Count).text_sm().child(rx::text(move |cx| G::DragStarts(cx[starts]))))
        .child(rx::div().id(Ids::Group).text_sm().child(rx::text(move |cx| G::DragEnds(cx[ends]))))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| G::DragOrder(cx[order].iter().copied().map(animal_name).collect::<alloc::vec::Vec<_>>().join(", ")))))
        .child(rx::div().id(Ids::DropTarget).text_sm().child(rx::text(move |cx| match &cx[dropped] {
            Some((target, items)) => G::DragResult(target.clone(), items.clone()),
            None => G::NoDrop,
        })))
        .child(rx::div().id(Ids::Control).text_sm().child(rx::text(move |cx| match cx[acted] {
            Some(key) => animal(key),
            None => L::NoAction,
        })))
        .child(rx::show(move |cx| cx[section_changed].is_some()).then(move |_| {
            rx::text(move |cx| if cx[section_changed].unwrap_or(false) { G::MovedSection } else { G::ReorderedSection }).into()
        }))
        .into()
}

pub(super) const CODE_EDITOR: Spec = Spec {
    group: Group::Inputs, title: M::CodeEditorStory, name: "CodeEditor", key: "code editor source syntax highlight gutter line numbers textarea", icon: GalleryIcon::CodeEditor, about: M::CodeEditorAbout,
    parts: code_editor,
};

/// The code each language starts with.
const SAMPLES: [(craft_ui::highlight::Language, &str, &str); 4] = [
    (craft_ui::highlight::Language::Rust, "Rust", "/// Greets each name.\nfn main() {\n    let names = vec![\"Ada\", \"Grace\"];\n    for (i, name) in names.iter().enumerate() {\n        println!(\"{i}: hello, {name}\");\n    }\n    // done\n}"),
    (craft_ui::highlight::Language::Python, "Python", "def greet(names):\n    \"\"\"Greets each name.\"\"\"\n    for i, name in enumerate(names):\n        print(f\"{i}: hello, {name}\")  # one line each\n\ngreet([\"Ada\", \"Grace\"])"),
    (craft_ui::highlight::Language::Json, "Json", "{\n  \"name\": \"craft_ui\",\n  \"version\": 2,\n  \"features\": [\"std\", \"web\"],\n  \"default\": true\n}"),
    (craft_ui::highlight::Language::Plain, "Plain", "Plain text keeps its own color.\nEach line is still numbered."),
];

/// The code editor's heights, by the order of the rows control.
const EDITOR_ROWS: [u32; 2] = [4, 9];

fn code_editor<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (language, read_only, rows) = (cx.input(0u8), cx.input(false), cx.input(1u8));
    let canvas = rx::column().gap_3().w_full().max_w(px(640.0))
        .child(dynamic(move |cx| (cx[language], cx[read_only], cx[rows]), move |cx, (language, read_only, rows)| {
            let (lang, _, sample) = SAMPLES[language as usize];
            let rows = EDITOR_ROWS[rows as usize];
            let code = cx.input(String::from(sample));
            // The row at the top, which scrolling writes.
            let top = cx.input(0usize);
            let mut editor = CodeEditor::new(code).language(lang).rows(rows).label(M::Snippet).scroll_row(top);
            if read_only { editor = editor.read_only(); }
            rx::column().gap_2().w_full()
                .child(rx::div().id(Ids::Subject).w_full().child(editor))
                .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| {
                    let shown = CodeEditor::visible_rows(&cx[code], cx[top], rows);
                    M::LinesShown(shown.start + 1, shown.end, cx[code].matches('\n').count() + 1)
                })))
                .into()
        }))
        .into();
    let code = cx.derive(move |cx| format!("let top = cx.input(0usize);\nCodeEditor::new(code)\n    .label(\"Snippet\")\n    .language(Language::{})\n    .rows({})\n    .scroll_row(top){}\n// Shown: CodeEditor::visible_rows(&code, top, {})",
        SAMPLES[cx[language] as usize].1, EDITOR_ROWS[cx[rows] as usize], if cx[read_only] { "\n    .read_only()" } else { "" }, EDITOR_ROWS[cx[rows] as usize]));
    Parts { canvas, code, controls: alloc::vec![choice(language, Arg::Language, &[M::LangRust, M::LangPython, M::LangJson, M::LangPlain]), choice(rows, Arg::Rows, &[M::FourRows, M::NineRows]), bool_arg(read_only, Arg::ReadOnly)] }
}

