//! [`Text`]: everything a person reads, as one type. A message (`M::Save`,
//! translated and recorded by its key), the user's or a server's words
//! ([`Text::data`]), or English written in place ([`Text::fixed`], which
//! warns). A plain `&str` is not text: a literal is a message, data, or
//! fixed, and the type says which.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::string::String;

/// What a person reads (`REDESIGN.md` 3.2). Builders that show words take
/// `impl Into<Text>`: a message converts by itself; anything else says what
/// it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Text(Kind);

/// Where an element's words came from: what the identity check asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextOrigin {
    Message,
    Data,
    Fixed,
}

impl core::ops::Deref for Text {
    type Target = str;
    /// Its words (a message's in the language it was built in).
    fn deref(&self) -> &str {
        match &self.0 { Kind::Message(_, _, words, _) | Kind::Data(words) => words, Kind::Fixed(english) => english }
    }
}

impl Default for Text {
    /// No words.
    fn default() -> Self { Text(Kind::Data(String::new())) }
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    /// A message: its key, its text as the graph takes it (bidi isolates
    /// marked), its words, and its tooltip when it has one.
    Message(crate::name::NameId, String, String, Option<String>),
    /// The user's or a server's words: not the app's to translate.
    Data(String),
    /// English written in place, not yet a message.
    Fixed(&'static str),
}

impl Text {
    /// The user's or a server's words (a note's title, a person's name, a
    /// file name): shown as they are, never translated.
    pub fn data(words: impl Into<String>) -> Self { Text(Kind::Data(words.into())) }

    /// English written in place, not a message: for tests, examples and
    /// prototypes. It warns wherever it is used, so it does not ship by
    /// accident; where English is meant, allow it on the item, module or
    /// test file (`#![allow(deprecated)]`).
    #[deprecated(note = "fixed text is not translated: write a message (`messages!`), or `Text::data` for the user's words; where English is meant (tests, examples, prototypes), allow it with `#[allow(deprecated)]`")]
    pub fn fixed(english: &'static str) -> Self { Text(Kind::Fixed(english)) }

    /// Words the kit already has in the active strings (a translated
    /// tooltip it passes on, a name it was given): shown as they are.
    pub(crate) fn resolved(words: impl AsRef<str>) -> Self { Text(Kind::Data(String::from(words.as_ref()))) }

    /// Its words now, in the active strings (for names, tooltips and
    /// placeholders).
    pub fn words(&self) -> String {
        match &self.0 { Kind::Message(_, _, words, _) | Kind::Data(words) => words.clone(), Kind::Fixed(english) => String::from(*english) }
    }

    /// Its words now, taking it.
    pub fn into_words(self) -> String {
        match self.0 { Kind::Message(_, _, words, _) | Kind::Data(words) => words, Kind::Fixed(english) => String::from(english) }
    }

    /// A message's key and its text as the graph takes it; `None` for
    /// words that are not a message.
    pub(crate) fn message_parts(&self) -> Option<(crate::name::NameId, String)> {
        match &self.0 { Kind::Message(key, shown, _, _) => Some((*key, shown.clone())), _ => None }
    }

    /// A message's tooltip, when it has one (`Save => "Save" { Tooltip: .. }`).
    pub(crate) fn tooltip_part(&self) -> Option<Text> {
        match &self.0 { Kind::Message(_, _, _, Some(tip)) => Some(Text::resolved(tip)), _ => None }
    }

    /// Whether it is English written in place ([`Text::fixed`]): what the
    /// identity check reports on a shipped screen.
    pub fn is_fixed(&self) -> bool { matches!(self.0, Kind::Fixed(_)) }

    /// An element showing it: a message recorded by its key, so tests and
    /// scripts find it by the message in any language.
    #[track_caller]
    pub fn element<'b>(&self) -> super::Element<'b> {
        match &self.0 {
            Kind::Message(key, shown, _, _) => { let mut e = super::plain(shown); e.message = Some(*key); e.origin = Some(TextOrigin::Message); e }
            Kind::Data(words) => { let mut e = super::plain(words); e.origin = Some(TextOrigin::Data); e }
            Kind::Fixed(english) => { let mut e = super::plain(english); e.origin = Some(TextOrigin::Fixed); e }
        }
    }
}

impl<M: crate::name::Message> From<M> for Text {
    fn from(message: M) -> Self {
        let (key, shown) = super::message_parts(&message);
        let tooltip = crate::strings::part(&message, crate::strings::MessagePart::Tooltip);
        Text(Kind::Message(key, shown, crate::strings::text(&message), tooltip))
    }
}
