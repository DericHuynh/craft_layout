//! The inheritance modes (`crate::inherit`) beyond layout: themes, recipes,
//! messages and icons find their starting value the same way, over the
//! view's provider scopes.

use std::cell::RefCell;
use std::rc::Rc;

use craft_ui::components::{IconKey, IconName, IconSet};
use craft_ui::design::Design;
use craft_ui::prelude::*;
use craft_ui::recipe::{Headless, Kit, Look, Recipe, SharedRecipe};
use craft_ui::strings::{self, KitMessage, Strings};
use craft_ui::theme::ColorToken;
use craft_ui::inherit::{Inherit, Lookup, Terminal};

fn red() -> Rgba { rgb(0xff0000) }

/// What `build` records while it builds.
fn probe<T: 'static>(build: impl for<'b> FnOnce(&mut Ui<'b>, Rc<RefCell<Option<T>>>) -> View<'b>) -> T {
    let seen = Rc::new(RefCell::new(None));
    let into = seen.clone();
    let _app = Harness::rx(200.0, 100.0, move |cx| build(cx, into));
    let out = seen.borrow_mut().take().expect("the probe ran");
    out
}

/// An edit over the window's theme applies over whichever theme the window
/// has: what it paints follows a switch, the edit kept.
#[test]
fn a_theme_edit_changes_what_it_inherits_and_follows_switches_above() {
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Ids { Edited, Plain }
    impl Names<kind::Id> for Ids {}
    env::set(env::Theme, Theme::light().into());
    let mut app = Harness::rx(200.0, 100.0, |_| {
        column()
            .child(env::refine(env::Theme, ThemeEdit::new().color(ColorToken::Primary, red()), |_| column().id(Ids::Edited).size_8().bg(colors().primary).text_color(colors().foreground).into()))
            .child(column().id(Ids::Plain).size_8().bg(colors().foreground))
            .into()
    });
    let fill = |app: &Harness, id: Ids| {
        let b = app.bounds(id);
        app.paint().ops.iter().find_map(|op| match op { craft_ui::render::PaintOp::Quad { bounds, background: Some(bg), .. } if *bounds == b => Some(format!("{bg:?}")), _ => None }).expect("painted")
    };
    let (edited_light, plain_light) = (fill(&app, Ids::Edited), fill(&app, Ids::Plain));
    assert!(edited_light.contains(&format!("{:?}", red().r)), "the edit over the window's light theme: {edited_light}");
    env::set(env::Theme, Theme::dark().into());
    app.advance(16.0);
    assert_eq!(fill(&app, Ids::Edited), edited_light, "the edited token kept");
    assert_ne!(fill(&app, Ids::Plain), plain_light, "the window switched to dark");
    env::set(env::Theme, Theme::light().into());
}

#[test]
fn theme_terminals_and_lookups() {
    let local = || Theme::dark();
    // `From(Root)`: the window's theme, past the local scope.
    let dark = probe(|_, seen| env::provide(env::Theme, local().into(), move |_| env::refine_from(env::Theme, Inherit::From(Terminal::Root), ThemeEdit::new(), move |_| { *seen.borrow_mut() = Some(theme().dark); column().into() })));
    assert!(!dark, "From(Root) skips the local dark theme");
    // A value: the wireframe, whatever is above.
    let radius = probe(|_, seen| env::provide(env::Theme, local().into(), move |_| env::refine_from(env::Theme, Inherit::From(Terminal::Value(Rc::new(Theme::wireframe()))), ThemeEdit::new(), move |_| { *seen.borrow_mut() = Some(theme().radius); column().into() })));
    assert_eq!(radius, 0.0, "the wireframe value");
    // `Parent` past a provider that does not offer: the fallback.
    let dark = probe(|_, seen| {
        env::provide(env::Theme, local().into(), move |_| {
            env::refine(env::Theme, ThemeEdit::new().radius(3.0).offers(false), move |_| {
                env::refine_from(env::Theme, Inherit::Nearest(Lookup::Parent, Terminal::Root), ThemeEdit::new(), move |_| { *seen.borrow_mut() = Some(theme().dark); column().into() })
            })
        })
    });
    assert!(!dark, "the parent does not offer, so Parent falls back to the root");
    // `Offering` past it: the dark scope above.
    let (dark, radius) = probe(|_, seen| {
        env::provide(env::Theme, local().into(), move |_| {
            env::refine(env::Theme, ThemeEdit::new().radius(3.0).offers(false), move |_| {
                env::refine_from(env::Theme, Inherit::Nearest(Lookup::Offering, Terminal::Root), ThemeEdit::new(), move |_| { let t = theme(); *seen.borrow_mut() = Some((t.dark, t.radius)); column().into() })
            })
        })
    });
    assert!(dark && radius != 3.0, "Offering skips the private edit and finds the dark theme");
    // `Scope`: the nearest design, past finer edits.
    let radius = probe(|_, seen| {
        env::refine(env::Design, Design::new().theme(Theme::wireframe), move |_| {
            env::refine(env::Theme, ThemeEdit::new().radius(9.0), move |_| {
                env::refine_from(env::Theme, Inherit::Nearest(Lookup::Scope, Terminal::Root), ThemeEdit::new(), move |_| { *seen.borrow_mut() = Some(theme().radius); column().into() })
            })
        })
    });
    assert_eq!(radius, 0.0, "Scope finds the design's wireframe, not the 9px edit");
}

