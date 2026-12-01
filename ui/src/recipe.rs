//! Recipes: a component's look comes from outside it (`STYLING.md` §4.2,
//! inversion of control). A component asks for its [`Look`] given its
//! options; the nearest recipe provided for it answers, or the kit's.
//!
//! ```
//! use craft_ui::looks::{self, ButtonOptions};
//! use craft_ui::components::ButtonVariant;
//! use craft_ui::recipe::{Kit, Look, Recipe};
//! use craft_ui::prelude::*;
//!
//! /// A brand: primary buttons are pill-shaped; everything else is the kit's.
//! struct Brand;
//!
//! impl Recipe<looks::Button> for Brand {
//!     fn look(&self, options: &ButtonOptions, look: Look) -> Look {
//!         let look = Recipe::<looks::Button>::look(&Kit, options, look);
//!         match options.variant {
//!             ButtonVariant::Primary => look.rounded_full(),
//!             _ => look,
//!         }
//!     }
//! }
//! ```
//!
//! Install one for a subtree with `with_recipe::<looks::Button>(Brand, |cx| …)`,
//! or for everything under a scope with `cx.provide_recipe::<looks::Button>(Brand)`.
//! A recipe that matches `options.variant.as_exhaustive()` instead, with no
//! fallback arm, stops the build when the kit adds a variant: a complete
//! design system says so by matching that way.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::reactive::Scope;
use crate::style::{StyleRefinement, Styled};
use alloc::rc::Rc;

/// Something with a look: a component's marker in [`crate::looks`].
pub trait Styleable: 'static {
    /// What the look depends on: variant, size, flags.
    type Options;
}

/// A look for `C`, for every combination of its options.
pub trait Recipe<C: Styleable + ?Sized>: 'static {
    /// The look for `options`, built on `look` (empty, or what an outer
    /// recipe already decided).
    fn look(&self, options: &C::Options, look: Look) -> Look;
}

/// The kit's look: a recipe for every component.
#[derive(Clone, Copy, Debug, Default)]
pub struct Kit;

/// A look: the base style and the style of each state, which the
/// component applies where it applies its states.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub base: StyleRefinement,
    pub hover: StyleRefinement,
    pub active: StyleRefinement,
    pub focus: StyleRefinement,
    /// While selected (a toggled button, the chosen tab).
    pub selected: StyleRefinement,
    /// While disabled.
    pub disabled: StyleRefinement,
}

impl Styled for Look {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.base
    }
}

impl crate::style::SequenceStyle for Look {}
impl crate::style::GridStyle for Look {}
impl crate::style::ContainerStyle for Look {}

impl Look {
    pub fn hover(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.hover = f(self.hover);
        self
    }

    pub fn active(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.active = f(self.active);
        self
    }

    pub fn focus(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.focus = f(self.focus);
        self
    }

    pub fn selected(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.selected = f(self.selected);
        self
    }

    pub fn disabled(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.disabled = f(self.disabled);
        self
    }

    /// Only the pointer and focus states (hover, active, focus): for an
    /// element that takes them only while enabled.
    pub fn interactions(&self) -> Look {
        Look { hover: self.hover.clone(), active: self.active.clone(), focus: self.focus.clone(), ..Look::default() }
    }
}

/// A shared recipe for `C`: what a provider resolves to, and a
/// `Terminal::Value` for `with_recipe_as`.
pub type SharedRecipe<C> = Rc<dyn Recipe<C>>;

/// The recipe provider for `C` in a subtree (`crate::inherit::Node`).
struct Installed<C: Styleable>(crate::inherit::Node<SharedRecipe<C>>);

/// `own` built on `base`: the look `base` decides, then `own`'s changes.
struct Layered<C: Styleable> {
    base: SharedRecipe<C>,
    own: SharedRecipe<C>,
}

impl<C: Styleable> Recipe<C> for Layered<C> {
    fn look(&self, options: &C::Options, look: Look) -> Look {
        self.own.look(options, self.base.look(options, look))
    }
}

