//! A gap given as a spacing token (`.gap(Axes::BOTH, SpaceToken::Md)`)
//! is resolved against the element's theme when its style is, not when it
//! is built: a subtree's theme spaces rows already built, and a theme
//! that changes re-spaces them in place.

use craft_ui::prelude::*;
use craft_ui::rx::components::Checkbox;
use craft_ui::theme::{SpaceToken, Theme};
use std::rc::Rc;

#[name(Id)]
enum Ids { Toggle, A, B, C, D }

fn pair<'b>(first: Ids, second: Ids) -> Element<'b> {
    row().gap(Axes::BOTH, SpaceToken::Md)
        .child(div().w(px(20.0)).h(px(10.0)).id(first))
        .child(div().w(px(20.0)).h(px(10.0)).id(second))
}

fn space(app: &Harness, first: Ids, second: Ids) -> f32 {
    let (a, b) = (app.bounds(first), app.bounds(second));
    b.x - (a.x + a.width)
}

#[test]
fn a_token_gap_follows_the_theme_it_is_under() {
    let mut app = Harness::rx(400.0, 300.0, |cx| {
        let compact = cx.input(false);
        column()
            .child(Checkbox::new(compact).accessibility_label(Text::untranslated("Compact")).id(Ids::Toggle))
            .child(pair(Ids::A, Ids::B))
            .child(pair(Ids::C, Ids::D).provide_rule(env::Theme, move |cx| {
                Rc::new(if cx[compact] { Theme::light().with_space(SpaceToken::Md, 4.0) } else { Theme::light() })
            }))
            .into()
    });
    assert_eq!(space(&app, Ids::A, Ids::B), 12.0, "the default scale");
    assert_eq!(space(&app, Ids::C, Ids::D), 12.0);
    app.click(Ids::Toggle);
    assert_eq!(space(&app, Ids::C, Ids::D), 4.0, "re-spaced in place");
    assert_eq!(space(&app, Ids::A, Ids::B), 12.0, "only under the provider");
    app.click(Ids::Toggle);
    assert_eq!(space(&app, Ids::C, Ids::D), 12.0);
}

#[test]
fn a_later_length_replaces_a_token_and_back() {
    let app = Harness::rx(400.0, 300.0, |_| {
        column()
            .child(pair(Ids::A, Ids::B).gap(Axes::BOTH, px(2.0)))
            .child(row().gap(Axes::BOTH, px(2.0)).gap(Axes::BOTH, SpaceToken::Lg)
                .child(div().w(px(20.0)).h(px(10.0)).id(Ids::C))
                .child(div().w(px(20.0)).h(px(10.0)).id(Ids::D)))
            .into()
    });
    assert_eq!(space(&app, Ids::A, Ids::B), 2.0);
    assert_eq!(space(&app, Ids::C, Ids::D), 16.0);
}
