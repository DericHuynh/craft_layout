//! The inputs stories.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::IconName;
use crate::round;
use super::{Spec, Group, Parts, Ids, M, live, choice, text_arg, bool_arg, quoted, C, s, see, ScriptStep};

pub(super) const SWITCH: Spec = Spec {
    group: Group::Inputs, title: M::Switch, key: "switch", icon: IconName::Settings, about: M::SwitchAbout,
    parts: switch, script: switch_script,
};

fn switch<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let on = cx.input(true);
    let canvas = rx::row().items_center().gap_3().child(Switch::new(on).accessibility_label(M::Wifi).id(Ids::Subject)).child(rx::div().text_sm().font_medium().child(rx::label(M::Wifi))).into();
    let code = cx.derive(move |cx| format!("let on = cx.input({});\nSwitch::new(on).accessibility_label(\"Wi-Fi\")", cx[on]));
    Parts { canvas, code, controls: alloc::vec![(M::ArgChecked, bool_arg(on, M::ArgChecked))] }
}

fn switch_script() -> Vec<ScriptStep> {
    alloc::vec![
        see("It starts on").check(C::checked("Wi-Fi", true)),
        s("click:#Ids::Subject", "Turn it off").check(C::checked("Wi-Fi", false)),
        s("key:Space", "Space turns it back on").check(C::checked("Wi-Fi", true)),
    ]
}

pub(super) const CHECKBOX: Spec = Spec {
    group: Group::Inputs, title: M::Checkbox, key: "checkbox", icon: IconName::CircleCheck, about: M::CheckboxAbout,
    parts: checkbox, script: checkbox_script,
};

fn checkbox<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let checked = cx.input(false);
    let mixed = cx.input(false);
    let canvas = live(move |cx| cx[mixed], move |_, mixed| {
        let c = Checkbox::new(checked).label(M::Agree);
        if mixed { c.indeterminate(|_| true).into() } else { c.into() }
    });
    let code = cx.derive(move |cx| format!("let checked = cx.input({});\nCheckbox::new(checked).label(\"I agree to the terms\"){}", cx[checked], if cx[mixed] { "\n    .indeterminate(|cx| some_but_not_all(cx))" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![(M::ArgChecked, bool_arg(checked, M::ArgChecked)), (M::ArgMixed, bool_arg(mixed, M::ArgMixed))] }
}

fn checkbox_script() -> Vec<ScriptStep> {
    alloc::vec![
        see("It starts unchecked").check(C::checked("I agree to the terms", false)),
        s("click:I agree to the terms", "Press its label").check(C::checked("I agree to the terms", true)),
        s("key:Space", "Space unchecks it").check(C::checked("I agree to the terms", false)),
    ]
}

pub(super) const SLIDER: Spec = Spec {
    group: Group::Inputs, title: M::Slider, key: "slider", icon: IconName::Filter, about: M::SliderAbout,
    parts: slider, script: slider_script,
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
        (M::ArgValue, Slider::new(value).range(0.0, 100.0).into()),
        (M::ArgStep, choice(step, &[M::Percent(1), M::Percent(10), M::Percent(25)])),
    ] }
}

fn slider_script() -> Vec<ScriptStep> {
    alloc::vec![
        see("It starts at 40").check(C::shows("40 of 100")),
        s("click:#Ids::Subject", "Press the middle of the track").check(C::shows("50 of 100")),
        s("key:Right", "The arrow key steps it").check(C::shows("51 of 100")),
        s("key:End", "End goes to the most").check(C::shows("100 of 100")),
        s("key:Home", "Home goes to the least").check(C::shows("0 of 100")),
    ]
}

pub(super) const RATING: Spec = Spec {
    group: Group::Inputs, title: M::Rating, key: "rating", icon: IconName::Star, about: M::RatingAbout,
    parts: rating, script: rating_script,
};

fn rating<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let value = cx.input(3usize);
    let stars = cx.input(5.0f32);
    let canvas = live(move |cx| round(cx[stars]) as u32, move |_, max| rx::div().gap_2().items_center()
        .child(Rating::new(value).max(max as usize).color(rgb(0xf59e0b)).id(Ids::Subject))
        .child(rx::div().text_sm().text_color(colors().muted_foreground).child(rx::text(move |cx| M::OutOf(cx[value] as u32, max))))
        .into());
    let code = cx.derive(move |cx| format!("let value = cx.input({});\nRating::new(value).max({}).color(rgb(0xf59e0b))", cx[value], round(cx[stars]) as u32));
    Parts { canvas, code, controls: alloc::vec![(M::ArgStars, Slider::new(stars).range(3.0, 10.0).step(1.0).into())] }
}

fn rating_script() -> Vec<ScriptStep> {
    alloc::vec![
        see("Three stars of five").check(C::shows("3 of 5")),
        s("click:#Ids::Subject", "Press a star").check(C::focused("#Ids::Subject")),
        s("key:End", "End gives every star").check(C::shows("5 of 5")),
        s("key:Left", "The arrow key takes one away").check(C::shows("4 of 5")),
        s("key:Right", "And adds it back").check(C::shows("5 of 5")),
    ]
}

pub(super) const TEXT_FIELD: Spec = Spec {
    group: Group::Inputs, title: M::TextField, key: "text field", icon: IconName::Pencil, about: M::TextFieldAbout,
    parts: text_field, script: text_field_script,
};

fn text_field<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let value = cx.input(String::new());
    let placeholder = cx.input(String::from("you@example.com"));
    let canvas = rx::div().w_full().max_w(px(360.0)).child(live(move |cx| cx[placeholder].clone(), move |_, p| TextInput::new(value).placeholder(Text::data(p)).label(M::TextField).id(Ids::Subject).into())).into();
    let code = cx.derive(move |cx| format!("let email = cx.input(String::new());\nTextInput::new(email).placeholder({})", quoted(&cx[placeholder])));
    Parts { canvas, code, controls: alloc::vec![(M::ArgPlaceholder, text_arg(placeholder, M::ArgPlaceholder))] }
}

fn text_field_script() -> Vec<ScriptStep> {
    alloc::vec![
        s("click:#Ids::Subject", "Focus the field").check(C::focused("#Ids::Subject")),
        s("type:ada@example.com", "Type an address").check(C::shows("ada@example.com")),
        s("key:Backspace", "Delete a letter").check(C::shows("ada@example.co")),
    ]
}
