//! Links, after GPUI-Kit's `link`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::identified_component;
use crate::name::IdSpec;
use super::common::styled_component;
use crate::events::ClickEvent;
use crate::style::{StyleRefinement, Styled};
use crate::view::{InteractiveElement, IntoView, ParentElement, View};
use alloc::boxed::Box;
use crate::url::Url;

identified_component!(Link<'_> => id);

/// Text that opens a URL or runs a handler, as GPUI-Kit's `Link`.
pub struct Link<'a> {
    id: Option<IdSpec>,
    href: Option<Url<'a>>,
    on_click: Option<Box<dyn Fn(&ClickEvent) + 'a>>,
    children: Vec<crate::view::Child<'a>>,
    style: StyleRefinement,
}

styled_component!(Link<'_>);

impl<'a> Link<'a> {
    pub fn new() -> Self {
        Self { id: None, href: None, on_click: None, children: Vec::new(), style: StyleRefinement::default() }
    }

    /// The URL the link opens: a [`Url`], so its scheme was checked
    /// (`Url::parse` for text from users, `Url::from_static` for literals).
    pub fn href(mut self, href: Url<'a>) -> Self {
        self.href = Some(href);
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent) + 'a) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl<'a> ParentElement<'a> for Link<'a> {
    type Layout = crate::view::Sequence;

    fn children_mut(&mut self) -> &mut Vec<crate::view::Child<'a>> {
        &mut self.children
    }
}

impl<'a> IntoView<'a> for Link<'a> {
    fn into_view(self) -> View<'a> {
        // Shared by the element and the click handler: a borrowed href is
        // never copied.
        let href = self.href;
        let handler = self.on_click;
        let mut root = column().id_spec(self.id).role(crate::a11y::Role::Link);
        if let Some(href) = &href {
            root = root.href(href.text());
        }
        root
            // Reached with Tab and followed with Enter, as in browsers.
            .focusable()
            .w_fit()
            .h_fit()
            .look(&crate::recipe::ambient_look::<crate::looks::Link>(&()))
            .on_click(move |event| {
                // The platform opens the URL first, then the app hears the
                // click (GPUI-Kit's order).
                if let Some(href) = &href {
                    crate::platform::platform().open_url(href);
                }
                if let Some(handler) = &handler {
                    handler(event);
                }
            })
            .child_items(self.children)
            .refine_style(&self.style)
            .into_view()
    }
}
