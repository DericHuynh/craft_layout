//! Window composition with stable slots. A resize changes layout without
//! re-creating the page, scroll state, footer or navigation controls.
use super::{Control, IntoBinding, Toasts, toaster};
use crate::rx::{Component, Ctx, Derived, Element, IntoView, Ui, View, column, row};
use crate::style::{StyleRefinement, Styled};
use crate::{env, theme::Theme};
use alloc::{boxed::Box, rc::Rc};

type Scope<'b> = Box<dyn FnOnce(View<'b>) -> View<'b> + 'b>;

/// Lay out a header and footer around a row of navigation and content.
/// The content takes the remaining space, even when its own default size
/// would be a full window. A sidebar and the content share a single row
/// at every breakpoint. Use a [`super::Sidebar`] for a drawer or icon rail.
///
/// ```
/// use craft_ui::prelude::*;
/// use craft_ui::rx::components::{AppShell, Sidebar, SidebarTrigger, ScrollArea};
/// let app = Harness::rx(900., 620., |cx| {
///     let rail = cx.input(false);
///     AppShell::new()
///         .header(SidebarTrigger::new(rail))
///         .sidebar(Sidebar::new().rail(rail).resizable(272.0))
///         .content(ScrollArea::new(column().max_width(960.)))
///         .into()
/// });
/// ```
pub struct AppShell<'b> {
    root: Element<'b>,
    header: Option<View<'b>>,
    sidebar: Option<View<'b>>,
    content: Option<View<'b>>,
    inspector: Option<View<'b>>,
    footer: Option<View<'b>>,
    toasts: Option<View<'b>>,
    theme: Option<Scope<'b>>,
    compact: bool,
    locale: Option<crate::intl::Language>,
}

impl<'b> AppShell<'b> {
    /// A full-window shell. All slots are optional.
    pub fn new() -> Self {
        Self {
            root: column().fill(),
            header: None,
            sidebar: None,
            content: None,
            inspector: None,
            footer: None,
            toasts: None,
            theme: None,
            compact: false,
            locale: None,
        }
    }

    /// A full-width header. Use `.mobile_only()` to keep a phone bar
    /// mounted while switching layouts.
    pub fn header(mut self, view: impl IntoView<'b>) -> Self {
        self.header = Some(view.into_view());
        self
    }

    /// Leading navigation. Its edge follows the window's direction.
    pub fn sidebar(mut self, view: impl IntoView<'b>) -> Self {
        self.sidebar = Some(view.into_view());
        self
    }

    /// The main surface. Use a scroll area when the content can overflow.
    pub fn content(mut self, view: impl IntoView<'b>) -> Self {
        self.content = Some(view.into_view().fill_remaining());
        self
    }

    /// Optional trailing panel, after the content in reading order.
    pub fn inspector(mut self, view: impl IntoView<'b>) -> Self {
        self.inspector = Some(view.into_view());
        self
    }

    /// A full-width footer, e.g. a status bar.
    pub fn footer(mut self, view: impl IntoView<'b>) -> Self {
        self.footer = Some(view.into_view());
        self
    }

    /// Mount a single notification host outside scrolling content.
    pub fn toaster(mut self, queue: &'b Toasts<'b>) -> Self {
        self.toasts = Some(toaster(queue).into_view());
        self
    }

    /// Report the available shell bounds, including its header and footer.
    pub fn bounds(mut self, bounds: Derived<'b, crate::paint::Bounds>) -> Self {
        self.root = self.root.bounds(bounds);
        self
    }

    /// Set update highlighting for the whole shell. Individual surfaces
    /// can still override the setting.
    pub fn flash_updates_with(mut self, rule: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.root = self.root.flash_updates_with(rule);
        self
    }

    /// Supply a theme for the shell, including its portals.
    pub fn theme(mut self, theme: impl Into<Rc<Theme>>) -> Self {
        let theme = theme.into();
        self.theme = Some(Box::new(move |root| root.provide(env::Theme, theme)));
        self
    }

    /// A reactive theme. Switching themes retains every mounted slot.
    pub fn theme_with(mut self, rule: impl Fn(&Ctx<'b>) -> Rc<Theme> + 'b) -> Self {
        self.theme = Some(Box::new(move |root| {
            env::provide_rule(env::Theme, rule, move |_| root)
        }));
        self
    }

    /// Choose between the built-in dark and light themes. For a custom
    /// palette use [`Self::theme_with`] instead.
    pub fn dark(mut self, dark: impl IntoBinding<'b, bool>) -> Self {
        let dark = dark.into_binding();
        self.theme = Some(Box::new(move |root| {
            crate::rx::view(move |cx| {
                let dark = cx.place(dark);
                env::provide_rule(
                    env::Theme,
                    move |cx| {
                        Rc::new(if cx[dark] {
                            Theme::dark()
                        } else {
                            Theme::light()
                        })
                    },
                    move |_| root,
                )
            })
        }));
        self
    }

    /// The formatting region of the shell. Translation catalogs are
    /// provided separately by the application's language registry.
    pub fn locale(mut self, language: crate::intl::Language) -> Self {
        self.locale = Some(language);
        self
    }

    /// Set the default control size for the shell. Explicit control sizes
    /// continue to win over the inherited size.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
}

impl Default for AppShell<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl Styled for AppShell<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement {
        self.root.style_mut()
    }
}

impl Control for AppShell<'_> {
    fn id_slot(&mut self) -> &mut Option<crate::name::NameId> {
        &mut self.root.id
    }
}

impl<'b> Component<'b> for AppShell<'b> {
    fn view(self, _: &mut Ui<'b>) -> impl IntoView<'b> {
        self.into_component_view()
    }

    fn into_component_view(self) -> View<'b> {
        let body = row()
            .fill_remaining()
            .children(self.sidebar)
            .children(self.content)
            .children(self.inspector);
        let mut root = self
            .root
            .children(self.header)
            .child(body)
            .children(self.footer)
            .children(self.toasts)
            .into_view();
        if self.compact {
            root = root.provide(env::ControlSize, Some(crate::components::Size::Small));
        }
        if let Some(theme) = self.theme {
            root = theme(root);
        }
        if let Some(locale) = self.locale {
            root = root.provide(env::Region, locale);
        }
        root
    }
}
