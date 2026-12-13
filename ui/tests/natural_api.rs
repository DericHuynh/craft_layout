//! Item properties are written on the child, as in CSS: `.child(search.flex_1())`,
//! `div().mx_auto()`, a component's `.flex_1()`, a condition's `s.flex_1()`.
//! Each lays out as the same property given with `.item(child, |it| ..)`.

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    A,
    B,
    Field,
    Bar,
}
impl Names<kind::Id> for Ids {}

fn rect(app: &Harness, id: Ids) -> [f32; 4] {
    let b = app.bounds(id);
    [b.x, b.y, b.width, b.height]
}

#[test]
fn an_item_property_on_the_child_is_the_one_given_by_the_parent() {
    let direct = Harness::rx(400.0, 100.0, |_| {
        row().w(px(300.0))
            .child(div().id(Ids::A).h(px(10.0)).flex_1().my_2())
            .child(div().id(Ids::B).w(px(50.0)).h(px(10.0)).flex_shrink_0().self_end())
            .into()
    });
    let given = Harness::rx(400.0, 100.0, |_| {
        row().w(px(300.0))
            .item(div().id(Ids::A).h(px(10.0)), |it| it.flex_1().my_2())
            .item(div().id(Ids::B).w(px(50.0)).h(px(10.0)), |it| it.flex_shrink_0().self_end())
            .into()
    });
    for id in [Ids::A, Ids::B] {
        assert_eq!(rect(&direct, id), rect(&given, id), "{id:?}");
    }
    assert_eq!(rect(&direct, Ids::A)[2], 250.0, "it grows into the free space");
}

#[test]
fn mx_auto_centers_a_column_with_a_max_width() {
    let app = Harness::rx(1000.0, 100.0, |_| {
        div().w(px(1000.0)).child(div().id(Ids::A).w_full().max_w(px(600.0)).h(px(10.0)).mx_auto()).into()
    });
    assert_eq!(rect(&app, Ids::A)[..3], [200.0, 0.0, 600.0]);
}

#[test]
fn a_condition_and_a_component_take_item_properties() {
    let wide = HostCell::new(true);
    let wide_in = wide.clone();
    let app = Harness::rx(400.0, 100.0, move |cx| {
        let text = cx.input(String::new());
        row().w(px(300.0))
            .child(craft_ui::rx::components::TextInput::new(text).id(Ids::Field).flex_1())
            .child(div().id(Ids::B).w(px(40.0)).h(px(10.0)).style_with(move |cx, s| if wide_in.get(cx) { s.flex_1() } else { s }))
            .into()
    });
    let (field, b) = (rect(&app, Ids::Field)[2], rect(&app, Ids::B)[2]);
    assert!(field > 100.0, "the field grows: {field}");
    wide.set(false);
    assert_eq!(rect(&app, Ids::B)[2], 40.0, "a condition's grow goes with it (was {b})");
}

#[test]
fn every_spacing_step_of_the_scale_is_there() {
    let app = Harness::rx(400.0, 400.0, |_| div().child(div().id(Ids::A).w_60().h_14()).child(div().id(Ids::B).size_28().mt_36()).into());
    assert_eq!(rect(&app, Ids::A)[2..], [240.0, 56.0]);
    assert_eq!(rect(&app, Ids::B)[1..], [56.0 + 144.0, 112.0, 112.0]);
}

#[test]
fn progress_follows_a_plain_number() {
    let app = Harness::rx(400.0, 100.0, |cx| {
        let done = cx.input(50.0f32);
        div().w(px(200.0)).child(craft_ui::rx::components::Progress::new(move |cx| cx[done]).id(Ids::Bar)).into()
    });
    assert!(rect(&app, Ids::Bar)[2] > 0.0);
}
