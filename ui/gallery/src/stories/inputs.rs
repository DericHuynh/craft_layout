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
    let shown = cx.input(false);
    let canvas = rx::div().w_full().max_w(px(360.0)).gap_3()
        .child(live(move |cx| (cx[step], cx[shown]), move |_, (step, shown)| {
            let slider = Slider::new(value).range(0.0, 100.0).step([1.0, 10.0, 25.0][step as usize]).label(M::Volume).id(Ids::Subject);
            if shown { slider.show_value().into() } else { slider.into() }
        }))
        .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::OutOf(round(cx[value]) as u32, 100))))
        .into();
    let code = cx.derive(move |cx| format!("let value = cx.input({:.0}.0);\nSlider::new(value).range(0.0, 100.0).step({}.0){}", cx[value], [1, 10, 25][cx[step] as usize], if cx[shown] { ".show_value()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![
        (Arg::Value, Slider::new(value).range(0.0, 100.0).label(Arg::Value.label()).id(Arg::Value).into()),
        choice(step, Arg::Step, &[M::Percent(1), M::Percent(10), M::Percent(25)]),
        bool_arg(shown, Arg::ShowValue),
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
    Case { name: "Quarters", steps: || [
        vec![
            s("click:25%", "Step by quarters").check(C::selected("25%")),
            s("click:#Ids::Subject", "Press the middle of the track").check(C::shows("50 of 100")),
            s("key:Right", "The arrow key steps a quarter").check(C::shows("75 of 100")).check(C::value("Volume", 75.0)),
        ],
        code_says(&[".step(25.0)"]),
    ].concat() },
    Case { name: "Its value beside it", steps: || [
        vec![s("click:#Arg::ShowValue", "Show the value").check(C::shows("40"))],
        code_says(&[".show_value()"]),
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
        .child(Rating::new(value).max(max as usize).color(rgb(0xf59e0b)).label(M::YourRating).id(Ids::Subject))
        .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::OutOf(cx[value] as u32, max))))
        .into());
    let code = cx.derive(move |cx| format!("let value = cx.input({});\nRating::new(value).max({}).color(rgb(0xf59e0b))\n    .label(\"Your rating\")", cx[value], round(cx[stars]) as u32));
    Parts { canvas, code, controls: alloc::vec![(Arg::Stars, Slider::new(stars).range(3.0, 10.0).step(1.0).label(Arg::Stars.label()).id(Arg::Stars).into())] }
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
    group: Group::Inputs, title: M::TextField, name: "Text field", key: "text field input textarea multiline", icon: IconName::Pencil, about: M::TextFieldAbout,
    parts: text_field, cases: TEXT_FIELD_CASES,
};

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
    let args = move |cx: &rx::Ctx<'b>| (cx[placeholder].clone(), cx[affixes], cx[multiline], cx[tab_types]);
    let canvas = rx::div().w_full().max_w(px(360.0)).child(live(args, move |_, (p, affixes, multiline, tab_types)| {
        let mut field = TextInput::new(value).placeholder(Text::data(p)).label(M::TextField).id(Ids::Subject).read_only_with(move |cx| cx[read_only]);
        if affixes { field = field.prefix(rx::icon(IconName::Mail)).suffix(Text::untranslated(".com")); }
        if multiline { field = field.multiline(4); }
        if tab_types { field = field.tab_types(); }
        field.into()
    })).into();
    let code = cx.derive(move |cx| {
        let (p, affixes, multiline, tab_types) = args(cx);
        format!("let email = cx.input(String::new());\nlet locked = cx.input({});\nTextInput::new(email).placeholder({})\n    .read_only_with(move |cx| cx[locked]){}{}{}", cx[read_only], quoted(&p), if affixes { "\n    .prefix(icon(IconName::Mail))\n    .suffix(\".com\")" } else { "" },
            if multiline { "\n    .multiline(4)" } else { "" }, if tab_types { "\n    .tab_types()" } else { "" })
    });
    Parts { canvas, code, controls: alloc::vec![text_arg(placeholder, Arg::Placeholder), bool_arg(read_only, Arg::ReadOnly), bool_arg(affixes, Arg::Affixes), bool_arg(multiline, Arg::Multiline), bool_arg(tab_types, Arg::TabTypes)] }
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
    Case { name: "Read only", steps: || [
        vec![
            s("click:#Ids::Subject", "Press the field"),
            s("type:ada", "Type a name").check(C::shows("ada")),
            s("click:#Arg::ReadOnly", "Make it read-only").check(C::checked("#Arg::ReadOnly", true)),
            s("click:#Ids::Subject", "Press the field"),
            s("type:xyz", "Typing changes nothing").check(C::shows("ada")).check(C::hides("adaxyz")),
            s("click:#Arg::ReadOnly", "Unlock it: the same field, its text kept").check(C::checked("#Arg::ReadOnly", false)),
            s("click:#Ids::Subject", "Press the field"),
            s("key:End", "To the end"),
            s("type:!", "It takes edits again").check(C::shows("ada!")),
        ],
        code_says(&["let locked = cx.input(false);", ".read_only_with(move |cx| cx[locked])"]),
    ].concat() },
    Case { name: "Prefix and suffix", steps: || [
        vec![
            s("click:#Arg::Affixes", "An icon before, a domain after").check(C::shows(".com")),
            s("click:#Ids::Subject", "Press the field"),
            s("type:ada", "What is typed goes between them").check(C::shows("ada")),
        ],
        code_says(&[".prefix(", ".suffix("]),
    ].concat() },
    Case { name: "Several lines", steps: || [
        vec![
            s("click:#Arg::Multiline", "Make it a text area, four lines tall").check(C::checked("#Arg::Multiline", true)),
            s("click:#Ids::Subject", "Press the field"),
            s("type:First line", "Type a line"),
            s("key:Enter", "Enter starts a new line, not a submit"),
            s("type:Second line", "Type another").check(C::contains("#Ids::Subject", "First line\nSecond line")),
        ],
        code_says(&[".multiline(4)"]),
    ].concat() },
    Case { name: "Tab types a tab", steps: || [
        vec![
            s("click:#Arg::Multiline", "Make it a text area").check(C::checked("#Arg::Multiline", true)),
            s("click:#Arg::TabTypes", "Let Tab type").check(C::checked("#Arg::TabTypes", true)),
            s("click:#Ids::Subject", "Press the field"),
            s("type:name", "Type a word"),
            s("key:Tab", "Tab types a tab, and the focus stays").check(C::focused("#Ids::Subject")),
            s("type:value", "Type another").check(C::contains("#Ids::Subject", "name\tvalue")),
        ],
        code_says(&[".multiline(4)", ".tab_types()"]),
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

pub(super) const FIELD: Spec = Spec {
    group: Group::Inputs, title: M::FieldStory, name: "Field", key: "field form label error required", icon: IconName::Pencil, about: M::FieldAbout,
    parts: field, cases: FIELD_CASES,
};

fn field<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let name = cx.input(String::new());
    let (required, check, beside) = (cx.input(true), cx.input(true), cx.input(false));
    let args = move |cx: &rx::Ctx<'b>| (cx[required], cx[check], cx[beside]);
    let canvas = rx::div().w_full().max_w(px(440.0)).child(live(args, move |_, (required, check, beside)| {
        let mut field = Field::new(M::DisplayName, TextInput::new(name).id(Ids::Subject)).description(M::ShownToOthers);
        if required { field = field.required(); }
        if check { field = field.error(move |cx| cx[name].trim().is_empty().then_some(M::SayAName)); }
        if beside { field = field.beside(); }
        field.into()
    })).into();
    let code = cx.derive(move |cx| {
        let (required, check, beside) = args(cx);
        let mut s = String::from("Field::new(\"Display name\", TextInput::new(name))\n    .description(\"Shown to the people you work with.\")");
        if required { s += "\n    .required()"; }
        if check { s += "\n    .error(move |cx| cx[name].trim().is_empty()\n        .then_some(\"Say what to call you\"))"; }
        if beside { s += "\n    .beside()"; }
        s
    });
    Parts { canvas, code, controls: alloc::vec![bool_arg(required, Arg::Required), bool_arg(check, Arg::Error), bool_arg(beside, Arg::Beside)] }
}

const FIELD_CASES: &[Case] = &[
    Case { name: "An error until it is filled", steps: || vec![
        see("Empty, it says what is wrong").check(C::shows("Say what to call you")),
        s("click:Display name", "A press on the label focuses the field").check(C::focused("#Ids::Subject")),
        s("type:Ada", "Give a name").check(C::hides("Say what to call you")),
        s("key:shift-Home", "Select it"),
        s("key:Backspace", "Delete it: the error is back").check(C::shows("Say what to call you")),
    ] },
    Case { name: "Label beside", steps: || [
        vec![s("click:#Arg::Beside", "Put the label beside the field").check(C::checked("#Arg::Beside", true))],
        code_says(&[".beside()"]),
    ].concat() },
    Case { name: "No checks", steps: || [
        vec![
            s("click:#Arg::Error", "Stop checking the value").check(C::hides("Say what to call you")),
            s("click:#Arg::Required", "Make it optional"),
        ],
        code_says(&["you work with.\")"]),
    ].concat() },
];

pub(super) const RADIO_GROUP: Spec = Spec {
    group: Group::Inputs, title: M::RadioGroupStory, name: "Radio group", key: "radio group choice option", icon: IconName::Circle, about: M::RadioGroupAbout,
    parts: radio_group, cases: RADIO_GROUP_CASES,
};

fn radio_group<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let plan = cx.input(Some(0u8));
    let (blocked, horizontal) = (cx.input(true), cx.input(false));
    let canvas = rx::div().gap_3()
        .child(live(move |cx| (cx[blocked], cx[horizontal]), move |_, (blocked, horizontal)| {
            let group = RadioGroup::new(plan).option(0, M::Free).option(1, M::TeamPlan).option(2, M::Enterprise).id(Ids::Subject)
                .disabled_options(move |&v| blocked && v == 1);
            if horizontal { group.horizontal().into() } else { group.into() }
        }))
        .child(rx::div().text_sm().text_color(colors().muted_foreground).id(Ids::Value).child(rx::text(move |cx| match cx[plan] {
            Some(v) => M::Chosen(craft_ui::strings::text(&[M::Free, M::TeamPlan, M::Enterprise][v as usize])),
            None => M::NothingChosen,
        })))
        .into();
    let code = cx.derive(move |cx| format!("RadioGroup::new(plan)\n    .option(Plan::Free, \"Free\")\n    .option(Plan::Team, \"Team\")\n    .option(Plan::Enterprise, \"Enterprise\"){}{}",
        if cx[blocked] { "\n    .disabled_options(|p| *p == Plan::Team)" } else { "" }, if cx[horizontal] { "\n    .horizontal()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(blocked, Arg::Disabled), bool_arg(horizontal, Arg::Vertical)] }
}

const RADIO_GROUP_CASES: &[Case] = &[
    Case { name: "Arrows pass over what can't be chosen", steps: || vec![
        see("Free is chosen").check(C::checked("Free", true)),
        s("click:Team", "Team can't be chosen").check(C::checked("Free", true)),
        s("click:Free", "Back on Free"),
        s("key:Down", "Down goes past Team").check(C::checked("Enterprise", true)).check(C::text("#Ids::Value", "Chosen: Enterprise")),
        s("key:Up", "Up comes back past it").check(C::checked("Free", true)),
    ] },
    Case { name: "Every option", steps: || vec![
        s("click:#Arg::Disabled", "Let Team be chosen"),
        s("click:Team", "Choose Team").check(C::checked("Team", true)),
    ] },
];

pub(super) const FIELDSET: Spec = Spec {
    group: Group::Inputs, title: M::FieldsetStory, name: "Fieldset", key: "fieldset group legend form", icon: IconName::Inbox, about: M::FieldsetAbout,
    parts: fieldset, cases: FIELDSET_CASES,
};

fn fieldset<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let (email, sms) = (cx.input(true), cx.input(false));
    let disabled = cx.input(false);
    let canvas = rx::div().w_full().max_w(px(420.0)).id(Ids::Subject).child(
        Fieldset::new(M::Notifications).description(M::WhereWeReach)
            .error(move |cx| (!cx[email] && !cx[sms]).then_some(M::ChooseOne))
            .disabled(move |cx| cx[disabled])
            .child(Checkbox::new(email).label(M::EmailChannel))
            .child(Checkbox::new(sms).label(M::TextMessage))).into();
    let code = cx.derive(move |cx| format!("Fieldset::new(\"Notifications\")\n    .description(\"Where we reach you about your account.\")\n    .error(move |cx| (!cx[email] && !cx[sms])\n        .then_some(\"Choose at least one\"))\n    .disabled(|_| {})\n    .child(Checkbox::new(email).label(\"Email\"))\n    .child(Checkbox::new(sms).label(\"Text message\"))", cx[disabled]));
    Parts { canvas, code, controls: alloc::vec![bool_arg(disabled, Arg::Disabled)] }
}

const FIELDSET_CASES: &[Case] = &[
    Case { name: "An error for the group", steps: || vec![
        see("One way is chosen").check(C::hides("Choose at least one")),
        s("click:Email", "Turn off the last one").check(C::checked("Email", false)).check(C::shows("Choose at least one")),
        s("click:Text message", "Choose another").check(C::hides("Choose at least one")),
    ] },
    Case { name: "Disabled together", steps: || [
        vec![
            s("click:#Arg::Disabled", "Disable the fieldset"),
            s("click:Email", "Its boxes don't change").check(C::checked("Email", true)),
        ],
        code_says(&[".disabled(|_| true)"]),
    ].concat() },
];

pub(super) const CALENDAR: Spec = Spec {
    group: Group::Inputs, title: M::CalendarStory, name: "Calendar", key: "calendar date picker month day", icon: IconName::Calendar, about: M::CalendarAbout,
    parts: calendar, cases: CALENDAR_CASES,
};

fn calendar<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::intl::{Date, DatePart, DateStyle, Weekday};
    // A fixed today, so its tests hold on any day.
    let today = Date::new(2026, 9, 17).unwrap_or_else(|| unreachable!("a date"));
    let sunday = cx.input(0u8);
    let value = cx.input(None::<Date>);
    // The month shown, kept here: the calendar turns it, and so does the
    // app's Today button.
    let shown = cx.input(today);
    let turns = cx.input(0usize);
    let canvas = rx::column().gap_3().items_start()
        .child(live(move |cx| cx[sunday], move |_, sunday| {
            Calendar::new(value).today(today).first_day_of_week(if sunday == 1 { Weekday::Sunday } else { Weekday::Monday })
                .visible_month(shown).on_month_change(move |cx, _| cx[turns] += 1).into()
        }))
        .child(rx::div().id(Ids::Subject).text_sm().child(rx::text(move |cx| match cx[value] {
            Some(day) => M::Picked(craft_ui::intl::date(day, DateStyle::Medium)),
            None => M::NothingPicked,
        })))
        .child(rx::row().gap_2().items_center()
            .child(Button::new(M::TodayButton).outline().with_size(craft_ui::components::Size::Small).on_click(move |cx| cx[shown] = today))
            .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground)
                .child(rx::text(move |cx| M::MonthShown(craft_ui::intl::date_part(cx[shown], DatePart::MonthYear), cx[turns])))))
        .into();
    let code = cx.derive(move |cx| format!(
        "let day = cx.input(None::<Date>);\nlet month = cx.input(today);\nCalendar::new(day)\n    .today(Date::new(2026, 9, 17)?)\n    .first_day_of_week(Weekday::{})\n    .visible_month(month)\n    .on_month_change(|cx, first| …)",
        if cx[sunday] == 1 { "Sunday" } else { "Monday" },
    ));
    Parts { canvas, code, controls: alloc::vec![choice(sunday, Arg::FirstDay, &[M::WeekFromMonday, M::WeekFromSunday])] }
}

