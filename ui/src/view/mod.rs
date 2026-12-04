//! What views share with the rest of the crate: text and its sources
//! (fixed, a message, or styled runs), the item types an arrangement gives
//! its children (`arrange`), handles to mounted elements (`ElementRef`),
//! and `FluentBuilder`. The view API itself is `crate::rx`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
pub(crate) mod arrange;
mod refs;

pub use arrange::{AnyItem, Arrangement, Grid, GridItem, ItemBuilder, ItemSpec, Kind, Overlay, OverlayItem, Sequence, SequenceItem};
pub use refs::ElementRef;
pub use crate::paint::{Bounds, Canvas};

use crate::style::Styled;
use alloc::borrow::Cow;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

/// Text: borrowed for literals and scope data, owned when built at run time.
pub type Text<'a> = Cow<'a, str>;

/// which keeps borrowed text without copying it.)
pub struct TextSource<'a>(pub(crate) TextKind<'a>);

impl TextSource<'_> {
    /// Its text now and, for a message, the message's key (`rx` names an
    /// element from it).
    pub(crate) fn text_and_key(&self) -> (String, Option<crate::name::NameId>) {
        match &self.0 {
            TextKind::Static(text) => (String::from(&**text), None),
            TextKind::Message(key, text, _) => (String::from(&**text), Some(*key)),
        }
    }
}

pub(crate) enum TextKind<'a> {
    Static(Text<'a>),
    /// A message's text, with the message (the element records it) and the
    /// byte ranges of its inserted values, which bidi isolates.
    Message(crate::name::NameId, Text<'a>, Option<Box<Vec<(u32, u32)>>>),
}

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
}

impl SpanRange {
    /// The run with its color resolved by `theme`, as the graph keeps it.
    pub(crate) fn resolve(&self, theme: &crate::theme::Theme) -> crate::text::TextSpan {
        crate::text::TextSpan {
            start: self.start,
            end: self.end,
            style: crate::text::SpanStyle { weight: self.weight, italic: self.italic, color: self.color.map(|color| color.resolve(theme)), decoration: self.decoration },
        }
    }
}

/// One run of a rich text ([`text_spans`]): its text, and what it sets
/// apart from the element's style. What it leaves unset follows the element.
pub struct Span<'a> {
    text: Text<'a>,
    weight: Option<u16>,
    italic: Option<bool>,
    color: Option<crate::style::Color>,
    decoration: Option<crate::style::Decoration>,
}

/// A run of text for [`text_spans`], in the element's style until it says
/// otherwise: `span("failed").font_bold().text_color(colors::danger())`.
pub fn span<'a>(text: impl Into<Text<'a>>) -> Span<'a> {
    Span { text: text.into(), weight: None, italic: None, color: None, decoration: None }
}

impl<'a> Span<'a> {
    pub fn font_weight(mut self, weight: crate::style::FontWeight) -> Self {
        self.weight = Some(weight.0);
        self
    }

    pub fn font_medium(self) -> Self { self.font_weight(crate::style::FontWeight::MEDIUM) }

    pub fn font_semibold(self) -> Self { self.font_weight(crate::style::FontWeight::SEMIBOLD) }

    pub fn font_bold(self) -> Self { self.font_weight(crate::style::FontWeight::BOLD) }

    pub fn italic(mut self) -> Self {
        self.italic = Some(true);
        self
    }

    pub fn text_color(mut self, color: impl Into<crate::style::Color>) -> Self {
        self.color = Some(color.into());
        self
    }

    pub fn underline(mut self) -> Self {
        self.decoration = Some(crate::style::Decoration::Underline);
        self
    }

    pub fn line_through(mut self) -> Self {
        self.decoration = Some(crate::style::Decoration::LineThrough);
        self
    }

    /// This span's style over bytes `start..end` of a text, if it has one.
    pub(crate) fn range(&self, start: u32, end: u32) -> Option<SpanRange> {
        (self.styled() && end > start).then(|| SpanRange { start, end, weight: self.weight, italic: self.italic, color: self.color, decoration: self.decoration })
    }

    fn styled(&self) -> bool {
        self.weight.is_some() || self.italic.is_some() || self.color.is_some() || self.decoration.is_some()
    }
}

impl<'a> From<&'a str> for Span<'a> {
    fn from(text: &'a str) -> Self { span(text) }
}

impl From<String> for Span<'_> {
    fn from(text: String) -> Self { span(text) }
}

/// The spans' text, and the ranges that are styled (`text_spans`).
pub(crate) fn join_spans<'a>(spans: impl IntoIterator<Item = Span<'a>>) -> (String, Vec<SpanRange>) {
    let mut text = String::new();
    let mut ranges = Vec::new();
    for span in spans {
        let start = text.len() as u32;
        text.push_str(&span.text);
        if span.styled() && text.len() as u32 > start {
            ranges.push(SpanRange { start, end: text.len() as u32, weight: span.weight, italic: span.italic, color: span.color, decoration: span.decoration });
        }
    }
    (text, ranges)
}

