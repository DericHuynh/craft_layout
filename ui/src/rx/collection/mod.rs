//! The core that listboxes, selects, comboboxes, menus, trees and tables
//! share (`docs/design/COLLECTIONS.md` §7): a collection's items as a list
//! shows them ([`Outline`](crate::rx::collection::Outline): headers, items, separators, the empty and
//! loader slots, each placed in O(log n)), and which of them are selected
//! ([`SelectionLogic`](crate::rx::collection::SelectionLogic) over a [`Picked`](crate::rx::collection::Picked), React Aria's `SelectionManager`
//! rule for rule).
//!
//! The selection logic is pure: no cells, no rules, for any order that
//! can place a key ([`OrderOf`](crate::rx::collection::OrderOf)). The outline follows a [`Groups`] or a
//! [`Selection`] per changed entry, or takes a caller's changes one item
//! at a time.
//!
//! On top: where a key moves focus ([`Delegate`](crate::rx::collection::Delegate): [`ListDelegate`](crate::rx::collection::ListDelegate) over
//! an outline, [`LinearDelegate`](crate::rx::collection::LinearDelegate) over a few stops), typing to find an
//! item ([`Typeahead`](crate::rx::collection::Typeahead)), and what each key does ([`on_key`](crate::rx::collection::on_key)), React Aria's
//! keyboard delegate, `useTypeSelect` and `useSelectableCollection`.
//!
//! For a tree, a [`TreeOutline`](crate::rx::collection::TreeOutline) (what shows of it, following its open
//! folders by splices) and a [`TreeDelegate`](crate::rx::collection::TreeDelegate); for a table, a
//! [`GridDelegate`](crate::rx::collection::GridDelegate) over rows and cells.
//!
//! Phase 6: drag and drop as data ([`dnd`](crate::rx::collection::dnd): where a drop goes, from
//! the pointer or the keyboard, and what a reorder makes), and paged
//! loading ([`load`](crate::rx::collection::load): which load is current, the next page's cursor).
//!
//! [`Groups`]: crate::rx::Groups
//! [`Selection`]: crate::rx::Selection

pub mod delegate;
pub mod dnd;
pub mod grid;
pub mod keys;
pub mod load;
pub mod outline;
pub mod selection;
pub mod tree;
pub mod typeahead;

pub use delegate::{Delegate, Extents, LinearDelegate, ListDelegate, Paging};
pub use keys::{on_key, on_stop_key, Escape, ItemPress, KeyOptions, KeyState, Keyed, Outcome};
pub use outline::{Outline, Slot};
pub use grid::{FocusMode, GridDelegate, GridKey, GridOrder};
pub use tree::{TreeDelegate, TreeMove, TreeOutline};
pub use typeahead::Typeahead;
pub use dnd::{DropKey, DropLabel, DropOperation, DropPosition, DropTarget, Flow, Operations};
pub use load::{Pages, Phase, Ticket};
pub use selection::{Behavior, DisabledBehavior, Mode, OrderOf, Picked, Pointer, Press, SelectionLogic};