const CALENDAR_CASES: &[Case] = &[
    Case { name: "Pick a day", steps: || vec![
        see("It opens on today's month").check(C::shows("September 2026")).check(C::text("#Ids::Value", "Showing September 2026, turned 0 times")),
        s("click:24", "Pick the 24th").check(C::contains("#Ids::Subject", "24")),
    ] },
    Case { name: "From the keyboard", steps: || vec![
        s("click:24", "Pick the 24th"),
        s("key:Right", "On a day"),
        s("key:Enter", "Pick it").check(C::contains("#Ids::Subject", "25")),
    ] },
    Case { name: "The month it shows", steps: || [
        vec![
            s("click:@Next", "Turn to the next month").check(C::shows("October 2026")).check(C::text("#Ids::Value", "Showing October 2026, turned 1 times")),
            s("click:@Next", "And the next").check(C::text("#Ids::Value", "Showing November 2026, turned 2 times")),
            s("click:Today", "The app turns it back").check(C::shows("September 2026")).check(C::text("#Ids::Value", "Showing September 2026, turned 3 times")),
            s("click:@Previous", "Back a month").check(C::text("#Ids::Value", "Showing August 2026, turned 4 times")),
        ],
        code_says(&[".visible_month(month)", ".on_month_change("]),
    ].concat() },
    Case { name: "Weeks from Sunday", steps: || [
        vec![s("click:Week from Sunday", "Start the weeks on Sunday").check(C::selected("Week from Sunday"))],
        code_says(&["Weekday::Sunday"]),
    ].concat() },
];

