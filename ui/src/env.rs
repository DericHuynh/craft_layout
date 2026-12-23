//! The environment (`ui/docs/design/REDESIGN.md` 3.5): typed values a window has and a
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
//! let app = Harness::rx(300.0, 200.0, |_| column()
//!     .child(text(|cx| Text::data(env::get(cx, Density).to_string())))
//!     .child(env::provide(Density, 3, |_| text(|cx| Text::data(env::get(cx, Density).to_string()))))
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
//! The kit's keys: [`Theme`], [`Locale`], [`Region`], [`Layout`], [`Disabled`], [`ControlSize`],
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
    fn track(&self, cx: &Ctx<'_>) { crate::rx::env::track(cx, crate::rx::env::Env::App); }
    /// This key's value in the subtree being built, when one was provided.
    #[doc(hidden)]
    fn subtree(&self, cx: &Ctx<'_>) -> Option<Self::Value> { provided::<Self>(cx) }
    /// `children`, built with `value`.
    #[doc(hidden)]
    fn provide_in<'b>(&self, value: Self::Value, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_with(Provided::<Self>::Value(value), children)
    }
    /// `children`, built with the value following `rule` ([`provide_rule`]).
    #[doc(hidden)]
    fn provide_rule_in<'b>(&self, rule: impl Fn(&Ctx<'b>) -> Self::Value + 'b, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b>
    where Self::Value: PartialEq {
        crate::rx::view(move |cx| {
            let cell = cx.derive(rule);
            // SAFETY: the cell is this scope's; everything that reads it is
            // built below in this scope's children, which go before it: what
            // they make in a part outside runs with that part's values
            // (`enter`), not this one.
            let cell: crate::rx::Derived<'static, Self::Value> = unsafe { crate::rx::erase(cell) };
            crate::rx::provide_with(Provided::<Self>::Cell(cell), children)
        })
    }
}


/// The nearest value of `key`: provided above, else the window's, else the
/// default. In a rule, the rule follows it.
pub fn get<K: EnvKey>(cx: &Ctx<'_>, key: K) -> K::Value {
    if let Some(v) = key.subtree(cx) { return v; }
    key.track(cx);
    key.window()
}

/// Sets the window's value of `key` (every window's, for the kit's
/// window-wide settings); rules reading it run again.
pub fn set<K: EnvKey>(key: K, value: K::Value) { key.set_window(value) }

/// The window's value of `key` (else its default), read outside a rule:
/// in a handler, or in work done [`outside`](crate::app::outside) the
/// window. What a provider above sets is not seen; a rule reads `key` with
/// [`get`], which follows it.
pub fn window<K: EnvKey>(key: K) -> K::Value { key.window() }

/// `children`, built with `value` as `key`'s value.
pub fn provide<'b, K: EnvKey, V: crate::rx::IntoView<'b>>(key: K, value: K::Value, children: impl FnOnce(&mut Ui<'b>) -> V + 'b) -> View<'b> {
    let children = move |cx: &mut Ui<'b>| children(cx).into_view();
    const { assert!(K::SUBTREE, "this key is window-wide: set it with `env::set`, it cannot be provided to a subtree") };
    key.provide_in(value, children)
}

