//! Messages and their text (`STYLING.md` §4.10): every word the kit shows
//! is a [`KitMessage`], and an app's own words are its own message enums,
//! declared with [`messages!`](crate::messages). A message becomes text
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
//! Install one for a subtree with `with_strings::<KitMessage>(French, |cx| …)`,
//! or for everything under a scope with `cx.provide_strings::<KitMessage>(French)`.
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
use crate::reactive::Scope;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;

/// Text for the messages of type `M`.
pub trait Strings<M>: 'static {
    fn text(&self, message: &M) -> String;

    /// Whether this has text for `message` (by default, every message):
    /// strings that answer only some messages pass the rest to what they
    /// inherit.
    fn has(&self, _message: &M) -> bool { true }
}

/// Shared strings for `M`: what a provider resolves to, and a
/// `Terminal::Value` for `with_strings_as`.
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
    fn has(&self, message: &M) -> bool { self.own.has(message) || self.base.has(message) }
}

/// The messages' own English.
#[derive(Clone, Copy, Debug, Default)]
pub struct English;

impl<M: Message> Strings<M> for English {
    fn text(&self, message: &M) -> String {
        message.english()
    }
}

crate::open_enum! {
/// Which text messages show: their [`Strings`], or one of the two tool
/// locales, for every message type at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Locale in locale_views {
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
}

impl Locale {
    /// Which way text in this locale runs: hosts lay out the window this way.
    pub fn dir(self) -> crate::style::Dir {
        if self == Locale::PseudoRtl { crate::style::Dir::Rtl } else { crate::style::Dir::Ltr }
    }
}

crate::local::ui_local! {
    static LOCALE: Cell<Locale> = Cell::new(Locale::Translated);
}

/// Show every message in `locale` from now on (text already shown keeps
/// its text). A tool locale logs a warning: screen readers would read keys.
pub fn set_locale(locale: Locale) {
    if locale != Locale::Translated {
        crate::log::warn(alloc::format!("the {locale:?} locale is active: messages show keys or pseudo-text, not translations"));
    }
    LOCALE.with(|cell| cell.set(locale));
}

/// The locale messages are shown in.
pub fn locale() -> Locale {
    LOCALE.with(Cell::get)
}

/// The strings provider for `M` in a subtree (`crate::inherit::Node`).
struct Installed<M>(crate::inherit::Node<SharedStrings<M>>);

impl<'a, 'p> Scope<'a, 'p> {
    /// Use `strings` for messages of type `M` everywhere under this scope,
    /// over what they inherit (`Inherit::DEFAULT`: the nearest strings above,
    /// else English).
    pub fn provide_strings<M: Message>(self, strings: impl Strings<M>) {
        self.install_strings::<M>(None, Rc::new(strings), false);
    }

    /// As `provide_strings`, with `inherit` saying what they are over.
    pub fn provide_strings_as<M: Message>(self, inherit: crate::inherit::Inherit<SharedStrings<M>>, strings: impl Strings<M>) {
        self.install_strings::<M>(Some(inherit), Rc::new(strings), false);
    }

    pub(crate) fn install_strings<M: Message>(self, inherit: Option<crate::inherit::Inherit<SharedStrings<M>>>, strings: SharedStrings<M>, scope: bool) {
        let above = self.use_context::<Installed<M>>().map(|installed| installed.0.clone());
        let node = crate::inherit::Node::under(above.as_ref(), inherit, Rc::new(English) as SharedStrings<M>, None, scope, |base| {
            Rc::new(Layered { base, own: strings }) as SharedStrings<M>
        });
        self.provide(Installed::<M>(node));
    }
}

/// `children` with `strings` for messages of type `M`, in a scope of their
/// own (see [`with_recipe`](crate::recipe::with_recipe)).
pub fn with_strings<'a, M: Message>(strings: impl Strings<M>, children: impl for<'b> FnOnce(Scope<'b, 'a>) -> crate::view::View<'b> + 'a) -> crate::view::View<'a> {
    crate::view::provide_with(move |cx| cx.provide_strings::<M>(strings), children)
}

