//! Messages and their text (`docs/history/STYLING.md` §4.10): every word the kit shows
//! is a [`KitMessage`], and an app's own words are its own message enums,
//! declared with [`#[messages]`](crate::messages). A message becomes text
//! through the nearest [`Strings`] provided for its type, else its English.
//!
//! ```
//! use craft_ui::strings::{KitMessage, Strings};
//! use craft_ui::exhaustive;
//!
//! /// French for every kit message: matched exhaustively, so a message the
//! /// kit adds later is a compile error here until it is translated.
//! struct French;
//!
//! impl Strings<KitMessage> for French {
//!     fn text(&self, message: &KitMessage) -> String {
//!         match message.as_exhaustive() {
//!             exhaustive::KitMessageRef::Close => "Fermer".into(),
//!             // ... every other message, by name.
//! #           _ => String::new(),
//!         }
//!     }
//! }
//! ```
//!
//! Install one for a subtree with `env::refine(env::Messages::<KitMessage>::KEY, French, |cx| …)`.
//! Message enums work directly as children or as the result of a typed
//! access branch. Use `label(message)` to style the text element.
//!
//! Two locales replace every message's text, of every type, for tools:
//! [`Locale::Identity`] shows each message's key (`⟦KitMessage::Page(3)⟧`),
//! so scripts read keys and a literal that never went through a message
//! stands out; [`Locale::Pseudo`] shows accented, 40% longer English, to
//! test layout under translation. Neither is ever a default.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::components::IconName;
use crate::name::Message;

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;
use crate::open_enum;
use crate::messages;

/// A text a message has beside its value, translated with it (Fluent's
/// attributes): what a control shows or says apart from its label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MessagePart {
    /// What a tooltip says.
    Tooltip,
    /// The accessible name, where it differs from the value shown.
    Label,
    /// The accessible description.
    Description,
    /// What an empty field shows.
    Placeholder,
    /// The key that activates it, in this language.
    AccessKey,
}

impl MessagePart {
    /// Every part, in that order.
    pub const ALL: [MessagePart; 5] = [MessagePart::Tooltip, MessagePart::Label, MessagePart::Description, MessagePart::Placeholder, MessagePart::AccessKey];

    /// Its name in keys and resource files: `tooltip`, `access-key`.
    pub const fn name(self) -> &'static str {
        match self {
            MessagePart::Tooltip => "tooltip",
            MessagePart::Label => "label",
            MessagePart::Description => "description",
            MessagePart::Placeholder => "placeholder",
            MessagePart::AccessKey => "access-key",
        }
    }
}

/// Text for the messages of type `M`.
pub trait Strings<M>: 'static {
    /// The text for `message`.
    fn text(&self, message: &M) -> String;

    /// One of `message`'s other texts ([`MessagePart`]); `None` where
    /// these strings have none for it, and what they are over answers.
    fn part(&self, _message: &M, _part: MessagePart) -> Option<String> { None }

    /// Whether this has text for `message` (by default, every message):
    /// strings that answer only some messages pass the rest to what they
    /// inherit.
    fn has(&self, _message: &M) -> bool { true }

    /// The stamp each of its entries records (`#[from(..)]` in
    /// `translations!`): the schema stamp of the English it was translated
    /// from, by message path. [`stale`] compares them with today's.
    fn stamps(&self) -> Vec<(&'static str, u32)> { Vec::new() }

    /// The language these strings are in (`as "de"` in `translations!`);
    /// `None` for the messages' own English. A subtree given a translation
    /// is in its language: a message type shown there with no strings in
    /// it is [`untranslated`].
    fn language(&self) -> Option<&'static str> { None }
}

/// The language a subtree's translations are in, where one is provided.
pub(crate) struct Language(pub(crate) &'static str);

/// A translation of one message type into one language: what
/// `translations!` makes, and what [`language_pack!`](crate::language_pack) bundles.
pub trait Translation: Strings<Self::Message> + Sized {
    /// The message type it translates.
    type Message: Message;
    /// The language it is in, as a BCP 47 tag (`"de"`).
    const LANGUAGE: &'static str;
}

/// Whether text in `language` (a BCP 47 tag) runs right to left: its
/// primary subtag is one of the right-to-left languages in use.
pub fn right_to_left(language: &str) -> bool {
    let mut subtags = language.split(['-', '_']);
    let primary = subtags.next().unwrap_or("");
    if let Some(script) = subtags.next().filter(|s| s.len() == 4 && s.bytes().all(|c| c.is_ascii_alphabetic())) {
        return ["Arab", "Hebr", "Syrc", "Thaa", "Nkoo", "Adlm", "Rohg", "Samr", "Mand"].iter().any(|s| script.eq_ignore_ascii_case(s));
    }
    matches!(primary, "ar" | "he" | "iw" | "fa" | "ur" | "ps" | "sd" | "ug" | "yi" | "dv" | "ckb" | "syr")
}

/// One language's translations of an app's message types, provided
/// together: `env::refine(env::Translation, German, app)`. Every
/// translation in it must be in the same language (checked when it
/// compiles).
///
/// ```ignore
/// craft_ui::translations! { pub GermanMsg for Msg as "de" { .. } }
/// craft_ui::translations! { pub GermanPrio for Prio as "de" { .. } }
/// craft_ui::language_pack! { pub German = GermanMsg, GermanPrio }
/// ```
#[macro_export]
macro_rules! language_pack {
    ($(#[$meta:meta])* $vis:vis $name:ident = $first:path $(, $rest:path)* $(,)?) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default)]
        $vis struct $name;
        $(const _: () = ::core::assert!(
            $crate::__private::same_str(<$first as $crate::strings::Translation>::LANGUAGE, <$rest as $crate::strings::Translation>::LANGUAGE),
            ::core::concat!("every translation in `", ::core::stringify!($name), "` must be in one language: `", ::core::stringify!($rest), "` is not in `", ::core::stringify!($first), "`'s")
        );)*
        impl $crate::env::Refine<$crate::env::Translation> for $name {
            fn refine_in<'b>(self, _base: ::core::option::Option<$crate::inherit::Inherit<()>>, children: impl ::core::ops::FnOnce(&mut $crate::rx::Ui<'b>) -> $crate::rx::View<'b> + 'b) -> $crate::rx::View<'b> {
                $crate::language_pack!(@nest children; $first $(, $rest)*)
            }
        }
    };
    (@nest $children:ident; $one:path) => {
        $crate::env::refine($crate::env::Messages::<<$one as $crate::strings::Translation>::Message>::KEY, $one, $children)
    };
    (@nest $children:ident; $one:path, $($rest:path),+) => {
        $crate::env::refine($crate::env::Messages::<<$one as $crate::strings::Translation>::Message>::KEY, $one, move |_| $crate::language_pack!(@nest $children; $($rest),+))
    };
}

/// A message enum for another crate's enum (a backend's `Priority`): each
/// of its values to the message of the same name, as `From`, in a match
/// that stops compiling when the other enum gains a value. The other
/// enum stays free of the UI; the app shows `PrioMsg::from(&p)`.
///
/// ```ignore
/// #[messages]
/// pub enum PrioMsg { #[text("Low")] Low, #[text("High")] High }
/// craft_ui::messages_for! { backend::Priority => PrioMsg { Low, High } }
/// ```
#[macro_export]
macro_rules! messages_for {
    ($other:path => $msg:ident { $($variant:ident),* $(,)? }) => {
        impl ::core::convert::From<&$other> for $msg {
            fn from(value: &$other) -> Self {
                #[allow(unused_imports)]
                use $other as __Other;
                match value { $(__Other::$variant => $msg::$variant,)* }
            }
        }
        impl ::core::convert::From<$other> for $msg {
            fn from(value: $other) -> Self { <$msg as ::core::convert::From<&$other>>::from(&value) }
        }
    };
}

/// A message type shown, in a subtree of some language, with no strings
/// in that language ([`untranslated`]): its English was shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Untranslated {
    /// The subtree's language (`"de"`).
    pub language: &'static str,
    type_id: core::any::TypeId,
    type_name: &'static str,
}

impl Untranslated {
    /// Whether it is the message type `M`.
    pub fn is<M: 'static>(&self) -> bool { self.type_id == core::any::TypeId::of::<M>() }
    /// The message type's name, for a report.
    pub fn type_name(&self) -> &'static str { self.type_name }
}

crate::local::app_local! {
    static UNTRANSLATED: core::cell::RefCell<Vec<Untranslated>> = core::cell::RefCell::new(Vec::new());
}

/// Each message type shown, so far, in a subtree whose language it has
/// no strings for (an app translated `Msg` to German but not `Prio`):
/// each once per language, logged when first seen. A test asserts what
/// it expects here.
pub fn untranslated() -> Vec<Untranslated> { UNTRANSLATED.with(|u| u.borrow().clone()) }

/// Forget what [`untranslated`] has recorded.
pub fn clear_untranslated() { UNTRANSLATED.with(|u| u.borrow_mut().clear()) }

/// Records `M` as untranslated if the subtree being built has a language
/// that `strings` (what `M` resolved to there) are not in.
fn check_language<M: 'static>(strings: Option<&SharedStrings<M>>) {
    let Some(want) = crate::rx::with_context::<Language, _>(|l| l.0).or_else(locales::active_tag) else { return };
    if strings.and_then(|s| s.language()) == Some(want) { return; }
    let seen = Untranslated { language: want, type_id: core::any::TypeId::of::<M>(), type_name: core::any::type_name::<M>() };
    UNTRANSLATED.with(|u| {
        let mut u = u.borrow_mut();
        if !u.contains(&seen) {
            crate::log::warn(alloc::format!("{} has no {want} strings: its English is shown", seen.type_name));
            u.push(seen);
        }
    });
}

/// The messages whose English changed since `strings` translated them:
/// entries whose recorded stamp (`#[from(..)]`) is not the schema's now.
/// The translation keeps being shown (better than English) until a
/// translator reviews it and the stamp is written again ([`lock::stamp_file`]).
pub fn stale<M: Message, S: Strings<M>>(strings: &S) -> Vec<&'static str> {
    let schema = M::schema();
    strings.stamps().iter().filter_map(|(path, stamp)| {
        let name = path.rsplit("::").next().unwrap_or(path).trim();
        let now = schema.iter().find(|s| s.name == name)?;
        (now.stamp != *stamp).then_some(now.name)
    }).collect()
}

