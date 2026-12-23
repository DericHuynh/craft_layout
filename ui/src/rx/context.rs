//! Values a subtree provides (`provide`, `context`, `env::Messages`, ...):
//! captured when rules and handlers are built and restored when they run.

#[allow(unused_imports)]
use super::*;

/// Runs `f` with `cell` holding `value`, then puts back what it held: also
/// when `f` unwinds, as a rule does that waits for an answer.
pub(crate) fn with_set<T: Copy + 'static, R>(cell: &'static crate::local::Store<core::cell::Cell<T>>, value: T, f: impl FnOnce() -> R) -> R {
    struct Back<T: Copy + 'static>(&'static crate::local::Store<core::cell::Cell<T>>, T);
    impl<T: Copy> Drop for Back<T> {
        fn drop(&mut self) { self.0.with(|c| c.set(self.1)); }
    }
    let _back = Back(cell, cell.with(|c| c.replace(value)));
    f()
}

// The id scope views mount in: what `.id(key)` puts `key` under.
crate::local::ui_local! {
    pub(super) static ID_SCOPE: core::cell::Cell<Option<crate::name::Id>> = core::cell::Cell::new(None);
}

/// Runs `f` with ids under `scope`.
pub(super) fn with_id_scope<R>(scope: Option<crate::name::Id>, f: impl FnOnce() -> R) -> R {
    with_set(&ID_SCOPE, scope, f)
}

// The owner a portal's parts are named under (`Element::part`).
crate::local::ui_local! {
    pub(super) static PART_OWNER: core::cell::Cell<Option<crate::name::Id>> = core::cell::Cell::new(None);
}

pub(super) fn with_part_owner<R>(owner: Option<crate::name::Id>, f: impl FnOnce() -> R) -> R {
    with_set(&PART_OWNER, owner, f)
}

// Values provided to a subtree ([`provide`]), innermost last; rows mounted
// later get the list their region was built under.
pub(super) type Contexts = Rc<Provided>;
type Value = (core::any::TypeId, Rc<dyn core::any::Any>);
pub(crate) struct Provided {
    values: Vec<Value>,
    /// The owner given under them in each scope that asked (`Ui::this`), by
    /// the scope's place.
    pub(super) owners: RefCell<BTreeMap<Option<u32>, Owner<'static>>>,
}

impl Provided {
    fn new(values: Vec<Value>) -> Contexts { Rc::new(Provided { values, owners: RefCell::default() }) }
    /// These with `value` over them.
    pub(super) fn with(&self, value: Value) -> Contexts {
        let mut values = Vec::with_capacity(self.values.len() + 1);
        values.extend_from_slice(&self.values);
        values.push(value);
        Self::new(values)
    }
    pub(super) fn is_empty(&self) -> bool { self.values.is_empty() }
}

crate::local::ui_local! {
    pub(super) static CONTEXTS: RefCell<Contexts> = RefCell::new(NONE.with(|none| none.clone()));
    static NONE: Contexts = Provided::new(Vec::new());
}

// The style a view was given (`impl Styled for View`), on its way to the
// elements the view puts in its parent: the first element mounted under
// it takes it, and its children mount without it.
crate::local::ui_local! {
    pub(super) static VIEW_STYLE: RefCell<Option<Rc<StyleRefinement>>> = const { RefCell::new(None) };
}

/// The style the view being mounted was given, if any.
pub(super) fn view_style() -> Option<Rc<StyleRefinement>> { VIEW_STYLE.with(|s| s.borrow().clone()) }

/// What a region's rows mount under, kept where the region mounts: rows
/// mount later, from its effect, under the id scope, the part owner and
/// the provided values there, and with the style the region was given.
#[derive(Clone)]
pub(super) struct Here { ids: Option<crate::name::Id>, owner: Option<crate::name::Id>, contexts: Contexts, style: Option<Rc<StyleRefinement>> }

impl Here {
    pub(super) fn capture() -> Self {
        Here { ids: ID_SCOPE.with(|s| s.get()), owner: PART_OWNER.with(|o| o.get()), contexts: captured(), style: view_style() }
    }
    /// `f`, under the id scope, part owner and provided values here.
    pub(super) fn within<R>(&self, f: impl FnOnce() -> R) -> R {
        with_contexts(self.contexts.clone(), || with_part_owner(self.owner, || with_id_scope(self.ids, f)))
    }
    /// A row's `view`, with the style the region was given.
    pub(super) fn styled<'c>(&self, view: View<'c>) -> View<'c> {
        match &self.style { Some(style) => View(super::element::Inner::Styled(Box::new((**style).clone()), Box::new(view))), None => view }
    }
}

/// The context views are being built in, for a rule made now to run under
/// later (a rule's `theme()`, strings and recipes are its subtree's).
pub(super) fn captured() -> Contexts {
    CONTEXTS.with(|c| c.borrow().clone())
}

