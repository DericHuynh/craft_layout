//! Names as keys: element ids, kit parts and (later) groups, tokens and
//! actions are values of types the app or kit defines, not strings
//! (`docs/history/STYLING.md` §4.9).
//!
//! - [`Name`] is blanket-implemented for every small `'static` type with
//!   equality, hashing and debug output. The roles a name plays are opt-in
//!   traits ([`Names<kind::Id>`], …), so an id can't be used as something else by
//!   mistake.
//! - Names are interned per UI runtime as `(type, value)`: two libraries'
//!   `Row` variants are different names, and comparing names compares
//!   4-byte handles.
//! - An element's [`Id`] is a path of names: the id scopes it is mounted in,
//!   then its own key; a kit component's [`Part`]s nest under the nearest
//!   element with an id.
//!
//! ```
//! use craft_ui::name::{Id, Names, kind, Part};
//!
//! #[derive(Clone, PartialEq, Eq, Hash, Debug)]
//! enum Page { Issues }
//! impl Names<kind::Id> for Page {}
//!
//! #[derive(Clone, PartialEq, Eq, Hash, Debug)]
//! enum Issues { Row(u32) }
//! impl Names<kind::Id> for Issues {}
//!
//! let close = Id::new(Page::Issues).child(Issues::Row(42)).child(Part::Close);
//! assert_eq!(close.get::<Issues>(), Some(Issues::Row(42)));
//! assert_eq!(close.last::<Part>(), Some(Part::Close));
//! assert_eq!(close.to_string(), "Page::Issues / Issues::Row(42) / Part::Close");
//! ```

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use core::any::{Any, TypeId};
use core::cell::RefCell;
use core::fmt::{self, Debug};
use core::hash::{BuildHasher, Hash};
use core::num::NonZeroU32;
use hashbrown::HashTable;
use crate::open_enum;

/// Anything that names something: every small `'static` type with equality,
/// hashing and debug output.
pub trait Name: Clone + Eq + Hash + Debug + 'static {}

impl<T: Clone + Eq + Hash + Debug + 'static> Name for T {}

/// A type whose values name one kind of thing (`K`, from [`kind`]): an
/// element's id (`Names<kind::Id>`), a group, a state, a preference, a
/// container, a grid area, a notification, a peer, a design token. An
/// app's enum says which kinds it names with one line each
/// (`impl Names<kind::Id> for Ids {}`); an API asks for the kind it takes
/// (`impl Names<kind::Group>`), so a misspelled name, or one of another
/// kind, is a compile error, and two libraries' names never match each
/// other.
pub trait Names<K: ?Sized>: Name {}

/// The kinds of thing a [`Names`] type names.
pub mod kind {
    use core::marker::PhantomData;
    /// An element's id: the segments of its [`Id`](super::Id) path.
    pub enum Id {}
    /// A group: descendants style themselves by the group's hover and press
    /// (`.when(State::group(Card::Row, State::Hover), …)`).
    pub enum Group {}
    /// A state an element can be in, for styles to ask about (`.when(state, ..)`):
    /// the kit's [`State`](crate::a11y::State), or an app's own
    /// (`enum Drop { Over }`, set with `.state(Drop::Over, hovering)`).
    pub enum State {}
    /// A preference the whole UI follows: the kit's
    /// [`Pref`](crate::condition::Pref) (dark, reduced motion, …), or an
    /// app's own (`enum Density { Comfortable, Compact }`), one value of
    /// which is chosen at a time.
    pub enum Pref {}
    /// A container: elements inside style themselves by its size
    /// (`.when(Sidebar::Nav.width_below(240.0), …)`).
    pub enum Container {}
    /// A named grid area (`GridAreas`, `.area(key)`).
    pub enum Area {}
    /// A notification: pushing another with the same name replaces it, and
    /// `dismiss` closes it by name.
    pub enum Notification {}
    /// A peer: an element styles itself by a sibling's state.
    pub enum Peer {}
    /// A design token for one family of values (`V`: colors, lengths,
    /// fonts): `ColorToken` is a `Names<kind::Token<Rgba>>`.
    pub struct Token<V: ?Sized>(PhantomData<fn() -> V>, core::convert::Infallible);
}

/// A message: a key for text the UI shows, typed so that tests, scripts and
/// translations name it rather than its English (`docs/history/STYLING.md` §4.10). The
/// app's root message enum composes the features' enums and overrides
/// [`Message::from_message`] to accept each of them.
pub trait Message: Name {
    /// The English text: what [`English`](crate::strings::English) shows,
    /// and the fallback where no `Strings<Self>` is provided.
    fn english(&self) -> String;

