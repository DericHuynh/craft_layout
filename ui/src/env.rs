//! The environment (`REDESIGN.md` 3.5): typed values a window has and a
//! subtree may override, read in rules as cells are. One mechanism for the
//! kit's settings (the theme, the locale, the formatting region, layout
//! defaults, reduced motion, preferences) and an app's own:
//!
//! ```
//! use craft_ui::prelude::*;
//! use craft_ui::env::{self, EnvKey};
//! /// How dense the app's lists are.
//! struct Density;
//! impl EnvKey for Density { type Value = u8; fn default() -> u8 { 1 } }
//! # #[allow(deprecated)]
//! let app = Harness::rx(300.0, 200.0, |_| column()
//!     .child(text(|cx| Text::data(env::get(cx, Density).to_string())))
//!     .child(env::provide(Density, 3, |_| text(|cx| Text::data(env::get(cx, Density).to_string())).into()))
//!     .into());
//! assert_eq!(app.texts(), ["1", "3"]);
//! ```
//!
//! [`get`] reads the nearest value: one [`provide`]d above (a constant, or
//! a rule with [`provide_rule`]), else the window's ([`set`]), else the
//! key's default. A rule reading it runs again when the value it read
//! changes. `set` applies on the window's next settle pass, as every
//! change from outside the app does.
//!
//! The kit's keys: [`Theme`], [`Locale`], [`Region`], [`Layout`],
//! [`ReducedMotion`], [`Pref`], [`Icons`], [`Messages`] and [`Looks`]. Some keys'
//! values are refined rather than replaced: [`refine`] puts an edit over
//! the value above (a [`ThemeEdit`](crate::theme::ThemeEdit) over the
//! inherited theme, an icon set over the icons above, a translation over
//! the strings above), or, with [`refine_from`], over another base (an
//! [`Inherit`] mode).
//!
//! The locale and preferences are window-wide: their keys cannot be
//! provided to a subtree (`EnvKey::SUBTREE`), and providing one is a
//! compile error:
//!
//! ```compile_fail
//! use craft_ui::env;
//! let _ = env::provide(env::Locale, craft_ui::strings::Locale::Pseudo, |_| craft_ui::rx::div().into());
//! ```

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::rx::{Ctx, Ui, View};
use alloc::rc::Rc;
use crate::inherit::Inherit;
use core::any::{Any, TypeId};
use core::cell::RefCell;
use core::ptr::NonNull;

/// A value of the environment: its type, and what it is where nothing sets
/// or provides one.
pub trait EnvKey: Sized + 'static {
    /// The value.
    type Value: Clone + 'static;
    /// The value where nothing sets or provides one.
    fn default() -> Self::Value;
    /// Whether a subtree may have a value of its own ([`provide`]); the
    /// locale and preferences are window-wide.
    const SUBTREE: bool = true;
    /// The window's value. An app's key keeps it in the window; the kit's
    /// keys read their subsystem's.
    #[doc(hidden)]
    fn window(&self) -> Self::Value { window_value::<Self>().unwrap_or_else(Self::default) }
    /// Sets the window's value.
    #[doc(hidden)]
    fn set_window(&self, value: Self::Value) { set_window_value::<Self>(value) }
    /// Follows the window's value in a rule.
    #[doc(hidden)]
    fn track(&self, cx: &Ctx) { crate::rx::env::track(cx, crate::rx::env::Env::App); }
    /// This key's value in the subtree being built, when one was provided.
    #[doc(hidden)]
    fn subtree(&self, cx: &Ctx) -> Option<Self::Value> { provided::<Self>(cx) }
    /// `children`, built with `value`.
    #[doc(hidden)]
    fn provide_in<'b>(&self, value: Self::Value, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_with(Provided::<Self>::Value(value), children)
    }
}


/// The nearest value of `key`: provided above, else the window's, else the
/// default. In a rule, the rule follows it.
pub fn get<K: EnvKey>(cx: &Ctx, key: K) -> K::Value {
    if let Some(v) = key.subtree(cx) { return v; }
    key.track(cx);
    key.window()
}

/// Sets the window's value of `key` (every window's, for the kit's
/// window-wide settings); rules reading it run again.
pub fn set<K: EnvKey>(key: K, value: K::Value) { key.set_window(value) }

/// `children`, built with `value` as `key`'s value.
pub fn provide<'b, K: EnvKey>(key: K, value: K::Value, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    const { assert!(K::SUBTREE, "this key is window-wide: set it with `env::set`, it cannot be provided to a subtree") };
    key.provide_in(value, children)
}