/// Shared strings for `M`: what a provider resolves to, and a
/// `Terminal::Value` for `env::refine_from`.
pub type SharedStrings<M> = Rc<dyn Strings<M>>;

/// `own` over `base`: `own`'s text where it has one, `base`'s otherwise.
struct Layered<M> {
    base: SharedStrings<M>,
    own: SharedStrings<M>,
}

impl<M: 'static> Strings<M> for Layered<M> {
    fn text(&self, message: &M) -> String {
        if self.own.has(message) { self.own.text(message) } else { self.base.text(message) }
    }
    fn part(&self, message: &M, part: MessagePart) -> Option<String> {
        let own = if self.own.has(message) { self.own.part(message, part) } else { None };
        own.or_else(|| self.base.part(message, part))
    }
    fn has(&self, message: &M) -> bool { self.own.has(message) || self.base.has(message) }
    fn language(&self) -> Option<&'static str> { self.own.language().or_else(|| self.base.language()) }
}

/// The messages' own English.
#[derive(Clone, Copy, Debug, Default)]
pub struct English;

impl<M: Message> Strings<M> for English {
    fn text(&self, message: &M) -> String {
        message.english_marked()
    }
    fn part(&self, message: &M, part: MessagePart) -> Option<String> {
        message.english_part(part)
    }
}

/// Which text messages show: their [`Strings`], or one of the two tool
/// locales, for every message type at once.
#[open_enum]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Locale {
    /// Each message through the nearest `Strings` for its type.
    #[default]
    Translated,
    /// Each message's key, `⟦KitMessage::Page(3)⟧`: for scripts, and to
    /// find text that never went through a message.
    Identity,
    /// Accented English about 40% longer, `[Ćĺôšé ~~~~]`: for layout.
    Pseudo,
    /// The pseudo-text shown right to left (in a right-to-left override, as
    /// Android's `ar-XB`): for mirrored layout, with the window's direction
    /// set from it (`Locale::dir`).
    PseudoRtl,
}

impl Locale {
    /// Which way text in this locale runs: hosts lay out the window this way.
    pub fn dir(self) -> crate::style::Dir {
        if self == Locale::PseudoRtl { crate::style::Dir::Rtl } else { crate::style::Dir::Ltr }
    }
}

crate::local::app_local! {
    static LOCALE: Cell<Locale> = Cell::new(Locale::Translated);
}

/// Show every message in `locale` from now on (text already shown keeps
/// its text). A tool locale logs a warning: screen readers would read keys.
pub(crate) fn set_locale(locale: Locale) {
    if locale != Locale::Translated {
        crate::log::warn(alloc::format!("the {locale:?} locale is active: messages show keys or pseudo-text, not translations"));
    }
    LOCALE.with(|cell| cell.set(locale));
    crate::rx::env::changed(crate::rx::env::Env::Settings);
}

/// The locale messages are shown in.
pub fn locale() -> Locale {
    note_locale_read();
    LOCALE.with(Cell::get)
}

/// The strings provider for `M` in a subtree (`crate::inherit::Node`).
struct Installed<M>(crate::inherit::Node<SharedStrings<M>>);

/// The strings for `M` installed where a subtree is being built, if any.
pub(crate) fn installed_strings<M: Message>() -> Option<SharedStrings<M>> {
    crate::rx::with_context::<Installed<M>, _>(|installed| installed.0.resolved.clone()).or_else(locales::active_strings::<M>)
}

/// Strings for `M` over what the new API's context has above
/// (`env::refine(env::Messages::<M>::KEY, ..)`): the value to provide.
pub(crate) fn rx_strings_node<M: Message>(inherit: Option<crate::inherit::Inherit<SharedStrings<M>>>, strings: SharedStrings<M>, scope: bool) -> impl core::any::Any {
    let above = crate::rx::context::<Installed<M>>().map(|installed| installed.0.clone());
    let root = crate::env::window_value::<crate::env::Messages<M>>().unwrap_or_else(|| Rc::new(English) as SharedStrings<M>);
    let root = locales::refinement_base(root);
    Installed::<M>(crate::inherit::Node::under(above.as_ref(), inherit, root, None, scope, |base| {
        Rc::new(Layered { base, own: strings }) as SharedStrings<M>
    }))
}




/// `message`'s text where it is shown: in a tool locale, its key or
/// pseudo-text; else through the nearest [`Strings`] for its type (in the
/// scope running now), else its English.
pub fn text<M: Message>(message: &M) -> String {
    strip_isolates(&marked_text(message)).0
}

/// One of `message`'s other texts where it is shown ([`MessagePart`]): as
/// [`text`] finds its value, falling back to its English. `None` when the
/// message has no such text.
pub fn part<M: Message>(message: &M, part: MessagePart) -> Option<String> {
    marked_part(message, part).map(|marked| strip_isolates(&marked).0)
}

/// A message's other text with its inserted values marked for isolation.
#[doc(hidden)]
pub fn marked_part<M: Message>(message: &M, part: MessagePart) -> Option<String> {
    let english = message.english_part(part)?;
    Some(match locale() {
        Locale::Identity => alloc::format!("⟦{}.{}⟧", message.encode(), part.name()),
        Locale::Pseudo => pseudo(&english),
        Locale::PseudoRtl => alloc::format!("\u{202E}{}\u{202C}", pseudo(&english)),
        _ => {
            let strings = installed_strings::<M>().or_else(crate::env::window_value::<crate::env::Messages<M>>);
            if strings.is_none() && let Some(text) = message.child_translation(Some(part)) { return Some(text); }
            check_language(strings.as_ref());
            strings.and_then(|strings| strings.part(message, part)).unwrap_or(english)
        }
    })
}

/// `template` with each `{0}`, `{1}`, … or `{date}` replaced by that
/// argument's text (`{{` and `}}` are braces): how a message's texts are
/// filled.
#[doc(hidden)]
pub fn fill(template: &str, args: &[Arg]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let mut name = String::new();
                for c in chars.by_ref() {
                    if c == '}' { break; }
                    name.push(c);
                }
                if let Some(arg) = arg(args, &name) {
                    out.push_str(&arg.text);
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// `value` marked as an inserted value of a message: right-to-left text in
/// it (a name, say) does not reorder the sentence around it. The marks are
/// removed before the text is shown; the range they cover is isolated by
/// bidi, as U+2068 and U+2069 would, but the shown, read and copied text
/// has no such characters (Fluent's isolation marks leak into all three).
/// The English arms of [`#[messages]`](crate::messages) mark every argument;
/// translations call this for theirs.
pub fn isolate(value: impl AsRef<str>) -> String {
    alloc::format!("\u{2068}{}\u{2069}", value.as_ref())
}

/// Text without its isolation marks (U+2068 … U+2069), and the byte ranges
/// they marked.
#[doc(hidden)]
pub fn strip_isolates(marked: &str) -> (String, Vec<(u32, u32)>) {
    let mut out = String::with_capacity(marked.len());
    let mut ranges = Vec::new();
    let mut open: Vec<u32> = Vec::new();
    for ch in marked.chars() {
        match ch {
            '\u{2068}' => open.push(out.len() as u32),
            '\u{2069}' => if let Some(start) = open.pop() {
                // Nested marks: the outer range covers the inner one.
                if open.is_empty() && start < out.len() as u32 { ranges.push((start, out.len() as u32)); }
            },
            _ => out.push(ch),
        }
    }
    (out, ranges)
}

/// `text` with U+2068 … U+2069 around each of `ranges` (the inverse of
/// [`strip_isolates`]).
pub(crate) fn mark_isolates(text: &str, ranges: &[(u32, u32)]) -> String {
    let mut out = String::with_capacity(text.len() + ranges.len() * 6);
    let mut at = 0;
    for &(a, b) in ranges {
        let (a, b) = (a as usize, b as usize);
        out.push_str(&text[at..a]);
        out.push('\u{2068}');
        out.push_str(&text[a..b]);
        out.push('\u{2069}');
        at = b;
    }
    out.push_str(&text[at..]);
    out
}

/// A message's text with its inserted values marked for isolation.
#[doc(hidden)]
pub fn marked_text<M: Message>(message: &M) -> String {
    match locale() {
        Locale::Identity => alloc::format!("⟦{}⟧", message.encode()),
        Locale::Pseudo => pseudo(&message.english_marked()),
        Locale::PseudoRtl => alloc::format!("\u{202E}{}\u{202C}", pseudo(&message.english_marked())),
        _ => {
            let strings = installed_strings::<M>().or_else(crate::env::window_value::<crate::env::Messages<M>>);
            if strings.is_none() && let Some(text) = message.child_translation(None) { return text; }
            check_language(strings.as_ref());
            match strings {
                Some(strings) => strings.text(message),
                None => message.english_marked(),
            }
        }
    }
}

/// The text of a message shown in the identity locale (`⟦…⟧`), as its key.
pub fn identity_key(text: &str) -> Option<&str> {
    let key = text.strip_prefix('⟦')?.strip_suffix('⟧')?;
    // One key, not several run together (`⟦A⟧ ⟦B⟧`); its arguments may be
    // the texts of messages (`⟦Name("⟦Red⟧")⟧`).
    let mut depth = 0usize;
    for c in key.chars() {
        match c {
            '⟦' => depth += 1,
            '⟧' => depth = depth.checked_sub(1)?,
            _ => {}
        }
    }
    (depth == 0).then_some(key)
}

/// `english` accented and padded about 40% longer, in brackets.
pub fn pseudo(english: &str) -> String {
    let mut out = String::from("[");
    let mut letters = 0usize;
    for c in english.chars() {
        let accented = match c {
            'a' => 'á', 'e' => 'é', 'i' => 'ĩ', 'o' => 'ô', 'u' => 'ü', 'c' => 'ć', 'l' => 'ĺ', 'n' => 'ñ', 's' => 'š', 'y' => 'ý', 'z' => 'ž',
            'A' => 'Å', 'E' => 'É', 'I' => 'Ĩ', 'O' => 'Ö', 'U' => 'Û', 'C' => 'Ć', 'N' => 'Ñ', 'S' => 'Š', 'Y' => 'Ý', 'Z' => 'Ž',
            other => other,
        };
        letters += 1;
        out.push(accented);
    }
    // The padding comes in words, as a longer translation does: one run
    // that never wraps would be a test of the padding, not of the layout.
    out.push(' ');
    for i in 0..(letters * 2).div_ceil(5).max(1) {
        if i > 0 && i % 6 == 0 { out.push(' '); }
        out.push('~');
    }
    out.push(']');
    out
}

/// A message's argument: shown in its English, and part of its key.
pub trait MessageArg: Sized {
    /// As the English of a message shows it.
    fn english(&self) -> String;
    /// The number it is, when it is one: what a translation selects a
    /// plural form by ([`crate::intl::plural`]).
    fn quantity(&self) -> Option<crate::intl::Quantity> { None }
    /// Which case it is, for a translation's `select!`: a message enum's
    /// variant name, a string itself; `None` for a number.
    fn case(&self) -> Option<String> { None }
    /// Its part of a message's key: stable, not `Debug`.
    fn encode(&self) -> String;
    /// From its part of a key.
    fn decode(key: &str) -> Option<Self>;
}

/// One argument of a message as a translation reads it: its text where
/// the message is shown (marked for isolation), and its number when it is
/// one. What compiled resources (`craft_ui_strings`) are written against.
#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    /// Its text as shown in the message, marked for isolation.
    pub text: String,
    /// Its number, when it is one, for plural rules.
    pub quantity: Option<crate::intl::Quantity>,
    /// Its field's name, in a struct variant (`Due { date }`), or a
    /// term's (`-Brand`).
    pub name: Option<&'static str>,
    /// Which case it is ([`MessageArg::case`]), for `select!`.
    pub case: Option<String>,
}

impl Arg {
    /// The argument `value` gives.
    pub fn of<A: MessageArg>(value: &A) -> Self {
        Arg { text: isolate(value.english()), quantity: value.quantity(), name: None, case: value.case() }
    }

    /// A translation's term `name` (`-Brand`): its own words, not an
    /// inserted value.
    pub fn term(name: &'static str, text: &'static str) -> Self {
        Arg { text: String::from(text), quantity: None, name: Some(name), case: None }
    }

    /// A struct variant's field `name`.
    pub fn named<A: MessageArg>(name: &'static str, value: &A) -> Self {
        Arg { name: Some(name), ..Arg::of(value) }
    }
}

/// The argument a template names: `{0}` by position, `{date}` by field.
#[doc(hidden)]
pub fn arg<'a>(args: &'a [Arg], name: &str) -> Option<&'a Arg> {
    match name.parse::<usize>() {
        Ok(index) => args.get(index),
        Err(_) => args.iter().find(|a| a.name == Some(name)),
    }
}