    /// The English text with its inserted values marked for bidi isolation
    /// ([`isolate`](crate::strings::isolate)); `#[messages]` makes it.
    #[doc(hidden)]
    fn english_marked(&self) -> String {
        self.english()
    }

    /// One of the message's other texts, in English and marked like
    /// `english_marked`: `None` when it has none. `#[messages]` makes it from
    /// the texts declared beside the value.
    fn english_part(&self, part: crate::strings::MessagePart) -> Option<String> {
        let _ = part;
        None
    }

    /// Its arguments' texts, in declaration order (`#[messages]` makes it):
    /// how a styled argument is found in any translation (`Text::style_arg`).
    #[doc(hidden)]
    fn arg_texts(&self) -> Vec<String> {
        Vec::new()
    }

    /// Its variant's name (`#[messages]` makes it).
    #[doc(hidden)]
    fn variant_name(&self) -> &'static str { "" }

    /// The stable namespace and variant for translation tools. Never includes
    /// argument values, which may be user data.
    fn catalog_key(&self) -> Option<(&'static str, &'static str)> { None }

    /// Its arguments as a translation fills them, a struct variant's with
    /// their names (`#[messages]` makes it).
    #[doc(hidden)]
    fn args(&self) -> Vec<crate::strings::Arg> { Vec::new() }

    /// Every message of this type as a schema: its name, its arguments,
    /// its English and their stamp (`#[messages]` makes it). Lock files and
    /// staleness checks read it (`ui/docs/design/REDESIGN.md` 3.10, fix 5).
    fn schema() -> &'static [crate::strings::Schema] where Self: Sized { &[] }

    /// A composed root forwards resolution to the wrapped message family.
    #[doc(hidden)]
    fn child_translation(&self, _part: Option<crate::strings::MessagePart>) -> Option<String> { None }

    /// Catalog families declared by this message or its composed children.
    fn namespaces() -> Vec<crate::strings::Namespace> where Self: Sized { Vec::new() }

    /// The message's key, `KitMessage::Page(3)`: what the identity locale
    /// shows and scripts decode. `#[messages]` makes it from variant names
    /// and arguments; written by hand, it is the `Debug` form.
    fn encode(&self) -> String {
        alloc::format!("{self:?}")
    }

    /// The message with this key, if it is one of this type's.
    fn decode(key: &str) -> Option<Self> {
        let _ = key;
        None
    }

    /// This message from a message of any type, if it is one: `Self` by
    /// default; a root enum tries its children.
    fn from_message(message: &dyn Any) -> Option<Self> {
        message.downcast_ref::<Self>().cloned()
    }
}

/// The interned message with `name`, as `M` if it is one, else its text form.
pub(crate) fn message_as<M: Message>(name: NameId) -> Result<M, String> {
    INTERNER.with(|interner| {
        let interner = interner.borrow();
        let value = &interner.names[name.0 as usize];
        M::from_message(value.as_any()).ok_or_else(|| {
            struct Show<'a>(&'a dyn AnyName);
            impl fmt::Display for Show<'_> {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    self.0.fmt_name(f)
                }
            }
            alloc::format!("{}", Show(&**value))
        })
    })
}

/// An interned name's text form (`IssueMsg::NewIssue`).
pub(crate) fn name_text(name: NameId) -> String {
    INTERNER.with(|interner| {
        let interner = interner.borrow();
        struct Show<'a>(&'a dyn AnyName);
        impl fmt::Display for Show<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt_name(f)
            }
        }
        alloc::format!("{}", Show(&*interner.names[name.0 as usize]))
    })
}








/// The kit's names for the parts of its components, nested under the
/// component's id: a dialog's close button is `<dialog id> / Part::Close`.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    /// What opens a menu, popover or select.
    Trigger,
    /// The panel a trigger opens.
    Content,
    /// A dismiss button.
    Close,
    /// A confirming button.
    Ok,
    /// A cancelling button.
    Cancel,
    /// A list of options.
    List,
    /// A search field (a list's, a select's, a settings screen's).
    Search,
    /// The item at an index (a radio, an option).
    Item(u32),
    /// A page button.
    Page(u32),
    /// The button to the previous page.
    Previous,
    /// The button to the next page.
    Next,
    /// A jump over the pages `start..end`.
    Ellipsis(u32, u32),
    /// The region notifications show in.
    Toaster,
}

impl Names<kind::Id> for Part {}