/// `children`, built with `key`'s value following `rule`: readers below run
/// again when it changes (a preview pane's density from a slider).
pub fn provide_rule<'b, K: EnvKey>(_key: K, rule: impl Fn(&Ctx) -> K::Value + 'b, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b>
where K::Value: PartialEq {
    const { assert!(K::SUBTREE, "this key is window-wide: set it with `env::set`, it cannot be provided to a subtree") };
    crate::rx::view(move |cx| {
        let cell = cx.derive(rule);
        // SAFETY: the cell is this scope's; everything that reads it below
        // is built in this scope's children, which go before it.
        let cell: NonNull<craft_reactive::Derived<'static, K::Value>> = NonNull::from(cell);
        crate::rx::provide_with(Provided::<K>::Cell(cell), children).into()
    })
}

/// How an edit refines `K`'s value (`REDESIGN.md` 3.5, a key's merge):
/// what [`refine`] takes. A theme edit refines [`Theme`], an icon set
/// [`Icons`], a translation [`Messages`].
pub trait Refine<K: EnvKey>: 'static {
    /// `children`, built with the value refined over `base` (`None`: the
    /// value above, by the mode above).
    #[doc(hidden)]
    fn refine_in<'b>(self, base: Option<Inherit<K::Value>>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b>;
}

/// `children`, built with `key`'s value refined by `edit`: the value above
/// with the edit over it (a radius changed, one icon redrawn, a few
/// messages translated).
///
/// ```
/// use craft_ui::prelude::*;
/// use craft_ui::theme::ThemeEdit;
/// let _ = Harness::rx(200.0, 100.0, |_| env::refine(env::Theme, ThemeEdit::new().radius(2.0), |_| column().into()));
/// ```
pub fn refine<'b, K: EnvKey>(_key: K, edit: impl Refine<K>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    const { assert!(K::SUBTREE, "this key is window-wide: set it with `env::set`, it cannot be provided to a subtree") };
    edit.refine_in(None, children)
}

/// As [`refine`], with the edit over `base` rather than the value above:
/// the window's (`Inherit::From(Terminal::Root)`), a value, or the
/// nearest offering provider or design scope (`Inherit::Nearest`). The
/// subtree's providers below start from `base` too, unless they say
/// otherwise.
pub fn refine_from<'b, K: EnvKey>(_key: K, base: Inherit<K::Value>, edit: impl Refine<K>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    const { assert!(K::SUBTREE, "this key is window-wide: set it with `env::set`, it cannot be provided to a subtree") };
    edit.refine_in(Some(base), children)
}

/// A provided value, found by its key's type.
enum Provided<K: EnvKey> {
    Value(K::Value),
    Cell(NonNull<craft_reactive::Derived<'static, K::Value>>),
}

fn provided<K: EnvKey>(cx: &Ctx) -> Option<K::Value> {
    let p = crate::rx::context::<Provided<K>>()?;
    Some(match &*p {
        Provided::Value(v) => v.clone(),
        // SAFETY: see `provide_rule`.
        Provided::Cell(cell) => cx[unsafe { cell.as_ref() }].clone(),
    })
}

crate::local::window_local! {
    /// The window's values of app keys, by type.
    static VALUES: RefCell<Vec<(TypeId, Rc<dyn Any>)>> = RefCell::new(Vec::new());
}

/// The window's value of `K`, when one was set.
pub(crate) fn window_value<K: EnvKey>() -> Option<K::Value> {
    VALUES.with(|v| v.borrow().iter().find(|(t, _)| *t == TypeId::of::<K>()).and_then(|(_, v)| v.downcast_ref::<K::Value>().cloned()))
}

fn set_window_value<K: EnvKey>(value: K::Value) {
    VALUES.with(|v| {
        let mut v = v.borrow_mut();
        let value: Rc<dyn Any> = Rc::new(value);
        match v.iter_mut().find(|(t, _)| *t == TypeId::of::<K>()) { Some(slot) => slot.1 = value, None => v.push((TypeId::of::<K>(), value)) }
    });
    crate::rx::env::changed(crate::rx::env::Env::App);
}

/// The window's theme; a subtree's with [`provide`], or the theme above
/// edited with [`refine`] and a [`ThemeEdit`](crate::theme::ThemeEdit).
pub struct Theme;
impl EnvKey for Theme {
    type Value = Rc<crate::theme::Theme>;
    fn default() -> Self::Value { Rc::new(crate::theme::Theme::light()) }
    fn window(&self) -> Self::Value { crate::theme::theme() }
    fn set_window(&self, value: Self::Value) { crate::theme::set_theme((*value).clone()) }
    fn track(&self, cx: &Ctx) { crate::rx::env::track(cx, crate::rx::env::Env::Theme); }
    fn subtree(&self, cx: &Ctx) -> Option<Self::Value> {
        crate::rx::subtree_theme().map(|t| { crate::rx::env::track(cx, crate::rx::env::Env::Theme); t.now() })
    }
    fn provide_in<'b>(&self, value: Self::Value, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_theme(None, None, move |_| value.clone(), children)
    }
}

