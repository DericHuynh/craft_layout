//! Containers typed by their arrangement, and items set by the parent
//! (`docs/history/LAYOUT.md` §2.3).
//!
//! A container's type says how it arranges its children: `row()`,
//! `column()` and `sequence(axis)` make a [`Sequence`], `grid()` a
//! [`Grid`], `overlay()` an [`Overlay`]. What a child is to its parent (how
//! it grows, which cells it spans, where its insets put it) is its *item*.
//! The item types ([`SequenceItem`], [`GridItem`], [`OverlayItem`]) have
//! only their arrangement's methods (capability traits: [`Grows`],
//! [`Aligns`], [`Spans`], [`Orders`], [`Insets`], [`Margins`]), and lower
//! into a style; the kit builds item styles with them.
//!
//! `crate::rx`'s elements, components and views are not typed by
//! arrangement: each takes every item property directly, as it is written
//! in CSS: `row().child(search.flex_1())`, `div().mx_auto()`, a list's
//! `.flex_1()` for each of its rows. The parent's arrangement reads the
//! ones it has.
//!
//! [`Grows`]: crate::style::Grows
//! [`Aligns`]: crate::style::Aligns
//! [`Spans`]: crate::style::Spans
//! [`Orders`]: crate::style::Orders
//! [`Insets`]: crate::style::Insets
//! [`Margins`]: crate::style::Margins

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::style::{ItemOps, Op, Position, StyleRefinement};

/// Children one after another along an axis, wrapping into lines when
/// asked: `row()`, `column()`, `sequence(axis)`.
pub enum Sequence {}

/// Children in the cells of column tracks: `grid()`.
pub enum Grid {}

/// Each child alone in the content box, placed by its insets: `overlay()`.
pub enum Overlay {}

/// Which arrangement a container is: the three kinds, a closed set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Children one after another along an axis: [`Sequence`].
    Sequence,
    /// Children in grid cells: [`Grid`].
    Grid,
    /// Children stacked in the content box: [`Overlay`].
    Overlay,
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::Sequence {}
    impl Sealed for super::Grid {}
    impl Sealed for super::Overlay {}
}

/// An arrangement, and the item its children carry.
pub trait Arrangement: sealed::Sealed + 'static {
    /// What the parent says about one child.
    type Item<'a>: ItemBuilder<'a>;
    /// Which of the three kinds it is.
    const KIND: Kind;
}

impl Arrangement for Sequence {
    type Item<'a> = SequenceItem<'a>;
    const KIND: Kind = Kind::Sequence;
}

impl Arrangement for Grid {
    type Item<'a> = GridItem<'a>;
    const KIND: Kind = Kind::Grid;
}

impl Arrangement for Overlay {
    type Item<'a> = OverlayItem<'a>;
    const KIND: Kind = Kind::Overlay;
}

/// A child's item as written: its operations, applied to the child's style
/// after its own base, so a child cannot undo what its parent says of it.
/// (An item that follows cells is the child's own `style_with`.)
#[derive(Default)]
pub struct ItemSpec<'a> {
    pub(crate) base: StyleRefinement,
    pub(crate) _scope: core::marker::PhantomData<&'a ()>,
}

/// An item builder: the item types of the arrangements, and a switch's item
/// with one slot per kind.
pub trait ItemBuilder<'a>: ItemOps {
    #[doc(hidden)]
    fn empty() -> Self;
    #[doc(hidden)]
    fn into_spec(self) -> ItemSpec<'a>;
    #[doc(hidden)]
    fn from_spec(spec: ItemSpec<'a>) -> Self;
}

macro_rules! item_type {
    ($(#[$meta:meta])* $name:ident, $($capability:ident),*) => {
        $(#[$meta])*
        pub struct $name<'a>(ItemSpec<'a>);

        impl ItemOps for $name<'_> {
            #[inline(always)]
            fn item_op(mut self, op: Op) -> Self {
                self.0.base.push(op);
                self
            }
        }

        impl<'a> ItemBuilder<'a> for $name<'a> {
            #[inline(always)]
            fn empty() -> Self {
                $name(ItemSpec::default())
            }
            #[inline(always)]
            fn into_spec(self) -> ItemSpec<'a> {
                self.0
            }
            #[inline(always)]
            fn from_spec(spec: ItemSpec<'a>) -> Self {
                $name(spec)
            }
        }


        $(impl crate::style::$capability for $name<'_> {})*

        impl crate::view::FluentBuilder for $name<'_> {}
    };
}

item_type!(
    /// A child of a sequence: how it grows and shrinks along it, where it
    /// sits across it, its order and margins.
    SequenceItem, Grows, Aligns, Orders, Margins
);
item_type!(
    /// A child of a grid: the cells it spans, where it sits in them, its
    /// order and margins.
    GridItem, Spans, Aligns, Orders, Margins
);
item_type!(
    /// An item of any arrangement (`crate::rx`, whose elements are not
    /// typed by arrangement): every capability; the parent's arrangement
    /// reads the ones it has.
    AnyItem, Grows, Spans, Aligns, Orders, Margins
);
item_type!(
    /// A child out of the flow (every child of an overlay, or one added with
    /// `.overlay`): its insets in the parent's padding box and its margins.
    OverlayItem, Insets, Margins
);

impl<'a> OverlayItem<'a> {
    /// Out of its parent's flow, at its insets.
    #[inline(always)]
    pub(crate) fn out_of_flow() -> Self {
        Self::empty().item_op(Op::Position(Position::Absolute))
    }
}
