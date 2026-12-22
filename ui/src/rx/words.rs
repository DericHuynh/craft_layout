//! [`Text`]: everything a person reads, as one type. A message (`M::Save`,
//! translated and recorded by its key), the user's or a server's words
//! ([`Text::data`]), English written in place
//! ([`Text::untranslated`], reported by the identity check), a message's other text ([`Text::part`]), or runs of these in
//! styles of their own ([`span`], [`Text::spans`]). A plain `&str` is not
//! text: a literal is a message, data, or untranslated, and the type says which.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::view::SpanRange;
use crate::held::{ElementText, TextContent};
use alloc::borrow::Cow;
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// What a person reads (`ui/docs/design/REDESIGN.md` 3.2). Builders that show words take
/// `impl Into<Text>`: a message converts by itself; anything else says what
/// it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// Its words, as read (inserted values not marked).
    words: ElementText,
    /// What few texts have (inserted values, runs, a message's arguments
    /// and tooltip): boxed, `None` when it would be empty, so a text is
    /// five words.
    more: Option<Box<More>>,
    source: Source,
}

/// A text's rarer parts (`Text::more`).
#[derive(Clone, Debug, Default, PartialEq)]
struct More {
    /// The byte ranges of its inserted values, which bidi isolates.
    isolates: Vec<(u32, u32)>,
    /// Runs in styles of their own, over `words`.
    runs: Vec<SpanRange>,
    viewport: Option<crate::text::TextViewport>,
    /// A message's arguments: where each landed in `words` (a translation
    /// may move them).
    args: Vec<Option<(u32, u32)>>,
    /// A message's tooltip, when it has one.
    tooltip: Option<Text>,
    /// A message's words again, in the locale then (`Text::translated`).
    again: Option<Again>,
}

/// Rebuild only when a message's translation changes. Keep styled
/// arguments by index since a translation can reorder them. Equality
/// still depends on the rendered words and styles, not the closure.
#[derive(Clone)]
struct Again {
    refresh: Rc<dyn Fn() -> Option<Text>>,
    args: Vec<(usize, crate::view::SpanRange)>,
}

impl Again {
    fn new(refresh: impl Fn() -> Option<Text> + 'static) -> Self {
        Self { refresh: Rc::new(refresh), args: Vec::new() }
    }

    fn message<M: crate::name::Message>(message: M, render: impl Fn(M) -> Option<Text> + 'static) -> Self {
        let strings = || crate::strings::installed_strings::<M>().or_else(crate::env::window_value::<crate::env::Messages<M>>);
        // A weak reference keeps the provider's address unique, without
        // retaining an old catalog just for a captured message.
        let provider = strings().as_ref().map(Rc::downgrade);
        let revision = || (crate::strings::locale(), crate::strings::locale_revision());
        let built = revision();
        Self::new(move || {
            if revision() == built && match (&provider, strings()) {
                (None, None) => true,
                (Some(old), Some(now)) => core::ptr::addr_eq(old.as_ptr(), Rc::as_ptr(&now)),
                _ => false,
            } { return None; }
            render(message.clone())
        })
    }
}

impl PartialEq for Again {
    fn eq(&self, _: &Again) -> bool { true }
}

impl core::fmt::Debug for Again {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { f.write_str("Again") }
}