/// A recipe that changes nothing: with `Terminal::Value(Rc::new(Headless))`
/// a component has no look of its own.
#[derive(Clone, Copy, Debug, Default)]
pub struct Headless;

impl<C: Styleable> Recipe<C> for Headless {
    fn look(&self, _options: &C::Options, look: Look) -> Look { look }
}

impl<'a, 'p> Scope<'a, 'p> {
    /// Use `recipe` for `C` everywhere under this scope, built on the look it
    /// inherits (`Inherit::DEFAULT`: the nearest recipe above, else the kit's).
    pub fn provide_recipe<C: Styleable>(self, recipe: impl Recipe<C>)
    where
        Kit: Recipe<C>,
    {
        self.install_recipe::<C>(None, Rc::new(recipe), false);
    }

    /// As `provide_recipe`, with `inherit` saying what `recipe` is built on
    /// (`Inherit::From(Terminal::Root)`: the kit's look, whatever is above).
    pub fn provide_recipe_as<C: Styleable>(self, inherit: crate::inherit::Inherit<SharedRecipe<C>>, recipe: impl Recipe<C>)
    where
        Kit: Recipe<C>,
    {
        self.install_recipe::<C>(Some(inherit), Rc::new(recipe), false);
    }

    pub(crate) fn install_recipe<C: Styleable>(self, inherit: Option<crate::inherit::Inherit<SharedRecipe<C>>>, recipe: SharedRecipe<C>, scope: bool)
    where
        Kit: Recipe<C>,
    {
        let above = self.use_context::<Installed<C>>().map(|installed| installed.0.clone());
        let node = crate::inherit::Node::under(above.as_ref(), inherit, Rc::new(Kit) as SharedRecipe<C>, None, scope, |base| {
            Rc::new(Layered { base, own: recipe }) as SharedRecipe<C>
        });
        self.provide(Installed::<C>(node));
    }

    /// `C`'s look for `options`: the nearest provider's, else the kit's.
    pub fn look<C: Styleable>(self, options: &C::Options) -> Look
    where
        Kit: Recipe<C>,
    {
        match self.use_context::<Installed<C>>() {
            Some(installed) => installed.0.resolved.look(options, Look::default()),
            None => Kit.look(options, Look::default()),
        }
    }
}

/// `children` with `recipe` for `C`: a subtree with its own look, in a
/// scope of its own (`scoped` shares its parent's, so providing there
/// would reach the parent's other children too).
pub fn with_recipe<'a, C: Styleable>(recipe: impl Recipe<C>, children: impl for<'b> FnOnce(Scope<'b, 'a>) -> crate::view::View<'b> + 'a) -> crate::view::View<'a>
where
    Kit: Recipe<C>,
{
    crate::view::provide_with(move |cx| cx.provide_recipe::<C>(recipe), children)
}

/// As `with_recipe`, with `inherit` saying what `recipe` is built on.
pub fn with_recipe_as<'a, C: Styleable>(inherit: crate::inherit::Inherit<SharedRecipe<C>>, recipe: impl Recipe<C>, children: impl for<'b> FnOnce(Scope<'b, 'a>) -> crate::view::View<'b> + 'a) -> crate::view::View<'a>
where
    Kit: Recipe<C>,
{
    crate::view::provide_with(move |cx| cx.provide_recipe_as::<C>(inherit, recipe), children)
}

/// `C`'s look for `options` in the scope running now (for code without a
/// scope at hand, such as the element builder's focus ring).
pub(crate) fn ambient_look<C: Styleable>(options: &C::Options) -> Look
where
    Kit: Recipe<C>,
{
    match crate::reactive::ambient_context_value::<Installed<C>, _>(|installed| installed.0.resolved.clone()) {
        Some(recipe) => recipe.look(options, Look::default()),
        None => Kit.look(options, Look::default()),
    }
}
