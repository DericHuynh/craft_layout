//! Theme scopes that change while mounted: `env::provide_rule(env::Theme, ..)`
//! gives a subtree a theme that follows a rule. Every element under it
//! follows, whatever reads the theme: a static style that reads tokens, a
//! reactive style, text, a component, an element mounted later, and a
//! nested scope over it. Outside the scope nothing changes.

use craft_ui::prelude::*;
use craft_ui::render::PaintOp;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Outside, Static, Reactive, Later, Nested, Fixed, FocusTarget }
impl Names<kind::Id> for Ids {}

#[messages]
enum M {
    #[text("Inside")] Inside,
    #[text("Outside")] Outside,
    #[text("Press")] Press,
}

fn themed(dark: bool) -> Rc<Theme> { Rc::new(if dark { Theme::dark() } else { Theme::light() }) }

/// The fill painted for `id`'s bounds.
fn fill(app: &Harness, id: Ids) -> Rgba {
    let b = app.bounds(id);
    app.paint().ops.iter().rev().find_map(|op| match op {
        PaintOp::Quad { bounds, background: Some(craft_ui::style::Background::Solid(bg)), .. } if *bounds == b => Some(*bg),
        _ => None,
    }).unwrap_or_else(|| panic!("no fill for {id:?}"))
}

fn color(app: &Harness, text: &str) -> Rgba {
    app.text_contrasts().into_iter().find(|c| c.text == text).unwrap_or_else(|| panic!("no text {text:?}")).color
}

fn dark(c: Rgba) -> bool { c.luminance() < 0.2 }

/// One scope over each kind of theme reader; `scope` says dark or light.
fn app(scope: HostCell<bool>, later: HostCell<bool>) -> Harness {
    Harness::rx(400.0, 300.0, move |cx| {
        let later = cx.derive(move |cx| later.get(cx));
        div()
            .child(div().id(Ids::Outside).size_8().bg(colors().background))
            .child(label(M::Outside))
            .child(env::provide_rule(env::Theme, move |cx| themed(scope.get(cx)), move |cx| {
                let flip = cx.input(false);
                div()
                    // Static, reading a token: a token reader.
                    .child(div().id(Ids::Static).size_8().bg(colors().background))
                    // Reactive, reading a token in its rule.
                    .child(div().id(Ids::Reactive).size_8().style_with(move |cx, s| { let _ = cx[flip]; s.bg(colors().muted) }))
                    // Text in the theme's foreground.
                    .child(div().text_color(colors().foreground).child(label(M::Inside)))
                    // A component.
                    .child(craft_ui::rx::components::Button::new(M::Press).primary())
                    // Mounted only once `later` holds.
                    .child(show(move |cx| cx[later]).then(|_| div().id(Ids::Later).size_8().bg(colors().background).into()))
                    // A nested scope that edits the radius only: its colors are the scope's.
                    .child(env::refine(env::Theme, ThemeEdit::new().radius(2.0), |_| div().id(Ids::Nested).size_8().bg(colors().background)))
                    // A nested scope with its own theme: it keeps it.
                    .child(env::provide(env::Theme, Theme::light().into(), |_| div().id(Ids::Fixed).size_8().bg(colors().primary)))
            }))
            .into()
    })
}

#[test]
fn every_reader_under_a_scope_follows_its_rule() {
    let (scope, later) = (HostCell::new(true), HostCell::new(false));
    let mut app = app(scope.clone(), later.clone());
    let outside = fill(&app, Ids::Outside);
    let fixed = fill(&app, Ids::Fixed);
    let outside_text = color(&app, "Outside");
    assert!(!dark(outside), "the window is light");
    for id in [Ids::Static, Ids::Reactive, Ids::Nested] { assert!(dark(fill(&app, id)), "{id:?} opens dark"); }
    assert!(!dark(color(&app, "Inside")), "light text on dark");

    scope.set(false);
    app.advance(16.0);
    for id in [Ids::Static, Ids::Reactive, Ids::Nested] { assert!(!dark(fill(&app, id)), "{id:?} follows to light"); }
    assert!(dark(color(&app, "Inside")), "the text follows");
    assert_eq!(fill(&app, Ids::Outside), outside, "outside the scope nothing changes");
    assert_eq!(color(&app, "Outside"), outside_text);
    assert_eq!(fill(&app, Ids::Fixed), fixed, "a nested scope with its own theme keeps it");

    // Mounted after the change: in the scope's theme as it is now.
    later.set(true);
    app.advance(16.0);
    assert!(!dark(fill(&app, Ids::Later)), "mounted later, light");

    // And back, the later one included.
    scope.set(true);
    app.advance(16.0);
    for id in [Ids::Static, Ids::Reactive, Ids::Nested, Ids::Later] { assert!(dark(fill(&app, id)), "{id:?} follows back to dark"); }
    assert!(!dark(color(&app, "Inside")));
}