/// A name of any type, as the interner keeps it.
trait AnyName {
    fn as_any(&self) -> &dyn Any;
    fn fmt_name(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result;
    /// The hash it was interned under (its type and value).
    fn hash_name(&self, hasher: &hashbrown::DefaultHashBuilder) -> u64;
}

impl<T: Name> AnyName for T {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn hash_name(&self, hasher: &hashbrown::DefaultHashBuilder) -> u64 {
        hasher.hash_one((TypeId::of::<T>(), self))
    }

    fn fmt_name(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `Page::Issues`, not just `Issues`: the type's last path segment.
        let ty = core::any::type_name::<T>();
        let ty = ty.split('<').next().unwrap_or(ty);
        let short = ty.rsplit("::").next().unwrap_or(ty);
        write!(f, "{short}::{self:?}")
    }
}

/// An interned name: an index into the runtime's table. What a component
/// keeps of the id it was given ([`Control`](crate::rx::components::Control)),
/// to put on its element (`Element::named`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct NameId(u32);

/// The names and paths of one UI runtime. Each index holds only a 4-byte
/// handle; hashes are recomputed from the tables when it grows.
#[derive(Default)]
struct Interner {
    names: Vec<Box<dyn AnyName>>,
    /// Names by the hash of `(type, value)`.
    name_index: HashTable<NameId>,
    /// Path nodes: a parent path (or none) and a last name.
    paths: Vec<(Option<Id>, NameId)>,
    path_index: HashTable<Id>,
    hasher: hashbrown::DefaultHashBuilder,
}

impl Interner {
    fn path_hash(&self, node: (Option<Id>, NameId)) -> u64 {
        self.hasher.hash_one(node)
    }
}

crate::local::ui_local! {
    static INTERNER: RefCell<Interner> = RefCell::new(Interner::default());
}

pub(crate) fn intern<T: Name>(value: &T) -> NameId {
    INTERNER.with(|interner| {
        let interner = &mut *interner.borrow_mut();
        let hash = interner.hasher.hash_one((TypeId::of::<T>(), value));
        let names = &interner.names;
        if let Some(&id) = interner.name_index.find(hash, |id| names[id.0 as usize].as_any().downcast_ref::<T>() == Some(value)) {
            return id;
        }
        let id = NameId(interner.names.len() as u32);
        interner.names.push(Box::new(value.clone()));
        let (names, hasher) = (&interner.names, &interner.hasher);
        interner.name_index.insert_unique(hash, id, |id| names[id.0 as usize].hash_name(hasher));
        id
    })
}

/// An element's identity: a path of [`Names<kind::Id>`] names, interned per UI
/// runtime (4 bytes; `Option<Id>` too). Make one with [`Id::new`] or `From`
/// a key, and extend it with [`Id::child`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(NonZeroU32);

impl Id {
    /// The one-segment path `key`.
    pub fn new(key: impl Names<kind::Id>) -> Id {
        Id::under(None, intern(&key))
    }

    /// This path followed by `key`.
    pub fn child(self, key: impl Names<kind::Id>) -> Id {
        Id::under(Some(self), intern(&key))
    }

    /// `parent` followed by `name`, or `name` alone.
    pub(crate) fn under(parent: Option<Id>, name: NameId) -> Id {
        INTERNER.with(|interner| {
            let interner = &mut *interner.borrow_mut();
            let hash = interner.path_hash((parent, name));
            let paths = &interner.paths;
            if let Some(&id) = interner.path_index.find(hash, |id| paths[id.index()] == (parent, name)) {
                return id;
            }
            interner.paths.push((parent, name));
            let id = Id(NonZeroU32::new(interner.paths.len() as u32).expect("fewer than 2^32 paths"));
            let (paths, hasher) = (&interner.paths, &interner.hasher);
            interner.path_index.insert_unique(hash, id, |id| hasher.hash_one(paths[id.index()]));
            id
        })
    }

    /// `prefix` followed by this path's segments.
    pub fn within(self, prefix: Option<Id>) -> Id {
        let Some(prefix) = prefix else { return self };
        self.names().into_iter().fold(prefix, |at, name| Id::under(Some(at), name))
    }

    /// This path's index among the runtime's paths (dense, from 0).
    pub(crate) fn index(self) -> usize {
        self.0.get() as usize - 1
    }

    fn node(self) -> (Option<Id>, NameId) {
        INTERNER.with(|interner| interner.borrow().paths[self.index()])
    }

    /// The path without its last segment.
    pub fn parent(self) -> Option<Id> {
        self.node().0
    }

    /// The segments, outermost first.
    fn names(self) -> Vec<NameId> {
        let mut names = Vec::new();
        let mut at = Some(self);
        while let Some(id) = at {
            let (parent, name) = id.node();
            names.push(name);
            at = parent;
        }
        names.reverse();
        names
    }

