//! The inheritance modes (`crate::inherit`) beyond layout: themes, recipes,
//! messages and icons find their starting value the same way, over the
//! view's provider scopes.

use std::cell::RefCell;
use std::rc::Rc;

use craft_ui::components::{IconKey, IconName, IconSet, with_icons, with_icons_as};
use craft_ui::design::{Design, with_design};
use craft_ui::prelude::*;
use craft_ui::recipe::{Headless, Kit, Look, Recipe, SharedRecipe, with_recipe, with_recipe_as};
use craft_ui::strings::{self, KitMessage, Strings, with_strings, with_strings_as};
use craft_ui::theme::ColorToken;

fn red() -> Rgba { rgb(0xff0000) }

/// Read `f` where `children` are built, under `wrap`.
fn probe<T: 'static>(build: impl FnOnce(Rc<RefCell<Option<T>>>) -> View<'static>) -> T {
    let seen = Rc::new(RefCell::new(None));
    let (_root, ()) = root(|cx| {
        let view = build(seen.clone());
        let _app = Harness::mount(cx, 200.0, 100.0, view);
    });
    seen.borrow_mut().take().expect("the probe ran")
}

#[test]
fn a_theme_edit_changes_what_it_inherits_and_follows_switches_above() {
    let (_root, ()) = root(|cx| {
        let seen: Rc<RefCell<Vec<(Rgba, bool)>>> = Rc::default();
        let probe = seen.clone();
        let view = with_theme_edits(ThemeEdit::new().color(ColorToken::Primary, red()), move |cx| {
            cx.effect(move || { let t = theme(); (t.color(ColorToken::Primary), t.dark) }, move |seen, _| probe.borrow_mut().push(*seen));
            column().into_view()
        });
        let _app = Harness::mount(cx, 200.0, 100.0, view);
        set_theme(Theme::dark());
        settle();
        let seen = seen.borrow();
        assert_eq!(seen.first(), Some(&(red(), false)), "the edit over the window's light theme");
        assert_eq!(seen.last(), Some(&(red(), true)), "the window switched to dark: the edit still applies, over dark");
    });
    set_theme(Theme::light());
}

#[test]
fn theme_terminals_and_lookups() {
    let local = || Theme::dark();
    // `From(Root)`: the window's theme, past the local scope.
    let dark = probe(|seen| with_theme(local, move |_| with_theme_edits(Inherit::From(Terminal::Root), move |_| { *seen.borrow_mut() = Some(theme().dark); column().into_view() })));
    assert!(!dark, "From(Root) skips the local dark theme");
    // A value: the wireframe, whatever is above.
    let radius = probe(|seen| with_theme(local, move |_| with_theme_edits(Inherit::From(Terminal::Value(Rc::new(Theme::wireframe()))), move |_| { *seen.borrow_mut() = Some(theme().radius); column().into_view() })));
    assert_eq!(radius, 0.0, "the wireframe value");
    // `Parent` past a provider that does not offer: the fallback.
    let dark = probe(|seen| {
        with_theme(local, move |_| {
            with_theme_edits(ThemeEdit::new().radius(3.0).offers(false), move |_| {
                with_theme_edits(Inherit::Nearest(Lookup::Parent, Terminal::Root), move |_| { *seen.borrow_mut() = Some(theme().dark); column().into_view() })
            })
        })
    });
    assert!(!dark, "the parent does not offer, so Parent falls back to the root");
    // `Offering` past it: the dark scope above.
    let (dark, radius) = probe(|seen| {
        with_theme(local, move |_| {
            with_theme_edits(ThemeEdit::new().radius(3.0).offers(false), move |_| {
                with_theme_edits(Inherit::Nearest(Lookup::Offering, Terminal::Root), move |_| { let t = theme(); *seen.borrow_mut() = Some((t.dark, t.radius)); column().into_view() })
            })
        })
    });
    assert!(dark && radius != 3.0, "Offering skips the private edit and finds the dark theme");
    // `Scope`: the nearest design, past finer edits.
    let radius = probe(|seen| {
        with_design(Design::new().theme(Theme::wireframe), move |_| {
            with_theme_edits(ThemeEdit::new().radius(9.0), move |_| {
                with_theme_edits(Inherit::Nearest(Lookup::Scope, Terminal::Root), move |_| { *seen.borrow_mut() = Some(theme().radius); column().into_view() })
            })
        })
    });
    assert_eq!(radius, 0.0, "Scope finds the design's wireframe, not the 9px edit");
}

#[test]
fn a_mode_passes_down_to_nested_edits() {
    let radius = probe(|seen| {
        with_theme(Theme::dark, move |_| {
            with_theme_edits(Inherit::From(Terminal::Value(Rc::new(Theme::wireframe()))), move |_| {
                // No mode of its own: it takes the one above, so it too starts from the wireframe.
                with_theme_edits(ThemeEdit::new().dark(true), move |_| { *seen.borrow_mut() = Some(theme().radius); column().into_view() })
            })
        })
    });
    assert_eq!(radius, 0.0);
}

