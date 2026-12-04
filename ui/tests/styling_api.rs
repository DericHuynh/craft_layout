//! Styling from shared values: theme tokens named directly (resolved when
//! the style applies, so they follow the theme), reusable styles built with
//! `style()`, and labels from owned text.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;
use craft_ui::rx::style;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Card, Plain, Title }
impl Names<kind::Id> for Ids {}

/// A design system's card: a plain value, applied with `refine_style`.
fn card() -> StyleRefinement {
    style().p_4().rounded_xl().border_1().bg(ColorToken::Secondary).border_color(Sides::ALL, ColorToken::Border)
}

#[test]
fn a_shared_style_and_tokens_apply_like_inline_ones() {
    let app = Harness::rx(300.0, 200.0, |_| {
        column()
            .child(column().id(Ids::Card).refine_style(card()).gap_2())
            .child(column().id(Ids::Plain).p_4().rounded_xl().border_1().bg(colors().secondary).border_color(Sides::ALL, colors().border).gap_2())
            .child(label(Text::data(format!("{} tasks", 3))).id(Ids::Title))
            .into()
    });
    let layers = |id| app.inspect(id).lines().find(|l| l.contains("computed")).map(String::from).unwrap_or_else(|| app.inspect(id));
    assert_eq!(app.bounds(Ids::Card).height, app.bounds(Ids::Plain).height);
    assert!(app.inspect(Ids::Card).contains("bg") && app.inspect(Ids::Card).contains("padding"), "{}", layers(Ids::Card));
    assert_eq!(app.text(Ids::Title), "3 tasks", "a label from an owned String");
}

#[test]
fn a_token_follows_the_theme() {
    let mut app = Harness::rx(200.0, 100.0, |_| column().child(column().id(Ids::Card).w(px(50.0)).h(px(50.0)).bg(ColorToken::Primary)).into());
    let before = app.paint();
    env::set(env::Theme, Theme::dark().into());
    let after = app.paint();
    env::set(env::Theme, Theme::light().into());
    assert_ne!(before, after, "a token resolves again when the theme changes");
    let _ = &mut app;
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Density { Compact }
impl Names<kind::Pref> for Density {}

/// The precedence `Element` documents: a condition written after `.hover`
/// still sits under it.
#[test]
fn hover_wins_over_a_condition_written_after_it() {
    use craft_ui::render::PaintOp;
    use craft_ui::style::Background;
    let mut app = Harness::rx(200.0, 100.0, |_| {
        column()
            .child(column().id(Ids::Card).w(px(50.0)).h(px(50.0))
                .bg(rgb(0x0000ff))
                .when(State::Hover, |s| s.bg(rgb(0xff0000)))
                .when(env::Pref(Density::Compact), |s| s.bg(rgb(0x00ff00))))
            .into()
    });
    let fill = |app: &Harness| {
        let at = app.bounds(Ids::Card);
        app.paint().ops.iter().find_map(|op| match op {
            PaintOp::Quad { bounds, background: Some(Background::Solid(c)), .. } if *bounds == at => Some(*c),
            _ => None,
        })
    };
    env::set(env::Pref(Density::Compact), true);
    assert_eq!(fill(&app), Some(rgb(0x00ff00).into()), "the condition over the base");
    app.hover(Ids::Card);
    assert_eq!(fill(&app), Some(rgb(0xff0000).into()), "hover over the condition, though written before it");
    env::set(env::Pref(Density::Compact), false);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Field { A, B }
impl Names<kind::Id> for Field {}

/// The harness answers focus and computed style directly.
#[test]
fn focus_and_computed_style_are_answers() {
    use craft_ui::rx::components::Button;
    use craft_ui::style::Background;
    let mut app = Harness::rx(300.0, 100.0, |_| {
        row()
            .child(Button::new(Text::fixed("A")).id(Field::A))
            .child(column().id(Field::B).focusable().w(px(40.0)).h(px(20.0)).bg(rgb(0x0000ff)).when(State::Focus, |s| s.bg(rgb(0xff0000))))
            .into()
    });
    assert!(!app.is_focused(Field::A) && !app.is_focused(Field::B));
    app.press(Key::Tab);
    assert!(app.is_focused(Field::A));
    assert_eq!(app.computed_style(Field::B).bg, Some(Background::Solid(rgb(0x0000ff).into())));
    app.press(Key::Tab);
    assert!(app.is_focused(Field::B) && !app.is_focused(Field::A));
    assert_eq!(app.computed_style(Field::B).bg, Some(Background::Solid(rgb(0xff0000).into())), "its focus style applies");
}
