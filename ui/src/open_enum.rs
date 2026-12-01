//! `open_enum!`: a public enum that can grow, with views for matching it
//! exhaustively.
//!
//! The kit's public enums that apps match on and that will gain variants
//! (roles, keys, variants of components, paint operations) are
//! `#[non_exhaustive]`, so adding a variant is not a breaking change: an
//! app's `match` needs a `_ =>` arm. An app that would rather be told when
//! the kit adds a variant matches a view instead:
//!
//! ```
//! # use craft_ui::a11y::Role;
//! # use craft_ui::exhaustive;
//! fn describe(role: Role) -> &'static str {
//!     match role.into_exhaustive() {
//!         exhaustive::Role::Button => "button",
//!         exhaustive::Role::Link => "link",
//!         // ... every other role, by name: no `_ =>` arm, so a new role
//!         // in a later kit version is a compile error here.
//! #       _ => "other",
//!     }
//! }
//! ```
//!
//! The views are exempt from semver: matching one opts in to breaking when
//! the kit adds a variant. They implement no role traits, so they can't be
//! used where a name is expected; convert back with `From`.
//!
//! The declaration names a hidden module for the views:
//!
//! ```ignore
//! open_enum! {
//!     /// What an element is.
//!     #[derive(Clone, Copy, Debug, PartialEq, Eq)]
//!     pub enum Role in role_views { Button, Link, Heading(u8) }
//! }
//! ```
//!
//! emits `Role` (`#[non_exhaustive]`), `role_views::Owned` (the same enum,
//! exhaustive), `role_views::Ref<'_>` (borrowing each field), and
//! `Role::into_exhaustive`, `Role::as_exhaustive` and the `From` impls in
//! both directions. Each conversion is a `match` written by the macro, so
//! the views can't drift from the enum.