pub(super) const SELECT: Spec = Spec {
    group: Group::Inputs, title: M::SelectStory, name: "Select", key: "select dropdown picker options", icon: IconName::ChevronsUpDown, about: M::SelectAbout,
    parts: select, cases: SELECT_CASES,
};

fn select<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let chosen = cx.input(None::<String>);
    let (searchable, clearable, disabled) = (cx.input(false), cx.input(false), cx.input(false));
    let canvas = rx::div().w_full().max_w(px(320.0)).gap_3()
        .child(live(move |cx| (cx[searchable], cx[clearable], cx[disabled]), move |_, (search, clear, off)| {
            let s = Select::labeled(chosen, |_, s: &String| Text::data(s.clone())).items(LANGUAGES.map(String::from))
                .placeholder(M::PickLanguage).accessibility_label(M::Language).searchable(search).id(Ids::Subject).w_full();
            let s = if clear { s.clearable() } else { s };
            if off { s.disabled(|_| true).into() } else { s.into() }
        }))
        .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground)
            .child(rx::text(move |cx| match &cx[chosen] { Some(name) => M::Chosen(name.clone()), None => M::NothingChosen })))
        .into();
    let code = cx.derive(move |cx| {
        let mut s = String::from("let language = cx.input(None::<String>);\nSelect::new(language).items(LANGUAGES)\n    .placeholder(\"Pick a language\")");
        if cx[searchable] { s += "\n    .searchable(true)"; }
        if cx[clearable] { s += "\n    .clearable()"; }
        if cx[disabled] { s += "\n    .disabled(|_| true)"; }
        s
    });
    Parts { canvas, code, controls: alloc::vec![bool_arg(searchable, Arg::Searchable), bool_arg(clearable, Arg::Clearable), bool_arg(disabled, Arg::Disabled)] }
}