/// As `with_strings`, with `inherit` saying what they are over.
pub fn with_strings_as<'a, M: Message>(inherit: crate::inherit::Inherit<SharedStrings<M>>, strings: impl Strings<M>, children: impl for<'b> FnOnce(Scope<'b, 'a>) -> crate::view::View<'b> + 'a) -> crate::view::View<'a> {
    crate::view::provide_with(move |cx| cx.provide_strings_as::<M>(inherit, strings), children)
}

/// `message`'s text where it is shown: in a tool locale, its key or
/// pseudo-text; else through the nearest [`Strings`] for its type (in the
/// scope running now), else its English.
pub fn text<M: Message>(message: &M) -> String {
    match locale() {
        Locale::Identity => alloc::format!("⟦{}⟧", message.encode()),
        Locale::Pseudo => pseudo(&message.english()),
        Locale::PseudoRtl => alloc::format!("\u{202E}{}\u{202C}", pseudo(&message.english())),
        _ => match crate::reactive::ambient_context_value::<Installed<M>, _>(|installed| installed.0.resolved.clone()) {
            Some(strings) => strings.text(message),
            None => message.english(),
        },
    }
}

/// The text of a message shown in the identity locale (`⟦…⟧`), as its key.
pub fn identity_key(text: &str) -> Option<&str> {
    let key = text.strip_prefix('⟦')?.strip_suffix('⟧')?;
    // One key, not several run together (`⟦A⟧ ⟦B⟧`).
    (!key.contains(['⟦', '⟧'])).then_some(key)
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
    out.push(' ');
    for _ in 0..(letters * 2).div_ceil(5).max(1) {
        out.push('~');
    }
    out.push(']');
    out
}

/// A message's argument: shown in its English, and part of its key.
pub trait MessageArg: Sized {
    /// As the English of a message shows it.
    fn english(&self) -> String;
    /// Its part of a message's key: stable, not `Debug`.
    fn encode(&self) -> String;
    /// From its part of a key.
    fn decode(key: &str) -> Option<Self>;
}

