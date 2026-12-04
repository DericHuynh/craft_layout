//! The kit's components on the new API (`REACTIVE.md`, R3/R4), ported one
//! by one from `crate::components`. Each takes its look from the same
//! recipe as the old one (`crate::looks`), so it looks the same. Recipes are
//! the kit's for now: installing a recipe for a subtree needs context on
//! the new API, which comes later.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::{Ctx, Element, IntoView, Ui, View, div, label};
use crate::a11y::{Role, State};
use crate::components::{ButtonVariant, Size};
use crate::recipe::{Kit, Look, Recipe};
use crate::style::{ContainerStyle, StyleRefinement, Styled};
use alloc::boxed::Box;
use alloc::rc::Rc;

/// A reactive prop a component keeps until it mounts. When the view reads
/// it in more than one place, the component makes it a cell once
/// (`cx.derive(rule)`): the handle is `Copy`, so every closure captures it
/// without an `Rc` or a clone, and the rule runs once per change.
pub(crate) type Rule<'b, T> = Box<dyn Fn(&Ctx) -> T + 'b>;

/// A yes-or-no prop as the view reads it: unset (never, and no cell) or a
/// cell of this scope. `Copy`, so any number of closures read it.
#[derive(Clone, Copy)]
pub(crate) struct Flag<'b>(Option<&'b craft_reactive::Derived<'static, bool>>);

impl<'b> Flag<'b> {
    /// Whether it holds now.
    #[inline]
    pub(crate) fn holds(self, cx: &Ctx) -> bool { self.0.is_some_and(|cell| cx[cell]) }
}

impl<'b> Ui<'b> {
    /// `rule` as a [`Flag`]: a cell when set, nothing when not.
    pub(crate) fn flag(&mut self, rule: Option<Rule<'b, bool>>) -> Flag<'b> { Flag(rule.map(|rule| self.derive(rule))) }
}

/// A piece of a component's state where the app keeps it: an input, a
/// writable derive, a field of a model through a lens, an entry of a map.
/// The component reads and writes it as its own, so the app reads it (in
/// a rule, an effect), writes it (to open a menu, move a caret), or keeps
/// it in its model. `Copy`; any number of closures capture it.
pub type Bound<'b, T> = &'b dyn craft_reactive::PlaceMut<'static, Value = T>;

/// What a component's state can be bound to: any writable place of `T`
/// (an `Input`, a lens, an entry), or a [`Bound`] already erased.
pub trait Bind<'b, T: 'static> {
    /// It, as the component holds it.
    fn bound(&'b self) -> Bound<'b, T>;
}

impl<'b, T: 'static, H: craft_reactive::PlaceMut<'static, Value = T> + 'b> Bind<'b, T> for H {
    #[inline]
    fn bound(&'b self) -> Bound<'b, T> { self }
}

impl<'b, T: 'static> Bind<'b, T> for dyn craft_reactive::PlaceMut<'static, Value = T> + 'b {
    #[inline]
    fn bound(&'b self) -> Bound<'b, T> { self }
}

impl<'b> Ui<'b> {
    /// `given`, or a cell of this scope starting at `start`: a component's
    /// state, the app's when it bound it, else the component's own.
    pub(crate) fn bound_or<T: 'static>(&mut self, given: Option<Bound<'b, T>>, start: T) -> Bound<'b, T> {
        match given { Some(place) => place, None => self.input(start) }
    }
}

mod bars;
mod button;
mod display;
mod entry;
mod forms;
mod layout;
mod menus;
mod overlays;
pub use bars::*;
pub use button::*;
pub use display::*;
pub use entry::*;
pub use forms::*;
pub use super::text_input::{TextInput, selectable_text};
pub use layout::*;
pub use menus::*;
pub use overlays::*;

/// The kit's look for `C`.
pub(crate) fn kit_look<C: crate::recipe::Styleable>(options: &C::Options) -> Look where Kit: Recipe<C> { kit::<C>(options) }

fn kit<C: crate::recipe::Styleable>(options: &C::Options) -> Look where Kit: Recipe<C> {
    // The recipes installed above (`with_recipe`), layered over the kit's.
    crate::recipe::ambient_look::<C>(options)
}

/// `children` with `recipe` styling every `C` built in them, over the
/// recipes inherited (as the old `with_recipe`).
pub fn with_recipe<'b, C: crate::recipe::Styleable + 'static>(recipe: impl Recipe<C>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> where Kit: Recipe<C> {
    let recipe: crate::recipe::SharedRecipe<C> = Rc::new(recipe);
    View::from_component(move |_| super::provide_with(crate::recipe::rx_recipe_node::<C>(None, recipe, false), children))
}

/// As [`with_recipe`], with `inherit` saying what it is built on.
pub fn with_recipe_as<'b, C: crate::recipe::Styleable + 'static>(inherit: crate::inherit::Inherit<crate::recipe::SharedRecipe<C>>, recipe: impl Recipe<C>, children: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> where Kit: Recipe<C> {
    let recipe: crate::recipe::SharedRecipe<C> = Rc::new(recipe);
    View::from_component(move |_| super::provide_with(crate::recipe::rx_recipe_node::<C>(Some(inherit), recipe, false), children))
}

impl<'b> IntoView<'b> for Button<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Label { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Field<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Header<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Kbd { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Separator { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Tag { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Checkbox<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Switch<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b, V: Clone + PartialEq + 'b> IntoView<'b> for RadioGroup<'b, V> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Radio<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Badge<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Popover<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Dialog<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Progress<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Alert { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Link<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Empty<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for GroupBox<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Avatar { fn into_view(self) -> View<'b> { self.into() } }
impl<'b, V: Clone + PartialEq + 'b> IntoView<'b> for TabBar<'b, V> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Collapsible<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Breadcrumb<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Slider<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for DropdownMenu<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b, T: Clone + PartialEq + core::fmt::Display + 'b> IntoView<'b> for Select<'b, T> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for ContextMenu<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b, V: Clone + PartialEq + 'b> IntoView<'b> for Accordion<'b, V> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Pagination<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for DescriptionList<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Toggle<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b, V: Clone + PartialEq + 'b> IntoView<'b> for ButtonGroup<'b, V> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Sheet<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for HoverCard<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for AlertDialog<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for NumberInput<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Toolbar<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for ToolbarGroup<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for StatusBar<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Rating<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Stepper<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for OtpInput<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for MenuBar<'b> { fn into_view(self) -> View<'b> { self.into() } }