impl More {
    /// Boxed, unless empty.
    fn boxed(self) -> Option<Box<More>> {
        (self != More::default()).then(|| Box::new(self))
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Source {
    /// A message: its key (its arguments and tooltip in `More`).
    Message { key: crate::name::NameId },
    /// The user's or a server's words: not the app's to translate.
    Data,
    /// A document whose byte offsets include its literal bidi controls.
    Document,
    /// English written in place, not yet a message.
    Untranslated,
    /// Runs joined ([`Text::spans`]): where the least translated run came
    /// from.
    Joined(TextOrigin),
}

/// Where an element's words came from: what the identity check asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TextOrigin {
    Message,
    Data,
    Untranslated,
    /// Visible for painting only. Redact in diagnostics and live regions.
    Protected,
}

impl core::ops::Deref for Text {
    type Target = str;
    /// Its words (a message's in the language it was built in).
    fn deref(&self) -> &str { self.words.as_str() }
}

impl Default for Text {
    /// No words.
    fn default() -> Self { Text::data(String::new()) }
}

impl Text {
    fn new(words: impl Into<Cow<'static, str>>, more: More, source: Source) -> Self {
        let words = match words.into() { Cow::Borrowed(words) => ElementText::Static(words), Cow::Owned(words) => ElementText::Owned(words) };
        Text { words, more: more.boxed(), source }
    }

    /// A message's words translated again, in the locale now (`None` for
    /// words that are not a message).
    pub(crate) fn translated(&self) -> Option<Text> {
        self.translates().then(|| self.refreshed().unwrap_or_else(|| self.clone()))
    }

    /// The new translation only. A freshly built rule can keep its
    /// result without cloning it on the common, unchanged path.
    pub(super) fn refreshed(&self) -> Option<Text> {
        let again = self.more.as_ref()?.again.as_ref()?;
        let mut text = (again.refresh)()?;
        // Its arguments' styles, wherever this translation put them.
        for &(index, run) in &again.args {
            let Some(&Some((start, end))) = text.more.as_ref().and_then(|m| m.args.get(index)) else { continue };
            let more = text.more.get_or_insert_with(Default::default);
            more.runs.push(crate::view::SpanRange { start, end, ..run });
            more.runs.sort_by_key(|r| r.start);
        }
        if let Some(a) = text.more.as_mut().and_then(|m| m.again.as_mut()) { a.args = again.args.clone(); }
        Some(text)
    }

    /// Whether it is a message that can be translated again.
    pub(crate) fn translates(&self) -> bool { self.more.as_ref().is_some_and(|m| m.again.is_some()) }

    /// The byte ranges of its inserted values.
    fn isolates(&self) -> &[(u32, u32)] { self.more.as_ref().map_or(&[], |m| &m.isolates[..]) }

    /// The user's or a server's words (a note's title, a person's name, a
    /// file name, a count): shown as they are, never translated.
    /// For UI copy including a value, put the value in a message argument
    /// such as `Msg::Welcome(name)` so translators can reorder the words.
    pub fn data(words: impl Into<String>) -> Self { Text::new(words.into(), More::default(), Source::Data) }

    pub(crate) fn protected(words: String) -> Self {
        Text::new(words, More::default(), Source::Joined(TextOrigin::Protected))
    }

