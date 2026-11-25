//! The inline size of an ordinary Block box, shared by the batch block plan.

use crate::declarations::{LayoutParams, Size, X};
use crate::prepare_frame::FrameFloat;
use crate::solve::sizing_finish::{bounded_axis, inner, inside_margins, padding_for};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Width {
    pub(crate) regular: f32,
    pub(crate) resolved: f32,
    pub(crate) available: f32,
    pub(crate) maximum: Option<f32>,
}

/// Whether a block box's declarations have a direct width rule.
pub(crate) fn accepts_declarations(p: &LayoutParams, root: bool) -> bool {
    let inline = matches!(p.size.x, Size::Pixels(_) | Size::Fill) || !root && matches!(p.size.x, Size::Auto);
    let block = matches!(p.size.y, Size::Pixels(_) | Size::Auto | Size::FitContent) || root && matches!(p.size.y, Size::Fill);
    inline && block && p.min_size.x.is_none() && p.min_size.y.is_none() && p.max_size.y.is_none()
        && matches!(p.max_size.x, None | Some(Size::Pixels(_)))
}

#[inline(always)]
pub(crate) fn width<F: FrameFloat>(p: &LayoutParams, parent: f32, root: bool) -> Width {
    let [before, after] = p.margin.x;
    let regular = match p.size.x {
        Size::Pixels(pixels) => pixels,
        _ if root => parent,
        _ => inside_margins::<F>(parent, [F::margin(before), F::margin(after)]),
    };
    let maximum = match p.max_size.x { Some(Size::Pixels(pixels)) => Some(pixels), _ => None };
    let pad = padding_for::<F>(p, X);
    let resolved = bounded_axis::<F>(regular, None, maximum, if root { None } else { Some(pad) });
    Width { regular, resolved, available: inner::<F>(resolved, pad), maximum }
}