/// The change lands in the frame that settles it: no frame shows the old
/// theme on some readers and the new on others.
#[test]
fn a_scope_change_lands_in_one_frame() {
    let (scope, later) = (HostCell::new(true), HostCell::new(true));
    let mut app = app(scope.clone(), later);
    scope.set(false);
    app.advance(0.0);
    let fills: Vec<bool> = [Ids::Static, Ids::Reactive, Ids::Nested, Ids::Later].into_iter().map(|id| dark(fill(&app, id))).collect();
    assert_eq!(fills, vec![false; 4], "every reader in the same frame");
}

/// A window theme change under a scope with a rule: the scope keeps its
/// own; the outside follows the window.
#[test]
fn the_window_theme_changes_around_a_scope() {
    let (scope, later) = (HostCell::new(false), HostCell::new(false));
    let mut app = app(scope.clone(), later);
    let inside = fill(&app, Ids::Static);
    env::set(env::Theme, Theme::dark().into());
    app.advance(16.0);
    assert!(dark(fill(&app, Ids::Outside)), "the window went dark");
    assert_eq!(fill(&app, Ids::Static), inside, "the scope stays light");
    env::set(env::Theme, Theme::light().into());
    app.advance(16.0);
}

/// Many changes in a row, each a new theme value: the readers follow each.
#[test]
fn a_scope_follows_every_change() {
    let (scope, later) = (HostCell::new(true), HostCell::new(true));
    let mut app = app(scope.clone(), later);
    for i in 0..6 {
        let on = i % 2 == 1;
        scope.set(on);
        app.advance(16.0);
        for id in [Ids::Static, Ids::Reactive, Ids::Nested, Ids::Later] { assert_eq!(dark(fill(&app, id)), on, "change {i}: {id:?}"); }
    }
}

#[test]
fn a_near_surface_accent_keeps_the_focus_ring_and_button_text_visible_after_a_theme_switch() {
    use craft_ui::theme::ColorToken;

    let dark_scope = HostCell::new(false);
    let scope = dark_scope.clone();
    let mut app = Harness::rx(390.0, 300.0, move |_| {
        env::provide_rule(env::Theme, move |cx| {
            let theme = if scope.get(cx) { Theme::dark() } else { Theme::light() };
            let accent = theme.color(ColorToken::Background);
            Rc::new(theme.with_accent(accent))
        }, |_| {
            column().p_4().bg(colors().background)
                .child(craft_ui::rx::components::Button::new(M::Press).primary().id(Ids::FocusTarget))
        })
    });
    app.press(Key::Tab);
    for dark_scope_value in [false, true, false] {
        dark_scope.set(dark_scope_value);
        app.advance(0.0);
        assert!(app.is_focused(Ids::FocusTarget));
        let theme = app.theme_at(Ids::FocusTarget);
        let paint = app.paint_of(Ids::FocusTarget);
        let ring = paint.ops.iter().find_map(|op| match op {
            PaintOp::Quad { background: None, border, border_color, .. } if *border == [2.0; 4] => Some(border_color[0]),
            _ => None,
        }).expect("focused button paints an outline");
        let ratio = ring.contrast_ratio(theme.color(ColorToken::Background));
        assert!(ratio >= 3.0, "focus ring in {:?} is only {ratio:.2}:1", theme.name);
        let button_text = app.text_contrasts().into_iter().find(|text| text.text == "Press").unwrap();
        assert!(button_text.meets_aa(), "button text in {:?}: {}", theme.name, button_text.ratio);
    }
}