/// `children`, built with `key`'s value following `rule`: readers below run
/// again when it changes (a preview pane's density from a slider).
pub fn provide_rule<'b, K: EnvKey, V: crate::rx::IntoView<'b>>(key: K, rule: impl Fn(&Ctx<'b>) -> K::Value + 'b, children: impl FnOnce(&mut Ui<'b>) -> V + 'b) -> View<'b>
where K::Value: PartialEq {
    let children = move |cx: &mut Ui<'b>| children(cx).into_view();
    const { assert!(K::SUBTREE, "this key is window-wide: set it with `env::set`, it cannot be provided to a subtree") };
    key.provide_rule_in(rule, children)
}

/// How an edit refines `K`'s value (`ui/docs/design/REDESIGN.md` 3.5, a key's merge):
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
/// let _ = Harness::rx(200.0, 100.0, |_| env::refine(env::Theme, ThemeEdit::new().radius(2.0), |_| column()));
/// ```
pub fn refine<'b, K: EnvKey, V: crate::rx::IntoView<'b>>(_key: K, edit: impl Refine<K>, children: impl FnOnce(&mut Ui<'b>) -> V + 'b) -> View<'b> {
    let children = move |cx: &mut Ui<'b>| children(cx).into_view();
    const { assert!(K::SUBTREE, "this key is window-wide: set it with `env::set`, it cannot be provided to a subtree") };
    edit.refine_in(None, children)
}

/// As [`refine`], with the edit over `base` rather than the value above:
/// the window's (`Inherit::From(Terminal::Root)`), a value, or the
/// nearest offering provider or design scope (`Inherit::Nearest`). The
/// subtree's providers below start from `base` too, unless they say
/// otherwise.
pub fn refine_from<'b, K: EnvKey, V: crate::rx::IntoView<'b>>(_key: K, base: Inherit<K::Value>, edit: impl Refine<K>, children: impl FnOnce(&mut Ui<'b>) -> V + 'b) -> View<'b> {
    let children = move |cx: &mut Ui<'b>| children(cx).into_view();
    const { assert!(K::SUBTREE, "this key is window-wide: set it with `env::set`, it cannot be provided to a subtree") };
    edit.refine_in(Some(base), children)
}

/// A provided value, found by its key's type.
enum Provided<K: EnvKey> {
    Value(K::Value),
    Cell(crate::rx::Derived<'static, K::Value>),
}

fn provided<K: EnvKey>(cx: &Ctx<'_>) -> Option<K::Value> {
    let p = crate::rx::context::<Provided<K>>()?;
    Some(match &*p {
        Provided::Value(v) => v.clone(),
        // SAFETY: see `provide_rule`.
        Provided::Cell(cell) => cx[cell.within()].clone(),
    })
}

/// Whether the controls in a subtree are disabled: a fieldset's, or a
/// form's while it saves. Every kit control built below a scope that
/// provides `true` (or a rule while it holds) is disabled, whatever its own
/// rule says. For subtrees: [`provide`] it, [`provide_rule`] it, or use a
/// [`Fieldset`](crate::rx::components::Fieldset).
pub struct Disabled;
impl EnvKey for Disabled {
    type Value = bool;
    fn default() -> bool { false }
}

/// Whether the controls in a subtree are read-only: a group of boxes
/// shown but not changed. Every kit choice control (checkbox, switch,
/// radio) built below a scope that provides `true` (or a rule while it
/// holds) reads as read-only and keeps its value, whatever its own rule
/// says. For subtrees: [`provide`] it, [`provide_rule`] it, or use a
/// [`Fieldset`](crate::rx::components::Fieldset)'s `read_only`.
pub struct ReadOnly;
impl EnvKey for ReadOnly {
    type Value = bool;
    fn default() -> bool { false }
}

/// How a subtree's fields show what is wrong with them, and whether it
/// holds their form back ([`ValidationBehavior`]): a [`Form`](crate::rx::components::Form)
/// provides it, a [`Fieldset`](crate::rx::components::Fieldset) or a
/// control may change it for itself. Outside a form, as `Aria`.
pub struct Validation;
impl EnvKey for Validation {
    type Value = ValidationBehavior;
    fn default() -> ValidationBehavior { ValidationBehavior::Aria }
}

/// How fields show what is wrong with them (React Aria's
/// `validationBehavior`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ValidationBehavior {
    /// As a native form: what is wrong shows once the form is submitted
    /// (then as values change), a value a field needs counts, and a field
    /// that is wrong holds the submit back and takes focus.
    #[default]
    Native,
    /// What the app says is wrong shows at once and is read out
    /// (`aria-invalid`); it does not hold a submit back.
    Aria,
}

/// Whether the choice controls in a subtree are read as wrong: a
/// fieldset's while its error shows. A control is invalid while it or a
/// scope around it says so.
pub struct Invalid;
impl EnvKey for Invalid {
    type Value = bool;
    fn default() -> bool { false }
}

/// The size of the kit's controls in a subtree: a toolbar of small
/// controls, or a large form. A control's own `with_size` wins over it;
/// where neither is set, a control keeps its kit look (buttons at
/// [`Size::Medium`](crate::components::Size::Medium)). A control reads it
/// when it is built: provide a value, not a rule.
///
/// ```
/// use craft_ui::prelude::*;
/// use craft_ui::components::Size;
/// let _ = Harness::rx(400.0, 100.0, |_| env::provide(env::ControlSize, Some(Size::Small), |_| row()));
/// ```
pub struct ControlSize;
impl EnvKey for ControlSize {
    type Value = Option<crate::components::Size>;
    fn default() -> Option<crate::components::Size> { None }
}

/// A control's size: its own, else its subtree's [`ControlSize`], else none
/// (the kit's look as it is).
pub(crate) fn control_size(cx: &Ctx<'_>, own: Option<crate::components::Size>) -> Option<crate::components::Size> {
    own.or_else(|| provided::<ControlSize>(cx).flatten())
}

/// How [`Disabled`] stands around the scope being built.
#[derive(Clone, Copy)]
pub(crate) enum DisabledHere {
    /// Disabled for good.
    Always,
    /// Disabled while the cell holds.
    While(crate::rx::Derived<'static, bool>),
}

impl DisabledHere {
    /// Whether it disables now (in a rule, followed).
    pub(crate) fn holds(self, cx: &Ctx<'_>) -> bool {
        match self { DisabledHere::Always => true, DisabledHere::While(cell) => cx[cell.within()] }
    }
}

/// How [`Disabled`] stands where controls are being built: none where no
/// scope disables, so controls outside one read nothing more.
pub(crate) fn disabled_here() -> Option<DisabledHere> { scope_here::<Disabled>() }

/// How [`ReadOnly`] stands where controls are being built.
pub(crate) fn read_only_here() -> Option<DisabledHere> { scope_here::<ReadOnly>() }

/// How [`Invalid`] stands where controls are being built.
pub(crate) fn invalid_here() -> Option<DisabledHere> { scope_here::<Invalid>() }

/// The validation behavior where controls are being built: the nearest
/// provided, else `Aria`.
pub(crate) fn validation_here() -> ValidationBehavior {
    match crate::rx::context::<Provided<Validation>>().as_deref() {
        Some(Provided::Value(v)) => *v,
        _ => ValidationBehavior::Aria,
    }
}

/// How a yes-or-no key a scope provides stands where controls are built.
fn scope_here<K: EnvKey<Value = bool>>() -> Option<DisabledHere> {
    let p = crate::rx::context::<Provided<K>>()?;
    match &*p {
        Provided::Value(true) => Some(DisabledHere::Always),
        Provided::Value(false) => None,
        Provided::Cell(cell) => Some(DisabledHere::While(*cell)),
    }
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
    fn track(&self, cx: &Ctx<'_>) { crate::rx::env::track(cx, crate::rx::env::Env::Theme); }
    fn subtree(&self, cx: &Ctx<'_>) -> Option<Self::Value> {
        crate::rx::subtree_theme().map(|t| { crate::rx::env::track(cx, crate::rx::env::Env::Theme); t.now() })
    }
    fn provide_in<'b>(&self, value: Self::Value, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_theme(None, None, move |_| value.clone(), children)
    }
    /// A theme that follows `rule` (a picker's choice): the subtree's theme
    /// is the rule's value now, and its readers run again when it changes.
    /// Subtree themes are read where elements mount, not through a cell
    /// (`subtree`), so the value is kept beside the scope and the theme's
    /// readers are woken as a window theme change wakes them.
    fn provide_rule_in<'b>(&self, rule: impl Fn(&Ctx<'b>) -> Self::Value + 'b, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::view(move |cx| {
            let cell = cx.derive(rule);
            let now = Rc::new(RefCell::new(cx[cell].clone()));
            let kept = now.clone();
            cx.effect(move |cx| cx[cell].clone(), move |cx, theme| {
                if *kept.borrow() != theme {
                    *kept.borrow_mut() = theme;
                    crate::rx::env::bump(cx, crate::rx::env::Env::Theme);
                    crate::graph::with(|graph| graph.subtree_theme_changed());
                }
            });
            crate::rx::provide_theme(None, None, move |_| now.borrow().clone(), children)
        })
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
    fn subtree(&self, _: &Ctx<'_>) -> Option<Self::Value> { crate::components::icon::installed_icons() }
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
    fn subtree(&self, _: &Ctx<'_>) -> Option<Self::Value> { crate::strings::installed_strings::<M>() }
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
    fn track(&self, cx: &Ctx<'_>) { crate::rx::env::track(cx, crate::rx::env::Env::Settings); }
    fn subtree(&self, _: &Ctx<'_>) -> Option<Self::Value> { None }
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
    fn subtree(&self, _: &Ctx<'_>) -> Option<Self::Value> { crate::recipe::installed::<C>() }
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
    fn track(&self, cx: &Ctx<'_>) { crate::rx::env::track(cx, crate::rx::env::Env::Region); }
    fn subtree(&self, cx: &Ctx<'_>) -> Option<Self::Value> { self.track(cx); Some(crate::intl::region()) }
    fn provide_in<'b>(&self, value: Self::Value, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::provide_with(crate::intl::rx_region(value), children)
    }
}

/// The host's language, used for formatting and the window's default direction.
/// A provided region or translation still applies within its own subtree.
pub fn set_system_language(language: crate::intl::Language) {
    use crate::style::Dir;
    let rtl = crate::strings::right_to_left(&language.tag()) || crate::strings::locale() == crate::strings::Locale::PseudoRtl;
    set(Region, language);
    let dir = if rtl { Dir::Rtl } else { Dir::Ltr };
    if let Some(mut layout) = crate::graph::with(|graph| graph.layout_defaults) && layout.dir != dir {
        layout.dir = dir;
        set(Layout, layout);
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
    fn track(&self, cx: &Ctx<'_>) { crate::rx::env::track(cx, crate::rx::env::Env::Settings); }
    fn subtree(&self, _: &Ctx<'_>) -> Option<Self::Value> { None }
    fn provide_in<'b>(&self, value: Self::Value, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        // `Dir::Auto` keeps the direction around the scope.
        let value = value.resolve_auto(crate::style::layout_defaults().dir);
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
    fn track(&self, cx: &Ctx<'_>) { crate::rx::env::track(cx, crate::rx::env::Env::Prefs); }
    fn subtree(&self, _: &Ctx<'_>) -> Option<bool> { None }
}

/// Whether the window is shown and focused: endless decorative loops
/// (a skeleton's pulse, a spinner; [`rx::loop_time`](crate::rx::loop_time))
/// hold still while it is not, so an idle background window draws no
/// frames. The host sets it (a web page from its visibility and focus).
/// Window-wide.
pub struct WindowActive;
impl EnvKey for WindowActive {
    const SUBTREE: bool = false;
    type Value = bool;
    fn default() -> bool { true }
    fn window(&self) -> bool { crate::rx::window_active() }
    fn set_window(&self, value: bool) { crate::rx::set_window_active(value) }
    fn track(&self, cx: &Ctx<'_>) { crate::rx::env::track(cx, crate::rx::env::Env::Settings); }
    fn subtree(&self, _: &Ctx<'_>) -> Option<bool> { None }
}

/// Whether the platform draws its own selection handles and edit menu
/// over text fields (a browser with EditContext on a phone): the fields
/// then draw none of their own for a finger's selection. The host sets it.
/// Window-wide.
pub struct SystemTextHandles;
impl EnvKey for SystemTextHandles {
    const SUBTREE: bool = false;
    type Value = bool;
    fn default() -> bool { false }
    fn window(&self) -> bool { crate::editing::system_handles() }
    fn set_window(&self, value: bool) { crate::editing::set_system_handles(value) }
    fn track(&self, cx: &Ctx<'_>) { crate::rx::env::track(cx, crate::rx::env::Env::Settings); }
    fn subtree(&self, _: &Ctx<'_>) -> Option<bool> { None }
}

/// Whether this host provides assistive touch drag through a long press.
pub struct AssistiveTouchDrag;
impl EnvKey for AssistiveTouchDrag {
    type Value = bool;
    fn default() -> bool { false }
}

/// Whether frames record their updates for the host to flash
/// ([`debug::set_flash_updates`](crate::debug::set_flash_updates)), read in
/// a rule: an app's own control for the flashes follows the host's switch
/// (a page's `flashUpdates(true)`), and setting this sets that switch.
/// Window-wide.
pub struct FlashUpdates;
impl EnvKey for FlashUpdates {
    const SUBTREE: bool = false;
    type Value = bool;
    fn default() -> bool { false }
    fn window(&self) -> bool { crate::graph::flash_updates() }
    fn set_window(&self, value: bool) { crate::graph::set_flash_updates(value) }
    fn track(&self, cx: &Ctx<'_>) { crate::rx::env::track(cx, crate::rx::env::Env::Settings); }
    fn subtree(&self, _: &Ctx<'_>) -> Option<bool> { None }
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
    fn track(&self, cx: &Ctx<'_>) { crate::rx::env::track(cx, crate::rx::env::Env::Prefs); }
    fn subtree(&self, _: &Ctx<'_>) -> Option<bool> { None }
}

/// A design system over a subtree, as one bundle of refinements
/// (`env::refine(env::Design, brand, ..)` with a
/// [`design::Design`](crate::design::Design)): its theme, layout rules,
/// looks, messages and icons, each over the value above; deeper scopes
/// still refine any one part. It has no value of its own to read.
pub struct Design;
impl EnvKey for Design {
    type Value = ();
    fn default() {}
}

impl Refine<Design> for crate::design::Design {
    /// A design's parts are over the values above: a base other than those
    /// is given per part (`env::refine_from(env::Theme, ..)`).
    fn refine_in<'b>(self, _base: Option<Inherit<()>>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        crate::rx::design_view(self, children)
    }
}

/// One language's translations of an app's message types, as one
/// refinement (`env::refine(env::Translation, German, app)`, with a bundle
/// [`language_pack!`](crate::language_pack) makes). It has no value of its own to
/// read; each message type's strings are [`Messages`].
pub struct Translation;
impl EnvKey for Translation {
    type Value = ();
    fn default() {}
}

/// The host's platform (window operations, the clipboard, opening URLs,
/// today's date): `env::set(env::Platform, Some(Rc::new(Desktop)))` at
/// start. `None`, the default, queues requests for a test to read
/// (`platform::opened_urls`). Window-wide.
pub struct Platform;
impl EnvKey for Platform {
    const SUBTREE: bool = false;
    type Value = Option<Rc<dyn crate::platform::Platform>>;
    fn default() -> Self::Value { None }
    fn window(&self) -> Self::Value { crate::platform::host() }
    fn set_window(&self, value: Self::Value) { crate::platform::set_host(value) }
    fn subtree(&self, _: &Ctx<'_>) -> Option<Self::Value> { None }
}

/// Whether the primary shortcut modifier (`mod-`) is Command rather than
/// Control, for a host that knows better than the build target (a web
/// page from the browser's OS); `None`, the default, leaves it to the
/// platform ([`Platform::primary_is_command`](crate::platform::Platform::primary_is_command)).
/// Window-wide.
pub struct PrimaryIsCommand;
impl EnvKey for PrimaryIsCommand {
    const SUBTREE: bool = false;
    type Value = Option<bool>;
    fn default() -> Option<bool> { None }
    fn window(&self) -> Option<bool> { crate::platform::primary_override() }
    fn set_window(&self, value: Option<bool>) { crate::platform::set_primary_override(value) }
    fn subtree(&self, _: &Ctx<'_>) -> Option<Option<bool>> { None }
}

/// Where fonts a stack names come from when none is loaded: the host's
/// platform fonts (`Some(text::system_font_source)` on desktops). When a
/// stack names a family no font has, the text system asks it once.
/// Window-wide.
pub struct FontSource;
impl EnvKey for FontSource {
    const SUBTREE: bool = false;
    type Value = Option<crate::text::FontSource>;
    fn default() -> Self::Value { None }
    fn window(&self) -> Self::Value { crate::text::font_source() }
    fn set_window(&self, value: Self::Value) { crate::text::set_font_source(value) }
    fn subtree(&self, _: &Ctx<'_>) -> Option<Self::Value> { None }
}

/// Where a font comes from for a character no loaded font has
/// (`Some(text::system_fallback_source)` on desktops): asked once per
/// character, its face shapes the character. Window-wide.
pub struct FallbackSource;
impl EnvKey for FallbackSource {
    const SUBTREE: bool = false;
    type Value = Option<crate::text::FallbackSource>;
    fn default() -> Self::Value { None }
    fn window(&self) -> Self::Value { crate::text::fallback_source() }
    fn set_window(&self, value: Self::Value) { crate::text::set_fallback_source(value) }
    fn subtree(&self, _: &Ctx<'_>) -> Option<Self::Value> { None }
}

/// Whether preference `K` is on (`Pref(Density::Compact)`): the kit's
/// (`condition::Pref`) or an app's own. Each value of an enum is its own
/// preference: choosing one sets it on and the others off
/// (`env::set(Pref(Density::Compact), true)`, `env::set(Pref(Density::Comfortable), false)`).
/// A subtree may have its own ([`provide`], [`provide_rule`]: a preview
/// pane in compact density): what is built there reads it, `.when`
/// conditions included.
pub struct Pref<K>(pub K);
impl<K: crate::name::Names<crate::name::kind::Pref>> EnvKey for Pref<K> {
    type Value = bool;
    fn default() -> bool { false }
    fn window(&self) -> bool { crate::condition::pref(self.0.clone()) }
    fn set_window(&self, value: bool) { crate::condition::set_pref(self.0.clone(), value) }
    fn track(&self, cx: &Ctx<'_>) { crate::rx::env::track(cx, crate::rx::env::Env::Prefs); }
    fn subtree(&self, cx: &Ctx<'_>) -> Option<bool> {
        let on = crate::condition::subtree_pref(&self.0)?;
        self.track(cx);
        Some(on)
    }
    fn provide_in<'b>(&self, value: bool, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        let key = self.0.clone();
        crate::rx::view(move |cx| {
            let slot = pref_slot(cx, &key);
            crate::condition::set_slot(&slot.1, value);
            crate::rx::provide_with(slot.0, children)
        })
    }
    fn provide_rule_in<'b>(&self, rule: impl Fn(&Ctx<'b>) -> bool + 'b, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
        let key = self.0.clone();
        crate::rx::view(move |cx| {
            let (overrides, on) = pref_slot(cx, &key);
            let value = cx.derive(rule);
            crate::condition::set_slot(&on, cx.untracked(value).clone());
            cx.effect(move |cx| cx[value], move |_, now| crate::condition::set_slot(&on, now));
            crate::rx::provide_with(overrides, children)
        })
    }
}

/// A slot of `key`'s for this scope's subtree, dropped with the scope: the
/// overrides to provide (those above and this one), and the slot.
fn pref_slot<K: crate::name::Names<crate::name::kind::Pref>>(cx: &mut Ui<'_>, key: &K) -> (crate::condition::PrefOverrides, Rc<core::cell::Cell<bool>>) {
    let (name, slot, on) = crate::condition::subtree_slot(key);
    cx.on_cleanup(move |_| crate::condition::drop_slot(slot));
    let mut overrides = crate::rx::context::<crate::condition::PrefOverrides>().map(|o| (*o).clone()).unwrap_or_default();
    overrides.0.push((name, slot));
    (overrides, on)
}
