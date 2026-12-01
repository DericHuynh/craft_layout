//! A design system as one value (`STYLING.md` §5b): the tokens (`Theme`),
//! the layout rules (`LayoutDefaults`), and the component looks, messages
//! and icons, applied to a subtree with [`with_design`]. Each part stays its
//! own concept: a theme is values, a recipe is a rule per component. Deeper
//! scopes still override any one part (`with_theme`, `with_layout`,
//! `with_recipe`, `with_strings`, `with_icons`), the nearest scope winning
//! per part.
//!
//! ```
//! use craft_ui::design::{Design, with_design};
//! use craft_ui::prelude::*;
//! use craft_ui::theme::Theme;
//!
//! let brand = Design::new()
//!     .theme(Theme::dark)
//!     .layout(LayoutDefaults { row_items: Shrink::Equal, ..LayoutDefaults::CRAFT });
//! let _view = with_design(brand, |_| column().into_view());
//! ```
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::components::IconSet;
use crate::name::Message;
use crate::reactive::Scope;
use crate::recipe::{Recipe, Styleable};
use crate::strings::Strings;
use crate::style::LayoutDefaults;
use crate::theme::Theme;
use crate::view::View;
use alloc::rc::Rc;

/// A part that installs itself in a scope (a recipe, messages, icons).
type Install = Rc<dyn for<'b, 'p> Fn(Scope<'b, 'p>)>;

/// A design system: any of a theme, layout rules, recipes, messages and
/// icons. Parts left out come from the enclosing scope.
#[derive(Clone, Default)]
pub struct Design {
    theme: Option<Rc<dyn Fn() -> Theme>>,
    layout: Option<LayoutDefaults>,
    installs: Vec<Install>,
}

impl Design {
    /// Nothing yet: every part from the enclosing scope.
    pub fn new() -> Self { Self::default() }

    /// The tokens, made reactively as `with_theme`'s are.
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
        let recipe: crate::recipe::SharedRecipe<C> = Rc::new(recipe);
        // A design is a scope that `Lookup::Scope` finds.
        self.installs.push(Rc::new(move |cx: Scope<'_, '_>| cx.install_recipe::<C>(None, recipe.clone(), true)));
        self
    }

    /// The messages of `M`.
    pub fn strings<M: Message>(mut self, strings: impl Strings<M> + Clone) -> Self {
        let strings: crate::strings::SharedStrings<M> = Rc::new(strings);
        self.installs.push(Rc::new(move |cx: Scope<'_, '_>| cx.install_strings::<M>(None, strings.clone(), true)));
        self
    }

    /// The icon set.
    pub fn icons(mut self, icons: impl IconSet + Clone) -> Self {
        let icons: crate::components::icon::SharedIcons = Rc::new(icons);
        self.installs.push(Rc::new(move |cx: Scope<'_, '_>| cx.install_icons(None, icons.clone(), true)));
        self
    }
}

/// Mount `children` under `design`.
pub fn with_design<'a>(design: Design, children: impl for<'b> FnOnce(Scope<'b, 'a>) -> View<'b> + 'a) -> View<'a> {
    crate::view::provide_with(move |cx| {
        if let Some(make) = design.theme.clone() {
            crate::theme::provide_theme(cx, move || make(), true);
        }
        if let Some(defaults) = design.layout {
            cx.provide(crate::style::ScopedLayout(crate::style::new_scope(defaults)));
        }
        for install in &design.installs {
            install(cx);
        }
    }, children)
}
