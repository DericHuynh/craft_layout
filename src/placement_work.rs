// This module is included directly by the retained-view proof.
#![allow(unexpected_cfgs)]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementWork {
    Clean,
    Descendants,
    Subtree,
}

impl PlacementWork {

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.with_child(child, coupled_size_change), no_unwind))]
    pub fn with_child(self, child: Self, coupled_size_change: bool) -> Self {
        if coupled_size_change {
            Self::Subtree
        } else if matches!(self, Self::Clean) && !matches!(child, Self::Clean) {
            Self::Descendants
        } else {
            self
        }
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.visits(force), no_unwind))]
    pub fn visits(self, force: bool) -> bool {
        force || !matches!(self, Self::Clean)
    }

    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns self.writes(force), no_unwind))]
    pub fn writes(self, force: bool) -> bool {
        force || matches!(self, Self::Subtree)
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns update_scale_dirty(dirty,changed), no_unwind))]
pub fn update_scale_dirty(dirty: bool, changed: bool) -> bool {
    dirty || changed
}
