//! Tracks sized by their items, as CSS sizes a grid's tracks (css-grid-2
//! §12) and craft_layout's `grid_sizing` does: a template with a track as
//! long as its longest item ([`Track::Content`]), and the tracks an item
//! reaches past it (automatic ones). Its arithmetic is craft_layout's
//! lengths' to the unit: rounded half to even, infinities absorbing.

use crate::{Len, Track};
use alloc::vec::Vec;

/// A length as craft_layout's `Lu`: `i64::MAX` is unbounded, and sums and
/// products saturate short of the infinities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct L(i64);

/// A ratio as craft_layout's `Factor`, in units of 1/65536.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct F(i64);

const ONE: i64 = 1 << 16;

impl L {
    const ZERO: L = L(0);
    const INFINITY: L = L(i64::MAX);
}

impl F {
    const ZERO: F = F(0);
    const ONE: F = F(ONE);
}

/// `x` short of the infinities.
fn finite(x: i128) -> i64 { x.clamp(-(i64::MAX as i128 - 1), i64::MAX as i128 - 1) as i64 }

/// `n / d` for `d > 0`, rounded to the nearest, ties to even.
fn round_div(n: i128, d: i128) -> i128 {
    let (q, r) = (n.div_euclid(d), n.rem_euclid(d));
    let rest = d - r;
    if r < rest { q } else if r > rest || q % 2 != 0 { q + 1 } else { q }
}

/// `a · b / d`, as craft_layout's `mul_units`.
fn mul_units(a: i64, b: i64, d: i64) -> i64 {
    if a == i64::MAX || a == i64::MIN || b == i64::MAX || b == i64::MIN {
        return if a == 0 || b == 0 { 0 } else if (a > 0) == (b > 0) { i64::MAX } else { i64::MIN };
    }
    finite(round_div(a as i128 * b as i128, d as i128))
}

/// `a · s / b`, as craft_layout's `div_units`.
fn div_units(a: i64, s: i64, b: i64) -> i64 {
    if b == 0 { return if a == 0 { 0 } else if a > 0 { i64::MAX } else { i64::MIN }; }
    if a == i64::MAX || a == i64::MIN { return if (a > 0) == (b > 0) { i64::MAX } else { i64::MIN }; }
    if b == i64::MAX || b == i64::MIN { return 0; }
    let (n, d) = if b > 0 { (a as i128 * s as i128, b as i128) } else { (-(a as i128 * s as i128), -(b as i128)) };
    finite(round_div(n, d))
}

/// A sum as craft_layout's: infinities absorbing, finite sums saturated.
fn sum(a: i64, b: i64) -> i64 {
    if a == i64::MAX || b == i64::MAX { i64::MAX } else if a == i64::MIN || b == i64::MIN { i64::MIN } else { finite(a as i128 + b as i128) }
}

impl core::ops::Add for L { type Output = L; fn add(self, o: L) -> L { L(sum(self.0, o.0)) } }
impl core::ops::Sub for L {
    type Output = L;
    fn sub(self, o: L) -> L {
        if self.0 == i64::MAX || o.0 == i64::MIN { L(i64::MAX) } else if self.0 == i64::MIN || o.0 == i64::MAX { L(i64::MIN) } else { L(finite(self.0 as i128 - o.0 as i128)) }
    }
}
impl core::ops::AddAssign for L { fn add_assign(&mut self, o: L) { *self = *self + o; } }
impl core::ops::SubAssign for L { fn sub_assign(&mut self, o: L) { *self = *self - o; } }
impl core::ops::Mul<F> for L { type Output = L; fn mul(self, f: F) -> L { L(mul_units(self.0, f.0, ONE)) } }
impl core::ops::Mul<L> for F { type Output = L; fn mul(self, l: L) -> L { l * self } }
impl core::ops::Div<F> for L { type Output = L; fn div(self, f: F) -> L { L(div_units(self.0, ONE, f.0)) } }
impl core::ops::Div for L { type Output = L; fn div(self, o: L) -> L { L(div_units(self.0, ONE, o.0)) } }
impl core::iter::Sum for L { fn sum<I: Iterator<Item = L>>(iter: I) -> L { iter.fold(L::ZERO, |a, b| a + b) } }
impl core::ops::Add for F { type Output = F; fn add(self, o: F) -> F { F(sum(self.0, o.0)) } }
impl core::ops::AddAssign for F { fn add_assign(&mut self, o: F) { *self = *self + o; } }
impl core::iter::Sum for F { fn sum<I: Iterator<Item = F>>(iter: I) -> F { iter.fold(F::ZERO, |a, b| a + b) } }