const SELECT_CASES: &[Case] = &[
    Case { name: "Open and choose", steps: || vec![
        see("Nothing is chosen").check(C::text("#Ids::Value", "Chosen: nothing")).check(C::expanded("Language", false)),
        s("click:#Ids::Subject", "Open it").check(C::expanded("Language", true)).check(C::shows("Haskell")),
        s("click:Go", "Choose an option").check(C::text("#Ids::Value", "Chosen: Go")).check(C::expanded("Language", false)),
    ] },
    Case { name: "Clear the choice", steps: || [
        vec![
            s("click:#Arg::Clearable", "Let it be cleared").check(C::checked("#Arg::Clearable", true)),
            s("click:#Ids::Subject", "Open it"),
            s("click:Rust", "Choose an option").check(C::text("#Ids::Value", "Chosen: Rust")),
            s("click:@Clear", "Clear it").check(C::text("#Ids::Value", "Chosen: nothing")),
        ],
        code_says(&[".clearable()"]),
    ].concat() },
    Case { name: "Type a letter to choose", steps: || vec![
        s("click:#Ids::Subject", "Open it"),
        s("click:Go", "Choose Go; the list closes, the select keeps the focus").check(C::text("#Ids::Value", "Chosen: Go")),
        s("key:h", "Closed, a letter chooses the option it starts").check(C::text("#Ids::Value", "Chosen: Haskell")).check(C::expanded("Language", false)),
        s("key:r", "R: Rust").check(C::text("#Ids::Value", "Chosen: Rust")),
        s("key:r", "R again: the next that starts with it").check(C::text("#Ids::Value", "Chosen: Ruby")),
        s("key:Enter", "Open it").check(C::expanded("Language", true)),
        s("key:p", "Open, a letter moves to the option it starts"),
        s("key:Enter", "Enter chooses it").check(C::text("#Ids::Value", "Chosen: Python")),
    ] },
    Case { name: "Backspace clears it", steps: || [
        vec![
            s("click:#Arg::Clearable", "Let it be cleared").check(C::checked("#Arg::Clearable", true)),
            s("click:#Ids::Subject", "Open it"),
            s("click:Rust", "Choose an option").check(C::text("#Ids::Value", "Chosen: Rust")),
            s("key:Backspace", "Backspace on the select clears it").check(C::text("#Ids::Value", "Chosen: nothing")),
            s("key:t", "A letter chooses again").check(C::text("#Ids::Value", "Chosen: TypeScript")),
            s("key:Delete", "And Delete clears it too").check(C::text("#Ids::Value", "Chosen: nothing")),
        ],
        code_says(&[".clearable()"]),
    ].concat() },
    Case { name: "Search the options", steps: || [
        vec![
            s("click:#Arg::Searchable", "Let it be searched").check(C::checked("#Arg::Searchable", true)),
            s("click:#Ids::Subject", "Open it").check(C::shows("Go")),
            s("type:has", "Type part of a name").check(C::shows("Haskell")).check(C::hides("Go")),
            s("key:Enter", "Choose the match").check(C::text("#Ids::Value", "Chosen: Haskell")),
        ],
        code_says(&[".searchable(true)"]),
    ].concat() },
    Case { name: "Disabled", steps: || vec![
        s("click:#Arg::Disabled", "Disable it").check(C::checked("#Arg::Disabled", true)),
        s("click:#Ids::Subject", "A press does nothing").check(C::expanded("Language", false)),
    ] },
];