/// `f`, with no values provided.
pub(super) fn with_none<R>(f: impl FnOnce() -> R) -> R {
    with_captured(&NONE.with(|none| none.clone()), f)
}

/// A lazy rule may first be read under a different provider. Even an
/// empty captured context must shadow the caller's context in that case.
#[inline]
pub(super) fn with_captured<R>(contexts: &Contexts, f: impl FnOnce() -> R) -> R {
    if CONTEXTS.with(|current| Rc::ptr_eq(&current.borrow(), contexts)) {
        f()
    } else {
        with_contexts(contexts.clone(), f)
    }
}

/// The context a rule, a handler, a task or any other closure was made in,
/// that it runs under. The engine takes one as each is made in a [`Ctx`]
/// and runs it within (`Brand`), whichever method made it.
pub struct Made { localized: bool, contexts: Contexts }

impl craft_planes::Around for Made {
    fn here() -> Made { Made { localized: crate::strings::has_locale_scope(), contexts: captured() } }
    fn outside<R>(f: impl FnOnce() -> R) -> R { with_none(f) }
    #[inline]
    fn run<R>(&self, f: impl FnOnce() -> R) -> R { with_captured(&self.contexts, f) }
    #[inline]
    fn rule<'r, 's, 'p, M: craft_planes::Mode, R>(&self, cx: &Cx<M, Fresh<'r, 's, 'p, Made>>, f: impl FnOnce() -> R) -> R {
        let _rule = RuleRunning::enter();
        // SAFETY: a root of this brand is `__fresh_root`'s: a `Ctx`, its
        // lifetimes apart.
        let cx = unsafe { &*(cx as *const Cx<M, Fresh<'r, 's, 'p, Made>> as *const Ctx<'s>) };
        with_captured(&self.contexts, || if self.localized { crate::strings::track_locale_reads(cx, f) } else { f() })
    }
}

/// `f`, run under the context it was made in: a rule the view layer keeps
/// itself, not the engine.
pub(super) fn rule<'f, 'b: 'f, T>(f: impl Fn(&Ctx<'b>) -> T + 'f) -> impl Fn(&Ctx<'b>) -> T + 'f {
    let made: Made = craft_planes::Around::here();
    move |cx| craft_planes::Around::rule(&made, cx, || f(cx))
}

crate::local::ui_local! {
    /// How many rules are running, nested (debug builds): the window must
    /// not be read inside one (`in_rule`).
    static RULES: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
}

/// A rule running, while alive (debug builds; nothing otherwise).
pub(crate) struct RuleRunning;

impl RuleRunning {
    #[inline(always)]
    pub(crate) fn enter() -> Self {
        #[cfg(debug_assertions)]
        RULES.with(|r| r.set(r.get() + 1));
        RuleRunning
    }
}

impl Drop for RuleRunning {
    #[inline(always)]
    fn drop(&mut self) {
        #[cfg(debug_assertions)]
        RULES.with(|r| r.set(r.get() - 1));
    }
}

/// `f`, the layout family's rule reading the window: the stratum that owns
/// the tree reads it, under the tree's revision (`rx::layout`); no other
/// rule may.
pub(crate) fn layout_stratum<R>(f: impl FnOnce() -> R) -> R {
    with_set(&RULES, 0, f)
}

/// Whether a rule is running (debug builds): a rule reads cells, never the
/// window, which shows what the projection delivered and is read back as
/// cells the frame writes (bounds, caret places): `reactive/FAMILIES.md`
/// §3.9.
pub(crate) fn in_rule() -> bool { RULES.with(|r| r.get()) != 0 }

#[inline(always)]
pub(super) fn with_contexts<R>(contexts: Contexts, f: impl FnOnce() -> R) -> R {
    let _outer = Outer(enter_contexts(contexts));
    f()
}

/// The contexts `with_contexts` replaced: back as it ends, or unwinds.
struct Outer(Contexts);

impl Drop for Outer {
    fn drop(&mut self) { CONTEXTS.with(|c| core::mem::swap(&mut *c.borrow_mut(), &mut self.0)); }
}

/// `with_contexts`' entry, shared by every caller: the contexts it
/// replaced.
fn enter_contexts(contexts: Contexts) -> Contexts { CONTEXTS.with(|c| c.replace(contexts)) }

/// `view` with `value` provided to it: what it builds finds it with
/// [`context`] (the nearest one of its type), portals and rows mounted later
/// included. For values a subtree shares (a feature's store, a section's
/// settings); a component's own dependencies are better passed as
/// arguments.
pub(crate) fn provide<'b, T: 'static>(value: T, view: impl IntoView<'b>) -> View<'b> {
    View(Inner::Provided(core::any::TypeId::of::<T>(), Rc::new(value), Box::new(view.into_view())))
}

/// The nearest value of type `T` provided above what is being built
/// ([`provide`]); `None` if there is none. Read while building (in a
/// component, `view(|cx| ..)`).
pub(crate) fn context<T: 'static>() -> Option<Rc<T>> {
    CONTEXTS.with(|c| c.borrow().values.iter().rev().find(|(t, _)| *t == core::any::TypeId::of::<T>()).map(|(_, v)| v.clone()))
        .and_then(|v| v.downcast::<T>().ok())
}

