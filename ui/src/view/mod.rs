//! What views share with the rest of the crate: the styled runs a text
//! keeps (`SpanRange`), the item types an arrangement gives its children
//! (`arrange`), handles to mounted elements (`ElementRef`), and
//! `FluentBuilder`. The view API itself is `crate::rx`; text is
//! `crate::rx::Text`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
pub(crate) mod arrange;
mod refs;

pub use arrange::{AnyItem, Arrangement, Grid, GridItem, ItemBuilder, ItemSpec, Kind, Overlay, OverlayItem, Sequence, SequenceItem};
pub use refs::ElementRef;
pub use crate::paint::{Bounds, Canvas};

use crate::style::Styled;

/// A run of a rich text as its builder holds it: its bytes, and its style
/// with its color still a token.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SpanRange {
    pub start: u32,
    pub end: u32,
    pub weight: Option<u16>,
    pub italic: Option<bool>,
    pub color: Option<crate::style::Color>,
    pub decoration: Option<crate::style::Decoration>,
    pub font: Option<crate::style::FontChoice>,
}

impl SpanRange {
    /// The run with its color resolved by `theme`, as the graph keeps it.
    pub(crate) fn resolve(&self, theme: &crate::theme::Theme) -> crate::text::TextSpan {
        crate::text::TextSpan {
            start: self.start,
            end: self.end,
            style: crate::text::SpanStyle { weight: self.weight, italic: self.italic, color: self.color.map(|color| color.resolve(theme)), decoration: self.decoration,
                family: self.font.map(|font| match font { crate::style::FontChoice::Token(token) => crate::text::font_stack(&theme.font(token).0), crate::style::FontChoice::Stack(stack) => stack }) },
        }
    }
}

/// Builder helpers that change the builder itself while it is built
/// (`when_some`, `map`). A conditional *style* is `Styled::when`, which
/// also takes states and other conditions that hold later.
pub trait FluentBuilder: Sized {
    /// `then` applied when `option` holds a value, given that value; else
    /// unchanged.
    #[inline(always)]
    fn when_some<T>(self, option: Option<T>, then: impl FnOnce(Self, T) -> Self) -> Self {
        match option {
            Some(value) => then(self, value),
            None => self,
        }
    }

    /// `then` applied when `option` is `None`; else unchanged.
    #[inline(always)]
    fn when_none<T>(self, option: &Option<T>, then: impl FnOnce(Self) -> Self) -> Self {
        if option.is_none() { then(self) } else { self }
    }

    /// `f` applied to the builder: a chain broken out into a function.
    #[inline(always)]
    fn map(self, f: impl FnOnce(Self) -> Self) -> Self {
        f(self)
    }
}

impl<T: Styled> FluentBuilder for T {}
