//! Control sizes after the kit's (gpuikit's `control_size_tests`): the
//! property is not any one control's but a row's. Every sized control on a
//! toolbar is one height, the size's; the sizes differ; a size set on a
//! subtree reaches every control in it, and a control's own wins.

use craft_ui::components::{IconName, Size};
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum C { Button, IconButton, Tag, Kbd, Checkbox, Switch, Toggle, Select, Field, Combobox, Tabs, Segmented, ToggleGroup, Radios, Slider }
impl Names<kind::Id> for C {}

const ALL: [C; 15] = [C::Button, C::IconButton, C::Tag, C::Kbd, C::Checkbox, C::Switch, C::Toggle, C::Select, C::Field, C::Combobox, C::Tabs, C::Segmented, C::ToggleGroup, C::Radios, C::Slider];
const SIZES: [Size; 4] = [Size::XSmall, Size::Small, Size::Medium, Size::Large];

fn t(s: &'static str) -> Text { Text::untranslated(s) }

/// A box around a control that adds nothing of its own, measured by id.
fn measured<'b>(id: C, control: impl IntoView<'b>) -> rx::Element<'b> { rx::div().flex_none().id(id).child(control.into_view()) }

/// Every control, unsized: they take the subtree's size.
fn toolbar<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let on = cx.input(true);
    let pick = cx.input(Some(1u8));
    let tab = cx.input(0u8);
    let text = cx.input(String::new());
    let level = cx.input(50.0f32);
    let combo = cx.input(None::<&'static str>);
    rx::row().gap_2().flex_wrap()
        // Not stretched: a row could look aligned because it stretched them.
        .items_start()
        .child(measured(C::Button, Button::new(t("Button"))))
        .child(measured(C::IconButton, Button::blank().icon(IconName::Star).tooltip(t("Star"))))
        .child(measured(C::Tag, Tag::new(t("Badge"))))
        .child(measured(C::Kbd, Kbd::new(t("K"))))
        .child(measured(C::Checkbox, Checkbox::new(on).label(t("Check"))))
        .child(measured(C::Switch, Switch::new(on).label(t("Switch"))))
        .child(measured(C::Toggle, Toggle::new(on).label(t("Toggle"))))
        .child(measured(C::Select, Select::new(pick).items([0u8, 1]).label_with(|_, n: &u8| Text::data(format!("Number {n}")))))
        .child(measured(C::Field, TextInput::new(text).placeholder(t("Field")).w(px(120.0))))
        .child(measured(C::Combobox, Combobox::new(combo).items(["One", "Two"]).w(px(120.0))))
        .child(measured(C::Tabs, TabBar::new(tab).tab(0, t("One")).tab(1, t("Two"))))
        .child(measured(C::Segmented, TabBar::new(tab).tab(0, t("One")).tab(1, t("Two")).segmented()))
        .child(measured(C::ToggleGroup, ButtonGroup::new().selected(tab).option(0, Button::new(t("Left"))).option(1, Button::new(t("Right")))))
        .child(measured(C::Radios, RadioGroup::new(pick).horizontal().option(0, t("Zero")).option(1, t("One"))))
        // A slider fills its width: give it one.
        .child(measured(C::Slider, rx::div().w(px(120.0)).child(Slider::new(level).accessibility_label(t("Level")))))
        .into()
}

fn heights(size: Size) -> Vec<(C, f32)> {
    let app = Harness::rx(1600.0, 400.0, move |_| env::provide(env::ControlSize, Some(size), toolbar));
    ALL.iter().map(|&c| (c, app.bounds(c).height)).collect()
}

#[test]
fn every_sized_control_on_a_row_is_the_same_height() {
    for size in SIZES {
        let off: Vec<_> = heights(size).into_iter().filter(|(_, h)| (h - size.height()).abs() > 0.5).collect();
        assert!(off.is_empty(), "at {size:?} ({}px) these are another height: {off:?}", size.height());
    }
}

#[test]
fn the_sizes_are_20_24_32_and_40_pixels() {
    // Or the assertion above is vacuous: one height for every size would pass it.
    let measured: Vec<f32> = SIZES.iter().map(|&s| heights(s)[0].1).collect();
    assert_eq!(measured, vec![20.0, 24.0, 32.0, 40.0]);
}

#[test]
fn a_controls_own_size_wins_over_its_subtrees() {
    let app = Harness::rx(800.0, 200.0, |cx| {
        let on = cx.input(true);
        env::provide(env::ControlSize, Some(Size::Small), move |_| rx::row().items_start()
            .child(measured(C::Button, Button::new(t("Big")).with_size(Size::Large)))
            .child(measured(C::Checkbox, Checkbox::new(on).label(t("Big")).with_size(Size::Large)))
            .child(measured(C::Switch, Switch::new(on))))
    });
    assert_eq!(app.bounds(C::Button).height, 40.0);
    assert_eq!(app.bounds(C::Checkbox).height, 40.0);
    assert_eq!(app.bounds(C::Switch).height, 24.0, "the rest take the subtree's");
}

#[test]
fn unsized_controls_keep_the_kit_look() {
    // No size anywhere: a checkbox is as tall as its box and label, a button medium.
    let app = Harness::rx(800.0, 200.0, |cx| {
        let on = cx.input(true);
        rx::row().items_start()
            .child(measured(C::Button, Button::new(t("Save"))))
            .child(measured(C::Checkbox, Checkbox::new(on).label(t("Check"))))
            .into()
    });
    assert_eq!(app.bounds(C::Button).height, 32.0);
    assert_eq!(app.bounds(C::Checkbox).height, 20.0);
}

#[test]
fn a_multiline_field_has_no_one_height() {
    // Several lines are not a row control: the subtree's size leaves them be.
    let app = Harness::rx(400.0, 300.0, |cx| {
        let text = cx.input(String::new());
        env::provide(env::ControlSize, Some(Size::XSmall), move |_| rx::column().items_start().child(measured(C::Field, TextInput::new(text).multiline(3).w(px(200.0)))))
    });
    assert!(app.bounds(C::Field).height > 40.0);
}

#[test]
fn sized_controls_still_work() {
    // A size changes the drawing, not the behavior: a click toggles, a key moves.
    let mut app = Harness::rx(400.0, 200.0, |cx| {
        let on = cx.input(false);
        let level = cx.input(50.0f32);
        env::provide(env::ControlSize, Some(Size::Large), move |_| rx::column().items_start()
            .child(measured(C::Checkbox, Checkbox::new(on).label(t("Check"))))
            .child(rx::div().w(px(200.0)).child(Slider::new(level).accessibility_label(t("Level")).id(C::Slider)))
            .child(rx::text(move |cx| Text::data(format!("{} {}", cx[on], cx[level])))))
    });
    app.click("Check");
    assert!(app.texts().iter().any(|t| t == "true 50"), "{:?}", app.texts());
    app.focus(C::Slider);
    app.press(Key::Right);
    assert!(app.texts().iter().any(|t| t == "true 51"), "{:?}", app.texts());
}
