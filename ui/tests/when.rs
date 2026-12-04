//! `.when(condition, ..)` (`REDESIGN.md` 3.4): states, preferences and
//! containers combine with `&`, `|` and `!`; a `bool` applies while built;
//! a `rule` follows cells.

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Box, Other }
impl Names<kind::Id> for Ids {}

craft_ui::open_enum! {
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Density in density_views { Compact }
}
impl Names<kind::Pref> for Density {}

fn height(app: &Harness) -> f32 { app.bounds(Ids::Box).height }

#[test]
fn combined_conditions_hold_together() {
    let mut app = Harness::rx(300.0, 200.0, |_| column()
        .child(div().id(Ids::Box).size(Axes::X, px(100.0)).size(Axes::Y, px(40.0))
            .when(State::Hover & env::Pref(Density::Compact), |s| s.size(Axes::Y, px(20.0))))
        .child(div().id(Ids::Other).size(Axes::BOTH, px(30.0)))
        .into());
    app.hover(Ids::Box);
    assert_eq!(height(&app), 40.0, "hovered, not compact");
    env::set(env::Pref(Density::Compact), true);
    app.hover(Ids::Other);
    assert_eq!(height(&app), 40.0, "compact, not hovered");
    app.hover(Ids::Box);
    assert_eq!(height(&app), 20.0, "both");
}

#[test]
fn not_inverts_a_condition() {
    let mut app = Harness::rx(300.0, 200.0, |_| column()
        .child(div().id(Ids::Box).size(Axes::BOTH, px(40.0)).when(!State::Hover, |s| s.size(Axes::Y, px(10.0))))
        .child(div().id(Ids::Other).size(Axes::BOTH, px(30.0)))
        .into());
    app.hover(Ids::Other);
    assert_eq!(height(&app), 10.0);
    app.hover(Ids::Box);
    assert_eq!(height(&app), 40.0);
}

#[test]
fn a_rule_follows_cells_and_a_bool_applies_once() {
    let mut app = Harness::rx(300.0, 200.0, |cx| {
        let tall = cx.input(false);
        column()
            .child(div().id(Ids::Box).size(Axes::BOTH, px(40.0))
                .when(true, |s| s.size(Axes::X, px(60.0)))
                .when(false, |s| s.size(Axes::X, px(5.0)))
                .when(rule(move |cx| cx[tall]), |s| s.size(Axes::Y, px(80.0))))
            .child(div().id(Ids::Other).size(Axes::BOTH, px(30.0)).on(Click, move |cx, _| cx[tall] = true))
            .into()
    });
    assert_eq!(app.bounds(Ids::Box).width, 60.0);
    assert_eq!(height(&app), 40.0);
    app.click(Ids::Other);
    assert_eq!(height(&app), 80.0);
}
