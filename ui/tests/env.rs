//! The environment (`craft_ui::env`, REDESIGN 3.5): typed values a window
//! has and a subtree may override, read in rules and followed.

use craft_ui::env::{self, EnvKey};
use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Outer, Inner, Deep, Bump }
impl Names<kind::Id> for Ids {}

/// An app's own key.
struct Density;
impl EnvKey for Density {
    type Value = u8;
    fn default() -> u8 { 1 }
}

fn shown<'b>(id: Ids) -> Element<'b> { text(|cx| Text::data(format!("{}", env::get(cx, Density)))).id(id) }

#[test]
fn a_key_reads_its_default_the_windows_value_and_the_nearest_provided() {
    let mut app = Harness::rx(300.0, 200.0, |_| column()
        .child(shown(Ids::Outer))
        .child(env::provide(Density, 3, |_| column()
            .child(shown(Ids::Inner))
            .child(env::provide(Density, 5, |_| shown(Ids::Deep)))
            ))
        .into());
    assert_eq!((app.text(Ids::Outer), app.text(Ids::Inner), app.text(Ids::Deep)), ("1".into(), "3".into(), "5".into()), "the default, then the nearest provided");
    env::set(Density, 2);
    app.advance(16.0);
    assert_eq!((app.text(Ids::Outer), app.text(Ids::Inner)), ("2".into(), "3".into()), "the window's value follows; a provided one stays");
}

/// Outside a rule (a handler, work done outside the window) the window's
/// value reads with `env::window`: its default until set, then what was
/// set, whatever a subtree provides.
#[test]
fn the_windows_value_reads_outside_a_rule() {
    let mut app = Harness::rx(300.0, 200.0, |_| column()
        .child(shown(Ids::Outer))
        .child(env::provide(Density, 7, |_| div().w(px(40.0)).h(px(20.0)).id(Ids::Bump).on(Click, |_, _| env::set(Density, env::window(Density) + 1))))
        .into());
    assert_eq!(env::window(Density), 1, "the default");
    app.click(Ids::Bump);
    app.click(Ids::Bump);
    assert_eq!(env::window(Density), 3, "the window's own, not the provided 7");
    assert_eq!(app.text(Ids::Outer), "3");
}

#[test]
fn a_provided_rule_is_followed_below() {
    let mut app = Harness::rx(300.0, 200.0, |cx| {
        let level = cx.input(4u8);
        column()
            .child(column().id(Ids::Bump).w(px(40.0)).h(px(20.0)).on(Click, move |cx, _| cx[level] += 1))
            .child(env::provide_rule(Density, move |cx| cx[level], |_| shown(Ids::Inner)))
            .into()
    });
    assert_eq!(app.text(Ids::Inner), "4");
    app.click(Ids::Bump);
    assert_eq!(app.text(Ids::Inner), "5", "readers below run again");
}

#[test]
fn the_kits_keys_follow_their_shorthands() {
    let mut app = Harness::rx(300.0, 200.0, |_| column()
        .child(text(|cx| Text::data(format!("{}", env::get(cx, env::Theme).dark))).id(Ids::Outer))
        .child(text(|cx| Text::data(format!("{:?}", env::get(cx, env::Locale)))).id(Ids::Inner))
        .into());
    assert_eq!(app.text(Ids::Outer), "false");
    env::set(env::Theme, Theme::dark().into());
    app.advance(16.0);
    assert_eq!(app.text(Ids::Outer), "true", "set_theme is env::set(Theme, ..)");
    env::set(env::Theme, std::rc::Rc::new(Theme::light()));
    app.advance(16.0);
    assert_eq!(app.text(Ids::Outer), "false");
    assert_eq!(app.text(Ids::Inner), "Translated");
}

#[messages] enum Greeting { #[text("Hello")] Hello }

/// German words for [`Greeting`].
struct German;
impl Strings<Greeting> for German {
    fn text(&self, message: &Greeting) -> String {
        match message { Greeting::Hello => String::from("Hallo") }
    }
}

/// The keys a subtree refines also have a window value: set once, every
/// subtree starts from it.
#[test]
fn a_refined_key_has_a_window_value() {
    let app = Harness::rx(200.0, 100.0, |_| {
        env::set(env::Messages::<Greeting>::KEY, std::rc::Rc::new(German));
        column().child(label(Greeting::Hello)).into()
    });
    assert_eq!(app.texts(), ["Hallo"]);
}
