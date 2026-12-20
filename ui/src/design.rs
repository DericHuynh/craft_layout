//! A design system as one value (`docs/history/STYLING.md` §5b): the tokens (`Theme`),
//! the layout rules (`LayoutDefaults`), and the component looks, messages
//! and icons, applied to a subtree with `env::refine(env::Design, design, ..)`, a
//! bundle of refinements ([`env::Design`](crate::env::Design)). Each part stays its
//! own concept: a theme is values, a recipe is a rule per component. Deeper
//! scopes still override any one part (`env::provide(env::Theme, ..)`, `env::provide(env::Layout, ..)`,
//! `env::Looks`, `env::Messages`, `env::refine(env::Icons, ..)`), the nearest scope winning
//! per part.
//!
//! ```
//! use craft_ui::design::Design;
//! use craft_ui::prelude::{LayoutDefaults, Shrink};
//! use craft_ui::prelude::*;
//! use craft_ui::theme::Theme;
//!
//! let brand = Design::new()
//!     .theme(Theme::dark)
//!     .layout(LayoutDefaults { row_items: Shrink::Equal, ..LayoutDefaults::CRAFT });
//! let _app = Harness::rx(200.0, 100.0, move |_| env::refine(env::Design, brand, |_| column()));
//! ```
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::components::IconSet;
use crate::name::Message;
use crate::recipe::{Recipe, Styleable};
use crate::strings::Strings;
use crate::style::LayoutDefaults;
use crate::theme::Theme;
use alloc::rc::Rc;

/// A part as the new API provides it: its type and value, made over the
/// context above (`env::refine(env::Design, ..)`).
type RxPart = Rc<dyn Fn() -> (core::any::TypeId, Rc<dyn core::any::Any>)>;

fn part(value: impl core::any::Any) -> (core::any::TypeId, Rc<dyn core::any::Any>) {
    (core::any::Any::type_id(&value), Rc::new(value))
}

/// A design system: any of a theme, layout rules, recipes, messages and
/// icons. Parts left out come from the enclosing scope.
#[derive(Clone, Default)]
pub struct Design {
    theme: Option<Rc<dyn Fn() -> Theme>>,
    layout: Option<LayoutDefaults>,
    rx: Vec<RxPart>,
}

impl Design {
    /// Nothing yet: every part from the enclosing scope.
    pub fn new() -> Self { Self::default() }

    /// The tokens, made reactively as `env::provide(env::Theme, ..)`'s are.
    pub fn theme(mut self, make: impl Fn() -> Theme + 'static) -> Self {
        self.theme = Some(Rc::new(make));
        self
    }

    /// The layout rules.
    pub fn layout(mut self, defaults: LayoutDefaults) -> Self {
        self.layout = Some(defaults);
        self
    }

    /// `C`'s look.
    pub fn recipe<C: Styleable>(mut self, recipe: impl Recipe<C> + Clone) -> Self
    where
        crate::recipe::Kit: Recipe<C>,
    {
        // A design is a scope that `Lookup::Scope` finds.
        let shared: crate::recipe::SharedRecipe<C> = Rc::new(recipe);
        self.rx.push(Rc::new(move || part(crate::recipe::rx_recipe_node::<C>(None, shared.clone(), true))));
        self
    }

    /// The messages of `M`.
    pub fn strings<M: Message>(mut self, strings: impl Strings<M> + Clone) -> Self {
        let shared: crate::strings::SharedStrings<M> = Rc::new(strings);
        self.rx.push(Rc::new(move || part(crate::strings::rx_strings_node::<M>(None, shared.clone(), true))));
        self
    }

    /// The icon set.
    pub fn icons(mut self, icons: impl IconSet + Clone) -> Self {
        let shared: crate::components::icon::SharedIcons = Rc::new(icons);
        self.rx.push(Rc::new(move || part(crate::components::icon::rx_icons_node(None, shared.clone(), true))));
        self
    }
}

impl Design {
    /// Its parts for the new API, theme and layout first.
    pub(crate) fn rx_parts(&self) -> Vec<RxPart> {
        let mut parts: Vec<RxPart> = Vec::new();
        if let Some(make) = self.theme.clone() {
            parts.push(Rc::new(move || {
                let make = make.clone();
                let own: Rc<dyn Fn(Rc<Theme>) -> Rc<Theme>> = Rc::new(move |_| Rc::new(make()));
                part(crate::theme::rx_theme(None, None, true, own))
            }));
        }
        if let Some(defaults) = self.layout {
            parts.push(Rc::new(move || part(crate::style::ScopedLayout(crate::style::new_scope(defaults)))));
        }
        parts.extend(self.rx.iter().cloned());
        parts
    }
}