/// A test component whose recipes record the order they run in.
struct Probe;
impl craft_ui::recipe::Styleable for Probe {
    type Options = ();
}

thread_local! { static TRACE: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) }; }

impl Recipe<Probe> for Kit {
    fn look(&self, _: &(), look: Look) -> Look { TRACE.with(|t| t.borrow_mut().push("kit")); look }
}

#[derive(Clone)]
struct Named(&'static str);
impl Recipe<Probe> for Named {
    fn look(&self, _: &(), look: Look) -> Look { TRACE.with(|t| t.borrow_mut().push(self.0)); look }
}

fn trace_of(build: impl FnOnce(Rc<RefCell<Option<()>>>) -> View<'static>) -> Vec<&'static str> {
    TRACE.with(|t| t.borrow_mut().clear());
    probe(build);
    TRACE.with(|t| t.take())
}

fn look_here(cx: Scope<'_, '_>, seen: &Rc<RefCell<Option<()>>>) -> View<'static> {
    TRACE.with(|t| t.borrow_mut().clear());
    let _ = cx.look::<Probe>(&());
    *seen.borrow_mut() = Some(());
    column().into_view()
}

#[test]
fn recipes_layer_over_what_they_inherit() {
    let trace = trace_of(|seen| with_recipe::<Probe>(Named("brand"), move |_| with_recipe::<Probe>(Named("card"), move |cx| look_here(cx, &seen))));
    assert_eq!(trace, ["kit", "brand", "card"], "the default: each recipe over the one above, over the kit's");
    let trace = trace_of(|seen| with_recipe::<Probe>(Named("brand"), move |_| with_recipe_as::<Probe>(Inherit::From(Terminal::Root), Named("widget"), move |cx| look_here(cx, &seen))));
    assert_eq!(trace, ["kit", "widget"], "From(Root): the kit's look, whatever brand is above");
    let headless: SharedRecipe<Probe> = Rc::new(Headless);
    let trace = trace_of(|seen| with_recipe::<Probe>(Named("brand"), move |_| with_recipe_as::<Probe>(Inherit::From(Terminal::Value(headless)), Named("own"), move |cx| look_here(cx, &seen))));
    assert_eq!(trace, ["own"], "over a headless value: no kit look at all");
}

/// Text for two messages only; the rest pass to what is inherited.
struct Partial;
impl Strings<KitMessage> for Partial {
    fn text(&self, message: &KitMessage) -> String {
        match message { KitMessage::Ok => "D'accord".into(), _ => "Annuler".into() }
    }
    fn has(&self, message: &KitMessage) -> bool { matches!(message, KitMessage::Ok | KitMessage::Cancel) }
}

struct Loud;
impl Strings<KitMessage> for Loud {
    fn text(&self, message: &KitMessage) -> String { message.english().to_uppercase() }
}

#[test]
fn strings_answer_their_messages_and_pass_the_rest_down() {
    let texts = probe(|seen| with_strings::<KitMessage>(Loud, move |_| with_strings::<KitMessage>(Partial, move |_| {
        *seen.borrow_mut() = Some((strings::text(&KitMessage::Ok), strings::text(&KitMessage::Close)));
        column().into_view()
    })));
    assert_eq!(texts, ("D'accord".to_string(), "CLOSE".to_string()), "its own message, and the inherited strings for the rest");
    let close = probe(|seen| with_strings::<KitMessage>(Loud, move |_| with_strings_as::<KitMessage>(Inherit::From(Terminal::Root), Partial, move |_| {
        *seen.borrow_mut() = Some(strings::text(&KitMessage::Close));
        column().into_view()
    })));
    assert_eq!(close, "Close", "From(Root): English under it, not the loud strings");
}

struct Arrow(&'static str);
impl IconSet for Arrow {
    fn path(&self, icon: IconName) -> Option<&'static str> { (icon == IconName::ChevronDown).then_some(self.0) }
}
struct Plus;
impl IconSet for Plus {
    fn path(&self, icon: IconName) -> Option<&'static str> { (icon == IconName::Plus).then_some("M0 0") }
}

#[test]
fn icon_sets_layer_too() {
    let kit = IconKey::path(&IconName::ChevronDown);
    let paths = probe(|seen| with_icons(Arrow("M1 1"), move |_| with_icons(Plus, move |_| {
        *seen.borrow_mut() = Some((IconKey::path(&IconName::ChevronDown), IconKey::path(&IconName::Plus)));
        column().into_view()
    })));
    assert_eq!(paths, ("M1 1", "M0 0"), "the inner set's icon, and the outer set's for the rest");
    let path = probe(|seen| with_icons(Arrow("M1 1"), move |_| with_icons_as(Inherit::From(Terminal::Root), Plus, move |_| {
        *seen.borrow_mut() = Some(IconKey::path(&IconName::ChevronDown));
        column().into_view()
    })));
    assert_eq!(path, kit, "From(Root): the kit's icons under it");
}