macro_rules! number_args {
    ($($ty:ty),*) => {
        $(impl MessageArg for $ty {
            fn english(&self) -> String {
                alloc::format!("{self}")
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
    let Some(open) = rest.find('(') else {
        return Some((rest, Vec::new()));
    };
    let (variant, args) = (&rest[..open], rest[open + 1..].strip_suffix(')')?);
    let mut parts = Vec::new();
    let (mut depth, mut quoted, mut escaped, mut start) = (0usize, false, false, 0usize);
    for (at, c) in args.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.checked_sub(1)?,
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

/// Declare a message enum: each variant with its English, from which the
/// enum, its exhaustive views (as `open_enum!`), its [`Message`] impl with
/// a stable key (`KitMessage::Page(3)`, from variant names and arguments,
/// not `Debug`) and its use as another message's argument are made. The
/// key's namespace is the enum's name unless `as "…"` gives another.
///
/// ```
/// craft_ui::messages! {
///     /// What the issue tracker says.
///     pub enum IssueMsg in issue_msg_views {
///         NewIssue => "New issue",
///         Count(usize) => "{0} issues",
///         Assigned(String, usize) => "{0} has {1}",
///     }
/// }
/// use craft_ui::name::Message;
/// assert_eq!(IssueMsg::Count(3).english(), "3 issues");
/// assert_eq!(IssueMsg::Assigned("Ana".into(), 2).encode(), r#"IssueMsg::Assigned("Ana", 2)"#);
/// assert_eq!(IssueMsg::decode(r#"IssueMsg::Assigned("Ana", 2)"#), Some(IssueMsg::Assigned("Ana".into(), 2)));
/// ```
///
/// Arguments are [`MessageArg`]s: numbers, `String`, `IconName`, and other
/// messages' enums.
#[macro_export]
macro_rules! messages {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident in $views:ident $(as $ns:literal)? {
            $(
                $(#[$vmeta:meta])*
                $variant:ident $( ( $($t:ty),* $(,)? ) )? => $fmt:literal
            ),* $(,)?
        }
    ) => {
        $crate::open_enum! {
            $(#[$meta])*
            #[derive(Clone, Debug, PartialEq, Eq, Hash)]
            $vis enum $name in $views {
                $( $(#[$vmeta])* $variant $( ( $($t),* ) )? ),*
            }
        }

        impl $name {
            /// The namespace of this enum's keys.
            pub const NAMESPACE: &'static str = $crate::__messages_ns!($name $(, $ns)?);
        }

        impl $crate::name::Message for $name {
            fn english(&self) -> $crate::__private::String {
                $crate::__messages_arms!(@english self; $name; []; $( [$variant $( ( $($t),* ) )? => $fmt] )*)
            }

            fn encode(&self) -> $crate::__private::String {
                $crate::__messages_arms!(@encode self; $name; []; $( [$variant $( ( $($t),* ) )?] )*)
            }

            fn decode(key: &str) -> ::core::option::Option<Self> {
                let (variant, args) = $crate::strings::split_key(key, Self::NAMESPACE)?;
                $( $crate::__messages_arms!(@decode variant; args; $name; $variant $( ( $($t),* ) )?); )*
                ::core::option::Option::None
            }
        }

        impl $crate::strings::MessageArg for $name {
            fn english(&self) -> $crate::__private::String {
                $crate::strings::text(self)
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

/// The `match`es behind `messages!`: one arm per variant, its fields bound
/// to names from a pool.
#[doc(hidden)]
#[macro_export]
macro_rules! __messages_arms {
    (@english $e:expr; $name:ident; [$($arms:tt)*];) => {
        match $e { $($arms)* }
    };
    (@english $e:expr; $name:ident; [$($arms:tt)*]; [$v:ident => $fmt:literal] $($rest:tt)*) => {
        $crate::__messages_arms!(@english $e; $name; [$($arms)* $name::$v => $crate::__private::format!($fmt),]; $($rest)*)
    };
    (@english $e:expr; $name:ident; [$($arms:tt)*]; [$v:ident ( $($t:ty),* ) => $fmt:literal] $($rest:tt)*) => {
        $crate::__messages_arms!(@english_tuple $e; $name; [$($arms)*]; $v; $fmt; [$($t),*]; []; [f0 f1 f2 f3 f4 f5 f6 f7]; $($rest)*)
    };
    (@english_tuple $e:expr; $name:ident; [$($arms:tt)*]; $v:ident; $fmt:literal; []; [$($b:ident)*]; [$($pool:ident)*]; $($rest:tt)*) => {
        $crate::__messages_arms!(@english $e; $name; [$($arms)* $name::$v($($b),*) => $crate::__private::format!($fmt, $($crate::strings::MessageArg::english($b)),*),]; $($rest)*)
    };
    (@english_tuple $e:expr; $name:ident; [$($arms:tt)*]; $v:ident; $fmt:literal; [$t:ty $(, $tr:ty)*]; [$($b:ident)*]; [$p:ident $($pool:ident)*]; $($rest:tt)*) => {
        $crate::__messages_arms!(@english_tuple $e; $name; [$($arms)*]; $v; $fmt; [$($tr),*]; [$($b)* $p]; [$($pool)*]; $($rest)*)
    };

    (@encode $e:expr; $name:ident; [$($arms:tt)*];) => {
        match $e { $($arms)* }
    };
    (@encode $e:expr; $name:ident; [$($arms:tt)*]; [$v:ident] $($rest:tt)*) => {
        $crate::__messages_arms!(@encode $e; $name; [$($arms)* $name::$v => $crate::__private::format!("{}::{}", $name::NAMESPACE, ::core::stringify!($v)),]; $($rest)*)
    };
    (@encode $e:expr; $name:ident; [$($arms:tt)*]; [$v:ident ( $($t:ty),* )] $($rest:tt)*) => {
        $crate::__messages_arms!(@encode_tuple $e; $name; [$($arms)*]; $v; [$($t),*]; []; [f0 f1 f2 f3 f4 f5 f6 f7]; $($rest)*)
    };
    (@encode_tuple $e:expr; $name:ident; [$($arms:tt)*]; $v:ident; []; [$($b:ident)*]; [$($pool:ident)*]; $($rest:tt)*) => {
        $crate::__messages_arms!(@encode $e; $name; [$($arms)* $name::$v($($b),*) => {
            let args: &[$crate::__private::String] = &[$($crate::strings::MessageArg::encode($b)),*];
            $crate::__private::format!("{}::{}({})", $name::NAMESPACE, ::core::stringify!($v), args.join(", "))
        },]; $($rest)*)
    };
    (@encode_tuple $e:expr; $name:ident; [$($arms:tt)*]; $v:ident; [$t:ty $(, $tr:ty)*]; [$($b:ident)*]; [$p:ident $($pool:ident)*]; $($rest:tt)*) => {
        $crate::__messages_arms!(@encode_tuple $e; $name; [$($arms)*]; $v; [$($tr),*]; [$($b)* $p]; [$($pool)*]; $($rest)*)
    };

    (@decode $variant:ident; $args:ident; $name:ident; $v:ident) => {
        if $variant == ::core::stringify!($v) && $args.is_empty() {
            return ::core::option::Option::Some($name::$v);
        }
    };
    (@decode $variant:ident; $args:ident; $name:ident; $v:ident ( $($t:ty),* )) => {
        if $variant == ::core::stringify!($v) && $args.len() == [$(::core::stringify!($t)),*].len() {
            let mut parts = $args.iter();
            return ::core::option::Option::Some($name::$v($(<$t as $crate::strings::MessageArg>::decode(parts.next()?)?),*));
        }
    };
}

/// Declare an app's root message enum, composing its features' enums: each
/// variant holds one child enum. Its text and key are the child's, and it
/// decodes a key by trying each child's namespace.
///
/// ```
/// craft_ui::messages! { pub enum IssueMsg in issue_msg_views { NewIssue => "New issue" } }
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

        impl $crate::name::Message for $name {
            fn english(&self) -> $crate::__private::String {
                match self { $( $name::$variant(child) => $crate::name::Message::english(child) ),* }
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

crate::messages! {
/// Every word the kit shows. A translation matches
/// [`KitMessage::as_exhaustive`] to be told when the kit adds one.
pub enum KitMessage in kit_message_views {
    Close => "Close",
    Ok => "OK",
    Cancel => "Cancel",
    Previous => "Previous",
    Next => "Next",
    /// A page's number, as a pagination control shows it.
    Page(usize) => "Page {0}",
    /// A pagination control's landmark.
    Pagination => "Pagination",
    /// A breadcrumb's landmark.
    Breadcrumb => "Breadcrumb",
    /// A select's placeholder.
    Select => "Select…",
    /// A searchable list's search field.
    Search => "Search…",
    /// A filtered list with nothing in it.
    NoMatches => "No matches",
    /// A toast's or a dialog's close button.
    Dismiss => "Dismiss",
    /// An icon-only button with no other name, named by its icon.
    Icon(IconName) => "{0}",
    /// An avatar's initials, made from a name.
    Initials(String) => "{0}",
    /// Keys named by a word in a shortcut (`Kbd`); key caps (letters,
    /// digits, F-keys) and symbols (⌘ ↵ ←) show as printed.
    EscapeKey => "Esc",
    SpaceKey => "Space",
    HomeKey => "Home",
    EndKey => "End",
    PageUpKey => "PgUp",
    PageDownKey => "PgDn",
    MenuKey => "Menu",
}
}