pub(super) const NUMBER_INPUT: Spec = Spec {
    group: Group::Inputs, title: M::NumberInputStory, name: "Number input", key: "number numeric amount decimal", icon: IconName::Keyboard, about: M::NumberInputAbout,
    parts: number_input, cases: NUMBER_INPUT_CASES,
};

fn number_input<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let amount = cx.input(12.5f64);
    let digits = cx.input(1u8);
    let canvas = rx::div().w_full().max_w(px(240.0)).gap_3()
        .child(live(move |cx| cx[digits], move |_, digits| NumberInput::new(amount).fraction_digits([0, 2][digits as usize]).label(M::Amount).id(Ids::Subject).into()))
        .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::Chosen(format!("{}", cx[amount])))))
        .into();
    let code = cx.derive(move |cx| format!("let amount = cx.input(12.5);\nNumberInput::new(amount).label(\"Amount\"){}", if cx[digits] == 1 { "\n    .fraction_digits(2)" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![choice(digits, Arg::Digits, &[M::NoDecimals, M::TwoDecimals])] }
}

const NUMBER_INPUT_CASES: &[Case] = &[
    Case { name: "Type a number", steps: || vec![
        see("It shows its value the region's way").check(C::text("#Ids::Value", "Chosen: 12.5")).check(C::shows("12.50")),
        s("click:@Amount", "Put the caret in it"),
        s("key:shift-Home", "Select what it holds"),
        s("type:42", "Type a number").check(C::text("#Ids::Value", "Chosen: 42")),
        s("key:Tab", "Leave it").check(C::shows("42.00")),
    ] },
    Case { name: "Letters are not numbers", steps: || vec![
        s("click:@Amount", "Put the caret in it"),
        s("key:shift-Home", "Select what it holds"),
        s("type:7x", "Type a digit and a letter: the value stays").check(C::text("#Ids::Value", "Chosen: 12.5")),
        s("key:Backspace", "Take the letter back").check(C::text("#Ids::Value", "Chosen: 7")),
    ] },
];

pub(super) const OTP_INPUT: Spec = Spec {
    group: Group::Inputs, title: M::OtpStory, name: "One-time code", key: "otp one-time code verification pin", icon: IconName::Mail, about: M::OtpAbout,
    parts: otp_input, cases: OTP_INPUT_CASES,
};

fn otp_input<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let code = cx.input(String::new());
    let (length, masked) = (cx.input(0u8), cx.input(false));
    let canvas = rx::div().gap_3()
        .child(live(move |cx| (cx[length], cx[masked]), move |_, (length, masked)| {
            let o = OtpInput::new(code).length([4, 6][length as usize]).label(M::VerifyCode).id(Ids::Subject);
            if masked { o.masked().into() } else { o.into() }
        }))
        .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::Chosen(cx[code].clone()))))
        .into();
    let code = cx.derive(move |cx| format!("OtpInput::new(code).length({}){}\n    .on_complete(|cx, code| verify(cx, code))", [4, 6][cx[length] as usize], if cx[masked] { ".masked()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![choice(length, Arg::Length, &[M::Four, M::Six]), bool_arg(masked, Arg::Masked)] }
}

const OTP_INPUT_CASES: &[Case] = &[
    Case { name: "Type the digits", steps: || vec![
        s("click:#Ids::Subject", "Focus it"),
        s("type:12", "Type two digits").check(C::text("#Ids::Value", "Chosen: 12")),
        s("key:Backspace", "Take one back").check(C::text("#Ids::Value", "Chosen: 1")),
        s("type:a345", "A letter is dropped, and it stops at four").check(C::text("#Ids::Value", "Chosen: 1345")),
    ] },
    Case { name: "Masked", steps: || [
        vec![
            s("click:#Arg::Masked", "Hide the digits").check(C::checked("#Arg::Masked", true)),
            s("click:#Ids::Subject", "Focus it"),
            s("type:9", "Type a digit").check(C::text("#Ids::Value", "Chosen: 9")).check(C::shows("•")),
        ],
        code_says(&[".masked()"]),
    ].concat() },
];

pub(super) const TIME_FIELD: Spec = Spec {
    group: Group::Inputs, title: M::TimeFieldStory, name: "Time field", key: "time clock hour minute", icon: IconName::Clock, about: M::TimeFieldAbout,
    parts: time_field, cases: TIME_FIELD_CASES,
};

fn time_field<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let time = cx.input(None::<Time>);
    let (precision, cycle) = (cx.input(0u8), cx.input(1u8));
    let canvas = rx::div().w_full().max_w(px(240.0)).gap_3()
        .child(live(move |cx| (cx[precision], cx[cycle]), move |_, (precision, cycle)| TimeField::new(time)
            .precision([TimePrecision::Minute, TimePrecision::Second][precision as usize])
            .hour_cycle([HourCycle::H12, HourCycle::H24][cycle as usize])
            .label(M::StartTime).id(Ids::Subject).into()))
        .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| match cx[time] {
            Some(t) => M::Chosen(format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second)),
            None => M::NothingChosen,
        })))
        .into();
    let code = cx.derive(move |cx| format!("TimeField::new(start)\n    .precision(TimePrecision::{})\n    .hour_cycle(HourCycle::{})", ["Minute", "Second"][cx[precision] as usize], ["H12", "H24"][cx[cycle] as usize]));
    Parts { canvas, code, controls: alloc::vec![choice(precision, Arg::Precision, &[M::Minutes, M::Seconds]), choice(cycle, Arg::Cycle, &[M::Clock12, M::Clock24])] }
}