/// The space the tracks are sized in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Space {
    /// A content box this long.
    Definite(Len),
    /// As small as the items allow.
    MinContent,
    /// As large as the items ask.
    MaxContent,
}

/// What an item asks of the tracks it spans: its footprints (margins in)
/// at its minimum, its min-content and its max-content length, whether
/// its minimum is automatic, and its padding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SizingItem {
    pub start: usize,
    pub span: usize,
    pub minimum: Len,
    pub auto_minimum: bool,
    pub min_content: Len,
    pub max_content: Len,
    pub padding: Len,
}

/// A track's lower bound: a length, automatic, or its items' max-content.
#[derive(Clone, Copy, Debug)]
enum Min { Px(L), Auto, MaxContent }

/// A track's upper bound: a length, a share of what is left, automatic,
/// or its items' max-content.
#[derive(Clone, Copy, Debug)]
enum Max { Px(L), Fr(F), Auto, MaxContent }

#[derive(Clone, Copy, Debug)]
struct State {
    min: Min,
    max: Max,
    base: L,
    limit: L,
    planned_base: L,
    planned_limit: L,
    incurred: L,
    infinitely_growable: bool,
}

impl State {
    fn new(min: Min, max: Max) -> Self {
        State { min, max, base: L::ZERO, limit: L::ZERO, planned_base: L::ZERO, planned_limit: L::ZERO, incurred: L::ZERO, infinitely_growable: false }
    }
    fn gutter(size: L) -> Self {
        let mut gutter = State::new(Min::Px(size), Max::Px(size));
        gutter.base = size;
        gutter.limit = size;
        gutter
    }
    fn flexible(&self) -> bool { matches!(self.max, Max::Fr(_)) }
    fn flex_factor(&self) -> F { match self.max { Max::Fr(fr) => fr, _ => F::ZERO } }
    fn min_fixed(&self) -> Option<L> { match self.min { Min::Px(px) => Some(px), _ => None } }
    fn max_fixed(&self) -> Option<L> { match self.max { Max::Px(px) => Some(px), _ => None } }
    fn max_limit(&self) -> Option<L> { self.max_fixed() }
    fn min_intrinsic(&self) -> bool { !matches!(self.min, Min::Px(_)) }
    fn max_intrinsic(&self) -> bool { matches!(self.max, Max::Auto | Max::MaxContent) }
    fn intrinsic(&self) -> bool { self.min_intrinsic() || self.max_intrinsic() }
    fn max_content_alike(&self) -> bool { matches!(self.max, Max::Auto | Max::MaxContent) }
    fn max_or_fit_content(&self) -> bool { matches!(self.max, Max::MaxContent) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Contribution { Minimum, Maximum }

/// Below this much space left, distributing stops (about a hundredth of a
/// pixel).
const SPACE_THRESHOLD: L = L(655);

/// An item's tracks and the gutters between them, in the list of tracks
/// with a gutter before and after each.
fn range(item: &SizingItem) -> core::ops::Range<usize> {
    let span = item.span.max(1);
    2 * item.start + 1..2 * (item.start + span)
}

fn crosses_flexible(tracks: &[State], item: &SizingItem) -> bool { tracks[range(item)].iter().any(State::flexible) }
fn crosses_intrinsic(tracks: &[State], item: &SizingItem) -> bool { tracks[range(item)].iter().any(State::intrinsic) }

/// The sum of the fixed upper bounds of what `item` spans, if each has one.
fn spanned_limit(tracks: &[State], item: &SizingItem) -> Option<L> {
    tracks[range(item)].iter().map(State::max_limit).sum()
}

/// What an item asks at least: its minimum, or with an automatic one, its
/// min-content where it spans an automatic track and no flexible one (or
/// one track), capped by fixed tracks' sum (no less than its padding).
fn minimum_contribution(tracks: &[State], item: &SizingItem) -> L {
    if !item.auto_minimum { return L(item.minimum); }
    let spanned = &tracks[range(item)];
    let spans_auto = spanned.iter().any(|track| matches!(track.min, Min::Auto));
    let one = item.span.max(1) == 1;
    if spans_auto && (one || !spanned.iter().any(State::flexible)) {
        match spanned.iter().map(State::max_fixed).sum::<Option<L>>() {
            Some(limit) => L(item.min_content).min(limit.max(L(item.padding))),
            None => L(item.min_content),
        }
    } else { L::ZERO }
}

/// The lengths of `tracks` (`gap` apart; the automatic ones past them as
/// many as the items reach) for `items` in `available` space: `inner`
/// where the content box is definite, `min_size` and `max_size` its fixed
/// bounds. Along the inline axis (columns).
pub(crate) fn size_tracks(tracks: &[Track], gap: Len, available: Space, inner: Option<Len>, min_size: Option<Len>, max_size: Option<Len>, items: &[SizingItem]) -> Vec<Len> {
    let count = items.iter().map(|item| item.start + item.span.max(1)).max().unwrap_or(0).max(tracks.len());
    let mut states: Vec<State> = Vec::with_capacity(2 * count + 1);
    states.push(State::gutter(L::ZERO));
    for k in 0..count {
        let (min, max) = match tracks.get(k) {
            Some(Track::Px(px)) => (Min::Px(L(*px)), Max::Px(L(*px))),
            Some(Track::Fr(w)) => (Min::Px(L::ZERO), Max::Fr(F(i64::from(*w) * ONE))),
            Some(Track::Content) => (Min::MaxContent, Max::MaxContent),
            None => (Min::Auto, Max::Auto),
        };
        let mut state = State::new(min, max);
        state.base = state.min_fixed().unwrap_or(L::ZERO);
        state.limit = state.max_fixed().unwrap_or(L::INFINITY);
        if state.limit < state.base { state.limit = state.base; }
        states.push(state);
        states.push(State::gutter(if k + 1 < count { L(gap) } else { L::ZERO }));
    }
    let items: Vec<SizingItem> = items.iter().copied()
        .filter(|item| item.start < count)
        .map(|mut item| { item.span = item.span.max(1).min(count - item.start); item })
        .collect();
    let fixed = states.iter().all(|track| track.base == track.limit && track.min_fixed().is_some());
    if !fixed {
        resolve_intrinsic(&mut states, &items, available);
        maximise(&mut states, available);
        let expansion = match inner {
            Some(inner) => Space::Definite(inner),
            None => match available { Space::MinContent => Space::MinContent, _ => Space::MaxContent },
        };
        expand_flexible(&mut states, &items, min_size.map(L), max_size.map(L), expansion);
        stretch_auto(&mut states, min_size.map(L), expansion);
    }
    states.iter().skip(1).step_by(2).map(|track| track.base.0).collect()
}

fn resolve_intrinsic(tracks: &mut [State], items: &[SizingItem], available: Space) {
    let mut order: Vec<(bool, usize, usize)> = items.iter().enumerate().map(|(i, item)| (crosses_flexible(tracks, item), item.span, i)).collect();
    order.sort_by_key(|&(flex, span, i)| (flex, if flex { 0 } else { span }, i));
    let mut at = 0;
    while at < order.len() {
        let (flex, span, _) = order[at];
        let mut end = at;
        while end < order.len() && order[end].0 == flex && (flex || order[end].1 == span) { end += 1; }
        let batch: Vec<&SizingItem> = order[at..end].iter().map(|&(_, _, i)| &items[i]).collect();
        if !flex && span == 1 { single_span(tracks, &batch, available); } else { spanning(tracks, &batch, flex, available); }
        at = end;
    }
    for track in tracks.iter_mut() {
        if track.limit == L::INFINITY { track.limit = track.base; }
    }
}

fn single_span(tracks: &mut [State], batch: &[&SizingItem], available: Space) {
    for &item in batch {
        let index = 2 * item.start + 1;
        let track = tracks[index];
        let base = match track.min {
            Min::MaxContent => track.base.max(L(item.max_content)),
            Min::Auto => {
                let space = match available {
                    Space::MinContent | Space::MaxContent => {
                        let minimum = minimum_contribution(tracks, item);
                        let limited = match track.max_limit() { Some(limit) => L(item.min_content).min(limit), None => L(item.min_content) };
                        limited.max(minimum)
                    }
                    Space::Definite(_) => minimum_contribution(tracks, item),
                };
                track.base.max(space)
            }
            Min::Px(_) => track.base,
        };
        tracks[index].base = base;
        let track = tracks[index];
        let planned = match track.max {
            Max::Auto | Max::MaxContent => Some(L(item.max_content)),
            _ => None,
        };
        if let Some(planned) = planned {
            tracks[index].planned_limit = tracks[index].planned_limit.max(planned);
        }
    }
    for track in tracks.iter_mut() {
        if track.planned_limit > L::ZERO {
            track.limit = if track.limit == L::INFINITY { track.planned_limit } else { track.limit.max(track.planned_limit) };
        }
        track.infinitely_growable = false;
        track.planned_limit = L::ZERO;
        if track.limit < track.base { track.limit = track.base; }
    }
}

fn flex_sum(tracks: &[State]) -> F { tracks.iter().filter(|track| track.flexible()).map(State::flex_factor).sum() }

/// `space` an item spanning flexible tracks gives them: past its
/// inflexible tracks', scaled by their weights (at most one).
fn flex_scaled(tracks: &[State], item: &SizingItem, space: L) -> L {
    let spanned = &tracks[range(item)];
    let inflexible: L = spanned.iter().filter(|track| !track.flexible()).map(|track| track.base).sum();
    let scale = flex_sum(spanned).min(F::ONE);
    inflexible + (space - inflexible).max(L::ZERO) * scale
}

fn spanning(tracks: &mut [State], batch: &[&SizingItem], flex: bool, available: Space) {
    let intrinsic = matches!(available, Space::MinContent | Space::MaxContent);
    let crossing: Vec<&SizingItem> = batch.iter().copied().filter(|item| crosses_intrinsic(tracks, item)).collect();
    for item in crossing {
        let space = if intrinsic {
            let minimum = minimum_contribution(tracks, item);
            let limited = match spanned_limit(tracks, item) { Some(limit) => L(item.min_content).min(limit), None => L(item.min_content) }.max(minimum);
            if flex { minimum.max(flex_scaled(tracks, item, limited)) } else { limited }
        } else { minimum_contribution(tracks, item) };
        if space > L::ZERO {
            to_base(flex, space, &mut tracks[range(item)], &|track: &State| track.min_intrinsic(), &|track: &State| track.limit, Contribution::Minimum);
        }
    }
    flush_base(tracks);
    let max_content_min = |track: &State| matches!(track.min, Min::MaxContent);
    for &item in batch {
        if !tracks[range(item)].iter().any(max_content_min) { continue; }
        let space = L(item.min_content);
        if space > L::ZERO {
            to_base(flex, space, &mut tracks[range(item)], &max_content_min, &|track: &State| track.limit, Contribution::Minimum);
        }
    }
    flush_base(tracks);
    if available == Space::MaxContent {
        let auto_min = |track: &State| matches!(track.min, Min::Auto);
        for &item in batch {
            if !tracks[range(item)].iter().any(|track| auto_min(track) || max_content_min(track)) { continue; }
            let mut space = match spanned_limit(tracks, item) { Some(limit) => L(item.max_content).min(limit), None => L(item.max_content) };
            if flex { space = flex_scaled(tracks, item, space); }
            if space > L::ZERO {
                if tracks[range(item)].iter().any(max_content_min) {
                    to_base(flex, space, &mut tracks[range(item)], &max_content_min, &|_: &State| L::INFINITY, Contribution::Maximum);
                } else {
                    to_base(flex, space, &mut tracks[range(item)], &auto_min, &|track: &State| track.limit, Contribution::Maximum);
                }
            }
        }
        flush_base(tracks);
    }
    for &item in batch {
        if !tracks[range(item)].iter().any(max_content_min) { continue; }
        let space = L(item.max_content);
        if space > L::ZERO {
            to_base(flex, space, &mut tracks[range(item)], &max_content_min, &|track: &State| track.limit, Contribution::Maximum);
        }
    }
    flush_base(tracks);
    for track in tracks.iter_mut() {
        if track.limit < track.base { track.limit = track.base; }
    }
    if !flex {
        let intrinsic_max = |track: &State| track.max_fixed().is_none() && !track.flexible();
        for &item in batch {
            if !tracks[range(item)].iter().any(intrinsic_max) { continue; }
            let space = L(item.min_content);
            if space > L::ZERO { to_limit(space, &mut tracks[range(item)], &intrinsic_max); }
        }
        flush_limit(tracks, true);
        let max_content_max = |track: &State| track.max_content_alike();
        for &item in batch {
            if !tracks[range(item)].iter().any(max_content_max) { continue; }
            let space = L(item.max_content);
            if space > L::ZERO { to_limit(space, &mut tracks[range(item)], &max_content_max); }
        }
        flush_limit(tracks, false);
    }
}

fn flush_base(tracks: &mut [State]) {
    for track in tracks.iter_mut() {
        track.base += track.planned_base;
        track.planned_base = L::ZERO;
    }
}

fn flush_limit(tracks: &mut [State], infinitely_growable: bool) {
    for track in tracks.iter_mut() {
        if track.planned_limit > L::ZERO {
            track.limit = if track.limit == L::INFINITY { track.base + track.planned_limit } else { track.limit + track.planned_limit };
            track.infinitely_growable = infinitely_growable;
        } else {
            track.infinitely_growable = false;
        }
        track.planned_limit = L::ZERO;
    }
}

fn to_base(flex: bool, space: L, tracks: &mut [State], affected: &dyn Fn(&State) -> bool, limit: &dyn Fn(&State) -> L, contribution: Contribution) {
    if flex {
        let filter = |track: &State| track.flexible() && affected(track);
        let total: F = tracks.iter().filter(|track| filter(track)).map(State::flex_factor).sum();
        if total > F::ZERO {
            to_base_by(space, tracks, &filter, &|track: &State| track.flex_factor(), limit, contribution);
        } else {
            to_base_by(space, tracks, &filter, &|_: &State| F::ONE, limit, contribution);
        }
    } else {
        to_base_by(space, tracks, affected, &|_: &State| F::ONE, limit, contribution);
    }
}

fn to_base_by(space: L, tracks: &mut [State], affected: &dyn Fn(&State) -> bool, share: &dyn Fn(&State) -> F, limit: &dyn Fn(&State) -> L, contribution: Contribution) {
    if space == L::ZERO || !tracks.iter().any(affected) { return; }
    let sizes: L = tracks.iter().map(|track| track.base).sum();
    let extra = (space - sizes).max(L::ZERO);
    let base = |track: &State| track.base;
    let extra = up_to_limits(extra, tracks, affected, share, &base, limit);
    if extra > L::ZERO {
        let beyond: fn(&State) -> bool = match contribution {
            Contribution::Minimum => |track: &State| track.max_intrinsic(),
            Contribution::Maximum => |track: &State| track.max_or_fit_content(),
        };
        let any = tracks.iter().any(|track| affected(track) && beyond(track));
        let filter = |track: &State| affected(track) && (!any || beyond(track));
        up_to_limits(extra, tracks, &filter, share, &base, &|_: &State| L::INFINITY);
    }
    for track in tracks.iter_mut() {
        if track.incurred > track.planned_base { track.planned_base = track.incurred; }
        track.incurred = L::ZERO;
    }
}

fn to_limit(space: L, tracks: &mut [State], affected: &dyn Fn(&State) -> bool) {
    if space == L::ZERO || !tracks.iter().any(affected) { return; }
    let sized = |track: &State| if track.limit == L::INFINITY { track.base } else { track.limit };
    let sizes: L = tracks.iter().map(sized).sum();
    let extra = (space - sizes).max(L::ZERO);
    let growable = |track: &State| affected(track) && (track.infinitely_growable || track.limit == L::INFINITY);
    let extra = up_to_limits(extra, tracks, &growable, &|_: &State| F::ONE, &sized, &|_: &State| L::INFINITY);
    if extra > L::ZERO {
        up_to_limits(extra, tracks, affected, &|_: &State| F::ONE, &sized, &|_: &State| L::INFINITY);
    }
    for track in tracks.iter_mut() {
        if track.incurred > track.planned_limit { track.planned_limit = track.incurred; }
        track.incurred = L::ZERO;
    }
}

/// Shares `space` out to the `affected` tracks by `share`, each up to its
/// `limit` from its `size`, as `incurred`, round by round; what is left.
fn up_to_limits(space: L, tracks: &mut [State], affected: &dyn Fn(&State) -> bool, share: &dyn Fn(&State) -> F, size: &dyn Fn(&State) -> L, limit: &dyn Fn(&State) -> L) -> L {
    let mut space = space;
    for _ in 0..tracks.len() + 1 {
        if space <= SPACE_THRESHOLD { break; }
        let open = |track: &State| affected(track) && size(track) + track.incurred < limit(track);
        let total: F = tracks.iter().filter(|track| open(track)).map(share).sum();
        if total == F::ZERO { break; }
        let step = tracks.iter().filter(|track| open(track))
            .map(|track| (limit(track) - size(track) - track.incurred) / share(track))
            .fold(L::INFINITY, L::min)
            .min(space / total);
        for track in tracks.iter_mut().filter(|track| affected(track)) {
            let increase = step * share(track);
            if increase > L::ZERO && size(track) + track.incurred + increase <= limit(track) + SPACE_THRESHOLD {
                track.incurred += increase;
                space -= increase;
            }
        }
    }
    space
}

fn maximise(tracks: &mut [State], available: Space) {
    let used: L = tracks.iter().map(|track| track.base).sum();
    let free = match available {
        Space::Definite(space) => L(space) - used,
        Space::MinContent => L::ZERO,
        Space::MaxContent => L::INFINITY,
    };
    if free == L::INFINITY {
        for track in tracks.iter_mut() { track.base = track.limit; }
    } else if free > L::ZERO {
        let base = |track: &State| track.base;
        up_to_limits(free, tracks, &|_: &State| true, &|_: &State| F::ONE, &base, &|track: &State| track.limit);
        for track in tracks.iter_mut() {
            track.base += track.incurred;
            track.incurred = L::ZERO;
        }
    }
}

/// The length of one share of `space` among the flexible tracks, the
/// others and the flexible ones their shares would shrink taken out.
fn size_of_fr(tracks: &[State], space: L) -> L {
    if space == L::ZERO { return L::ZERO; }
    let mut size = L::INFINITY;
    for _ in 0..tracks.len() + 1 {
        let mut used = L::ZERO;
        let mut factors = F::ZERO;
        for track in tracks {
            if track.flexible() && track.flex_factor() * size >= track.base { factors += track.flex_factor(); } else { used += track.base; }
        }
        let previous = size;
        size = (space - used) / factors.max(F::ONE);
        let valid = tracks.iter().all(|track| !track.flexible() || track.flex_factor() * size >= track.base || track.flex_factor() * previous < track.base);
        if valid { break; }
    }
    size
}

fn expand_flexible(tracks: &mut [State], items: &[SizingItem], min_size: Option<L>, max_size: Option<L>, space: Space) {
    let fraction = match space {
        Space::Definite(space) => {
            let used: L = tracks.iter().map(|track| track.base).sum();
            if L(space) - used <= L::ZERO { L::ZERO } else { size_of_fr(tracks, L(space)) }
        }
        Space::MinContent => L::ZERO,
        Space::MaxContent => {
            let by_tracks = tracks.iter().filter(|track| track.flexible())
                .map(|track| if track.flex_factor() > F::ONE { track.base / track.flex_factor() } else { track.base })
                .fold(L::ZERO, L::max);
            let by_items = items.iter().filter(|item| crosses_flexible(tracks, item))
                .map(|item| size_of_fr(&tracks[range(item)], L(item.max_content)))
                .fold(L::ZERO, L::max);
            let fraction = by_tracks.max(by_items);
            let size: L = tracks.iter().map(|track| if track.flexible() { track.base.max(track.flex_factor() * fraction) } else { track.base }).sum();
            if size < min_size.unwrap_or(L::ZERO) { size_of_fr(tracks, min_size.unwrap_or(L::ZERO)) }
            else if size > max_size.unwrap_or(L::INFINITY) { size_of_fr(tracks, max_size.unwrap_or(L::INFINITY)) }
            else { fraction }
        }
    };
    for track in tracks.iter_mut().filter(|track| track.flexible()) {
        track.base = track.base.max(track.flex_factor() * fraction);
    }
}

fn stretch_auto(tracks: &mut [State], min_size: Option<L>, space: Space) {
    let count = tracks.iter().filter(|track| matches!(track.max, Max::Auto)).count();
    if count == 0 { return; }
    let used: L = tracks.iter().map(|track| track.base).sum();
    let free = match space {
        Space::Definite(space) => L(space) - used,
        _ => match min_size { Some(size) => size - used, None => L::ZERO },
    };
    if free > L::ZERO {
        let share = free / L(count as i64 * ONE);
        for track in tracks.iter_mut().filter(|track| matches!(track.max, Max::Auto)) { track.base += share; }
    }
}
