//! The navigation stories.

use alloc::format;
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::*;
use craft_ui::components::IconName;
use crate::round;
use super::{Spec, Case, Group, Parts, Arg, M, live, bool_arg, code_says, C, s};
use alloc::vec;

pub(super) const STEPPER: Spec = Spec {
    group: Group::Navigation, title: M::Stepper, name: "Stepper", key: "stepper", icon: IconName::ChevronsRight, about: M::StepperAbout,
    parts: stepper, cases: STEPPER_CASES,
};

fn stepper<'b>(cx: &mut rx::Ui<'b>) -> Parts<'b> {
    let current = cx.input(1usize);
    let vertical = cx.input(false);
    let canvas = rx::div().w_full().max_w(px(560.0)).child(live(move |cx| cx[vertical], move |_, vertical| {
        let s = Stepper::new(current).steps([Step::new(M::Cart), Step::new(M::Shipping), Step::new(M::Payment), Step::new(M::DoneStep)]);
        if vertical { s.vertical().into() } else { s.into() }
    })).into();
    let step = cx.input(1.0f32);
    cx.effect(move |cx| round(cx[step]) as usize, move |cx, s| cx[current] = s);
    let code = cx.derive(move |cx| format!("let current = cx.input({});\nStepper::new(current){}\n    .steps([Step::new(\"Cart\"), Step::new(\"Shipping\"),\n            Step::new(\"Payment\"), Step::new(\"Done\")])", cx[current], if cx[vertical] { ".vertical()" } else { "" }));
    Parts { canvas, code, controls: alloc::vec![(Arg::Step, Slider::new(step).range(0.0, 3.0).step(1.0).id(Arg::Step).into()), bool_arg(vertical, Arg::Vertical)] }
}

const STEPPER_CASES: &[Case] = &[
    Case { name: "Steps", steps: || [
        vec![
            s("click:#Arg::Step", "Take the step slider"),
            s("key:End", "Go to the last step"),
        ],
        code_says(&["cx.input(3)"]),
        vec![
            s("click:#Arg::Step", "Take the slider again"),
            s("key:Home", "Back to the first step"),
        ],
        code_says(&["cx.input(0)"]),
    ].concat() },
    Case { name: "Vertical", steps: || [
        vec![s("click:#Arg::Vertical", "Stack the steps").check(C::checked("#Arg::Vertical", true))],
        code_says(&[".vertical()"]),
    ].concat() },
];