const TIME_FIELD_CASES: &[Case] = &[
    Case { name: "Type a time", steps: || vec![
        see("No time yet").check(C::text("#Ids::Value", "Chosen: nothing")),
        s("click:@Hour", "Go to the hours").check(C::focused("@Hour")),
        s("type:1430", "Type the hours and minutes").check(C::text("#Ids::Value", "Chosen: 14:30:00")),
        s("key:Up", "Step the minutes up").check(C::text("#Ids::Value", "Chosen: 14:31:00")),
    ] },
    Case { name: "Seconds", steps: || [
        vec![
            s("click:Seconds", "Show the seconds").check(C::selected("Seconds")),
            s("click:@Hour", "Go to the hours"),
            s("type:0915", "Type the hours and minutes").check(C::focused("@Second")),
            s("type:45", "And the seconds").check(C::text("#Ids::Value", "Chosen: 09:15:45")),
        ],
        code_says(&["TimePrecision::Second"]),
    ].concat() },
];

pub(super) const DATE_PICKER: Spec = Spec {
    group: Group::Inputs, title: M::DatePickerStory, name: "Date picker", key: "date picker calendar range", icon: IconName::Calendar, about: M::DatePickerAbout,
    parts: date_picker, cases: DATE_PICKER_CASES,
};

fn date_picker<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    use craft_ui::intl::Date;
    let september = Date::new(2026, 9, 1).unwrap_or_else(|| unreachable!("a date"));
    let (day, days) = (cx.input(None::<Date>), cx.input(None::<DateRange>));
    let range = cx.input(false);
    let canvas = rx::div().w_full().max_w(px(320.0))
        .child(live(move |cx| cx[range], move |_, range| if range {
            DatePicker::new(days).month(september).id(Ids::Subject).into()
        } else {
            DatePicker::new(day).month(september).id(Ids::Subject).into()
        }))
        .into();
    let code = cx.derive(move |cx| format!("let {0} = cx.input(None::<{1}>);\nDatePicker::new({0})", if cx[range] { "stay" } else { "day" }, if cx[range] { "DateRange" } else { "Date" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(range, Arg::Range)] }
}