impl Refine<Theme> for crate::theme::ThemeEdit {
    fn refine_in<'b>(self, base: Option<Inherit<Rc<crate::theme::Theme>>>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        let offers = self.offers;
        crate::rx::provide_theme(base, offers, move |above| if self.changes_tokens() { Rc::new(self.apply(&above)) } else { above }, children)
    }
}

/// The icon set the kit's icons are drawn from; refined with [`refine`]
/// and any [`IconSet`](crate::components::IconSet): its paths over those
/// above.
pub struct Icons;
impl EnvKey for Icons {
    type Value = crate::components::SharedIcons;
    fn default() -> Self::Value { Rc::new(crate::components::KitIcons) }
    fn subtree(&self, _: &Ctx) -> Option<Self::Value> { crate::components::icon::installed_icons() }
    fn provide_in<'b>(&self, value: Self::Value, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_icons(Some(Inherit::From(crate::inherit::Terminal::Root)), value, children)
    }
}

impl<S: crate::components::IconSet> Refine<Icons> for S {
    fn refine_in<'b>(self, base: Option<Inherit<crate::components::SharedIcons>>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_icons(base, Rc::new(self), children)
    }
}

/// The strings messages of type `M` are shown in (`env::Messages::<M>::KEY`,
/// or [`messages`]); refined with [`refine`] and a translation (any
/// [`Strings<M>`](crate::strings::Strings)): its words over those above.
pub struct Messages<M>(core::marker::PhantomData<fn() -> M>);

impl<M> Messages<M> {
    /// The key.
    pub const KEY: Self = Messages(core::marker::PhantomData);
}

/// [`Messages`]'s key for `M`, inferred from the translation it refines
/// with: `env::refine(env::messages(), French, ..)`.
pub const fn messages<M>() -> Messages<M> { Messages::KEY }

impl<M: crate::name::Message> EnvKey for Messages<M> {
    type Value = crate::strings::SharedStrings<M>;
    fn default() -> Self::Value { Rc::new(crate::strings::English) }
    fn subtree(&self, _: &Ctx) -> Option<Self::Value> { crate::strings::installed_strings::<M>() }
    fn provide_in<'b>(&self, value: Self::Value, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_strings(Some(Inherit::From(crate::inherit::Terminal::Root)), value, children)
    }
}

impl<M: crate::name::Message, S: crate::strings::Strings<M>> Refine<Messages<M>> for S {
    fn refine_in<'b>(self, base: Option<Inherit<crate::strings::SharedStrings<M>>>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_strings::<M>(base, Rc::new(self), children)
    }
}

/// The locale messages are shown in. Window-wide.
pub struct Locale;
impl EnvKey for Locale {
    const SUBTREE: bool = false;
    type Value = crate::strings::Locale;
    fn default() -> Self::Value { crate::strings::Locale::Translated }
    fn window(&self) -> Self::Value { crate::strings::locale() }
    fn set_window(&self, value: Self::Value) { crate::strings::set_locale(value) }
    fn track(&self, cx: &Ctx) { crate::rx::env::track(cx, crate::rx::env::Env::Settings); }
    fn subtree(&self, _: &Ctx) -> Option<Self::Value> { None }
}

/// How components of kind `C` look (`env::Looks::<looks::Button>::KEY`,
/// or [`looks`]): the kit's recipe, refined with [`refine`] and any
/// [`Recipe<C>`](crate::recipe::Recipe), its look over the one above. An
/// app's own component has a look the same way: a marker type that is
/// [`Styleable`](crate::recipe::Styleable) and the kit's recipe for it.
pub struct Looks<C>(core::marker::PhantomData<fn() -> C>);

impl<C> Looks<C> {
    /// The key.
    pub const KEY: Self = Looks(core::marker::PhantomData);
}

/// [`Looks`]'s key for `C`, inferred from the recipe it refines with:
/// `env::refine(env::looks(), Brand, ..)`.
pub const fn looks<C>() -> Looks<C> { Looks::KEY }

