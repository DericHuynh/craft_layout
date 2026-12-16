//! The inputs stories.

use alloc::format;
use alloc::string::String;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::IconName;
use crate::round;
use super::{Spec, Case, Group, Parts, Ids, Arg, M, live, choice, text_arg, bool_arg, quoted, code_says, C, s, see};
use alloc::vec;

pub(super) const SWITCH: Spec = Spec {
    group: Group::Inputs, title: M::Switch, name: "Switch", key: "switch", icon: IconName::Settings, about: M::SwitchAbout,
    parts: switch, cases: SWITCH_CASES,
};

fn switch<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let on = cx.input(true);
    let canvas = rx::row().items_center().gap_3().child(Switch::new(on).accessibility_label(M::Wifi).id(Ids::Subject)).child(rx::div().text_sm().font_medium().child(rx::label(M::Wifi))).into();
    let code = cx.derive(move |cx| format!("let on = cx.input({});\nSwitch::new(on).accessibility_label(\"Wi-Fi\")", cx[on]));
    Parts { canvas, code, controls: alloc::vec![bool_arg(on, Arg::Checked)] }
}

const SWITCH_CASES: &[Case] = &[
    Case { name: "Press and Space", steps: || vec![
        see("It starts on").check(C::checked("Wi-Fi", true)),
        s("click:#Ids::Subject", "Turn it off").check(C::checked("Wi-Fi", false)),
        s("key:Space", "Space turns it back on").check(C::checked("Wi-Fi", true)),
    ] },
    Case { name: "From the control", steps: || [
        vec![s("click:#Arg::Checked", "Turn the control off").check(C::checked("#Arg::Checked", false)).check(C::checked("Wi-Fi", false))],
        code_says(&["cx.input(false)"]),
    ].concat() },
];

pub(super) const CHECKBOX: Spec = Spec {
    group: Group::Inputs, title: M::Checkbox, name: "Checkbox", key: "checkbox", icon: IconName::CircleCheck, about: M::CheckboxAbout,
    parts: checkbox, cases: CHECKBOX_CASES,
};

fn checkbox<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let checked = cx.input(false);
    let mixed = cx.input(false);
    let canvas = live(move |cx| cx[mixed], move |_, mixed| {
        let c = Checkbox::new(checked).label(M::Agree);
        if mixed { c.indeterminate(|_| true).into() } else { c.into() }
    });
    let code = cx.derive(move |cx| format!("let checked = cx.input({});\nCheckbox::new(checked).label(\"I agree to the terms\"){}", cx[checked], if cx[mixed] { "\n    .indeterminate(|cx| some_but_not_all(cx))" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(checked, Arg::Checked), bool_arg(mixed, Arg::Mixed)] }
}

const CHECKBOX_CASES: &[Case] = &[
    Case { name: "Press and Space", steps: || vec![
        see("It starts unchecked").check(C::checked("I agree to the terms", false)),
        s("click:I agree to the terms", "Press its label").check(C::checked("I agree to the terms", true)),
        s("key:Space", "Space unchecks it").check(C::checked("I agree to the terms", false)),
    ] },
    Case { name: "Mixed", steps: || [
        vec![s("click:#Arg::Mixed", "Show it mixed").check(C::checked("#Arg::Mixed", true))],
        code_says(&[".indeterminate("]),
    ].concat() },
];

pub(super) const SLIDER: Spec = Spec {
    group: Group::Inputs, title: M::Slider, name: "Slider", key: "slider", icon: IconName::Filter, about: M::SliderAbout,
    parts: slider, cases: SLIDER_CASES,
};

fn slider<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let value = cx.input(40.0f32);
    let step = cx.input(0u8);
    let canvas = rx::div().w_full().max_w(px(360.0)).gap_3()
        .child(live(move |cx| cx[step], move |_, step| Slider::new(value).range(0.0, 100.0).step([1.0, 10.0, 25.0][step as usize]).id(Ids::Subject).into()))
        .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::OutOf(round(cx[value]) as u32, 100))))
        .into();
    let code = cx.derive(move |cx| format!("let value = cx.input({:.0}.0);\nSlider::new(value).range(0.0, 100.0).step({}.0)", cx[value], [1, 10, 25][cx[step] as usize]));
    Parts { canvas, code, controls: alloc::vec![
        (Arg::Value, Slider::new(value).range(0.0, 100.0).id(Arg::Value).into()),
        choice(step, Arg::Step, &[M::Percent(1), M::Percent(10), M::Percent(25)]),
    ] }
}