    /// English written in place, not a message: for tests, examples and
    /// prototypes. The name says what it is at every use, and the identity
    /// check reports it wherever it reaches a shipped screen
    /// (`Harness::untranslated_texts`): write a message (`#[messages]`)
    /// before it ships, or `Text::data` for the user's words.
    pub fn untranslated(english: &'static str) -> Self { Text::new(english, More::default(), Source::Untranslated) }

    /// A literal from a source edit. Own it for the lifetime of the text
    /// while retaining the same translation audit as a compiled literal.
    #[cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]
    pub(crate) fn live_untranslated(english: String) -> Self {
        Text::new(english, More::default(), Source::Untranslated)
    }

    /// One of a message's other texts ([`MessagePart`](crate::strings::MessagePart):
    /// its tooltip, its access key), recorded with the message's key; `None`
    /// when the message has none.
    pub fn part(message: impl crate::name::Message, part: crate::strings::MessagePart) -> Option<Text> {
        let (words, isolates) = crate::strings::strip_isolates(&crate::strings::marked_part(&message, part)?);
        let key = crate::name::intern(&message);
        let again = Some(Again::message(message, move |m| Text::part(m, part)));
        Some(Text::new(words, More { isolates, again, ..More::default() }, Source::Message { key }))
    }

    /// Runs joined into one text, each in its own style
    /// (`Text::spans([span(M::Build), span(M::Failed).font_bold()])`).
    pub fn spans(spans: impl IntoIterator<Item = Span>) -> Text {
        let (mut words, mut isolates, mut runs) = (String::new(), Vec::new(), Vec::new());
        let mut origin = TextOrigin::Message;
        let spans: Vec<_> = spans.into_iter().collect();
        for span in &spans {
            let at = words.len() as u32;
            words.push_str(&span.text);
            isolates.extend(span.text.isolates().iter().map(|&(a, b)| (a + at, b + at)));
            runs.extend(span.text.runs().iter().map(|r| SpanRange { start: r.start + at, end: r.end + at, ..*r }));
            if let Some(run) = span.range(at, words.len() as u32) { runs.push(run); }
            origin = origin.max(span.text.origin());
        }
        runs.sort_by_key(|r| r.start);
        // Rejoin the runs after translation so both the style and the
        // isolate offsets follow any change in preceding UTF-8 lengths.
        let again = spans.iter().any(|s| s.text.translates()).then(|| Again::new(move || {
            let mut changed = None;
            for (i, span) in spans.iter().enumerate() {
                if let Some(text) = span.text.refreshed() {
                    changed.get_or_insert_with(|| spans.clone())[i].text = text;
                }
            }
            changed.map(Text::spans)
        }));
        Text::new(words, More { isolates, runs, again, ..More::default() }, Source::Joined(origin))
    }

    /// Plain accessible text read in sequence. Keep a temporary label
    /// visible to the audit even when it accompanies user content.
    pub(crate) fn followed_by(&self, other: &Text) -> Text {
        let origin = self.origin().max(other.origin());
        let words = alloc::format!("{} {}", self.words.as_str(), other.words.as_str());
        let again = (self.translates() || other.translates()).then(|| {
            let (a, b) = (self.clone(), other.clone());
            Again::new(move || match (a.refreshed(), b.refreshed()) {
                (None, None) => None,
                (first, second) => Some(first.as_ref().unwrap_or(&a).followed_by(second.as_ref().unwrap_or(&b))),
            })
        });
        Text::new(words, More { again, ..More::default() }, Source::Joined(origin))
    }

    /// Styles already indexed into the same data string, in start order.
    pub(crate) fn styled_data(words: String, runs: Vec<SpanRange>) -> Text {
        Text::new(words, More { runs, ..More::default() }, Source::Joined(TextOrigin::Data))
    }

    pub(crate) fn styled_document(words: crate::rx::editor_viewport::IndexedDocument, runs: Vec<SpanRange>) -> Text {
        Text { words: ElementText::document(words), more: More { runs, ..More::default() }.boxed(), source: Source::Document }
    }

    pub(crate) fn in_viewport(mut self, viewport: crate::text::TextViewport) -> Self {
        self.more.get_or_insert_with(Default::default).viewport = Some(viewport);
        self
    }

    pub(crate) fn viewport(&self) -> Option<&crate::text::TextViewport> {
        self.more.as_ref()?.viewport.as_ref()
    }

    /// The message's argument `index` (in its declaration's order) in a
    /// style of its own, wherever the translation put it: `style` gets the
    /// argument as a span (`.style_arg(0, |name| name.text_color(red))`).
    /// A text that is not a message, or an index it has no argument at, is
    /// left as it is.
    pub fn style_arg(mut self, index: usize, style: impl FnOnce(Span) -> Span) -> Text {
        let Source::Message { .. } = &self.source else { return self };
        let Some(&Some((start, end))) = self.more.as_ref().and_then(|m| m.args.get(index)) else { return self };
        let words = String::from(&self[start as usize..end as usize]);
        if let Some(run) = style(span(Text::data(words))).range(start, end) {
            let more = self.more.get_or_insert_with(Default::default);
            more.runs.push(run);
            more.runs.sort_by_key(|r| r.start);
            if let Some(again) = more.again.as_mut() { again.args.push((index, run)); }
        }
        self
    }

    /// Its words now, in the active strings (for names, tooltips and
    /// placeholders).
    pub fn words(&self) -> String {
        self.refreshed().map_or_else(|| String::from(self.words.as_str()), |text| text.words.into_owned())
    }

    /// Its words now, taking it.
    pub fn into_words(self) -> String { self.refreshed().unwrap_or(self).words.into_owned() }

    /// A binding already translated its words under the right subtree.
    /// Its delivery can run outside that scope, so keep those words.
    pub(super) fn graph_words(&self) -> ElementText { self.words.clone() }

    /// A message's key, if it is one.
    pub(crate) fn key(&self) -> Option<crate::name::NameId> {
        match &self.source { Source::Message { key, .. } => Some(*key), _ => None }
    }

    /// A message's tooltip, when it has one (`Save => "Save" { Tooltip: .. }`).
    pub(crate) fn tooltip_part(&self) -> Option<Text> {
        self.more.as_ref().and_then(|m| m.tooltip.clone())
    }

    /// Its text as the graph takes it: inserted values marked for
    /// isolation (the graph strips the marks).
    pub(crate) fn shown(&self) -> String {
        if self.isolates().is_empty() { String::from(self.words.as_str()) } else { crate::strings::mark_isolates(self, self.isolates()) }
    }

    pub(crate) fn graph_text(&self) -> TextContent {
        if !self.isolates().is_empty() { return TextContent::Marked(ElementText::Owned(self.shown())); }
        self.graph_value_text()
    }

    pub(crate) fn graph_value_text(&self) -> TextContent {
        if self.source == Source::Document { TextContent::Verbatim(self.words.clone()) }
        else { TextContent::Marked(self.words.clone()) }
    }

    /// Its styled runs.
    pub(crate) fn runs(&self) -> &[SpanRange] { self.more.as_ref().map_or(&[], |m| &m.runs[..]) }

    /// Where its words came from.
    pub(crate) fn origin(&self) -> TextOrigin {
        match self.source { Source::Message { .. } => TextOrigin::Message, Source::Data | Source::Document => TextOrigin::Data, Source::Untranslated => TextOrigin::Untranslated, Source::Joined(origin) => origin }
    }

    /// Whether it is English written in place ([`Text::untranslated`]), or has a
    /// run that is: what the identity check reports on a shipped screen.
    pub fn is_untranslated(&self) -> bool { self.origin() == TextOrigin::Untranslated }

    /// An element showing it: a message recorded by its key, so tests and
    /// scripts find it by the message in any language.
    #[track_caller]
    pub fn element<'b>(&self) -> super::Element<'b> {
        let mut element = super::text(|_| super::Text::default());
        element.text = Some(super::element::TextRule::Fixed(Box::new(self.clone())));
        element
    }
}

impl<M: crate::name::Message> From<M> for Text {
    fn from(message: M) -> Self {
        let (words, isolates) = crate::strings::strip_isolates(&crate::strings::marked_text(&message));
        // Each argument where the translation inserted it: the first unused
        // isolated range holding its value.
        let values: Vec<String> = message.arg_texts().iter().map(|a| crate::strings::strip_isolates(a).0).collect();
        let mut used = alloc::vec![false; isolates.len()];
        let args = values.iter().map(|value| {
            let (i, &range) = isolates.iter().enumerate().find(|(i, (a, b))| !used[*i] && words.get(*a as usize..*b as usize) == Some(value.as_str()))?;
            used[i] = true;
            Some(range)
        }).collect();
        let key = crate::name::intern(&message);
        let tooltip = Text::part(message.clone(), crate::strings::MessagePart::Tooltip);
        let again = Again::message(message, |m| Some(Text::from(m)));
        Text::new(words, More { isolates, args, tooltip, again: Some(again), ..More::default() }, Source::Message { key })
    }
}

impl<const N: usize> From<[Span; N]> for Text {
    /// Runs joined ([`Text::spans`]).
    fn from(spans: [Span; N]) -> Self { Text::spans(spans) }
}

/// One run of a rich text ([`Text::spans`]): its words, and what it sets
/// apart from the element's style. What it leaves unset follows the element.
#[derive(Clone, Debug)]
pub struct Span {
    text: Text,
    weight: Option<u16>,
    italic: Option<bool>,
    color: Option<crate::style::Color>,
    decoration: Option<crate::style::Decoration>,
    font: Option<crate::style::FontChoice>,
}

/// A run of text, in the element's style until it says otherwise:
/// `span(M::Failed).font_bold().text_color(ColorToken::Destructive)`.
pub fn span(text: impl Into<Text>) -> Span {
    Span { text: text.into(), weight: None, italic: None, color: None, decoration: None, font: None }
}

impl Span {
    /// The span's font weight.
    pub fn font_weight(mut self, weight: crate::style::FontWeight) -> Self {
        self.weight = Some(weight.0);
        self
    }