const DATE_PICKER_CASES: &[Case] = &[
    Case { name: "Pick a day", steps: || vec![
        see("Nothing is picked").check(C::shows("Pick a date")),
        s("click:#Ids::Subject", "Open the calendar").check(C::shows("September 2026")),
        s("click:@Monday, September 7, 2026", "Pick a day").check(C::shows("Sep 7, 2026")).check(C::hides("September 2026")),
    ] },
    Case { name: "Pick a range", steps: || [
        vec![
            s("click:#Arg::Range", "Pick a range instead").check(C::checked("#Arg::Range", true)),
            s("click:#Ids::Subject", "Open the calendar"),
            s("click:@Monday, September 7, 2026", "Pick its start").check(C::shows("September 2026")),
            s("click:@Friday, September 11, 2026", "And its end").check(C::shows("Sep 7, 2026 – Sep 11, 2026")).check(C::hides("September 2026")),
        ],
        code_says(&["DateRange"]),
    ].concat() },
];

pub(super) const COLOR_PICKER: Spec = Spec {
    group: Group::Inputs, title: M::ColorPickerStory, name: "Color picker", key: "color colour picker hex palette", icon: IconName::Palette, about: M::ColorPickerAbout,
    parts: color_picker, cases: COLOR_PICKER_CASES,
};

fn color_picker<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let color = cx.input(Some(craft_ui::style::rgb(0xff0000)));
    let canvas = rx::div().gap_3()
        .child(ColorPicker::new(color).id(Ids::Subject))
        .child(rx::div().id(Ids::Value).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| match cx[color] {
            Some(c) => M::Chosen(hex_code(c)),
            None => M::NothingChosen,
        })))
        .into();
    let code = cx.derive(|_| String::from("let color = cx.input(Some(rgb(0xff0000)));\nColorPicker::new(color)\n    .on_change(|cx, color| preview(cx, color))"));
    Parts { canvas, code, controls: alloc::vec![] }
}

const COLOR_PICKER_CASES: &[Case] = &[
    Case { name: "Pick from the palette", steps: || vec![
        see("It starts red").check(C::text("#Ids::Value", "Chosen: #FF0000")),
        s("click:@Pick a color", "Open it").check(C::shows("@Hex code")).check(C::shows("@Lightness")),
        s("click:@#3B82F6", "Pick a color from the palette").check(C::text("#Ids::Value", "Chosen: #3B82F6")),
    ] },
    Case { name: "Type a hex code", steps: || vec![
        s("click:@Pick a color", "Open it"),
        s("click:@Hex code", "Go to the hex field"),
        s("key:shift-Home", "Select it"),
        s("type:#00ff00", "Type a code"),
        s("key:Enter", "Commit it").check(C::text("#Ids::Value", "Chosen: #00FF00")),
    ] },
];