const SLIDER_CASES: &[Case] = &[
    Case { name: "Pointer and keys", steps: || vec![
        see("It starts at 40").check(C::shows("40 of 100")),
        s("click:#Ids::Subject", "Press the middle of the track").check(C::shows("50 of 100")),
        s("key:Right", "The arrow key steps it").check(C::shows("51 of 100")),
        s("key:End", "End goes to the most").check(C::shows("100 of 100")),
        s("key:Home", "Home goes to the least").check(C::shows("0 of 100")),
    ] },
    Case { name: "Step", steps: || [
        vec![
            s("click:10%", "Step by ten").check(C::selected("10%")),
            s("click:#Ids::Subject", "Press the middle of the track").check(C::shows("50 of 100")),
            s("key:Right", "The arrow key steps ten").check(C::shows("60 of 100")),
        ],
        code_says(&[".step(10.0)"]),
    ].concat() },
];

pub(super) const RATING: Spec = Spec {
    group: Group::Inputs, title: M::Rating, name: "Rating", key: "rating", icon: IconName::Star, about: M::RatingAbout,
    parts: rating, cases: RATING_CASES,
};

fn rating<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let value = cx.input(3usize);
    let stars = cx.input(5.0f32);
    let canvas = live(move |cx| round(cx[stars]) as u32, move |_, max| rx::div().gap_2().items_center()
        .child(Rating::new(value).max(max as usize).color(rgb(0xf59e0b)).id(Ids::Subject))
        .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::OutOf(cx[value] as u32, max))))
        .into());
    let code = cx.derive(move |cx| format!("let value = cx.input({});\nRating::new(value).max({}).color(rgb(0xf59e0b))", cx[value], round(cx[stars]) as u32));
    Parts { canvas, code, controls: alloc::vec![(Arg::Stars, Slider::new(stars).range(3.0, 10.0).step(1.0).id(Arg::Stars).into())] }
}

const RATING_CASES: &[Case] = &[
    Case { name: "Keys", steps: || vec![
        see("Three stars of five").check(C::shows("3 of 5")),
        s("click:#Ids::Subject", "Press a star").check(C::focused("#Ids::Subject")),
        s("key:End", "End gives every star").check(C::shows("5 of 5")),
        s("key:Left", "The arrow key takes one away").check(C::shows("4 of 5")),
        s("key:Right", "And adds it back").check(C::shows("5 of 5")),
    ] },
    Case { name: "More stars", steps: || [
        vec![
            s("click:#Arg::Stars", "Take the stars slider"),
            s("key:End", "As many as it goes").check(C::shows("3 of 10")),
        ],
        code_says(&[".max(10)"]),
    ].concat() },
];

pub(super) const TEXT_FIELD: Spec = Spec {
    group: Group::Inputs, title: M::TextField, name: "Text field", key: "text field", icon: IconName::Pencil, about: M::TextFieldAbout,
    parts: text_field, cases: TEXT_FIELD_CASES,
};

fn text_field<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let value = cx.input(String::new());
    let placeholder = cx.input(String::from("you@example.com"));
    let canvas = rx::div().w_full().max_w(px(360.0)).child(live(move |cx| cx[placeholder].clone(), move |_, p| TextInput::new(value).placeholder(Text::data(p)).label(M::TextField).id(Ids::Subject).into())).into();
    let code = cx.derive(move |cx| format!("let email = cx.input(String::new());\nTextInput::new(email).placeholder({})", quoted(&cx[placeholder])));
    Parts { canvas, code, controls: alloc::vec![text_arg(placeholder, Arg::Placeholder)] }
}

const TEXT_FIELD_CASES: &[Case] = &[
    Case { name: "Type and delete", steps: || vec![
        s("click:#Ids::Subject", "Focus the field").check(C::focused("#Ids::Subject")),
        s("type:ada@example.com", "Type an address").check(C::shows("ada@example.com")),
        s("key:Backspace", "Delete a letter").check(C::shows("ada@example.co")),
        s("key:Home", "Go to the start"),
        s("key:Delete", "Delete forward").check(C::shows("da@example.co")),
        s("key:shift-End", "Select the rest"),
        s("key:Backspace", "Delete it all").check(C::shows("you@example.com")),
    ] },
    Case { name: "Placeholder", steps: || [
        vec![
            s("click:#Arg::Placeholder", "Put the caret in the placeholder").check(C::focused("#Arg::Placeholder")),
            s("key:End", "Go to its end"),
            s("key:shift-Home", "Select all of it"),
            s("type:name@work.com", "Type a new one").check(C::text("#Arg::Placeholder", "name@work.com")),
        ],
        code_says(&[".placeholder(\"name@work.com\")"]),
    ].concat() },
];