/// Whether `template` is well formed for a message's arguments: a tuple
/// variant's (`names` empty) as `{N}` with `N < count`, a struct variant's
/// as `{field}` naming one of `names`; every other brace doubled.
/// `#[messages]` asserts it of each of a message's texts while the app is
/// built.
#[doc(hidden)]
pub const fn template_fits_args(template: &str, count: usize, names: &[&str]) -> bool {
    if names.is_empty() { return template_fits(template, count); }
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                i += 2;
                continue;
            }
            let mut j = i + 1;
            while j < bytes.len() && bytes[j] != b'}' { j += 1; }
            if j >= bytes.len() || !name_in(bytes, i + 1, j, names) { return false; }
            i = j + 1;
        } else if bytes[i] == b'}' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'}' {
                i += 2;
            } else {
                return false;
            }
        } else {
            i += 1;
        }
    }
    true
}

/// Whether a translation's `template` names only `names` (its pattern's
/// bindings) and `terms` (`{-Brand}`), and doubles its literal braces.
#[doc(hidden)]
pub const fn template_fits_terms(template: &str, names: &[&str], terms: &[(&str, &str)]) -> bool {
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' { i += 2; continue; }
            let mut j = i + 1;
            while j < bytes.len() && bytes[j] != b'}' { j += 1; }
            if j >= bytes.len() { return false; }
            let fits = if j > i + 1 && bytes[i + 1] == b'-' { term_in(bytes, i + 1, j, terms) } else if names.is_empty() { digits_only(bytes, i + 1, j) } else { name_in(bytes, i + 1, j, names) };
            if !fits { return false; }
            i = j + 1;
        } else if bytes[i] == b'}' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'}' { i += 2; } else { return false; }
        } else {
            i += 1;
        }
    }
    true
}

/// Whether `bytes[from..to]` is a term of `terms`.
const fn term_in(bytes: &[u8], from: usize, to: usize, terms: &[(&str, &str)]) -> bool {
    let mut n = 0;
    while n < terms.len() {
        let name = terms[n].0.as_bytes();
        if name.len() == to - from {
            let mut k = 0;
            while k < name.len() && name[k] == bytes[from + k] { k += 1; }
            if k == name.len() { return true; }
        }
        n += 1;
    }
    false
}

/// Whether `bytes[from..to]` is a position (`0`), as a tuple variant's
/// translation names its bindings positionally.
const fn digits_only(bytes: &[u8], from: usize, to: usize) -> bool {
    if from == to { return false; }
    let mut k = from;
    while k < to { if !bytes[k].is_ascii_digit() { return false; } k += 1; }
    true
}

/// Whether `bytes[from..to]` is one of `names`.
const fn name_in(bytes: &[u8], from: usize, to: usize, names: &[&str]) -> bool {
    let mut n = 0;
    while n < names.len() {
        let name = names[n].as_bytes();
        if name.len() == to - from {
            let mut k = 0;
            while k < name.len() && name[k] == bytes[from + k] { k += 1; }
            if k == name.len() { return true; }
        }
        n += 1;
    }
    false
}

/// Whether `name` is one of `names` (a struct variant's fields).
#[doc(hidden)]
pub const fn has_name(names: &[&str], name: &str) -> bool {
    name_in(name.as_bytes(), 0, name.len(), names)
}

/// Whether `template` is well formed for `count` arguments: each `{N}` has
/// `N < count`, and every other brace is doubled.
#[doc(hidden)]
pub const fn template_fits(template: &str, count: usize) -> bool {
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                i += 2;
                continue;
            }
            let (mut j, mut index, mut digits) = (i + 1, 0usize, 0usize);
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                index = index.saturating_mul(10).saturating_add((bytes[j] - b'0') as usize);
                j += 1;
                digits += 1;
            }
            if digits == 0 || j >= bytes.len() || bytes[j] != b'}' || index >= count {
                return false;
            }
            i = j + 1;
        } else if bytes[i] == b'}' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'}' {
                i += 2;
            } else {
                return false;
            }
        } else {
            i += 1;
        }
    }
    true
}

/// Whether two strings are equal, where `==` is not `const` yet.
#[doc(hidden)]
pub const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

macro_rules! number_args {
    ($($ty:ty),*) => {
        $(impl MessageArg for $ty {
            fn english(&self) -> String {
                alloc::format!("{self}")
            }

            fn quantity(&self) -> Option<crate::intl::Quantity> {
                Some(crate::intl::Quantity::from(*self))
            }

            fn encode(&self) -> String {
                alloc::format!("{self}")
            }

            fn decode(key: &str) -> Option<Self> {
                key.trim().parse().ok()
            }
        })*
    };
}

number_args!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

impl MessageArg for String {
    fn english(&self) -> String {
        self.clone()
    }

    fn case(&self) -> Option<String> {
        Some(self.clone())
    }

    /// Quoted, with `"` and `\` escaped.
    fn encode(&self) -> String {
        let mut out = String::from("\"");
        for c in self.chars() {
            if c == '"' || c == '\\' {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
        out
    }

    fn decode(key: &str) -> Option<Self> {
        let inner = key.trim().strip_prefix('"')?.strip_suffix('"')?;
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            out.push(if c == '\\' { chars.next()? } else { c });
        }
        Some(out)
    }
}

impl MessageArg for IconName {
    /// Its words: `ChevronDown` is "Chevron down".
    fn english(&self) -> String {
        let mut words = String::new();
        for (i, c) in self.name().chars().enumerate() {
            if c.is_uppercase() && i > 0 {
                words.push(' ');
            }
            words.push(if i > 0 { c.to_ascii_lowercase() } else { c });
        }
        words
    }

    fn encode(&self) -> String {
        alloc::format!("IconName::{}", self.name())
    }

    fn decode(key: &str) -> Option<Self> {
        let name = key.trim().strip_prefix("IconName::")?;
        IconName::all().iter().copied().find(|icon| icon.name() == name)
    }
}

/// A key's parts: `Ns::Variant(a, b)` is `("Variant", ["a", "b"])`, after
/// checking the namespace. Commas inside quotes and parentheses don't split.
#[doc(hidden)]
pub fn split_key<'k>(key: &'k str, namespace: &str) -> Option<(&'k str, Vec<&'k str>)> {
    let rest = key.trim().strip_prefix(namespace)?.strip_prefix("::")?;
    // A struct variant's: `Variant { field: value, .. }`, its parts
    // `field: value` (`named_part` takes them apart).
    let (variant, args) = match (rest.find('('), rest.find('{')) {
        (None, None) => return Some((rest, Vec::new())),
        (Some(paren), brace) if brace.is_none_or(|b| paren < b) => (&rest[..paren], rest[paren + 1..].strip_suffix(')')?),
        (_, Some(brace)) => (rest[..brace].trim_end(), rest[brace + 1..].trim_end().strip_suffix('}')?),
        _ => return None,
    };
    let mut parts = Vec::new();
    let (mut depth, mut quoted, mut escaped, mut start) = (0usize, false, false, 0usize);
    for (at, c) in args.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '(' | '{' if !quoted => depth += 1,
            ')' | '}' if !quoted => depth = depth.checked_sub(1)?,
            ',' if !quoted && depth == 0 => {
                parts.push(args[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    if !args.trim().is_empty() {
        parts.push(args[start..].trim());
    }
    Some((variant, parts))
}

/// A struct variant's key part `field: value`, when its field is `name`:
/// the value.
#[doc(hidden)]
pub fn named_part<'k>(part: &'k str, name: &str) -> Option<&'k str> {
    let (field, value) = part.split_once(':')?;
    (field.trim() == name).then(|| value.trim())
}

/// One message as a schema (`ui/docs/design/REDESIGN.md` 3.10, fix 5): what a lock file
/// records and a translation's stamp is checked against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schema {
    /// The variant's name.
    pub name: &'static str,
    /// How many arguments it has.
    pub arity: usize,
    /// A struct variant's field names, in order; empty otherwise.
    pub names: &'static [&'static str],
    /// Its English.
    pub english: &'static str,
    /// A hash of its English and its arguments' names: what a translation
    /// records as the text it was made from (`#[from(..)]`).
    pub stamp: u32,
    /// Its attributes as written, doc comments among them: the translator's
    /// note ([`Schema::note`]).
    pub attributes: &'static str,
    /// Its other texts' English, by part name (`Tooltip`).
    pub parts: &'static [(&'static str, &'static str)],
}

