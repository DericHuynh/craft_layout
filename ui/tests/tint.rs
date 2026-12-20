//! `tint`: a color mixed into the background an element has, so a state
//! keeps the element's own color. A kit component given an app color
//! takes its hover as a tint of that color; without one, its kit look.

use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use craft_ui::style::{Background, Rgba};
use craft_ui::theme::ColorToken;

#[name(Id)]
enum Ids { Save, Plain, Row }

const BLUE: u32 = 0x2563eb;

fn bg(app: &Harness, id: Ids) -> Option<Background> { app.computed_style(id).bg }

#[test]
fn hover_on_an_app_colour_tints_it() {
    let mut app = Harness::rx(400.0, 200.0, |_| {
        column().p_4().child(Button::new(Text::untranslated("Save")).id(Ids::Save).bg(rgb(BLUE))).into()
    });
    assert_eq!(bg(&app, Ids::Save), Some(Background::Solid(rgb(BLUE))));
    app.hover(Ids::Save);
    let style = app.computed_style(Ids::Save);
    assert_eq!(style.tint, Some((Rgba::WHITE, 0.08)), "white contrasts with the blue");
    assert_eq!(style.bg, Some(Background::Solid(rgb(BLUE).mix(Rgba::WHITE, 0.08))), "the app's blue, lightened: not the kit's hover color");
}

#[test]
fn without_an_app_colour_the_kit_hover_stays() {
    let mut app = Harness::rx(400.0, 200.0, |_| {
        column().p_4().child(Button::new(Text::untranslated("Save")).primary().id(Ids::Plain)).into()
    });
    app.hover(Ids::Plain);
    let style = app.computed_style(Ids::Plain);
    assert_eq!(style.tint, None);
    assert_eq!(style.bg, Some(Background::Solid(theme().color(ColorToken::PrimaryHover))));
}

#[test]
fn an_element_tints_whatever_background_it_has() {
    let mut app = Harness::rx(400.0, 200.0, |_| {
        column().p_4().child(div().id(Ids::Row).h(px(20.0)).bg(rgb(BLUE)).when(State::Hover, |s| s.tint(rgb(0x000000), 0.5))).into()
    });
    app.hover(Ids::Row);
    assert_eq!(bg(&app, Ids::Row), Some(Background::Solid(rgb(BLUE).mix(Rgba::BLACK, 0.5))));
}

#[test]
fn a_tint_over_no_background_is_the_colour_at_its_amount() {
    let app = Harness::rx(400.0, 200.0, |_| column().p_4().child(div().id(Ids::Row).h(px(20.0)).tint(rgb(0x000000), 0.25)).into());
    assert_eq!(bg(&app, Ids::Row), Some(Background::Solid(Rgba::BLACK.with_alpha(0.25))));
}