pub(super) const LIST: Spec = Spec {
    group: Group::Inputs, title: M::ListStory, name: "List", key: "list listbox sections search choose", icon: IconName::Menu, about: M::ListAbout,
    parts: list, cases: LIST_CASES,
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
    let canvas = rx::column().gap_3().w_full().max_w(px(320.0))
        .child(live(move |cx| (cx[searchable], cx[several]), move |_, (searchable, several)| {
            let mut list = List::labeled(selected, |_, i: &u8| PRODUCE[*i as usize].clone()).label(M::Produce)
                .sections(|_| alloc::vec![ListSection::titled(M::Fruit, [0u8, 1, 2]), ListSection::titled(M::Vegetables, [3u8, 4])])
                .disabled_items(|_, i| *i == 2)
                .on_confirm(move |cx, i| cx[confirmed] = Some(*i))
                .id(Ids::Subject).h(px(260.0));
            if searchable { list = list.searchable(); }
            if several { list = list.checked_items(checked); }
            list.into()
        }))
        .child(rx::div().id(Ids::Value).text_sm().child(rx::text(move |cx| match cx[confirmed] { Some(i) => PRODUCE[i as usize].clone(), None => M::NothingConfirmed })))
        .child(rx::div().id(Ids::Count).text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::CheckedCount(cx[checked].len()))))
        .into();
    let code = cx.derive(move |cx| format!("List::labeled(selected, |_, i| name(i))\n    .sections(|_| vec![\n        ListSection::titled(\"Fruit\", [0, 1, 2]),\n        ListSection::titled(\"Vegetables\", [3, 4]),\n    ])\n    .disabled_items(|_, i| *i == 2){}{}\n    .on_confirm(|cx, i| …)",
        if cx[searchable] { "\n    .searchable()" } else { "" }, if cx[several] { "\n    .checked_items(checked)" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![bool_arg(searchable, Arg::Searchable), bool_arg(several, Arg::Checkboxes)] }
}

const LIST_CASES: &[Case] = &[
    Case { name: "Choose and confirm", steps: || vec![
        see("Two sections").check(C::shows("Fruit")).check(C::shows("Vegetables")).check(C::text("#Ids::Value", "Nothing confirmed")),
        s("click:Banana", "Choose one").check(C::selected("Banana")),
        s("key:Down", "The arrows move the choice past a disabled one").check(C::selected("Carrot")),
        s("key:Enter", "Enter confirms it").check(C::text("#Ids::Value", "Carrot")),
    ] },
    Case { name: "Search", steps: || vec![
        s("click:#Ids::Subject / Part::Search", "Put the caret in the search"),
        s("type:pe", "Type part of a name").check(C::shows("Pea")).check(C::hides("Banana")).check(C::hides("Apple")),
        s("key:Backspace", "Take a letter back").check(C::shows("Apple")),
    ] },
    Case { name: "Without a search", steps: || [
        vec![s("click:#Arg::Searchable", "Turn the search off").check(C::checked("#Arg::Searchable", false)).check(C::hides("#Ids::Subject / Part::Search"))],
        code_says(&["List::labeled"]),
    ].concat() },
    Case { name: "Check several", steps: || [
        vec![
            s("click:#Arg::Searchable", "No search, so Space checks").check(C::checked("#Arg::Searchable", false)),
            s("click:#Arg::Checkboxes", "Check several").check(C::checked("#Arg::Checkboxes", true)).check(C::text("#Ids::Count", "0 checked")),
            s("click:Apple", "Select Apple"),
            s("key:Space", "Check it").check(C::text("#Ids::Count", "1 checked")),
            s("key:Down", "Down to Banana"),
            s("key:Space", "Check it too").check(C::text("#Ids::Count", "2 checked")),
            s("key:Space", "Space again unchecks it").check(C::text("#Ids::Count", "1 checked")),
        ],
        code_says(&[".checked_items(checked)"]),
    ].concat() },
];

pub(super) const CODE_EDITOR: Spec = Spec {
    group: Group::Inputs, title: M::CodeEditorStory, name: "CodeEditor", key: "code editor source syntax highlight gutter line numbers textarea", icon: IconName::File, about: M::CodeEditorAbout,
    parts: code_editor, cases: CODE_EDITOR_CASES,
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
        .child(live(move |cx| (cx[language], cx[read_only], cx[rows]), move |cx, (language, read_only, rows)| {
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

const CODE_EDITOR_CASES: &[Case] = &[
    Case { name: "The status line follows the caret", steps: || vec![
        s("click:@Snippet", "Into the code").check(C::focused("@Snippet")),
        s("key:ctrl-Home", "To the start").check(C::shows("Ln 1, Col 1")).check(C::shows("Rust")),
        s("key:Down", "A line down").check(C::shows("Ln 2, Col 1")),
        s("key:shift-End", "Select the line").check(C::shows("11 selected")),
        s("key:shift-Down", "And the next").check(C::shows("2 lines, 24 characters selected")).check(C::shows("Ln 3, Col 13")),
    ] },
    Case { name: "Typing edits the code", steps: || vec![
        s("click:@Snippet", "Into the code"),
        s("key:ctrl-End", "To the end").check(C::shows("Ln 8, Col 2")),
        s("key:Enter", "A new line").check(C::shows("Ln 9, Col 1")),
        s("type:// the end", "Add a comment").check(C::shows("Ln 9, Col 11")),
        s("key:ctrl-z", "Undo it").check(C::shows("Ln 9, Col 1")),
    ] },
    Case { name: "Other languages", steps: || [
        vec![
            s("click:Python", "Python: the caret at the end").check(C::shows("Ln 6, Col 24")),
            s("click:JSON", "JSON").check(C::shows("Ln 6, Col 2")),
        ],
        code_says(&[".language(Language::Json)"]),
    ].concat() },
    Case { name: "Scrolling shows other lines", steps: || [
        vec![
            see("Nine rows show all eight lines").check(C::text("#Ids::Value", "Lines 1 to 8 of 8")),
            s("click:4 rows", "Four rows tall").check(C::selected("4 rows")),
            s("click:@Snippet", "Into the code"),
            s("key:ctrl-Home", "To the start: the top rows").check(C::text("#Ids::Value", "Lines 1 to 4 of 8")),
            s("key:ctrl-End", "To the end: it scrolls to the caret").check(C::text("#Ids::Value", "Lines 5 to 8 of 8")),
            s("key:Up", "Up a line stays in view").check(C::text("#Ids::Value", "Lines 5 to 8 of 8")),
        ],
        code_says(&[".rows(4)", ".scroll_row(top)"]),
    ].concat() },
    Case { name: "Read only", steps: || [
        vec![
            s("click:#Arg::ReadOnly", "Make it read only").check(C::checked("#Arg::ReadOnly", true)),
            s("click:@Snippet", "Into the code"),
            s("key:ctrl-End", "To the end").check(C::shows("Ln 8, Col 2")),
            s("type:xyz", "Typing changes nothing").check(C::shows("Ln 8, Col 2")),
        ],
        code_says(&[".read_only()"]),
    ].concat() },
];