    /// Medium weight (500).
    pub fn font_medium(self) -> Self { self.font_weight(crate::style::FontWeight::MEDIUM) }

    /// Semibold weight (600).
    pub fn font_semibold(self) -> Self { self.font_weight(crate::style::FontWeight::SEMIBOLD) }

    /// Bold weight (700).
    pub fn font_bold(self) -> Self { self.font_weight(crate::style::FontWeight::BOLD) }

    /// Italic text.
    pub fn italic(mut self) -> Self {
        self.italic = Some(true);
        self
    }

    /// The span's text color.
    pub fn text_color(mut self, color: impl Into<crate::style::Color>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Underlined text.
    pub fn underline(mut self) -> Self {
        self.decoration = Some(crate::style::Decoration::Underline);
        self
    }

    /// Text struck through.
    pub fn line_through(mut self) -> Self {
        self.decoration = Some(crate::style::Decoration::LineThrough);
        self
    }

    /// In the theme's monospaced font: code in a sentence.
    pub fn font_mono(self) -> Self { self.font(crate::theme::FontToken::Mono) }

    /// In one of the theme's fonts.
    pub fn font(mut self, font: crate::theme::FontToken) -> Self {
        self.font = Some(crate::style::FontChoice::Token(font));
        self
    }

    /// This span's style over bytes `start..end` of a text, if it has one.
    fn range(&self, start: u32, end: u32) -> Option<SpanRange> {
        let styled = self.weight.is_some() || self.italic.is_some() || self.color.is_some() || self.decoration.is_some() || self.font.is_some();
        (styled && end > start).then(|| SpanRange { start, end, weight: self.weight, italic: self.italic, color: self.color, decoration: self.decoration, font: self.font })
    }
}

/// How a value reads as an item (a select's option, a column's cell): a
/// message in the window's language, or the user's data as it is
/// (`&'static str`, `String`, numbers). An app's own type is one or the
/// other: a message enum is already, and any other says which
/// (`impl ItemText for Fruit { fn item_text(&self) -> Text { Msg::from(*self).into() } }`).
pub trait ItemText {
    /// The text the value shows as.
    fn item_text(&self) -> Text;
}

impl<M: crate::name::Message> ItemText for M {
    fn item_text(&self) -> Text { Text::from(self.clone()) }
}

impl ItemText for &'static str {
    fn item_text(&self) -> Text { Text::data(*self) }
}

impl ItemText for alloc::string::String {
    fn item_text(&self) -> Text { Text::data(self.clone()) }
}

impl ItemText for char {
    fn item_text(&self) -> Text { Text::data(alloc::string::ToString::to_string(self)) }
}

macro_rules! numbers_are_item_text {
    ($($t:ty)*) => { $(impl ItemText for $t { fn item_text(&self) -> Text { Text::data(alloc::string::ToString::to_string(self)) } })* };
}
numbers_are_item_text!(u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64);