pub(super) const COMBOBOX: Spec = Spec {
    group: Group::Inputs, title: M::Combobox, name: "Combobox", key: "combobox autocomplete search filter", icon: IconName::Search, about: M::ComboboxAbout,
    parts: combobox, cases: COMBOBOX_CASES,
};

const LANGUAGES: [&str; 6] = ["Rust", "Ruby", "Python", "Go", "Haskell", "TypeScript"];

fn combobox<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let languages = cx.input(LANGUAGES.map(String::from).to_vec());
    let chosen = cx.input(None::<String>);
    let placeholder = cx.input(String::from("Pick a language"));
    // 0: put back, 1: keep, 2: create.
    let mode = cx.input(0u8);
    let disabled = cx.input(false);
    let canvas = rx::div().w_full().max_w(px(320.0)).gap_3()
        .child(live(move |cx| (cx[placeholder].clone(), cx[mode], cx[disabled]), move |_, (p, mode, off)| {
            let c = Combobox::labeled(chosen, |_, s: &String| Text::data(s.clone())).items_with(move |cx| cx[languages].clone())
                .placeholder(Text::data(p)).accessibility_label(M::Language).id(Ids::Subject).w_full();
            let c = match mode { 1 => c.keep_unmatched_text(), 2 => c.on_create(move |cx, name| { cx[languages].push(name.clone()); cx[chosen] = Some(name); }), _ => c };
            if off { c.disabled(|_| true).into() } else { c.into() }
        }))
        .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground)
            .child(rx::text(move |cx| match &cx[chosen] { Some(name) => M::Chosen(name.clone()), None => M::NothingChosen })))
        .into();
    let code = cx.derive(move |cx| {
        let rule = match cx[mode] { 1 => "\n    .keep_unmatched_text()", 2 => "\n    .on_create(|cx, name| add(cx, name))", _ => "" };
        format!("let language = cx.input(None::<String>);\nCombobox::new(language).items(LANGUAGES)\n    .placeholder({}){rule}{}", quoted(&cx[placeholder]), if cx[disabled] { "\n    .disabled(|_| true)" } else { "" })
    });
    Parts { canvas, code, controls: alloc::vec![text_arg(placeholder, Arg::Placeholder), choice(mode, Arg::Unmatched, &[M::PutBack, M::KeepText, M::CreateIt]), bool_arg(disabled, Arg::Disabled)] }
}