impl<'a> TextSource<'a> {
    /// Fixed text.
    pub fn fixed(text: impl Into<Text<'a>>) -> Self {
        TextSource(TextKind::Static(text.into()))
    }

    pub fn is_static(&self) -> bool {
        true
    }

    /// The same text, borrowed: fixed text is not copied, and a closure is
    /// called through the borrow.
    pub fn borrow(&self) -> TextSource<'_> {
        match &self.0 {
            TextKind::Static(text) => TextSource(TextKind::Static(Cow::Borrowed(text))),
            TextKind::Message(name, text, isolates) => TextSource(TextKind::Message(*name, Cow::Borrowed(text), isolates.clone())),
        }
    }

    /// The same text, owned: fixed text is copied, a closure's read now.
    pub fn borrow_owned<'b>(&self) -> TextSource<'b> {
        match &self.0 {
            TextKind::Static(text) => TextSource(TextKind::Static(Text::Owned(String::from(&**text)))),
            TextKind::Message(name, text, isolates) => TextSource(TextKind::Message(*name, Text::Owned(String::from(&**text)), isolates.clone())),
        }
    }

    /// The text as it is now: fixed text as it is, a closure's read once,
    /// untracked.
    pub fn into_fixed(self) -> Text<'a> {
        match self.0 {
            TextKind::Static(text) | TextKind::Message(_, text, _) => text,
        }
    }

    /// The fixed text, if it is fixed.
    pub fn as_fixed(&self) -> Option<&str> {
        match &self.0 {
            TextKind::Static(text) | TextKind::Message(_, text, _) => Some(text),
        }
    }

    /// Read the text in place. Tracked when it comes from a closure.
    pub fn with_text<R>(&self, f: impl FnOnce(&str) -> R) -> R {
        match &self.0 {
            TextKind::Static(text) | TextKind::Message(_, text, _) => f(text),
        }
    }
}

/// Text content: a string, borrowed or owned (never copied), or a message.
pub trait IntoText<'a> {
    fn into_text(self) -> TextSource<'a>;
}

/// A message's text, through the nearest `Strings` for its type (see
/// [`crate::strings`]), recorded with the element so tests and scripts can
/// name it by its key: `text(msg(IssueMsg::NewIssue))`.
pub fn msg<'a>(message: impl crate::name::Message) -> TextSource<'a> {
    let (text, isolates) = crate::strings::strip_isolates(&crate::strings::marked_text(&message));
    TextSource(TextKind::Message(crate::name::intern(&message), Text::Owned(text), (!isolates.is_empty()).then(|| Box::new(isolates))))
}

/// One of a message's other texts ([`MessagePart`](crate::strings::MessagePart)),
/// through the nearest `Strings` for its type: `None` when the message has
/// none. `Button::new().label(msg(M::Save)).tooltip_opt(msg_part(M::Save, MessagePart::Tooltip))`,
/// or `Button::new().message(M::Save)` for all of a button's at once.
pub fn msg_part<'a>(message: impl crate::name::Message, part: crate::strings::MessagePart) -> Option<TextSource<'a>> {
    let (text, isolates) = crate::strings::strip_isolates(&crate::strings::marked_part(&message, part)?);
    Some(TextSource(TextKind::Message(crate::name::intern(&message), Text::Owned(text), (!isolates.is_empty()).then(|| Box::new(isolates)))))
}

impl<'a> IntoText<'a> for &'a str {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        TextSource::fixed(self)
    }
}

impl<'a> IntoText<'a> for String {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        TextSource::fixed(self)
    }
}

impl<'a> IntoText<'a> for Text<'a> {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        TextSource::fixed(self)
    }
}

impl<'a> IntoText<'a> for TextSource<'a> {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        self
    }
}


/// when the builder runs; use `.reactive` for styles that follow signals.
pub trait FluentBuilder: Sized {
    #[inline(always)]
    fn when(self, condition: bool, then: impl FnOnce(Self) -> Self) -> Self {
        if condition { then(self) } else { self }
    }

    #[inline(always)]
    fn when_some<T>(self, option: Option<T>, then: impl FnOnce(Self, T) -> Self) -> Self {
        match option {
            Some(value) => then(self, value),
            None => self,
        }
    }

    #[inline(always)]
    fn when_none<T>(self, option: &Option<T>, then: impl FnOnce(Self) -> Self) -> Self {
        if option.is_none() { then(self) } else { self }
    }

    #[inline(always)]
    fn map(self, f: impl FnOnce(Self) -> Self) -> Self {
        f(self)
    }
}

impl<T: Styled> FluentBuilder for T {}