impl Schema {
    #[doc(hidden)]
    pub const fn new(name: &'static str, arity: usize, names: &'static [&'static str], english: &'static str, attributes: &'static str, parts: &'static [(&'static str, &'static str)]) -> Schema {
        Schema { name, arity, names, english, stamp: stamp(english, arity, names), attributes, parts }
    }

    /// Its doc comment: what a translator reads beside it.
    pub fn note(&self) -> String {
        let mut note = String::new();
        for attribute in self.attributes.split('\n') {
            let Some(literal) = attribute.trim().strip_prefix("doc = ") else { continue };
            // A doc comment reads back as a raw string (`r" text"`), a
            // `#[doc = "…"]` as a plain one.
            let (raw, literal) = match literal.strip_prefix('r') { Some(rest) => (true, rest.trim_matches('#')), None => (false, literal) };
            let Some(text) = literal.strip_prefix('"').and_then(|t| t.strip_suffix('"')) else { continue };
            if !note.is_empty() { note.push(' '); }
            if raw { note.push_str(text.trim()); } else { note.push_str(text.trim().replace("\\\"", "\"").as_str()); }
        }
        note
    }

    /// Its line in a lock file: `Due { date } "Due on {date}" #3f2a1b2c`.
    pub fn line(&self) -> String {
        let shape = if !self.names.is_empty() { alloc::format!(" {{ {} }}", self.names.join(", ")) } else if self.arity > 0 { alloc::format!("({})", self.arity) } else { String::new() };
        alloc::format!("{}{} {:?} #{:08x}", self.name, shape, self.english, self.stamp)
    }
}

/// FNV-1a over a message's English, its argument count and its field
/// names: changes when what a translator translated changes.
#[doc(hidden)]
pub const fn stamp(english: &str, arity: usize, names: &[&str]) -> u32 {
    let mut hash: u32 = 0x811c9dc5;
    let mut i = 0;
    let bytes = english.as_bytes();
    while i < bytes.len() { hash = (hash ^ bytes[i] as u32).wrapping_mul(0x01000193); i += 1; }
    hash = (hash ^ (arity as u32 + 0x100)).wrapping_mul(0x01000193);
    let mut n = 0;
    while n < names.len() {
        let name = names[n].as_bytes();
        let mut k = 0;
        while k < name.len() { hash = (hash ^ name[k] as u32).wrapping_mul(0x01000193); k += 1; }
        hash = (hash ^ 0x2c).wrapping_mul(0x01000193);
        n += 1;
    }
    hash
}

/// Message schemas on disk (`ui/docs/design/REDESIGN.md` 3.10, fix 5, layers 2 and 3).
#[cfg(feature = "std")]
pub mod lock;
/// Translations loaded at run time, migrated as they load.
mod catalog;
pub use catalog::{Catalog, validate_section};
mod locales;
pub use locales::{Locales, Namespace, check_catalog};
pub(crate) use locales::{has_locale_scope, locale_revision, track_locale_reads, note_locale_read};
/// Catalogs to and from XLIFF, for a translation vendor.
pub mod xliff;

/// What `#[messages]` makes of an enum: an implementation detail of the
/// attribute (see [`messages`](macro@crate::messages)).
#[doc(hidden)]
#[macro_export]
macro_rules! __messages {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident in $views:ident $(as $ns:literal)? {
            $(
                $(#[$vmeta:meta])*
                $variant:ident
                $( ( $($t:ty),* $(,)? ) )?
                $( { $($fname:ident : $fty:ty),* $(,)? } )?
                => $fmt:literal $( { $( $part:ident : $pfmt:literal ),* $(,)? } )?
            ),* $(,)?
        }
    ) => {
        $crate::__open_enum! {
            $(#[$meta])*
            #[derive(Clone, Debug, PartialEq, Eq, Hash)]
            $vis enum $name in $views {
                $( $(#[$vmeta])* $variant $( ( $($t),* ) )? $( { $($fname: $fty),* } )? ),*
            }
        }

        impl $name {
            /// The namespace of this enum's keys.
            pub const NAMESPACE: &'static str = $crate::__messages_ns!($name $(, $ns)?);

            /// This message's arguments, as a translation reads them: by
            /// position, and a struct variant's by field name too.
            #[doc(hidden)]
            pub fn __args(&self) -> $crate::__private::Vec<$crate::strings::Arg> {
                self.__parts().into_iter().map(|(_, arg)| arg).collect()
            }

            /// Each argument: its part of the key, and as a translation
            /// reads it.
            #[doc(hidden)]
            pub fn __parts(&self) -> $crate::__private::Vec<($crate::__private::String, $crate::strings::Arg)> {
                $crate::__messages_arms!(@parts self; $name; []; $( [$variant $( ( $($t),* ) )? $( { $($fname),* } )?] )*)
            }

            /// The name of this message's variant.
            #[doc(hidden)]
            pub fn __variant(&self) -> &'static str {
                match self {
                    $( $name::$variant { .. } => ::core::stringify!($variant), )*
                }
            }

            /// The English of the message named `variant`, its arguments as
            /// `{0}` or `{field}`: one row of the enum's table.
            #[doc(hidden)]
            pub const fn __template(variant: &str) -> &'static str {
                $(
                    if $crate::strings::str_eq(variant, ::core::stringify!($variant)) { return $fmt; }
                )*
                ""
            }

            /// The English of `part` of the message named `variant`: `None`
            /// when it has no such text.
            #[doc(hidden)]
            pub const fn __part_template(variant: &str, part: $crate::strings::MessagePart) -> ::core::option::Option<&'static str> {
                $(
                    if $crate::strings::str_eq(variant, ::core::stringify!($variant)) {
                        $( $(
                            if ::core::matches!(part, $crate::strings::MessagePart::$part) {
                                return ::core::option::Option::Some($pfmt);
                            }
                        )* )?
                        return ::core::option::Option::None;
                    }
                )*
                let _ = part;
                ::core::option::Option::None
            }

            /// How many arguments the message named `variant` has; `None`
            /// when there is none of that name. Compiled resources check
            /// their placeholders against it while they are built.
            #[doc(hidden)]
            pub const fn __arity(variant: &str) -> ::core::option::Option<usize> {
                $(
                    if $crate::strings::str_eq(variant, ::core::stringify!($variant)) {
                        return ::core::option::Option::Some(0usize $( $( + $crate::__messages_one!($t) )* )? $( $( + $crate::__messages_one!($fty) )* )?);
                    }
                )*
                ::core::option::Option::None
            }

            /// A struct variant's field names, in order; empty for a tuple
            /// or unit variant.
            #[doc(hidden)]
            pub const fn __names(variant: &str) -> &'static [&'static str] {
                $(
                    if $crate::strings::str_eq(variant, ::core::stringify!($variant)) {
                        return &[$( $( ::core::stringify!($fname) ),* )?];
                    }
                )*
                &[]
            }
        }

        // Each text names only arguments its message has, by position in
        // a tuple variant and by field in a struct variant.
        const _: () = {
            $(
                // The fields are in scope here. Looking them up by variant
                // name twice per row made checking large catalogs quadratic.
                let arity = 0usize $( $( + $crate::__messages_one!($t) )* )? $( $( + $crate::__messages_one!($fty) )* )?;
                let names: &[&str] = &[$( $( ::core::stringify!($fname) ),* )?];
                ::core::assert!(
                    $crate::strings::template_fits_args($fmt, arity, names),
                    ::core::concat!("the English of ", ::core::stringify!($variant), " names an argument the message does not have, or has a brace that is not doubled")
                );
                $( $(
                    ::core::assert!(
                        $crate::strings::template_fits_args($pfmt, arity, names),
                        ::core::concat!("the ", ::core::stringify!($part), " of ", ::core::stringify!($variant), " names an argument the message does not have, or has a brace that is not doubled")
                    );
                )* )?
            )*
        };

        impl ::core::convert::From<$name> for $crate::rx::View<'_> {
            fn from(message: $name) -> Self {
                Self::from($crate::rx::Text::from(message))
            }
        }

        impl $crate::name::Message for $name {
            fn english(&self) -> $crate::__private::String {
                $crate::strings::strip_isolates(&self.english_marked()).0
            }

            fn english_marked(&self) -> $crate::__private::String {
                $crate::strings::fill(Self::__template(self.__variant()), &self.__args())
            }

            fn arg_texts(&self) -> $crate::__private::Vec<$crate::__private::String> {
                self.__args().into_iter().map(|arg| arg.text).collect()
            }

            fn english_part(&self, part: $crate::strings::MessagePart) -> ::core::option::Option<$crate::__private::String> {
                match Self::__part_template(self.__variant(), part) {
                    ::core::option::Option::Some(template) => ::core::option::Option::Some($crate::strings::fill(template, &self.__args())),
                    ::core::option::Option::None => ::core::option::Option::None,
                }
            }

            fn variant_name(&self) -> &'static str { self.__variant() }

            fn catalog_key(&self) -> ::core::option::Option<(&'static str, &'static str)> {
                ::core::option::Option::Some((Self::NAMESPACE, self.__variant()))
            }

            fn args(&self) -> $crate::__private::Vec<$crate::strings::Arg> { self.__args() }

            fn namespaces() -> $crate::__private::Vec<$crate::strings::Namespace> {
                $crate::__private::Vec::from([$crate::strings::Namespace::of::<Self>(Self::NAMESPACE)])
            }

