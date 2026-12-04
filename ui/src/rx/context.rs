//! Values a subtree provides (`provide`, `context`, `with_strings`, ...):
//! captured when rules and handlers are built and restored when they run.

#[allow(unused_imports)]
use super::*;

// The id scope views mount in: what `.id(key)` puts `key` under.
crate::local::ui_local! {
    pub(super) static ID_SCOPE: core::cell::Cell<Option<crate::name::Id>> = core::cell::Cell::new(None);
}

/// Runs `f` with ids under `scope`.
pub(super) fn with_id_scope<R>(scope: Option<crate::name::Id>, f: impl FnOnce() -> R) -> R {
    let outer = ID_SCOPE.with(|s| s.replace(scope));
    let out = f();
    ID_SCOPE.with(|s| s.set(outer));
    out
}

// The owner a portal's parts are named under (`Element::part`).
crate::local::ui_local! {
    pub(super) static PART_OWNER: core::cell::Cell<Option<crate::name::Id>> = core::cell::Cell::new(None);
}

pub(super) fn with_part_owner<R>(owner: Option<crate::name::Id>, f: impl FnOnce() -> R) -> R {
    let outer = PART_OWNER.with(|o| o.replace(owner));
    let out = f();
    PART_OWNER.with(|o| o.set(outer));
    out
}

// Values provided to a subtree ([`provide`]), innermost last; rows mounted
// later get the list their region was built under.
pub(super) type Contexts = Rc<Vec<(core::any::TypeId, Rc<dyn core::any::Any>)>>;

crate::local::ui_local! {
    pub(super) static CONTEXTS: RefCell<Contexts> = RefCell::new(Rc::new(Vec::new()));
}

/// The context views are being built in, for a rule made now to run under
/// later (a rule's `theme()`, strings and recipes are its subtree's).
pub(super) fn captured() -> Contexts {
    CONTEXTS.with(|c| c.borrow().clone())
}

/// `f`, run under the context it was made in.
pub(super) fn rule<'f, T>(f: impl Fn(&Ctx) -> T + 'f) -> impl Fn(&Ctx) -> T + 'f {
    let contexts = captured();
    move |cx| if contexts.is_empty() { f(cx) } else { with_contexts(contexts.clone(), || f(cx)) }
}

pub(super) fn with_contexts<R>(contexts: Contexts, f: impl FnOnce() -> R) -> R {
    let outer = CONTEXTS.with(|c| c.replace(contexts));
    let out = f();
    CONTEXTS.with(|c| *c.borrow_mut() = outer);
    out
}

/// `view` with `value` provided to it: what it builds finds it with
/// [`context`] (the nearest one of its type), portals and rows mounted later
/// included. For values a subtree shares (a feature's store, a section's
/// settings); a component's own dependencies are better passed as
/// arguments.
pub fn provide<'b, T: 'static>(value: T, view: impl IntoView<'b>) -> View<'b> {
    View(Inner::Provided(core::any::TypeId::of::<T>(), Rc::new(value), Box::new(view.into_view())))
}

/// The nearest value of type `T` provided above what is being built
/// ([`provide`]); `None` if there is none. Read while building (in a
/// component, `view(|cx| ..)`).
pub fn context<T: 'static>() -> Option<Rc<T>> {
    CONTEXTS.with(|c| c.borrow().iter().rev().find(|(t, _)| *t == core::any::TypeId::of::<T>()).map(|(_, v)| v.clone()))
        .and_then(|v| v.downcast::<T>().ok())
}

/// `f` of the value of type `T` the context provides, if one does (what
/// strings, recipes, icons, the region and layout rules look up).
pub(crate) fn with_context<T: 'static, R>(f: impl FnOnce(&T) -> R) -> Option<R> {
    context::<T>().map(|value| f(&value))
}

/// `children`, built with `value` provided ([`provide`]): what they build
/// finds it while being built (strings, recipes, a region resolve then).
pub fn provide_with<'b, T: 'static>(value: T, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    provide(value, View(Inner::Component(Box::new(children))))
}

/// `children` with `strings` for messages of type `M`, over the strings
/// inherited (as the old `with_strings`).
pub fn with_strings<'b, M: crate::name::Message>(strings: impl crate::strings::Strings<M>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    let strings: crate::strings::SharedStrings<M> = Rc::new(strings);
    View(Inner::Component(Box::new(move |_| provide_with(crate::strings::rx_strings_node::<M>(None, strings, false), children))))
}

