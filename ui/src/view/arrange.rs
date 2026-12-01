//! Containers typed by their arrangement, and items set by the parent
//! (`LAYOUT.md` §2.3).
//!
//! A container's type says how it arranges its children: `row()`,
//! `column()` and `sequence(axis)` make a [`Sequence`], `grid()` a
//! [`Grid`], `overlay()` an [`Overlay`]. What a child is to its parent (how
//! it grows, which cells it spans, where its insets put it) is its *item*,
//! written where the parent adds it and typed by the parent's arrangement:
//!
//! ```ignore
//! row()
//!     .child(icon)                                     // the default item
//!     .item(search, |it| it.grow(1.0))                 // it: SequenceItem
//!     .overlay(close, |at| at.top_2().right_2())       // out of the flow, in any container
//! grid().grid_cols(3).item(chart, |it| it.span(2, 1)) // it: GridItem
//! row().item(search, |it| it.span(2, 1));              // error: no `span` on `SequenceItem`
//! ```
//!
//! A property the parent does not read cannot be written: the item types
//! have only their arrangement's methods (capability traits: [`Grows`],
//! [`Aligns`], [`Spans`], [`Orders`], [`Insets`], [`Margins`]), and an
//! element's own builder (`Styled`) has none of them.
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
use alloc::boxed::Box;
use alloc::vec::Vec;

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
    Sequence,
    Grid,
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

/// A child's item as written: operations, and reactive operations that run
/// again when what they read changes. Applied to the child's style after
/// its own base, so a child cannot undo what its parent says of it.
#[derive(Default)]
pub struct ItemSpec<'a> {
    pub(crate) base: StyleRefinement,
    pub(crate) reactive: Vec<Box<dyn Fn(StyleRefinement) -> StyleRefinement + 'a>>,
}

impl ItemSpec<'_> {
    /// Whether resolving it reads signals.
    pub(crate) fn is_reactive(&self) -> bool {
        !self.reactive.is_empty()
    }

    /// Apply it to a style under construction (`StyleRefinement::apply`).
    pub(crate) fn apply(&self, style: &mut crate::style::Style, theme: &crate::theme::Theme) {
        self.base.apply(style, theme);
        for refine in &self.reactive {
            refine(StyleRefinement::default()).apply(style, theme);
        }
    }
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

/// One child and the item its parent gave it (`None`: the default).
pub struct Child<'a> {
    pub(crate) view: super::View<'a>,
    pub(crate) item: Option<Box<ItemSpec<'a>>>,
}

impl<'a> Child<'a> {
    pub(crate) fn plain(view: super::View<'a>) -> Self {
        Child { view, item: None }
    }

    pub(crate) fn with_item(view: super::View<'a>, item: ItemSpec<'a>) -> Self {
        Child { view, item: Some(Box::new(item)) }
    }
}

macro_rules! item_type {
    ($(#[$meta:meta])* $name:ident, $($capability:ident),*) => {
        $(#[$meta])*
        pub struct $name<'a>(ItemSpec<'a>);

        impl ItemOps for $name<'_> {
            #[inline(always)]
            fn op(mut self, op: Op) -> Self {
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

        impl<'a> $name<'a> {
            /// Item properties that follow signals: `f` runs tracked, and
            /// again when what it read changes
            /// (`.reactive(move |it| if wide.get() { it.grow(1.0) } else { it })`).
            #[inline(always)]
            pub fn reactive(mut self, f: impl Fn(Self) -> Self + 'a) -> Self {
                self.0.reactive.push(Box::new(move |mut refinement| {
                    refinement.refine(&f(Self::empty()).0.base);
                    refinement
                }));
                self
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
    /// A child out of the flow (every child of an overlay, or one added with
    /// `.overlay`): its insets in the parent's padding box and its margins.
    OverlayItem, Insets, Margins
);

impl<'a> OverlayItem<'a> {
    /// Out of its parent's flow, at its insets.
    #[inline(always)]
    pub(crate) fn out_of_flow() -> Self {
        Self::empty().op(Op::Position(Position::Absolute))
    }
}
