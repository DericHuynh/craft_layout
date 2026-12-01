//! Names as keys: element ids, kit parts and (later) groups, tokens and
//! actions are values of types the app or kit defines, not strings
//! (`STYLING.md` §4.9).
//!
//! - [`Name`] is blanket-implemented for every small `'static` type with
//!   equality, hashing and debug output. The roles a name plays are opt-in
//!   traits ([`IdKey`], …), so an id can't be used as something else by
//!   mistake.
//! - Names are interned per UI runtime as `(type, value)`: two libraries'
//!   `Row` variants are different names, and comparing names compares
//!   4-byte handles.
//! - An element's [`Id`] is a path of names: the id scopes it is mounted in,
//!   then its own key; a kit component's [`Part`]s nest under the nearest
//!   element with an id.
//!
//! ```
//! use craft_ui::name::{Id, IdKey, Part};
//!
//! #[derive(Clone, PartialEq, Eq, Hash, Debug)]
//! enum Page { Issues }
//! impl IdKey for Page {}
//!
//! #[derive(Clone, PartialEq, Eq, Hash, Debug)]
//! enum Issues { Row(u32) }
//! impl IdKey for Issues {}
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

/// Anything that names something: every small `'static` type with equality,
/// hashing and debug output.
pub trait Name: Clone + Eq + Hash + Debug + 'static {}

impl<T: Clone + Eq + Hash + Debug + 'static> Name for T {}

/// A name that identifies an element (its [`Id`] path's segments).
pub trait IdKey: Name {}

/// A group's name: descendants style themselves by the group's hover and
/// press (`group_hover(Card::Row, …)`). A misspelled group is a compile
/// error, and two libraries' groups never match each other.
pub trait GroupKey: Name {}

/// A message: a key for text the UI shows, typed so that tests, scripts and
/// translations name it rather than its English (`STYLING.md` §4.10). The
/// app's root message enum composes the features' enums and overrides
/// [`Message::from_message`] to accept each of them.
pub trait Message: Name {
    /// The English text: what [`English`](crate::strings::English) shows,
    /// and the fallback where no `Strings<Self>` is provided.
    fn english(&self) -> String;

    /// The message's key, `KitMessage::Page(3)`: what the identity locale
    /// shows and scripts decode. `messages!` makes it from variant names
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

/// A state an element can be in, for styles to ask about (`when_state`):
/// the kit's [`State`](crate::a11y::State), or an app's own
/// (`enum Drop { Over }`, set with `.state(Drop::Over, hovering)`).
pub trait StateKey: Name {}

/// A preference the whole UI follows: the kit's
/// [`Pref`](crate::condition::Pref) (dark, reduced motion, …), set by the
/// host, or an app's own (`enum Density { Comfortable, Compact }`), one
/// value of which is chosen at a time.
pub trait PrefKey: Name {}

/// A container's name: elements inside style themselves by its size
/// (`when_container(Sidebar::Nav.width_below(240.0), …)`).
pub trait ContainerKey: Name {}

/// A named grid area (`GridAreas`, `.area(key)`).
pub trait AreaKey: Name {}

/// A design token's name, for one family of values (`V`: colors, lengths,
/// fonts): `ColorToken::Ring` is a `TokenKey<Rgba>`.
pub trait TokenKey<V>: Name {}

/// A notification's name: pushing another with the same name replaces it,
/// and `dismiss` closes it by name.
pub trait NotificationKey: Name {}

/// A peer's name: an element styles itself by a sibling's state (the
/// conditions of `STYLING.md` §4.2).
pub trait PeerKey: Name {}

crate::open_enum! {
/// The kit's names for the parts of its components, nested under the
/// component's id: a dialog's close button is `<dialog id> / Part::Close`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part in part_views {
    /// What opens a menu, popover or select.
    Trigger,
    /// The panel a trigger opens.
    Content,
    /// A dismiss button.
    Close,
    Ok,
    Cancel,
    /// A list of options.
    List,
    /// A search field.
    Search,
    /// The item at an index (a radio, an option).
    Item(u32),
    /// A page button.
    Page(u32),
    Previous,
    Next,
    /// A jump over the pages `start..end`.
    Ellipsis(u32, u32),
    /// The region notifications show in.
    Toaster,
}
}

impl IdKey for Part {}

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

/// An interned name: an index into the runtime's table.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub(crate) struct NameId(u32);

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

/// An element's identity: a path of [`IdKey`] names, interned per UI
/// runtime (4 bytes; `Option<Id>` too). Make one with [`Id::new`] or `From`
/// a key, and extend it with [`Id::child`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(NonZeroU32);

impl Id {
    /// The one-segment path `key`.
    pub fn new(key: impl IdKey) -> Id {
        Id::under(None, intern(&key))
    }

    /// This path followed by `key`.
    pub fn child(self, key: impl IdKey) -> Id {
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

    /// The last segment, if it is a `K`.
    pub fn last<K: IdKey>(self) -> Option<K> {
        name_as::<K>(self.node().1)
    }

    /// The innermost segment that is a `K`, if any: what delegation matches
    /// on (`id.get::<Part>()`, `id.get::<Issues>()`).
    pub fn get<K: IdKey>(self) -> Option<K> {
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

fn name_as<K: IdKey>(name: NameId) -> Option<K> {
    INTERNER.with(|interner| interner.borrow().names[name.0 as usize].as_any().downcast_ref::<K>().cloned())
}

/// How a builder names its element, resolved when the element mounts.
#[derive(Clone, Copy, Debug)]
pub(crate) enum IdSpec {
    /// An app's key, under the enclosing [`id_scope`](crate::view::id_scope)s.
    Key(NameId),
    /// A kit part, under the nearest ancestor with an id (or, in a portal,
    /// the portal's owner).
    Part(NameId),
    /// A whole path.
    Path(Id),
}

/// The id prefix [`id_scope`](crate::view::id_scope) gives what it mounts.
pub(crate) struct IdScope(pub Id);

/// The id a portal's content has its parts under: its owner's.
pub(crate) struct PartOwner(pub Id);

impl IdSpec {
    /// The id this names for an element mounted in `cx` under `parent`.
    pub(crate) fn resolve(self, cx: crate::reactive::Scope<'_, '_>, parent: crate::graph::El) -> Id {
        match self {
            IdSpec::Key(name) => Id::under(cx.use_context::<IdScope>().map(|scope| scope.0), name),
            IdSpec::Part(name) => {
                let owner = crate::graph::with(|graph| graph.nearest_id(parent))
                    .flatten()
                    .or_else(|| cx.use_context::<PartOwner>().map(|owner| owner.0))
                    .or_else(|| cx.use_context::<IdScope>().map(|scope| scope.0));
                Id::under(owner, name)
            }
            IdSpec::Path(id) => id,
        }
    }
}

impl<K: IdKey> From<K> for Id {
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
    impl IdKey for Mine {}

    #[derive(Clone, PartialEq, Eq, Hash, Debug)]
    enum Theirs {
        Close,
    }
    impl IdKey for Theirs {}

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
