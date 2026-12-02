//! A group box's variants ([`GroupBoxVariant`]).

#[allow(unused_imports)]
use crate::alloc_prelude::*;






crate::open_enum! {
/// How a group box sets off its content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupBoxVariant in group_box_variant_views {
    /// No frame.
    #[default]
    Normal,
    /// A filled panel.
    Fill,
    /// A bordered panel.
    Outline,
}
}

impl GroupBoxVariant {
    /// The variant named `name`, ignoring case; `Normal` for any other.
    pub fn from_str(name: &str) -> Self {
        if name.eq_ignore_ascii_case("fill") {
            GroupBoxVariant::Fill
        } else if name.eq_ignore_ascii_case("outline") {
            GroupBoxVariant::Outline
        } else {
            GroupBoxVariant::Normal
        }
    }
}

#[cfg(test)]
mod tests {
    // gpui-component: group_box.rs
    #[test]
    fn test_group_variant_from_str() {
        use super::GroupBoxVariant;
        assert_eq!(GroupBoxVariant::from_str("normal"), GroupBoxVariant::Normal);
        assert_eq!(GroupBoxVariant::from_str("fill"), GroupBoxVariant::Fill);
        assert_eq!(GroupBoxVariant::from_str("outline"), GroupBoxVariant::Outline);
        assert_eq!(GroupBoxVariant::from_str("other"), GroupBoxVariant::Normal);
        assert_eq!(GroupBoxVariant::from_str("FILL"), GroupBoxVariant::Fill);
        assert_eq!(GroupBoxVariant::from_str("OutLine"), GroupBoxVariant::Outline);
    }
}
