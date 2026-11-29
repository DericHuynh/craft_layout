//! Links, after GPUI-Kit's `link`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::styled_component;
use crate::events::ClickEvent;
use crate::style::{StyleRefinement, Styled};
use crate::theme::colors;
use crate::view::{Text, InteractiveElement, IntoView, ParentElement, View, div};
use alloc::boxed::Box;

/// Text that opens a URL or runs a handler, as GPUI-Kit's `Link`.
pub struct Link<'a> {
    id: Text<'a>,
    href: Option<Text<'a>>,
    on_click: Option<Box<dyn Fn(&ClickEvent) + 'a>>,
    children: Vec<View<'a>>,
    style: StyleRefinement,
}

styled_component!(Link<'_>);

impl<'a> Link<'a> {
    pub fn new(id: impl Into<Text<'a>>) -> Self {
        Self { id: id.into(), href: None, on_click: None, children: Vec::new(), style: StyleRefinement::default() }
    }

    pub fn href(mut self, href: impl Into<Text<'a>>) -> Self {
        self.href = Some(href.into());
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent) + 'a) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl<'a> ParentElement<'a> for Link<'a> {
    fn children_mut(&mut self) -> &mut Vec<View<'a>> {
        &mut self.children
    }
}

impl<'a> IntoView<'a> for Link<'a> {
    fn into_view(self) -> View<'a> {
        // Shared by the element and the click handler: a borrowed href is
        // never copied.
        let href = self.href;
        let handler = self.on_click;
        let mut root = div().id(self.id).role(crate::a11y::Role::Link);
        if let Some(href) = &href {
            root = root.href(href.clone());
        }
        root
            // Reached with Tab and followed with Enter, as in browsers.
            .focusable()
            .self_start()
            .cursor_pointer()
            .text_color(colors().link)
            .hover(|s| s.text_color(colors().link_hover).underline())
            .active(|s| s.text_color(colors().link_active))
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
            .children(self.children)
            .refine_style(&self.style)
            .into_view()
    }
}