const COMBOBOX_CASES: &[Case] = &[
    Case { name: "Type to filter and choose", steps: || vec![
        see("Nothing is chosen").check(C::text("#Ids::Value", "Chosen: nothing")).check(C::expanded("Language", false)),
        s("click:#Ids::Subject", "Focus the field"),
        s("type:ru", "Type part of a name").check(C::expanded("Language", true)).check(C::shows("Rust")).check(C::shows("Ruby")).check(C::hides("Python")).check(C::selected("Rust")),
        s("key:Down", "Move to the next match").check(C::selected("Ruby")),
        s("key:Enter", "Choose it").check(C::text("#Ids::Value", "Chosen: Ruby")).check(C::expanded("Language", false)),
    ] },
    Case { name: "Arrow keys open the whole list", steps: || vec![
        s("click:#Ids::Subject", "Focus the field"),
        s("key:Down", "Down opens the list").check(C::expanded("Language", true)).check(C::shows("TypeScript")).check(C::selected("Rust")),
        s("key:Up", "Up wraps to the last").check(C::selected("TypeScript")),
        s("key:Enter", "Choose it").check(C::text("#Ids::Value", "Chosen: TypeScript")),
        s("key:Backspace", "Typing clears the choice").check(C::text("#Ids::Value", "Chosen: nothing")),
    ] },
    Case { name: "A press on an option", steps: || vec![
        s("click:@Show options", "Open the list").check(C::expanded("Language", true)),
        s("click:Haskell", "Press an option").check(C::text("#Ids::Value", "Chosen: Haskell")).check(C::expanded("Language", false)),
    ] },
    Case { name: "Escape, then leave with no match", steps: || vec![
        s("click:#Ids::Subject", "Focus the field"),
        s("type:zz", "Type what matches nothing").check(C::shows("No matches")),
        s("key:Escape", "Escape closes the list").check(C::expanded("Language", false)),
        s("key:Tab", "Tab out of the field").check(C::hides("zz")).check(C::text("#Ids::Value", "Chosen: nothing")),
    ] },
    Case { name: "An exact name on leaving", steps: || vec![
        s("click:#Ids::Subject", "Focus the field"),
        s("type:python", "Type a whole name in lower case"),
        s("key:Tab", "Tab out of the field").check(C::text("#Ids::Value", "Chosen: Python")),
    ] },
    Case { name: "Create", steps: || [
        vec![
            s("click:Create", "Make unmatched text create an option").check(C::selected("Create")),
            s("click:#Ids::Subject", "Focus the field"),
            s("type:Zig", "Type a new language"),
            s("key:Tab", "Tab out of the field").check(C::text("#Ids::Value", "Chosen: Zig")),
            s("click:@Show options", "Open the list").check(C::shows("Zig")),
            s("key:Escape", "Close it").check(C::expanded("Language", false)),
        ],
        code_says(&[".on_create("]),
    ].concat() },
    Case { name: "Keep", steps: || vec![
        s("click:Keep", "Keep unmatched text").check(C::selected("Keep")),
        s("click:#Ids::Subject", "Focus the field"),
        s("type:Kotlin", "Type a language not listed"),
        s("key:Tab", "Tab out of the field").check(C::shows("Kotlin")).check(C::text("#Ids::Value", "Chosen: nothing")),
    ] },
    Case { name: "Disabled", steps: || vec![
        s("click:#Arg::Disabled", "Disable it").check(C::checked("#Arg::Disabled", true)),
        s("click:#Ids::Subject", "Press the field"),
        s("key:Down", "Down does nothing").check(C::expanded("Language", false)),
    ] },
];

pub(super) const LABEL: Spec = Spec {
    group: Group::Inputs, title: M::LabelStory, name: "Label", key: "label caption required", icon: IconName::Pencil, about: M::LabelAbout,
    parts: label, cases: LABEL_CASES,
};

fn label<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let text = cx.input(String::from("Email"));
    let required = cx.input(true);
    let disabled = cx.input(false);
    // Built again when the text or the mark changes: the field with it,
    // as the label names its own control.
    let canvas = live(move |cx| (cx[text].clone(), cx[required]), move |cx, (text, required)| {
        let email = cx.input(String::new());
        let field = cx.node_ref();
        let label = Label::new(Text::data(text)).for_control(field).disabled(move |cx| cx[disabled]);
        rx::div().w_full().max_w(px(320.0)).gap_2()
            .child(rx::div().id(Ids::Subject).child(if required { label.required() } else { label }))
            .child(TextInput::new(email).node_ref(field).label(M::Email).id(Ids::Value).disabled(move |cx| cx[disabled]))
            .into()
    });
    let code = cx.derive(move |cx| format!(
        "let field = cx.node_ref();\nLabel::new({}){}{}\n    .for_control(field);\nTextInput::new(email).node_ref(field)",
        quoted(&cx[text]), if cx[required] { ".required()" } else { "" }, if cx[disabled] { ".disabled(|_| true)" } else { "" },
    ));
    Parts { canvas, code, controls: alloc::vec![text_arg(text, Arg::Text), bool_arg(required, Arg::Required), bool_arg(disabled, Arg::Disabled)] }
}

const LABEL_CASES: &[Case] = &[
    Case { name: "A press focuses the field", steps: || vec![
        see("Marked required").check(C::shows("@required")),
        s("click:#Ids::Subject", "Press the label").check(C::focused("#Ids::Value")),
    ] },
    Case { name: "Not required", steps: || [
        vec![s("click:#Arg::Required", "Make it optional").check(C::hides("@required"))],
        code_says(&["Label::new(\"Email\")\n"]),
    ].concat() },
    Case { name: "Disabled", steps: || [
        vec![
            s("click:#Arg::Disabled", "Disable the field and its label").check(C::checked("#Arg::Disabled", true)),
        ],
        code_says(&[".disabled(|_| true)"]),
    ].concat() },
];
