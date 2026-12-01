//! Traits shared by the components, as GPUI-Kit's `Sizable`,
//! `Disableable` and `Selectable`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::view::IntoProp;

crate::open_enum! {
/// A component size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size in size_views {
    XSmall,
    Small,
    #[default]
    Medium,
    Large,
}
}

impl Size {
    /// The control height in pixels.
    pub fn height(self) -> f32 {
        match self {
            Size::XSmall => 20.0,
            Size::Small => 24.0,
            Size::Medium => 32.0,
            Size::Large => 40.0,
        }
    }

    /// The horizontal padding in pixels.
    pub fn padding_x(self) -> f32 {
        match self {
            Size::XSmall => 6.0,
            Size::Small => 10.0,
            Size::Medium => 14.0,
            Size::Large => 20.0,
        }
    }

    /// Text size and leading in pixels.
    pub fn text(self) -> (f32, f32) {
        match self {
            Size::XSmall => (12.0, 16.0),
            Size::Small | Size::Medium => (14.0, 20.0),
            Size::Large => (16.0, 24.0),
        }
    }

    /// The icon size in pixels.
    pub fn icon(self) -> f32 {
        match self {
            Size::XSmall => 12.0,
            Size::Small => 14.0,
            Size::Medium => 16.0,
            Size::Large => 18.0,
        }
    }
}

/// Components with a size.
pub trait Sizable: Sized {
    fn with_size(self, size: Size) -> Self;

    fn xsmall(self) -> Self {
        self.with_size(Size::XSmall)
    }

    fn small(self) -> Self {
        self.with_size(Size::Small)
    }

    fn medium(self) -> Self {
        self.with_size(Size::Medium)
    }

    fn large(self) -> Self {
        self.with_size(Size::Large)
    }
}

/// Components that can be disabled. The value may be a signal.
pub trait Disableable<'a>: Sized {
    fn disabled(self, disabled: impl IntoProp<'a, bool>) -> Self;
}

/// Components that can be selected. The value may be a signal.
pub trait Selectable<'a>: Sized {
    fn selected(self, selected: impl IntoProp<'a, bool>) -> Self;
}

/// Implement `Styled` for a component whose root takes `self.style`.
macro_rules! styled_component {
    ($($ty:ty),* $(,)?) => {
        $(impl crate::style::Styled for $ty {
            #[inline(always)]
            fn style(&mut self) -> &mut crate::style::StyleRefinement {
                &mut self.style
            }
        })*
    };
}

pub(crate) use styled_component;

/// `.id(key)`, `.id_path(id)` and the crate's `.id_spec(spec)` for components
/// whose id is the field at `$($field).+` (an `Option<IdSpec>`). The id goes
/// on the component's root; its parts are named under it.
macro_rules! identified_component {
    ($($ty:ty => $($field:ident).+),* $(,)?) => {
        $(impl $ty {
            /// An id: say that something refers to this component (see
            /// `InteractiveElement::id`). Its parts are named under it.
            pub fn id(mut self, key: impl crate::name::IdKey) -> Self {
                self.$($field).+ = Some(crate::name::IdSpec::Key(crate::name::intern(&key)));
                self
            }

            /// A whole id path, as it is.
            pub fn id_path(mut self, id: crate::name::Id) -> Self {
                self.$($field).+ = Some(crate::name::IdSpec::Path(id));
                self
            }

            /// A kit part's id: `key` under the nearest element with an id.
            #[allow(dead_code)]
            pub(crate) fn part(mut self, key: impl crate::name::IdKey) -> Self {
                self.$($field).+ = Some(crate::name::IdSpec::Part(crate::name::intern(&key)));
                self
            }

            #[allow(dead_code)]
            pub(crate) fn id_spec(mut self, spec: Option<crate::name::IdSpec>) -> Self {
                if spec.is_some() {
                    self.$($field).+ = spec;
                }
                self
            }
        })*
    };
}

pub(crate) use identified_component;
