//! Recipes: a component's look comes from outside it (`docs/history/STYLING.md` §4.2,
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
//! Install one for a subtree with `env::refine(env::Looks::<looks::Button>::KEY, Brand, |cx| …)`,
//! or for the window with `env::set(env::Looks::<looks::Button>::KEY, Rc::new(Brand))`.
//! A recipe that matches `options.variant.as_exhaustive()` instead, with no
//! fallback arm, stops the build when the kit adds a variant: a complete
//! design system says so by matching that way.

#[allow(unused_imports)]
use crate::alloc_prelude::*;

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

/// A closure is a recipe: the look for `options`, built on `look`. One
/// part changed, the rest as the recipe above has them:
///
/// ```
/// use craft_ui::prelude::*;
/// use craft_ui::looks::{self, SliderPart};
/// use craft_ui::recipe::Look;
/// let _ = Harness::rx(300.0, 100.0, |cx| {
///     let level = cx.input(0.5f32);
///     env::refine(env::Looks::<looks::Slider>::KEY, |part: &SliderPart, look: Look| match part {
///         SliderPart::Thumb => look.rounded_none(),
///         _ => look,
///     }, move |_| craft_ui::rx::components::Slider::new(level))
/// });
/// ```
impl<C: Styleable + ?Sized, F: Fn(&C::Options, Look) -> Look + 'static> Recipe<C> for F {
    fn look(&self, options: &C::Options, look: Look) -> Look { self(options, look) }
}

/// The kit's look: a recipe for every component.
#[derive(Clone, Copy, Debug, Default)]
pub struct Kit;

/// A look: the base style and the style of each state, which the
/// component applies where it applies its states.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// The style in every state.
    pub base: StyleRefinement,
    /// While the pointer is over it.
    pub hover: StyleRefinement,
    /// While pressed.
    pub active: StyleRefinement,
    /// While focused.
    pub focus: StyleRefinement,
    /// While selected (a toggled button, the chosen tab).
    pub selected: StyleRefinement,
    /// While disabled.
    pub disabled: StyleRefinement,
    /// Which recipe made it (set when a component asks for its look).
    pub source: Option<LookSource>,
}

impl Styled for Look {
    #[inline(always)]
    fn style_mut(&mut self) -> &mut StyleRefinement {
        &mut self.base
    }
}

impl crate::style::SequenceStyle for Look {}
impl crate::style::GridStyle for Look {}
impl crate::style::ContainerStyle for Look {}

impl Look {
    /// With the hover style changed by `f`.
    pub fn hover(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.hover = f(self.hover);
        self
    }

    /// With the pressed style changed by `f`.
    pub fn active(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.active = f(self.active);
        self
    }

    /// With the focus style changed by `f`.
    pub fn focus(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.focus = f(self.focus);
        self
    }

    /// With the selected style changed by `f`.
    pub fn selected(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.selected = f(self.selected);
        self
    }

    /// With the disabled style changed by `f`.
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
/// `Terminal::Value` for `env::refine_from`.
pub type SharedRecipe<C> = Rc<dyn Recipe<C>>;

/// The recipe provider for `C` in a subtree (`crate::inherit::Node`).
struct Installed<C: Styleable>(crate::inherit::Node<SharedRecipe<C>>);

/// The recipe for `C` installed where a subtree is being built, if any.
pub(crate) fn installed<C: Styleable>() -> Option<SharedRecipe<C>> {
    crate::rx::with_context::<Installed<C>, _>(|installed| installed.0.resolved.clone())
}

/// A recipe for `C` over what the new API's context has above
/// (`env::refine(env::Looks::<C>::KEY, ..)`).
pub(crate) fn rx_recipe_node<C: Styleable>(inherit: Option<crate::inherit::Inherit<SharedRecipe<C>>>, recipe: SharedRecipe<C>, scope: bool) -> impl core::any::Any
where
    Kit: Recipe<C>,
{
    let above = crate::rx::context::<Installed<C>>().map(|installed| installed.0.clone());
    let root = crate::env::window_value::<crate::env::Looks<C>>().unwrap_or_else(|| Rc::new(Kit) as SharedRecipe<C>);
    Installed::<C>(crate::inherit::Node::under(above.as_ref(), inherit, root, None, scope, |base| {
        Rc::new(Layered { base, own: recipe }) as SharedRecipe<C>
    }))
}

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




/// `C`'s look for `options` in the scope running now (for code without a
/// scope at hand, such as the element builder's focus ring).
pub(crate) fn ambient_look<C: Styleable>(options: &C::Options) -> Look
where
    Kit: Recipe<C>,
{
    let (mut look, provided) = match installed::<C>().or_else(crate::env::window_value::<crate::env::Looks<C>>) {
        Some(recipe) => (recipe.look(options, Look::default()), true),
        None => (Kit.look(options, Look::default()), false),
    };
    // Where it came from, for the inspector.
    look.source = Some(if provided { LookSource::Provided(core::any::type_name::<C>()) } else { LookSource::Kit(core::any::type_name::<C>()) });
    look
}

/// [`ambient_look`], and a maker of it again: the same recipe (the one
/// installed where it is built), so a look made again under another theme
/// (`theme::with_theme`) keeps an app's recipe.
pub(crate) fn ambient_look_maker<C: Styleable>(options: &C::Options) -> (Look, impl Fn() -> Look + 'static)
where
    Kit: Recipe<C>,
    C::Options: Clone + 'static,
{
    let recipe = installed::<C>().or_else(crate::env::window_value::<crate::env::Looks<C>>);
    let options = options.clone();
    let make = move || {
        let mut look = match &recipe {
            Some(recipe) => recipe.look(&options, Look::default()),
            None => Kit.look(&options, Look::default()),
        };
        look.source = Some(if recipe.is_some() { LookSource::Provided(core::any::type_name::<C>()) } else { LookSource::Kit(core::any::type_name::<C>()) });
        look
    };
    (make(), make)
}

/// Which recipe a look came from (`Look::source`), for the inspector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookSource {
    /// The kit's recipe for this component.
    Kit(&'static str),
    /// A recipe the app provided (`env::Looks`), over the kit's.
    Provided(&'static str),
}