#[test]
fn a_mode_passes_down_to_nested_edits() {
    let radius = probe(|_, seen| {
        env::provide(env::Theme, Theme::dark().into(), move |_| {
            env::refine_from(env::Theme, Inherit::From(Terminal::Value(Rc::new(Theme::wireframe()))), ThemeEdit::new(), move |_| {
                // No mode of its own: it takes the one above, so it too starts from the wireframe.
                env::refine(env::Theme, ThemeEdit::new().dark(true), move |_| { *seen.borrow_mut() = Some(theme().radius); column().into() })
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

fn trace_of(build: impl for<'b> FnOnce(&mut Ui<'b>, Rc<RefCell<Option<()>>>) -> View<'b>) -> Vec<&'static str> {
    TRACE.with(|t| t.borrow_mut().clear());
    probe(build);
    TRACE.with(|t| t.take())
}

fn look_here<'b>(seen: &Rc<RefCell<Option<()>>>) -> View<'b> {
    TRACE.with(|t| t.borrow_mut().clear());
    let _ = craft_ui::rx::look::<Probe>(&());
    *seen.borrow_mut() = Some(());
    column().into()
}

#[test]
fn recipes_layer_over_what_they_inherit() {
    let trace = trace_of(|_, seen| env::refine(env::Looks::<Probe>::KEY, Named("brand"), move |_| env::refine(env::Looks::<Probe>::KEY, Named("card"), move |_| look_here(&seen))));
    assert_eq!(trace, ["kit", "brand", "card"], "the default: each recipe over the one above, over the kit's");
    let trace = trace_of(|_, seen| env::refine(env::Looks::<Probe>::KEY, Named("brand"), move |_| env::refine_from(env::Looks::<Probe>::KEY, Inherit::From(Terminal::Root), Named("widget"), move |_| look_here(&seen))));
    assert_eq!(trace, ["kit", "widget"], "From(Root): the kit's look, whatever brand is above");
    let headless: SharedRecipe<Probe> = Rc::new(Headless);
    let trace = trace_of(|_, seen| env::refine(env::Looks::<Probe>::KEY, Named("brand"), move |_| env::refine_from(env::Looks::<Probe>::KEY, Inherit::From(Terminal::Value(headless)), Named("own"), move |_| look_here(&seen))));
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
    let texts = probe(|_, seen| env::refine(env::Messages::<KitMessage>::KEY, Loud, move |_| env::refine(env::Messages::<KitMessage>::KEY, Partial, move |_| {
        *seen.borrow_mut() = Some((strings::text(&KitMessage::Ok), strings::text(&KitMessage::Close)));
        column().into()
    })));
    assert_eq!(texts, ("D'accord".to_string(), "CLOSE".to_string()), "its own message, and the inherited strings for the rest");
    let close = probe(|_, seen| env::refine(env::Messages::<KitMessage>::KEY, Loud, move |_| env::refine_from(env::Messages::<KitMessage>::KEY, Inherit::From(Terminal::Root), Partial, move |_| {
        *seen.borrow_mut() = Some(strings::text(&KitMessage::Close));
        column().into()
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
    let paths = probe(|_, seen| env::refine(env::Icons, Arrow("M1 1"), move |_| env::refine(env::Icons, Plus, move |_| {
        *seen.borrow_mut() = Some((IconKey::path(&IconName::ChevronDown), IconKey::path(&IconName::Plus)));
        column().into()
    })));
    assert_eq!(paths, ("M1 1", "M0 0"), "the inner set's icon, and the outer set's for the rest");
    let path = probe(|_, seen| env::refine(env::Icons, Arrow("M1 1"), move |_| env::refine_from(env::Icons, Inherit::From(Terminal::Root), Plus, move |_| {
        *seen.borrow_mut() = Some(IconKey::path(&IconName::ChevronDown));
        column().into()
    })));
    assert_eq!(path, kit, "From(Root): the kit's icons under it");
}