/// `f` of the value of type `T` the context provides, if one does (what
/// strings, recipes, icons, the region and layout rules look up).
pub(crate) fn with_context<T: 'static, R>(f: impl FnOnce(&T) -> R) -> Option<R> {
    context::<T>().map(|value| f(&value))
}

/// `children`, built with `value` provided ([`provide`]): what they build
/// finds it while being built (strings, recipes, a region resolve then).
pub(crate) fn provide_with<'b, T: 'static>(value: T, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    provide(value, View(Inner::Component(Box::new(children))))
}

/// `children` with `strings` for messages of type `M` over the strings
/// above, or over `base` ([`env::Messages`](crate::env::Messages)).
pub(crate) fn provide_strings<'b, M: crate::name::Message>(base: Option<crate::inherit::Inherit<crate::strings::SharedStrings<M>>>, strings: crate::strings::SharedStrings<M>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    // A translation puts the subtree in its language, so a message type
    // with no strings in it is noticed (`strings::untranslated`).
    // Its direction also belongs to the subtree when the window's language changes.
    let language = strings.language();
    View(Inner::Component(Box::new(move |_| provide_with(crate::strings::rx_strings_node::<M>(base, strings, false), move |_| match language {
        Some(language) => {
            let mut rules = crate::style::layout_defaults();
            let rtl = crate::strings::right_to_left(language) || crate::strings::locale() == crate::strings::Locale::PseudoRtl;
            rules.dir = if rtl { crate::style::Dir::Rtl } else { crate::style::Dir::Ltr };
            rules.dir_auto = false;
            provide_with(crate::strings::Language(language), move |_| provide_with(crate::style::ScopedLayout(crate::style::new_scope(rules)), children))
        }
        None => View(Inner::Component(Box::new(children))),
    }))))
}

/// `children` with `recipe` styling every `C` built in them over the
/// recipe above, or over `base` ([`env::Looks`](crate::env::Looks)).
pub(crate) fn provide_recipe<'b, C: crate::recipe::Styleable>(base: Option<crate::inherit::Inherit<crate::recipe::SharedRecipe<C>>>, recipe: crate::recipe::SharedRecipe<C>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b>
where crate::recipe::Kit: crate::recipe::Recipe<C> {
    View(Inner::Component(Box::new(move |_| provide_with(crate::recipe::rx_recipe_node::<C>(base, recipe, false), children))))
}

/// `children` drawing the kit's icons from `icons` over those above, or
/// over `base` ([`env::Icons`](crate::env::Icons)).
pub(crate) fn provide_icons<'b>(base: Option<crate::inherit::Inherit<crate::components::SharedIcons>>, icons: crate::components::SharedIcons, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    View(Inner::Component(Box::new(move |_| provide_with(crate::components::icon::rx_icons_node(base, icons, false), children))))
}

/// `children` under `design` (`env::refine(env::Design, ..)`): its theme,
/// layout rules, recipes, strings and icons, as a scope `Lookup::Scope`
/// finds.
pub(crate) fn design_view<'b>(design: crate::design::Design, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    View(Inner::Component(Box::new(move |_| {
        let mut contexts = captured();
        // Each part over what is above, in order.
        for part in design.rx_parts() { contexts = contexts.with(with_captured(&contexts, || part())); }
        View(Inner::Contexts(contexts, Box::new(View(Inner::Component(Box::new(children))))))
    })))
}

/// `C`'s look here: the recipes installed above
/// (`env::Looks`), layered over the kit's. Read while
/// building.
pub fn look<C: crate::recipe::Styleable>(options: &C::Options) -> crate::recipe::Look where crate::recipe::Kit: crate::recipe::Recipe<C> {
    crate::recipe::ambient_look::<C>(options)
}

/// `children` with a theme of their own: `own` over the theme above, or
/// over `base` ([`env::Theme`](crate::env::Theme)); it offers itself to
/// the lookups below unless `offers` is `Some(false)`.
pub(crate) fn provide_theme<'b>(base: Option<crate::inherit::Inherit<Rc<crate::theme::Theme>>>, offers: Option<bool>, own: impl Fn(Rc<crate::theme::Theme>) -> Rc<crate::theme::Theme> + 'static, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    View(Inner::Component(Box::new(move |_| provide_with(crate::theme::rx_theme(base, offers, false, Rc::new(own)), children))))
}

/// The subtree theme where an element mounts: a maker, `None` for the
/// window's.
pub(crate) fn subtree_theme() -> Option<crate::theme::RxTheme> { context::<crate::theme::RxTheme>().map(|t| (*t).clone()) }