            fn schema() -> &'static [$crate::strings::Schema] {
                const SCHEMA: &[$crate::strings::Schema] = &[$(
                    $crate::strings::Schema::new(::core::stringify!($variant), 0usize $( $( + $crate::__messages_one!($t) )* )? $( $( + $crate::__messages_one!($fty) )* )?, &[$( $( ::core::stringify!($fname) ),* )?], $fmt, ::core::concat!($(::core::stringify!($vmeta), "\n"),*), &[$( $( (::core::stringify!($part), $pfmt) ),* )?]),
                )*];
                SCHEMA
            }

            fn encode(&self) -> $crate::__private::String {
                let variant = self.__variant();
                let encoded: $crate::__private::Vec<$crate::__private::String> = self.__parts().into_iter().map(|(key, _)| key).collect();
                $crate::strings::encode_key(Self::NAMESPACE, variant, $name::__names(variant), &encoded)
            }

            fn decode(key: &str) -> ::core::option::Option<Self> {
                let (variant, args) = $crate::strings::split_key(key, Self::NAMESPACE)?;
                $( $crate::__messages_arms!(@decode variant; args; $name; $variant $( ( $($t),* ) )? $( { $($fname : $fty),* } )?); )*
                ::core::option::Option::None
            }
        }

        impl $crate::strings::MessageArg for $name {
            fn english(&self) -> $crate::__private::String {
                $crate::strings::text(self)
            }

            fn case(&self) -> ::core::option::Option<$crate::__private::String> {
                ::core::option::Option::Some($crate::__private::String::from($crate::name::Message::variant_name(self)))
            }

            fn encode(&self) -> $crate::__private::String {
                $crate::name::Message::encode(self)
            }

            fn decode(key: &str) -> ::core::option::Option<Self> {
                <Self as $crate::name::Message>::decode(key)
            }
        }
    };
}

