// Ordered arithmetic while collecting the inputs to a Fill distribution.
#![allow(unexpected_cfgs)]
#[allow(unused_imports)]
use crate::units::{Factor, Lu};
#[cfg(verus_keep_ghost)]
use super::*;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
pub trait NumericModel: Copy {
    spec fn zero_bits() -> Self;
    spec fn sum(left: Self,right: Self) -> Self;
    spec fn charge(left: Self,right: Self) -> Self;
    spec fn clamp_nonnegative(value: Self) -> Self;
    spec fn max_weight(old: Option<Self>, weight: Self) -> Self;
}
}

#[cfg(not(verus_keep_ghost))]
pub trait NumericModel: Copy {}
#[cfg(not(verus_keep_ghost))]
impl NumericModel for Lu {}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub trait Numeric: NumericModel {
    #[cfg_attr(verus_keep_ghost, verus_spec(returns Self::zero_bits(), no_unwind))]
    fn zero() -> Self;
    #[cfg_attr(verus_keep_ghost, verus_spec(returns Self::sum(self,other), no_unwind))]
    fn add(self, other: Self) -> Self;
    #[cfg_attr(verus_keep_ghost, verus_spec(returns Self::charge(self,other), no_unwind))]
    fn subtract(self, other: Self) -> Self;
    #[cfg_attr(verus_keep_ghost, verus_spec(returns Self::clamp_nonnegative(self), no_unwind))]
    fn nonnegative(self) -> Self;
    #[cfg_attr(verus_keep_ghost, verus_spec(returns Self::max_weight(old,weight), no_unwind))]
    fn unconstrained(old: Option<Self>, weight: Self) -> Self;
}

#[cfg(not(verus_keep_ghost))]
impl Numeric for Lu {
    #[inline(always)]
    fn zero() -> Self {
        Lu::ZERO
    }
    #[inline(always)]
    fn add(self, other: Self) -> Self {
        self + other
    }
    #[inline(always)]
    fn subtract(self, other: Self) -> Self {
        super::fill_budget::charge(self, other)
    }
    #[inline(always)]
    fn nonnegative(self) -> Self {
        super::fill_budget::nonnegative(self)
    }
    #[inline(always)]
    fn unconstrained(old: Option<Self>, weight: Self) -> Self {
        let abs_weight = weight.abs();
        old.map_or(abs_weight, |current| current.max(abs_weight))
    }
}

/// Weights: sums of factors, never clamped.
#[cfg(verus_keep_ghost)]
verus! {
impl NumericModel for Factor {
    open spec fn zero_bits() -> Self { Factor(0) }
    open spec fn sum(left: Self, right: Self) -> Self { crate::units::factor_sum(left, right) }
    open spec fn charge(left: Self, right: Self) -> Self { crate::units::factor_difference(left, right) }
    open spec fn clamp_nonnegative(value: Self) -> Self { if value.0 > 0 { value } else { Factor(0) } }
    open spec fn max_weight(old: Option<Self>, weight: Self) -> Self {
        match old {
            Some(current) => crate::units::factor_max(current, crate::units::factor_magnitude(weight)),
            None => crate::units::factor_magnitude(weight),
        }
    }
}
}

#[cfg(not(verus_keep_ghost))]
impl NumericModel for Factor {}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Numeric for Factor {
    #[inline(always)]
    fn zero() -> Self { Factor::ZERO }
    #[inline(always)]
    fn add(self, other: Self) -> Self { Factor::add(self, other) }
    #[inline(always)]
    fn subtract(self, other: Self) -> Self { Factor::sub(self, other) }
    #[inline(always)]
    fn nonnegative(self) -> Self { if self.0 > 0 { self } else { Factor::ZERO } }
    #[inline(always)]
    fn unconstrained(old: Option<Self>, weight: Self) -> Self {
        let magnitude = weight.abs();
        match old { Some(current) => current.max(magnitude), None => magnitude }
    }
}

/// A Fill distribution's inputs as they are collected: the budget left
/// (lengths), the weight shared (factors), and the largest weight of an
/// unconstrained child.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct FillCollection<F: Copy = Lu, W: Copy = Factor> {
    pub budget: F,
    pub weight: W,
    pub worst: Option<W>,
}

impl<F: Numeric, W: Numeric> FillCollection<F, W> {
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns fresh::<F, W>(budget), no_unwind))]
    pub fn new(budget: F) -> Self {
        Self {
            budget,
            weight: W::zero(),
            worst: None,
        }
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        ensures *final(self) == charge(*old(self),F::sum(start,end)),
        no_unwind
    ))]
    pub fn margin(&mut self, start: F, end: F) {
        self.budget = self.budget.subtract(start.add(end));
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(ensures *final(self) == charge(*old(self),size), no_unwind))]
    pub fn fixed(&mut self, size: F) {
        self.budget = self.budget.subtract(size);
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(ensures *final(self) == add_weight(*old(self),weight), no_unwind))]
    pub fn weight(&mut self, weight: W) {
        self.weight = self.weight.add(weight);
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(ensures *final(self) == record_worst(*old(self),weight), no_unwind))]
    pub fn mark_unconstrained(&mut self, weight: W) {
        self.worst = Some(W::unconstrained(self.worst, weight));
    }

    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    #[cfg_attr(verus_keep_ghost, verus_spec(returns finish(self), no_unwind))]
    pub fn finish(self) -> (F, W, Option<W>) {
        (self.budget.nonnegative(), self.weight, self.worst)
    }
}

#[inline(always)]
#[cfg_attr(verus_keep_ghost, verus_verify(dual_spec, open))]
#[cfg_attr(verus_keep_ghost, verus_spec(returns has_constraint(content,min,max), no_unwind))]
pub fn has_constraint<F: Copy>(content: Option<F>, min: Option<F>, max: Option<F>) -> bool {
    content.is_some() || min.is_some() || max.is_some()
}