/// Declare a public, growable enum with exhaustive views (see the module
/// docs). Unit, tuple (up to eight fields) and struct variants are allowed.
#[macro_export]
macro_rules! open_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident in $views:ident $(with $cases:ident)? {
            $(
                $(#[$vmeta:meta])*
                $variant:ident
                $( ( $($tty:ty),* $(,)? ) )?
                $( { $($fname:ident : $fty:ty),* $(,)? } )?
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[non_exhaustive]
        $vis enum $name {
            $(
                $(#[$vmeta])*
                $variant $( ( $($tty),* ) )? $( { $($fname : $fty),* } )?
            ),*
        }

        /// Exhaustive views of the enum of the same name (see `open_enum!`):
        /// exempt from semver.
        #[doc(hidden)]
        $vis mod $views {
            #[allow(unused_imports)]
            use super::*;

            /// The enum, matched exhaustively: a new variant in a later
            /// version is a compile error where it is matched.
            $(#[$meta])*
            pub enum Owned {
                $(
                    $(#[$vmeta])*
                    $variant $( ( $($tty),* ) )? $( { $($fname : $fty),* } )?
                ),*
            }

            /// The enum, borrowed, matched exhaustively.
            #[derive(Clone, Copy, Debug)]
            pub enum Ref<'a> {
                $(
                    $variant $( ( $(&'a $tty),* ) )? $( { $($fname : &'a $fty),* } )?,
                )*
                /// Never made: it holds the lifetime for enums with no
                /// fields. Its uninhabited field lets matches leave it out.
                #[doc(hidden)]
                __Never(::core::marker::PhantomData<&'a ()>, ::core::convert::Infallible),
            }

            $crate::__open_enum_cases!([$($cases)?] $name; $($variant),*);
        }

        impl $name {
            /// This value as the exhaustive view (see `open_enum!`).
            #[inline]
            pub fn into_exhaustive(self) -> $views::Owned {
                $crate::__open_enum_match!(@go self; [$name] [$views::Owned]; []; $( [$variant $( ( $($tty),* ) )? $( { $($fname),* } )?] )*)
            }

            /// This value as the borrowed exhaustive view.
            #[inline]
            pub fn as_exhaustive(&self) -> $views::Ref<'_> {
                $crate::__open_enum_match!(@go self; [$name] [$views::Ref]; []; $( [$variant $( ( $($tty),* ) )? $( { $($fname),* } )?] )*)
            }
        }

        impl ::core::convert::From<$name> for $views::Owned {
            #[inline]
            fn from(value: $name) -> Self {
                value.into_exhaustive()
            }
        }

        impl ::core::convert::From<$views::Owned> for $name {
            #[inline]
            fn from(value: $views::Owned) -> Self {
                $crate::__open_enum_match!(@go value; [$views::Owned] [$name]; []; $( [$variant $( ( $($tty),* ) )? $( { $($fname),* } )?] )*)
            }
        }
    };
}

/// The `Cases` of an `open_enum!` declared `with cases`: a struct with a
/// field per variant, which `switch` takes, so every variant has its case.
#[doc(hidden)]
#[macro_export]
macro_rules! __open_enum_cases {
    ([] $($rest:tt)*) => {};
    ([cases] $name:ident; $($variant:ident),*) => {
        /// A case per variant, for `switch` (`crate::view::switch`): a field
        /// each, so every variant has its case.
        #[allow(non_snake_case)]
        pub struct Cases<$($variant),*> {
            $(pub $variant: $variant),*
        }

        #[allow(non_camel_case_types, dead_code)]
        enum Slot {
            $($variant),*
        }

        impl<'a, $($variant: $crate::view::switch::Case<'a>),*> $crate::view::switch::CaseList<'a, $name> for Cases<$($variant),*> {
            type Kinds = $crate::__case_kinds!('a; $($variant),*);
            fn into_cases(self) -> $crate::__alloc::vec::Vec<$crate::view::switch::CaseEntry<'a>> {
                $crate::__alloc::vec![$($crate::view::switch::Case::into_entry(self.$variant)),*]
            }
            fn index(key: &$name) -> usize {
                match key.as_exhaustive() {
                    $(Ref::$variant { .. } => Slot::$variant as usize,)*
                }
            }
        }
    };
}

/// The `match` behind `open_enum!`'s conversions: one arm per variant,
/// mapping each to the same variant of the other type with its fields.
#[doc(hidden)]
#[macro_export]
macro_rules! __open_enum_match {
    // Every variant has its arm.
    (@go $e:expr; [$($from:tt)*] [$($to:tt)*]; [$($arms:tt)*];) => {
        match $e { $($arms)* }
    };
    // A unit variant.
    (@go $e:expr; [$($from:tt)*] [$($to:tt)*]; [$($arms:tt)*]; [$v:ident] $($rest:tt)*) => {
        $crate::__open_enum_match!(@go $e; [$($from)*] [$($to)*]; [$($arms)* $($from)*::$v => $($to)*::$v,]; $($rest)*)
    };
    // A struct variant: its fields bind by name.
    (@go $e:expr; [$($from:tt)*] [$($to:tt)*]; [$($arms:tt)*]; [$v:ident { $($f:ident),* }] $($rest:tt)*) => {
        $crate::__open_enum_match!(@go $e; [$($from)*] [$($to)*]; [$($arms)* $($from)*::$v { $($f),* } => $($to)*::$v { $($f),* },]; $($rest)*)
    };
    // A tuple variant: its fields bind to names from a pool, one per type.
    (@go $e:expr; [$($from:tt)*] [$($to:tt)*]; [$($arms:tt)*]; [$v:ident ( $($t:ty),* )] $($rest:tt)*) => {
        $crate::__open_enum_match!(@tuple $e; [$($from)*] [$($to)*]; [$($arms)*]; $v; [$($t),*]; []; [f0 f1 f2 f3 f4 f5 f6 f7]; $($rest)*)
    };
    (@tuple $e:expr; [$($from:tt)*] [$($to:tt)*]; [$($arms:tt)*]; $v:ident; []; [$($b:ident)*]; [$($pool:ident)*]; $($rest:tt)*) => {
        $crate::__open_enum_match!(@go $e; [$($from)*] [$($to)*]; [$($arms)* $($from)*::$v($($b),*) => $($to)*::$v($($b),*),]; $($rest)*)
    };
    (@tuple $e:expr; [$($from:tt)*] [$($to:tt)*]; [$($arms:tt)*]; $v:ident; [$t:ty $(, $tr:ty)*]; [$($b:ident)*]; [$p:ident $($pool:ident)*]; $($rest:tt)*) => {
        $crate::__open_enum_match!(@tuple $e; [$($from)*] [$($to)*]; [$($arms)*]; $v; [$($tr),*]; [$($b)* $p]; [$($pool)*]; $($rest)*)
    };
}

#[cfg(test)]
mod tests {
    crate::open_enum! {
        /// A test enum with every kind of variant.
        #[derive(Clone, Debug, Default, PartialEq)]
        pub enum Sample in sample_views with cases {
            #[default]
            Unit,
            One(u8),
            Two(char, f32),
            Named { width: f32, label: &'static str },
        }
    }

    /// `with cases`: a field per variant, picked by the variant whatever
    /// its fields.
    #[test]
    fn cases_have_a_field_per_variant() {
        use crate::view::switch::CaseList;
        type Cases = sample_views::Cases<crate::view::Div<'static>, crate::view::Div<'static>, crate::view::Div<'static>, crate::view::Div<'static>>;
        let keys = [Sample::Unit, Sample::One(1), Sample::Two('a', 1.0), Sample::Named { width: 1.0, label: "x" }];
        let indices: alloc::vec::Vec<usize> = keys.iter().map(<Cases as CaseList<'static, Sample>>::index).collect();
        assert_eq!(indices, [0, 1, 2, 3]);
        let all: Cases = sample_views::Cases { Unit: crate::view::column(), One: crate::view::column(), Two: crate::view::row(), Named: crate::view::column() };
        assert_eq!(CaseList::<'static, Sample>::into_cases(all).len(), 4);
    }

    #[test]
    fn views_round_trip() {
        for value in [Sample::Unit, Sample::One(3), Sample::Two('x', 1.5), Sample::Named { width: 2.0, label: "a" }] {
            let owned = value.clone().into_exhaustive();
            assert_eq!(Sample::from(owned), value);
        }
        assert_eq!(Sample::default(), Sample::Unit);
    }

    #[test]
    fn borrowed_view_matches_every_variant() {
        fn describe(value: &Sample) -> alloc::string::String {
            match value.as_exhaustive() {
                sample_views::Ref::Unit => "unit".into(),
                sample_views::Ref::One(n) => alloc::format!("one {n}"),
                sample_views::Ref::Two(c, x) => alloc::format!("two {c} {x}"),
                sample_views::Ref::Named { width, label } => alloc::format!("named {width} {label}"),
            }
        }
        assert_eq!(describe(&Sample::Two('y', 0.5)), "two y 0.5");
        assert_eq!(describe(&Sample::Named { width: 1.0, label: "b" }), "named 1 b");
    }
}