impl<C: crate::recipe::Styleable> EnvKey for Looks<C> where crate::recipe::Kit: crate::recipe::Recipe<C> {
    type Value = crate::recipe::SharedRecipe<C>;
    fn default() -> Self::Value { Rc::new(crate::recipe::Kit) }
    fn subtree(&self, _: &Ctx) -> Option<Self::Value> { crate::recipe::installed::<C>() }
    fn provide_in<'b>(&self, value: Self::Value, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_recipe(Some(Inherit::From(crate::inherit::Terminal::Root)), value, children)
    }
}

impl<C: crate::recipe::Styleable, R: crate::recipe::Recipe<C>> Refine<Looks<C>> for R where crate::recipe::Kit: crate::recipe::Recipe<C> {
    fn refine_in<'b>(self, base: Option<Inherit<crate::recipe::SharedRecipe<C>>>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_recipe::<C>(base, Rc::new(self), children)
    }
}

/// The formatting region (numbers, dates, lists); a subtree's with
/// [`provide`].
pub struct Region;
impl EnvKey for Region {
    type Value = crate::intl::Language;
    fn default() -> Self::Value { crate::intl::region() }
    fn window(&self) -> Self::Value { crate::intl::region() }
    fn set_window(&self, value: Self::Value) { crate::intl::set_region(value) }
    fn track(&self, cx: &Ctx) { crate::rx::env::track(cx, crate::rx::env::Env::Region); }
    fn subtree(&self, cx: &Ctx) -> Option<Self::Value> { self.track(cx); Some(crate::intl::region()) }
    fn provide_in<'b>(&self, value: Self::Value, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_with(crate::intl::rx_region(value), children)
    }
}

/// The layout defaults (how items shrink, stretch and keep their content);
/// a subtree's with [`provide`].
pub struct Layout;
impl EnvKey for Layout {
    type Value = crate::style::LayoutDefaults;
    fn default() -> Self::Value { crate::style::LayoutDefaults::CRAFT }
    fn window(&self) -> Self::Value { crate::style::layout_defaults() }
    fn set_window(&self, value: Self::Value) { crate::style::set_layout_defaults(value) }
    fn track(&self, cx: &Ctx) { crate::rx::env::track(cx, crate::rx::env::Env::Settings); }
    fn subtree(&self, _: &Ctx) -> Option<Self::Value> { None }
    fn provide_in<'b>(&self, value: Self::Value, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_with(crate::style::ScopedLayout(crate::style::new_scope(value)), children)
    }
}

/// Whether the user asked for reduced motion. Window-wide.
pub struct ReducedMotion;
impl EnvKey for ReducedMotion {
    const SUBTREE: bool = false;
    type Value = bool;
    fn default() -> bool { false }
    fn window(&self) -> bool { crate::motion::reduced_motion() }
    fn set_window(&self, value: bool) { crate::motion::set_reduced_motion(value) }
    fn track(&self, cx: &Ctx) { crate::rx::env::track(cx, crate::rx::env::Env::Prefs); }
    fn subtree(&self, _: &Ctx) -> Option<bool> { None }
}

/// Whether the window is maximized: the host says, and a title bar shows
/// restore instead of maximize. Window-wide.
pub struct Maximized;
crate::local::window_local! {
    static MAXIMIZED: core::cell::Cell<bool> = core::cell::Cell::new(false);
}
impl EnvKey for Maximized {
    const SUBTREE: bool = false;
    type Value = bool;
    fn default() -> bool { false }
    fn window(&self) -> bool { MAXIMIZED.with(|m| m.get()) }
    fn set_window(&self, value: bool) {
        if MAXIMIZED.with(|m| m.replace(value)) != value { crate::rx::env::changed(crate::rx::env::Env::Prefs); }
    }
    fn track(&self, cx: &Ctx) { crate::rx::env::track(cx, crate::rx::env::Env::Prefs); }
    fn subtree(&self, _: &Ctx) -> Option<bool> { None }
}

/// Whether preference `K` is on (`Pref(Density::Compact)`): the kit's
/// (`condition::Pref`) or an app's own. Window-wide. Each value of an
/// enum is its own preference: choosing one sets it on and the others off
/// (`env::set(Pref(Density::Compact), true)`, `env::set(Pref(Density::Comfortable), false)`).
pub struct Pref<K>(pub K);
impl<K: crate::name::Names<crate::name::kind::Pref>> EnvKey for Pref<K> {
    const SUBTREE: bool = false;
    type Value = bool;
    fn default() -> bool { false }
    fn window(&self) -> bool { crate::condition::pref(self.0.clone()) }
    fn set_window(&self, value: bool) { crate::condition::set_pref(self.0.clone(), value) }
    fn track(&self, cx: &Ctx) { crate::rx::env::track(cx, crate::rx::env::Env::Prefs); }
    fn subtree(&self, _: &Ctx) -> Option<bool> { None }
}