/// As [`with_strings`], with `inherit` saying what they are over.
pub fn with_strings_as<'b, M: crate::name::Message>(inherit: crate::inherit::Inherit<crate::strings::SharedStrings<M>>, strings: impl crate::strings::Strings<M>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    let strings: crate::strings::SharedStrings<M> = Rc::new(strings);
    View(Inner::Component(Box::new(move |_| provide_with(crate::strings::rx_strings_node::<M>(Some(inherit), strings, false), children))))
}

/// `children` with `region` as their formatting region (numbers, dates,
/// lists), whatever language their messages are in.
pub fn with_region<'b>(region: crate::intl::Language, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    provide_with(crate::intl::rx_region(region), children)
}

/// `children` drawing the kit's icons from `icons`, over those inherited.
pub fn with_icons<'b>(icons: impl crate::components::IconSet, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    let icons: crate::components::SharedIcons = Rc::new(icons);
    View(Inner::Component(Box::new(move |_| provide_with(crate::components::icon::rx_icons_node(None, icons, false), children))))
}

/// As [`with_icons`], with `inherit` saying what they are over.
pub fn with_icons_as<'b>(inherit: crate::inherit::Inherit<crate::components::SharedIcons>, icons: impl crate::components::IconSet, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    let icons: crate::components::SharedIcons = Rc::new(icons);
    View(Inner::Component(Box::new(move |_| provide_with(crate::components::icon::rx_icons_node(Some(inherit), icons, false), children))))
}

/// `children` under `design` (as the old `with_design`): its theme, layout
/// rules, recipes, strings and icons, as a scope `Lookup::Scope` finds.
pub fn with_design<'b>(design: crate::design::Design, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    View(Inner::Component(Box::new(move |_| {
        let mut list: Vec<_> = CONTEXTS.with(|c| c.borrow().as_ref().clone());
        // Each part over what is above, in order.
        for part in design.rx_parts() {
            let (ty, value) = with_contexts(Rc::new(list.clone()), || part());
            list.push((ty, value));
        }
        let contexts: Contexts = Rc::new(list);
        View(Inner::Contexts(contexts, Box::new(View(Inner::Component(Box::new(children))))))
    })))
}

/// `C`'s look here: the recipes installed above
/// (`components::with_recipe`), layered over the kit's. Read while
/// building.
pub fn look<C: crate::recipe::Styleable>(options: &C::Options) -> crate::recipe::Look where crate::recipe::Kit: crate::recipe::Recipe<C> {
    crate::recipe::ambient_look::<C>(options)
}

/// `view` in a layout scope with `defaults` (as the old `with_layout`).
pub fn with_layout<'b>(defaults: crate::style::LayoutDefaults, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    provide_with(crate::style::ScopedLayout(crate::style::new_scope(defaults)), children)
}

/// `view` with the theme it inherits changed by `edit` (as the old
/// `with_theme_edits`, within this subtree).
/// Its children are built inside it (`theme()` there is the edited one).
pub fn with_theme_edits<'b>(edit: impl Into<crate::theme::ThemeEdit>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    let edit = edit.into();
    View(Inner::Component(Box::new(move |_| {
        let (mode, offers) = (edit.inherit.clone(), edit.offers);
        let own: Rc<dyn Fn(Rc<crate::theme::Theme>) -> Rc<crate::theme::Theme>> = Rc::new(move |base| if edit.changes_tokens() { Rc::new(edit.apply(&base)) } else { base });
        provide_with(crate::theme::rx_theme(mode, offers, false, own), children)
    })))
}

/// The subtree theme where an element mounts: a maker, `None` for the
/// window's.
pub(crate) fn subtree_theme() -> Option<crate::theme::RxTheme> { context::<crate::theme::RxTheme>().map(|t| (*t).clone()) }

/// `view` with its own theme, whatever the window's is (a dark card on a
/// light page): `with_theme(Theme::dark, card)`.
pub fn with_theme<'b>(make: impl Fn() -> crate::theme::Theme + 'static, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    View(Inner::Component(Box::new(move |_| {
        let own: Rc<dyn Fn(Rc<crate::theme::Theme>) -> Rc<crate::theme::Theme>> = Rc::new(move |_| Rc::new(make()));
        provide_with(crate::theme::rx_theme(None, None, false, own), children)
    })))
}