/// One, for each argument type counted.
#[doc(hidden)]
#[macro_export]
macro_rules! __messages_one {
    ($t:ty) => {
        1usize
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __messages_ns {
    ($name:ident) => {
        ::core::stringify!($name)
    };
    ($name:ident, $ns:literal) => {
        $ns
    };
}

/// The `match`es behind `#[messages]`: one arm per variant, a tuple
/// variant's fields bound to names from a pool, a struct variant's by
/// their own names, written `field: field` (a shorthand pattern would have
/// an editor's rename of the field rewrite the declaration as
/// `field: binding`).
#[doc(hidden)]
#[macro_export]
macro_rules! __messages_arms {
    // Each argument of a message: its part of the key, and as a
    // translation reads it. Keys and arguments are both made from these.
    (@parts $e:expr; $name:ident; [$($arms:tt)*];) => {
        match $e { $($arms)* }
    };
    (@parts $e:expr; $name:ident; [$($arms:tt)*]; [$v:ident] $($rest:tt)*) => {
        $crate::__messages_arms!(@parts $e; $name; [$($arms)* $name::$v => $crate::__private::Vec::new(),]; $($rest)*)
    };
    (@parts $e:expr; $name:ident; [$($arms:tt)*]; [$v:ident { $($f:ident),* }] $($rest:tt)*) => {
        $crate::__messages_arms!(@parts $e; $name; [$($arms)* $name::$v { $($f: $f),* } => $crate::__private::Vec::from([$(($crate::strings::MessageArg::encode($f), $crate::strings::Arg::named(::core::stringify!($f), $f))),*]),]; $($rest)*)
    };
    (@parts $e:expr; $name:ident; [$($arms:tt)*]; [$v:ident ( $($t:ty),* )] $($rest:tt)*) => {
        $crate::__messages_arms!(@parts_tuple $e; $name; [$($arms)*]; $v; [$($t),*]; []; [f0 f1 f2 f3 f4 f5 f6 f7]; $($rest)*)
    };
    (@parts_tuple $e:expr; $name:ident; [$($arms:tt)*]; $v:ident; []; [$($b:ident)*]; [$($pool:ident)*]; $($rest:tt)*) => {
        $crate::__messages_arms!(@parts $e; $name; [$($arms)* $name::$v($($b),*) => $crate::__private::Vec::from([$(($crate::strings::MessageArg::encode($b), $crate::strings::Arg::of($b))),*]),]; $($rest)*)
    };
    (@parts_tuple $e:expr; $name:ident; [$($arms:tt)*]; $v:ident; [$t:ty $(, $tr:ty)*]; [$($b:ident)*]; [$p:ident $($pool:ident)*]; $($rest:tt)*) => {
        $crate::__messages_arms!(@parts_tuple $e; $name; [$($arms)*]; $v; [$($tr),*]; [$($b)* $p]; [$($pool)*]; $($rest)*)
    };

    (@decode $variant:ident; $args:ident; $name:ident; $v:ident) => {
        if $variant == ::core::stringify!($v) && $args.is_empty() {
            return ::core::option::Option::Some($name::$v);
        }
    };
    (@decode $variant:ident; $args:ident; $name:ident; $v:ident { $($f:ident : $fty:ty),* }) => {
        if $variant == ::core::stringify!($v) && $args.len() == [$(::core::stringify!($f)),*].len() {
            let mut parts = $args.iter();
            return ::core::option::Option::Some($name::$v { $($f: <$fty as $crate::strings::MessageArg>::decode($crate::strings::named_part(parts.next()?, ::core::stringify!($f))?)?),* });
        }
    };
    (@decode $variant:ident; $args:ident; $name:ident; $v:ident ( $($t:ty),* )) => {
        if $variant == ::core::stringify!($v) && $args.len() == [$(::core::stringify!($t)),*].len() {
            let mut parts = $args.iter();
            return ::core::option::Option::Some($name::$v($(<$t as $crate::strings::MessageArg>::decode(parts.next()?)?),*));
        }
    };
}

/// A translation written where the editor sees it (`ui/docs/design/REDESIGN.md` 3.10,
/// fix 2): each entry is a real pattern of the message enum, so renaming a
/// variant or a field in the editor (rust-analyzer's rename) edits every
/// language's file, and "find references" on a variant lists its text in
/// each. It makes a unit struct implementing [`Strings`] for the enum.
///
/// ```
/// #[craft_ui::messages]
/// pub enum TaskMsg {
///     #[text("Tasks")] Title,
///     #[text("Due on {date}")] Due { date: String },
///     #[text("{count} open tasks", Tooltip = "Tasks left: {count}")] Open { count: u32 },
/// }
/// craft_ui::translations! { pub German for TaskMsg as "de" {
///     TaskMsg::Title => "Aufgaben",
///     TaskMsg::Due { date: d } => "Fällig am {d}",
///     TaskMsg::Open { count: n } => plural!(n, one: "{n} offene Aufgabe", other: "{n} offene Aufgaben") { Tooltip: "Noch {n}" },
/// }}
/// use craft_ui::strings::{Strings, strip_isolates};
/// assert_eq!(strip_isolates(&German.text(&TaskMsg::Due { date: "3. Mai".into() })).0, "Fällig am 3. Mai");
/// assert_eq!(strip_isolates(&German.text(&TaskMsg::Open { count: 1 })).0, "1 offene Aufgabe");
/// assert_eq!(strip_isolates(&German.text(&TaskMsg::Open { count: 4 })).0, "4 offene Aufgaben");
/// ```
///
/// An entry binds each field it uses as `field: binding`, and its texts
/// name the bindings (`{d}`): a rename of the field then edits `date:`
/// and leaves the binding and the text alone. A text is a string literal,
/// or `plural!(binding, one: "…", other: "…")` chosen by the language's
/// plural rules (`zero`, `one`, `two`, `few`, `many`, `other`; `other` is
/// required), or `select!(binding, Case: "…", other: "…")` chosen by the
/// argument's case: a message enum's variant (`She`), a string's value;
/// `other` takes the rest and is required. A block may open with its
/// terms, words its texts share (a product's name, the language's word for
/// a thing), named in texts as `{-Brand}`:
///
/// ```
/// #[craft_ui::messages]
/// pub enum Shop { #[text("Welcome to Nimbus")] Welcome }
/// craft_ui::translations! { pub German for Shop as "de" {
///     terms { Brand: "Nimbus" }
///     Shop::Welcome => "Willkommen bei {-Brand}",
/// }}
/// # use craft_ui::strings::{Strings, strip_isolates};
/// assert_eq!(strip_isolates(&German.text(&Shop::Welcome)).0, "Willkommen bei Nimbus");
/// ```
///
/// Other texts of a message (`{ Tooltip: "…" }`) follow its main one. A
/// missing message, a text naming no binding or no term, and a shorthand
/// field (`Due { date }`) are compile errors:
///
/// ```compile_fail
/// #[craft_ui::messages]
/// pub enum Shop { #[text("Welcome to Nimbus")] Welcome }
/// craft_ui::translations! { pub German for Shop as "de" {
///     Shop::Welcome => "Willkommen bei {-Brand}",
/// }}
/// ```
///
///
/// ```compile_fail
/// #[craft_ui::messages]
/// pub enum TaskMsg { #[text("Due on {date}")] Due { date: String } }
/// craft_ui::translations! { pub German for TaskMsg as "de" {
///     TaskMsg::Due { date } => "Fällig am {date}",
/// }}
/// ```
#[macro_export]
macro_rules! translations {
    ($(#[$meta:meta])* $vis:vis $name:ident for $msg:ident as $lang:literal { terms { $($term:ident : $tt:literal),* $(,)? } $($entries:tt)* }) => {
        $crate::translations!(@with [$((::core::concat!("-", ::core::stringify!($term)), $tt)),*] $(#[$meta])* $vis $name for $msg as $lang { $($entries)* });
    };
    ($(#[$meta:meta])* $vis:vis $name:ident for $msg:ident as $lang:literal { $($entries:tt)* }) => {
        $crate::translations!(@with [] $(#[$meta])* $vis $name for $msg as $lang { $($entries)* });
    };
    (@with [$($terms:tt)*] $(#[$meta:meta])* $vis:vis $name:ident for $msg:ident as $lang:literal { $($entries:tt)* }) => {
        $(#[$meta])*
        $vis struct $name;

        impl $name {
            /// Its terms (`-Brand`) and their words.
            #[doc(hidden)]
            pub const __TERMS: &'static [(&'static str, &'static str)] = &[$($terms)*];
        }

        impl $crate::strings::Strings<$msg> for $name {
            fn text(&self, message: &$msg) -> $crate::__private::String {
                $crate::__translations!(@text message; $lang, $name; []; $($entries)*)
            }

            fn part(&self, message: &$msg, part: $crate::strings::MessagePart) -> ::core::option::Option<$crate::__private::String> {
                // Unused when no entry has a part of its own.
                let _ = &part;
                $crate::__translations!(@part message; part; $lang, $name; []; $($entries)*)
            }

            fn stamps(&self) -> $crate::__private::Vec<(&'static str, u32)> {
                $crate::__private::Vec::from($crate::__translations!(@stamps []; $($entries)*))
            }

            fn language(&self) -> ::core::option::Option<&'static str> { ::core::option::Option::Some($lang) }
        }

        impl $crate::strings::Translation for $name {
            type Message = $msg;
            const LANGUAGE: &'static str = $lang;
        }
    };
}

/// The arms behind `translations!`, munched one entry at a time.
#[doc(hidden)]
#[macro_export]
macro_rules! __translations {
    // A shorthand field: the editor's rename would miss its text.
    (@text $m:ident; $lang:literal, $tn:ident; [$($arms:tt)*]; $(#[from($st:expr)])? $($seg:ident)::+ { $($f:ident),+ $(,)? } => $($rest:tt)*) => {
        ::core::compile_error!(::core::concat!("write each field as `field: binding` (`", ::core::stringify!($($seg)::+), " { ", $(::core::stringify!($f), ": ", ::core::stringify!($f), ", ",)+ "}`), so an editor's rename of the field reaches this file"))
    };
    (@part $m:ident; $p:ident; $lang:literal, $tn:ident; [$($arms:tt)*]; $(#[from($st:expr)])? $($seg:ident)::+ { $($f:ident),+ $(,)? } => $($rest:tt)*) => {
        ::core::option::Option::None
    };
    (@stamps [$($acc:tt)*]; $(#[from($st:expr)])? $($seg:ident)::+ { $($f:ident),+ $(,)? } => $($rest:tt)*) => {
        []
    };

    // Stamps: the entries that record the English they were made from.
    (@stamps [$($acc:tt)*];) => {
        [$($acc)*]
    };
    (@stamps [$($acc:tt)*]; #[from($st:expr)] $($seg:ident)::+ $( ( $($b:ident),* ) )? $( { $($f:ident : $fb:ident),* $(,)? } )? => $t:tt $( ! ($($targs:tt)*) )? $( { $($part:ident : $pt:tt $( ! ($($ptargs:tt)*) )?),* $(,)? } )? $(, $($rest:tt)*)?) => {
        $crate::__translations!(@stamps [$($acc)* (::core::stringify!($($seg)::+), $st),]; $($($rest)*)?)
    };
    (@stamps [$($acc:tt)*]; $($seg:ident)::+ $( ( $($b:ident),* ) )? $( { $($f:ident : $fb:ident),* $(,)? } )? => $t:tt $( ! ($($targs:tt)*) )? $( { $($part:ident : $pt:tt $( ! ($($ptargs:tt)*) )?),* $(,)? } )? $(, $($rest:tt)*)?) => {
        $crate::__translations!(@stamps [$($acc)*]; $($($rest)*)?)
    };

    // Text: the match, once every entry is an arm.
    (@text $m:ident; $lang:literal, $tn:ident; [$($arms:tt)*];) => {
        match $m { $($arms)* }
    };
    (@text $m:ident; $lang:literal, $tn:ident; [$($arms:tt)*]; $(#[from($st:expr)])? $($seg:ident)::+ $( ( $($b:ident),* ) )? $( { $($f:ident : $fb:ident),* $(,)? } )? => $t:tt $( ! ($($targs:tt)*) )? $( { $($part:ident : $pt:tt $( ! ($($ptargs:tt)*) )?),* $(,)? } )? $(, $($rest:tt)*)?) => {
        $crate::__translations!(@text $m; $lang, $tn; [$($arms)*
            $($seg)::+ $( ( $($b),* ) )? $( { $($f: $fb),* } )? => {
                let mut args: $crate::__private::Vec<$crate::strings::Arg> = $crate::__private::Vec::from([$($($crate::strings::Arg::named(::core::stringify!($b), $b)),*)? $($($crate::strings::Arg::named(::core::stringify!($fb), $fb)),*)?]);
                args.extend($tn::__TERMS.iter().map(|&(name, words)| $crate::strings::Arg::term(name, words)));
                $crate::__translations!(@fill args; $lang, $tn; [$($(::core::stringify!($b)),*)? $($(::core::stringify!($fb)),*)?]; $t $( ! ($($targs)*) )?)
            },
        ]; $($($rest)*)?)
    };
    (@parts $p:ident; $args:ident; $lang:literal, $tn:ident; $names:tt; $($part:ident : $pt:tt $( ! ($($ptargs:tt)*) )?),*) => {
        match $p {
            $( $crate::strings::MessagePart::$part => ::core::option::Option::Some($crate::__translations!(@fill $args; $lang, $tn; $names; $pt $( ! ($($ptargs)*) )?)), )*
            _ => ::core::option::Option::None,
        }
    };

    // Other texts: an arm per message that has some.
    (@part $m:ident; $p:ident; $lang:literal, $tn:ident; [$($arms:tt)*];) => {
        #[allow(unreachable_patterns)]
        match $m { $($arms)* _ => ::core::option::Option::None }
    };
    (@part $m:ident; $p:ident; $lang:literal, $tn:ident; [$($arms:tt)*]; $(#[from($st:expr)])? $($seg:ident)::+ $( ( $($b:ident),* ) )? $( { $($f:ident : $fb:ident),* $(,)? } )? => $t:tt $( ! ($($targs:tt)*) )? $(, $($rest:tt)*)?) => {
        $crate::__translations!(@part $m; $p; $lang, $tn; [$($arms)*]; $($($rest)*)?)
    };
    (@part $m:ident; $p:ident; $lang:literal, $tn:ident; [$($arms:tt)*]; $(#[from($st:expr)])? $($seg:ident)::+ $( ( $($b:ident),* ) )? $( { $($f:ident : $fb:ident),* $(,)? } )? => $t:tt $( ! ($($targs:tt)*) )? { $($part:ident : $pt:tt $( ! ($($ptargs:tt)*) )?),* $(,)? } $(, $($rest:tt)*)?) => {
        $crate::__translations!(@part $m; $p; $lang, $tn; [$($arms)*
            $($seg)::+ $( ( $($b),* ) )? $( { $($f: $fb),* } )? => {
                let mut args: $crate::__private::Vec<$crate::strings::Arg> = $crate::__private::Vec::from([$($($crate::strings::Arg::named(::core::stringify!($b), $b)),*)? $($($crate::strings::Arg::named(::core::stringify!($fb), $fb)),*)?]);
                args.extend($tn::__TERMS.iter().map(|&(name, words)| $crate::strings::Arg::term(name, words)));
                $crate::__translations!(@parts $p; args; $lang, $tn; [$($(::core::stringify!($b)),*)? $($(::core::stringify!($fb)),*)?]; $($part : $pt $( ! ($($ptargs)*) )?),*)
            },
        ]; $($($rest)*)?)
    };

    // One text: a literal, or a choice by plural category.
    (@fill $args:ident; $lang:literal, $tn:ident; $names:tt; $t:literal) => {{
        const _: () = ::core::assert!($crate::strings::template_fits_terms($t, &$names, $tn::__TERMS), "a translation's text names a binding its pattern does not have, a term its translations do not define, or has a brace that is not doubled");
        $crate::strings::fill($t, &$args)
    }};
    (@fill $args:ident; $lang:literal, $tn:ident; $names:tt; plural ! ($n:ident, $($cat:ident : $ct:literal),+ $(,)?)) => {{
        const _: () = {
            $( ::core::assert!($crate::strings::template_fits_terms($ct, &$names, $tn::__TERMS), "a translation's text names a binding its pattern does not have, a term its translations do not define, or has a brace that is not doubled"); )+
            ::core::assert!($crate::strings::has_name(&[$(::core::stringify!($cat)),+], "other"), "a plural! needs an `other` text");
        };
        let category = $crate::strings::arg(&$args, ::core::stringify!($n)).and_then(|arg| arg.quantity.clone())
            .map_or($crate::intl::PluralCategory::Other, |quantity| $crate::intl::plural(&$crate::language!($lang), quantity));
        let texts: &[(&str, &str)] = &[$((::core::stringify!($cat), $ct)),+];
        let chosen = texts.iter().find(|(name, _)| $crate::strings::category_named(name) == ::core::option::Option::Some(category))
            .or_else(|| texts.iter().find(|(name, _)| *name == "other"))
            .map_or("", |(_, text)| text);
        $crate::strings::fill(chosen, &$args)
    }};
    (@fill $args:ident; $lang:literal, $tn:ident; $names:tt; select ! ($n:ident, $($case:ident : $ct:literal),+ $(,)?)) => {{
        const _: () = {
            $( ::core::assert!($crate::strings::template_fits_terms($ct, &$names, $tn::__TERMS), "a translation's text names a binding its pattern does not have, a term its translations do not define, or has a brace that is not doubled"); )+
            ::core::assert!($crate::strings::has_name(&[$(::core::stringify!($case)),+], "other"), "a select! needs an `other` text");
        };
        let case = $crate::strings::arg(&$args, ::core::stringify!($n)).and_then(|arg| arg.case.clone());
        let texts: &[(&str, &str)] = &[$((::core::stringify!($case), $ct)),+];
        let chosen = texts.iter().find(|(name, _)| case.as_deref().is_some_and(|case| $crate::strings::same_case(case, name)))
            .or_else(|| texts.iter().find(|(name, _)| *name == "other"))
            .map_or("", |(_, text)| text);
        $crate::strings::fill(chosen, &$args)
    }};
}

/// Whether a select's case names an argument's (`FirstTime`, `first-time`
/// and `first_time` are one case): letters alike in any case, `-` and `_`
/// left out.
#[doc(hidden)]
pub fn same_case(a: &str, b: &str) -> bool {
    let keep = |c: &char| *c != '-' && *c != '_';
    a.chars().filter(keep).map(|c| c.to_ascii_lowercase()).eq(b.chars().filter(keep).map(|c| c.to_ascii_lowercase()))
}

/// A message's key from its namespace, variant, field names (a struct
/// variant's; else empty) and its arguments' encoded parts:
/// `Ns::Variant`, `Ns::Variant(a, b)`, `Ns::Variant { f: a }`.
#[doc(hidden)]
pub fn encode_key(namespace: &str, variant: &str, names: &[&str], encoded: &[String]) -> String {
    if encoded.is_empty() { return alloc::format!("{namespace}::{variant}"); }
    if names.is_empty() { return alloc::format!("{namespace}::{variant}({})", encoded.join(", ")); }
    let fields: Vec<String> = names.iter().zip(encoded).map(|(name, part)| alloc::format!("{name}: {part}")).collect();
    alloc::format!("{namespace}::{variant} {{ {} }}", fields.join(", "))
}

/// A plural category by its name in `plural!` (`one`, `other`).
#[doc(hidden)]
pub fn category_named(name: &str) -> Option<crate::intl::PluralCategory> {
    use crate::intl::PluralCategory as P;
    Some(match name { "zero" => P::Zero, "one" => P::One, "two" => P::Two, "few" => P::Few, "many" => P::Many, "other" => P::Other, _ => return None })
}

/// Declare an app's root message enum, composing its features' enums: each
/// variant holds one child enum. Its text and key are the child's, and it
/// decodes a key by trying each child's namespace.
///
/// ```
/// #[craft_ui::messages]
/// pub enum IssueMsg { #[text("New issue")] NewIssue }
/// craft_ui::message_root! {
///     pub enum AppMessage { Kit(craft_ui::strings::KitMessage), Issues(IssueMsg) }
/// }
/// use craft_ui::name::Message;
/// assert_eq!(AppMessage::decode("IssueMsg::NewIssue"), Some(AppMessage::Issues(IssueMsg::NewIssue)));
/// ```
#[macro_export]
macro_rules! message_root {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident { $( $(#[$vmeta:meta])* $variant:ident ( $child:ty ) ),* $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        $vis enum $name { $( $(#[$vmeta])* $variant($child) ),* }

        impl ::core::convert::From<$name> for $crate::rx::View<'_> {
            fn from(message: $name) -> Self {
                Self::from($crate::rx::Text::from(message))
            }
        }

        impl $name {
            /// The schemas of every message family in this root.
            pub fn namespaces() -> $crate::__private::Vec<$crate::strings::Namespace> {
                <Self as $crate::name::Message>::namespaces()
            }

            /// Strict translation checks for tools and tests.
            pub fn check_catalog(tag: &str, source: &str) -> $crate::__private::Vec<$crate::__private::String> {
                $crate::strings::check_catalog::<Self>(tag, source)
            }
        }

        impl $crate::name::Message for $name {
            fn namespaces() -> $crate::__private::Vec<$crate::strings::Namespace> {
                let mut out = $crate::__private::Vec::new();
                $( out.extend(<$child as $crate::name::Message>::namespaces()); )*
                out
            }

            fn catalog_key(&self) -> ::core::option::Option<(&'static str, &'static str)> {
                match self { $( $name::$variant(child) => $crate::name::Message::catalog_key(child) ),* }
            }

            fn child_translation(&self, part: ::core::option::Option<$crate::strings::MessagePart>) -> ::core::option::Option<$crate::__private::String> {
                match self { $( $name::$variant(child) => match part {
                    ::core::option::Option::Some(p) => $crate::strings::marked_part(child, p),
                    ::core::option::Option::None => ::core::option::Option::Some($crate::strings::marked_text(child)),
                } ),* }
            }

            fn english_part(&self, part: $crate::strings::MessagePart) -> ::core::option::Option<$crate::__private::String> {
                match self { $( $name::$variant(child) => $crate::name::Message::english_part(child, part) ),* }
            }

            fn english(&self) -> $crate::__private::String {
                match self { $( $name::$variant(child) => $crate::name::Message::english(child) ),* }
            }

            fn english_marked(&self) -> $crate::__private::String {
                match self { $( $name::$variant(child) => $crate::name::Message::english_marked(child) ),* }
            }

            fn arg_texts(&self) -> $crate::__private::Vec<$crate::__private::String> {
                match self { $( $name::$variant(child) => $crate::name::Message::arg_texts(child) ),* }
            }

            fn encode(&self) -> $crate::__private::String {
                match self { $( $name::$variant(child) => $crate::name::Message::encode(child) ),* }
            }

            fn decode(key: &str) -> ::core::option::Option<Self> {
                $( if let ::core::option::Option::Some(child) = <$child as $crate::name::Message>::decode(key) {
                    return ::core::option::Option::Some($name::$variant(child));
                } )*
                ::core::option::Option::None
            }

            fn from_message(message: &dyn ::core::any::Any) -> ::core::option::Option<Self> {
                if let ::core::option::Option::Some(this) = message.downcast_ref::<Self>() {
                    return ::core::option::Option::Some(this.clone());
                }
                $( if let ::core::option::Option::Some(child) = <$child as $crate::name::Message>::from_message(message) {
                    return ::core::option::Option::Some($name::$variant(child));
                } )*
                ::core::option::Option::None
            }
        }
    };
}

/// Every word the kit shows; in German, [`KitGerman`]. A translation matches
/// [`KitMessage::as_exhaustive`] to be told when the kit adds one.
#[messages]
pub enum KitMessage {
    /// Closes a dialog, sheet or toast.
    #[text("Close")] Close,
    /// Clears a choice (a select's clear button).
    #[text("Clear")] Clear,
    /// Heading for a Markdown `[!NOTE]` alert.
    #[text("Note")] MarkdownNote,
    /// Heading for a Markdown `[!TIP]` alert.
    #[text("Tip")] MarkdownTip,
    /// Heading for a Markdown `[!IMPORTANT]` alert.
    #[text("Important")] MarkdownImportant,
    /// Heading for a Markdown `[!WARNING]` alert.
    #[text("Warning")] MarkdownWarning,
    /// Heading for a Markdown `[!CAUTION]` alert.
    #[text("Caution")] MarkdownCaution,
    /// A command palette's name.
    #[text("Commands")] Commands,
    /// A command palette's search field, while empty.
    #[text("Type a command or search…")] CommandSearch,
    /// A window's buttons.
    #[text("Minimize")] Minimize,
    /// A window's button that maximizes it.
    #[text("Maximize")] Maximize,
    /// A window's button that restores it from maximized.
    #[text("Restore")] Restore,
    /// A window's button that closes it.
    #[text("Close window")] CloseWindow,
    /// A handle between resizable panels.
    #[text("Resize")] ResizeHandle,
    /// A calendar's name.
    #[text("Calendar")] Calendar,
    /// A named calendar followed by the visible date range in its grid.
    #[text("{0}, {1}")] CalendarGridName(String, String),
    /// Names the current day in a calendar grid.
    #[text("Today, {0}")] TodayDate(String),
    /// A date picker's field while nothing is picked.
    #[text("Pick a date")] PickDate,
    /// The month of a date.
    #[text("Month")] DateMonth,
    /// The day of a date.
    #[text("Day")] DateDay,
    /// The year of a date.
    #[text("Year")] DateYear,
    /// An empty date field's month.
    #[text("mm")] DateMonthPlaceholder,
    /// An empty date field's day.
    #[text("dd")] DateDayPlaceholder,
    /// An empty date field's year.
    #[text("yyyy")] DateYearPlaceholder,
    /// A required date field's message.
    #[text("Enter a complete date.")] DateRequired,
    /// A required date range's message.
    #[text("Enter a complete date range.")] DateRangeRequired,
    /// The start of an editable date range.
    #[text("Start date")] StartDate,
    /// The end of an editable date range.
    #[text("End date")] EndDate,
    /// The first clock time in a date-and-time range picker.
    #[text("Start time")] StartTime,
    /// The last clock time in a date-and-time range picker.
    #[text("End time")] EndTime,
    /// Opens the calendar beside an editable date.
    #[text("Open calendar")] OpenCalendar,
    /// A sidebar's trigger, which opens and closes it.
    #[text("Toggle sidebar")] ToggleSidebar,
    /// A table's checkbox that checks every row.
    #[text("Select all rows")] SelectAllRows,
    /// A table row's checkbox.
    #[text("Select row")] SelectRow,
    /// A table with no rows.
    #[text("No rows")] NoRows,
    /// A time field's parts.
    #[text("Hour")] Hour,
    /// A time field's minutes.
    #[text("Minute")] Minute,
    /// A time field's seconds.
    #[text("Second")] Second,
    /// A time field's AM/PM part.
    #[text("AM or PM")] Period,
    /// Before and after noon, in a twelve-hour time.
    #[text("AM")] Am,
    /// After noon.
    #[text("PM")] Pm,
    /// Text written for the region (a date, a month's name): data,
    /// through a message.
    #[text("{0}")] Formatted(String),
    /// A color picker's swatch, and its panel's parts.
    #[text("Pick a color")] PickColor,
    /// A color picker's hue slider.
    #[text("Hue")] Hue,
    /// A color picker's saturation slider.
    #[text("Saturation")] Saturation,
    /// A color picker's lightness slider.
    #[text("Lightness")] Lightness,
    /// A color picker's opacity slider.
    #[text("Opacity")] Opacity,
    /// An HSV color's brightness channel.
    #[text("Brightness")] Brightness,
    /// The red channel of an RGB color.
    #[text("Red")] ColorRed,
    /// The green channel of an RGB color.
    #[text("Green")] ColorGreen,
    /// The blue channel of an RGB color.
    #[text("Blue")] ColorBlue,
    /// A color picker's hex code field.
    #[text("Hex code")] HexCode,
    /// Shown when a required color field has no color.
    #[text("Enter a color.")] ColorRequired,
    /// The default name of a carousel.
    #[text("Carousel")] Carousel,
    /// The default accessible name of a code editor.
    #[text("Code editor")] CodeEditor,
    /// The caret’s line and column, both starting at one.
    #[text("Ln {0}, Col {1}")] LineColumn(usize, usize),
    /// The number of characters selected on a single line.
    #[text("{0} selected")] SelectedChars(usize),
    /// The number of lines and characters in a multiline selection.
    #[text("{0} lines, {1} characters selected")] SelectedLines(usize, usize),
    /// The language label for a document without syntax highlighting.
    #[text("Plain text")] PlainText,
    /// A diff view's name, unless the app gives one.
    #[text("Changes")] Changes,
    /// The column of line numbers in the original file.
    #[text("Old line")] OldLine,
    /// The column of line numbers in the revised file.
    #[text("New line")] NewLine,
    /// The code column in a unified diff.
    #[text("Code")] DiffCode,
    /// The original text column in a side-by-side diff.
    #[text("Before")] BeforeText,
    /// The revised text column or the editable text in a live diff.
    #[text("After")] AfterText,
    /// Spoken after the code on an added line.
    #[text("added")] AddedLine,
    /// Spoken after the code on a deleted line.
    #[text("deleted")] DeletedLine,
    /// Spoken after the code on a moved line.
    #[text("moved")] MovedLine,
    /// A diff's folded unchanged lines.
    #[text("Show {0} unchanged lines")] ShowUnchanged(usize),
    /// Which change a diff is at, and how many it has.
    #[text("Change {0} of {1}")] ChangeOf(usize, usize),
    /// The total number of changes when none is selected.
    #[text("Changes: {0}")] ChangeCount(usize),
    /// The diff summary for two identical texts.
    #[text("No changes")] NoChanges,
    /// A slide's name: its number and the count.
    #[text("Slide {0} of {1}")] SlideOf(usize, usize),
    /// How a table's column sorts, read with its heading.
    #[text("sorted ascending")] SortedAscending,
    /// A column sorted from greatest to least.
    #[text("sorted descending")] SortedDescending,
    /// A chart's name unless the app gives one.
    #[text("Chart")] Chart,
    /// A dialog's confirming button, unless the app names it.
    #[text("OK")] Ok,
    /// A dialog's cancelling button, unless the app names it.
    #[text("Cancel")] Cancel,
    /// A pagination or carousel control's step back.
    #[text("Previous")] Previous,
    /// A pagination or carousel control's step forward.
    #[text("Next")] Next,
    /// The default name of a list of steps.
    #[text("Steps")] Steps,
    /// A step the user has finished.
    #[text("Completed")] StepCompleted,
    /// The step the user is on.
    #[text("Current")] StepCurrent,
    /// A step the user has yet to complete.
    #[text("Not completed")] StepIncomplete,
    /// The default name of the region that displays toasts.
    #[text("Notifications")] Notifications,
    /// The button that adds one step to a number field.
    #[text("Increase")] Increase,
    /// The button that subtracts one step from a number field.
    #[text("Decrease")] Decrease,
    /// The accessible role description of an editable number field.
    #[text("Number field")] NumberField,
    /// A validation error for a number outside the range or off the step.
    #[text("Enter a number in the allowed range and step.")] NumberRangeError,
    /// A page's number, as a pagination control shows it.
    #[text("Page {0}")] Page(usize),
    /// A pagination control's landmark.
    #[text("Pagination")] Pagination,
    /// A breadcrumb's landmark.
    #[text("Breadcrumb")] Breadcrumb,
    /// A select's placeholder.
    #[text("Select…")] Select,
    /// A searchable list's search field.
    #[text("Search…")] Search,
    /// A filtered list with nothing in it.
    #[text("No matches")] NoMatches,
    /// A combobox's button that opens its list.
    #[text("Show options")] ShowOptions,
    /// A text field's touch actions: take the selection to the clipboard.
    #[text("Cut")] Cut,
    /// Put the selection on the clipboard.
    #[text("Copy")] Copy,
    /// Put the clipboard's text at the caret.
    #[text("Paste")] Paste,
    /// Select all of the field's text.
    #[text("Select all")] SelectAll,
    /// The bar of a text selection's touch actions.
    #[text("Text actions")] TextActions,
    /// The handle a finger drags to move a text selection's start.
    #[text("Selection start")] SelectionStart,
    /// The handle a finger drags to move a text selection's end.
    #[text("Selection end")] SelectionEnd,
    /// A spinner's name: something is loading.
    #[text("Loading")] Loading,
    /// A progress bar's name when its app gives none.
    #[text("Progress")] Progress,
    /// A measured quantity.
    #[text("Meter")] Meter,
    /// The mark of a required field, as it is read.
    #[text("required")] Required,
    /// What a required radio group left unchosen says, once its form was
    /// submitted.
    #[text("Choose one of these options.")] ChooseAnOption,
    /// What a required search field left empty says.
    #[text("Enter a search term.")] SearchRequired,
    /// A toast's or a dialog's close button.
    #[text("Dismiss")] Dismiss,
    /// An icon-only button with no other name, named by its icon.
    #[text("{0}")] Icon(IconName),
    /// An avatar's initials, made from a name.
    #[text("{0}")] Initials(String),
    /// Keys named by a word in a shortcut (`Kbd`); key caps (letters,
    /// digits, F-keys) and symbols (⌘ ↵ ←) show as printed.
    #[text("Esc")] EscapeKey,
    /// The space bar.
    #[text("Space")] SpaceKey,
    /// The Home key.
    #[text("Home")] HomeKey,
    /// The End key.
    #[text("End")] EndKey,
    /// The Page Up key.
    #[text("PgUp")] PageUpKey,
    /// The Page Down key.
    #[text("PgDn")] PageDownKey,
    /// The context menu key.
    #[text("Menu")] MenuKey,
    /// Modifiers and keys as shortcuts name them off Apple platforms
    /// (`Ctrl+Shift+S`), where key-cap symbols are not the custom.
    #[text("Ctrl")] ControlKey,
    /// The Alt (Option) key.
    #[text("Alt")] AltKey,
    /// The Shift key.
    #[text("Shift")] ShiftKey,
    /// The Super (Windows) key.
    #[text("Super")] SuperKey,
    /// The Enter key.
    #[text("Enter")] EnterKey,
    /// The Tab key.
    #[text("Tab")] TabKey,
    /// The Backspace key.
    #[text("Backspace")] BackspaceKey,
    /// The Delete key.
    #[text("Del")] DeleteKey,
    /// A rating's value as assistive technology reads it.
    #[text("{0} of {1}")] RatingOf(usize, usize),
    /// A one-time code field with no name of its own.
    #[text("One-time code")] OneTimeCode,
    /// Announced as a keyboard drag starts in a collection.
    #[text("Started dragging. Press Tab to navigate to a drop target, then press Enter to drop, or press Escape to cancel.")] DragStarted,
    /// Announced as a drag drops.
    #[text("Drop complete.")] DropComplete,
    /// Announced as a drag stops without dropping.
    #[text("Drop canceled.")] DropCanceled,
    /// A drop target that is a whole collection.
    #[text("Drop on")] DropOnCollection,
    /// A drop target that is an item.
    #[text("Drop on {0}")] DropOn(String),
    /// A tree folder's chevron, named for its row: it opens the folder.
    #[text("Expand {0}")] ExpandRow(String),
    /// A tree folder's chevron, named for its row: it closes the folder.
    #[text("Collapse {0}")] CollapseRow(String),
    /// Action of a separate disclosure button whose row names it.
    #[text("Expand")] Expand,
    /// Action of a separate disclosure button whose row names it.
    #[text("Collapse")] Collapse,
    /// A drop indicator before a collection's first item.
    #[text("Insert before {0}")] InsertBefore(String),
    /// A drop indicator between two items.
    #[text("Insert between {0} and {1}")] InsertBetween(String, String),
    /// A drop indicator after a collection's last item.
    #[text("Insert after {0}")] InsertAfter(String),
    /// What a drop target is, read with its name.
    #[text("drop indicator")] DropIndicator,
    /// The touch gesture that opens a preview.
    #[text("Long press to open preview")] LongPressPreview,
    /// How to start a drag with the Enter key.
    #[text("Press Enter to start dragging.")] DragHint,
    /// How to drag an item whose Enter runs its action.
    #[text("Press Alt + Enter to start dragging.")] DragHintAlt,
    /// The keyboard hint on the focused drop target.
    #[text("Press Enter to drop.")] DropHint,
    /// A gesture hint on a draggable item when the host uses touch.
    #[text("Double tap to start dragging.")] DragTouchHint,
    /// How to start dragging one item with a long press.
    #[text("Long press to start dragging.")] DragLongPress,
    /// How to drag a selection by long pressing, with the number of items.
    #[text("Long press to drag {0} selected items.")] DragLongPressMany(usize),
    /// The action to cancel a drag started by assistive technology.
    #[text("Dragging. Click to cancel drag.")] DragCancelHint,
    /// The gesture to cancel a drag started by assistive technology.
    #[text("Dragging. Double tap to cancel drag.")] DragCancelTouchHint,
    /// The action to drop at a destination during an assistive drag.
    #[text("Click to drop.")] DropClickHint,
    /// The gesture to drop during an assistive drag on touch devices.
    #[text("Double tap to drop.")] DropTouchHint,
    /// The announcement when a drag starts through an accessibility API.
    #[text("Started dragging. Navigate to a drop target, then click or press Enter to drop.")] DragStartedAccessible,
    /// The announcement when an assistive drag starts on a touch device.
    #[text("Started dragging. Navigate to a drop target, then double tap to drop.")] DragStartedTouch,
    /// A drag's preview carrying several items.
    #[text("{0} items")] DraggedItems(usize),
    /// The drag grip of a row in a group of selected items.
    #[text("Drag {0} selected items")] DragSelectedItems(usize),
    /// A collection's row while its next page loads.
    #[text("Loading more…")] LoadingMore,
    /// A search field's clear button.
    #[text("Clear search")] ClearSearch,
    /// A tag's remove button.
    #[text("Remove")] RemoveTag,
    /// How to remove a focused tag from the keyboard, read after its name.
    #[text("Press Delete or Backspace to remove.")] RemoveHint,
    /// A tag group with no tags.
    #[text("No tags")] NoTags,
    /// A select whose list has nothing in it.
    #[text("No options")] NoOptions,
    /// What a required field says while it is empty.
    #[text("Fill in this field.")] FillIn,
    /// A removed tag, announced.
    #[text("{0} removed")] Removed(String),
}

pub use crate::kit_german::KitGerman;