    /// The last segment, whatever its type.
    pub(crate) fn last_name(self) -> NameId {
        self.node().1
    }

    /// The last segment, if it is a `K`.
    pub fn last<K: Names<kind::Id>>(self) -> Option<K> {
        name_as::<K>(self.node().1)
    }

    /// The innermost segment that is a `K`, if any: what delegation matches
    /// on (`id.get::<Part>()`, `id.get::<Issues>()`).
    pub fn get<K: Names<kind::Id>>(self) -> Option<K> {
        let mut at = Some(self);
        while let Some(id) = at {
            let (parent, name) = id.node();
            if let Some(key) = name_as::<K>(name) {
                return Some(key);
            }
            at = parent;
        }
        None
    }

    /// Whether `prefix` is this path or one of its ancestors.
    pub fn starts_with(self, prefix: Id) -> bool {
        let mut at = Some(self);
        while let Some(id) = at {
            if id == prefix {
                return true;
            }
            at = id.parent();
        }
        false
    }
}

fn name_as<K: Names<kind::Id>>(name: NameId) -> Option<K> {
    INTERNER.with(|interner| interner.borrow().names[name.0 as usize].as_any().downcast_ref::<K>().cloned())
}

impl<K: Names<kind::Id>> From<K> for Id {
    fn from(key: K) -> Id {
        Id::new(key)
    }
}

/// `Page::Issues / Issues::Row(42)`: the identity's text form, as the
/// inspector shows it and external scripts name elements.
impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = self.names();
        INTERNER.with(|interner| {
            let interner = interner.borrow();
            for (i, name) in names.iter().enumerate() {
                if i > 0 {
                    f.write_str(" / ")?;
                }
                interner.names[name.0 as usize].fmt_name(f)?;
            }
            Ok(())
        })
    }
}

impl Debug for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({self})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, PartialEq, Eq, Hash, Debug)]
    enum Mine {
        Row(u32),
        Close,
    }
    impl Names<kind::Id> for Mine {}

    #[derive(Clone, PartialEq, Eq, Hash, Debug)]
    enum Theirs {
        Close,
    }
    impl Names<kind::Id> for Theirs {}

    #[test]
    fn equal_paths_are_one_handle() {
        assert_eq!(Id::new(Mine::Row(1)).child(Part::Close), Id::new(Mine::Row(1)).child(Part::Close));
        assert_ne!(Id::new(Mine::Row(1)), Id::new(Mine::Row(2)));
        assert_eq!(core::mem::size_of::<Option<Id>>(), 4);
    }

    #[test]
    fn names_of_different_types_never_collide() {
        assert_ne!(Id::new(Mine::Close), Id::new(Theirs::Close));
        assert_ne!(Id::new(Mine::Close), Id::new(Part::Close));
        assert_eq!(Id::new(Theirs::Close).get::<Mine>(), None);
    }

    #[test]
    fn segments_are_found_by_type() {
        let id = Id::new(Mine::Row(7)).child(Part::Item(2));
        assert_eq!(id.get::<Mine>(), Some(Mine::Row(7)));
        assert_eq!(id.last::<Part>(), Some(Part::Item(2)));
        assert_eq!(id.last::<Mine>(), None);
        assert_eq!(id.parent(), Some(Id::new(Mine::Row(7))));
        assert!(id.starts_with(Id::new(Mine::Row(7))));
        assert_eq!(id.to_string(), "Mine::Row(7) / Part::Item(2)");
    }

    #[test]
    fn a_path_moves_under_a_prefix() {
        let inner = Id::new(Mine::Row(1)).child(Part::Close);
        let moved = inner.within(Some(Id::new(Theirs::Close)));
        assert_eq!(moved, Id::new(Theirs::Close).child(Mine::Row(1)).child(Part::Close));
        assert_eq!(inner.within(None), inner);
    }
}

/// What `#[name(Kind)]` makes of an enum: an implementation detail of the
/// attribute (see [`name`](macro@crate::name)).
#[doc(hidden)]
#[macro_export]
macro_rules! __names {
    ($kind:ident : $(#[$meta:meta])* $vis:vis enum $name:ident { $($body:tt)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        $vis enum $name { $($body)* }
        $crate::__names!(@kind $kind $name);
    };
    (@kind Action $name:ident) => { impl $crate::keymap::Action for $name {} };
    (@kind $kind:ident $name:ident) => { impl $crate::name::Names<$crate::name::kind::$kind> for $name {} };
}
