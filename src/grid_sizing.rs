//! Grid track sizing (CSS Grid §11/§12) for any number of tracks: the
//! sizes of a grid's tracks on one axis from their sizing functions and
//! what the items placed in them contribute.
//!
//! The steps follow the specification as browsers implement it (the
//! conformance fixtures are Chrome's), with the same quirks Taffy records:
//!
//! 1. Initialize each track's base size and growth limit from its bounds.
//! 2. Resolve intrinsic sizes: single-track items size their tracks
//!    directly; items spanning several tracks are taken in order of span
//!    and distribute what they need beyond the spanned tracks, first to
//!    base sizes (intrinsic, content-based and max-content minimums) and
//!    then to growth limits; items crossing a flexible track are taken
//!    last, together, and distribute to the flexible tracks in proportion
//!    to their `fr`.
//! 3. Maximize: free space grows the base sizes to the growth limits.
//! 4. Expand flexible tracks to the largest `fr` size that fits (or, sized
//!    by content, the largest any flexible track or item needs).
//! 5. Stretch `auto` tracks into what is still free.
//!
//! Gutters are tracks of their own between the real ones, fixed at the
//! gap, so an item's spanned range includes the gaps it crosses.
#![allow(unexpected_cfgs)]

#[allow(unused_imports)]
use crate::units::{Factor, Lu};
use alloc::vec::Vec;
use crate::declarations::{Track, TrackMax, TrackMin};

/// The space a grid's tracks are sized in along one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Space {
    Definite(Lu),
    MinContent,
    MaxContent,
}

/// What an item placed in the tracks needs along the axis, margins
/// included. `auto_minimum`: its minimum is CSS's automatic minimum (its
/// content-based minimum where that applies, else zero) rather than
/// `minimum`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SizingItem {
    /// The first track it spans, and how many.
    pub start: usize,
    pub span: usize,
    pub minimum: Lu,
    pub auto_minimum: bool,
    pub min_content: Lu,
    pub max_content: Lu,
    /// A scroll container: its automatic minimum is zero and its
    /// contributions are not raised to its min-content.
    pub scroll: bool,
    /// Its padding on the axis: a content-based minimum clamped by fixed
    /// tracks never goes below it.
    pub padding: Lu,
}

/// The grid's axis: its tracks, the gap between them, the space it sizes
/// them in, its inner size when definite, its inner minimum and maximum,
/// and whether free space stretches its `auto` tracks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Axis<'a> {
    pub tracks: &'a [Track],
    pub gap: Lu,
    pub available: Space,
    pub inner: Option<Lu>,
    pub min_size: Option<Lu>,
    pub max_size: Option<Lu>,
    pub stretch: bool,
    /// The inline axis (columns): sized under a min-content constraint,
    /// its flexible tracks do not expand.
    pub inline: bool,
}

/// A track's lower bound with its length in units and percentages resolved.
#[derive(Clone, Copy, Debug)]
enum Min { Px(Lu), Auto, MinContent, MaxContent }

/// A track's upper bound with its lengths in units and percentages resolved.
#[derive(Clone, Copy, Debug)]
enum Max { Px(Lu), Fr(Factor), Auto, MinContent, MaxContent, FitContent(Lu) }

#[derive(Clone, Copy, Debug)]
struct State {
    min: Min,
    max: Max,
    base: Lu,
    limit: Lu,
    fit_limit: Lu,
    planned_base: Lu,
    planned_limit: Lu,
    incurred: Lu,
    infinitely_growable: bool,
}

impl State {
    fn new(min: Min, max: Max) -> Self {
        State { min, max, base: Lu::ZERO, limit: Lu::ZERO, fit_limit: Lu::INFINITY, planned_base: Lu::ZERO, planned_limit: Lu::ZERO, incurred: Lu::ZERO, infinitely_growable: false }
    }
    fn gutter(size: Lu) -> Self {
        let mut gutter = State::new(Min::Px(size), Max::Px(size));
        gutter.base = size;
        gutter.limit = size;
        gutter
    }
    fn flexible(&self) -> bool { matches!(self.max, Max::Fr(_)) }
    fn flex_factor(&self) -> Factor { match self.max { Max::Fr(fr) => fr, _ => Factor::ZERO } }
    fn min_fixed(&self) -> Option<Lu> { match self.min { Min::Px(px) => Some(px), _ => None } }
    fn max_fixed(&self) -> Option<Lu> { match self.max { Max::Px(px) => Some(px), _ => None } }
    /// A fixed upper bound or a `fit-content()` argument.
    fn max_limit(&self) -> Option<Lu> { match self.max { Max::Px(px) | Max::FitContent(px) => Some(px), _ => None } }
    fn min_intrinsic(&self) -> bool { !matches!(self.min, Min::Px(_)) }
    fn max_intrinsic(&self) -> bool { matches!(self.max, Max::Auto | Max::MinContent | Max::MaxContent | Max::FitContent(_)) }
    fn intrinsic(&self) -> bool { self.min_intrinsic() || self.max_intrinsic() }
    fn max_content_alike(&self) -> bool { matches!(self.max, Max::Auto | Max::MaxContent | Max::FitContent(_)) }
    fn max_or_fit_content(&self) -> bool { matches!(self.max, Max::MaxContent | Max::FitContent(_)) }
    fn fit_limited(&self) -> Lu { self.limit.min(self.fit_limit) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Contribution { Minimum, Maximum }

/// A hundredth of a pixel, at least one unit.
const SPACE_THRESHOLD: Lu = crate::units::Lu((crate::units::PER_PX + 99) / 100);
const ITEM_THRESHOLD: Lu = Lu::ZERO;

/// The internal index range of the tracks (and the gutters between them)
/// an item spans.
fn range(item: &SizingItem) -> core::ops::Range<usize> {
    let span = item.span.max(1);
    2 * item.start + 1..2 * (item.start + span)
}

fn crosses_flexible(tracks: &[State], item: &SizingItem) -> bool { tracks[range(item)].iter().any(State::flexible) }

fn crosses_intrinsic(tracks: &[State], item: &SizingItem) -> bool { tracks[range(item)].iter().any(State::intrinsic) }

/// The sum of the fixed upper bounds (and `fit-content()` arguments) of the
/// spanned tracks, when they all have one.
fn spanned_limit(tracks: &[State], item: &SizingItem) -> Option<Lu> {
    tracks[range(item)].iter().map(State::max_limit).sum()
}

/// The sum of the fixed upper bounds of the spanned tracks, when they all have one.
fn spanned_fixed_limit(tracks: &[State], item: &SizingItem) -> Option<Lu> {
    tracks[range(item)].iter().map(State::max_fixed).sum()
}

/// CSS's minimum contribution: an automatic minimum is the content-based
/// minimum when the item spans an `auto`-minimum track and, spanning
/// several, no flexible one; clamped by the spanned fixed upper bounds.
fn minimum_contribution(tracks: &[State], item: &SizingItem) -> Lu {
    if !item.auto_minimum { return item.minimum; }
    if item.scroll { return Lu::ZERO; }
    let spanned = &tracks[range(item)];
    let spans_auto = spanned.iter().any(|track| matches!(track.min, Min::Auto));
    let one = item.span.max(1) == 1;
    if spans_auto && (one || !spanned.iter().any(State::flexible)) {
        match spanned_fixed_limit(tracks, item) {
            Some(limit) => item.min_content.min(limit.max(item.padding)),
            None => item.min_content,
        }
    } else { Lu::ZERO }
}

/// The tracks' sizes along the axis.
pub(crate) fn size_tracks(axis: Axis<'_>, items: &[SizingItem]) -> Vec<Lu> {
    let count = axis.tracks.len();
    let mut tracks: Vec<State> = Vec::with_capacity(2 * count + 1);
    tracks.push(State::gutter(Lu::ZERO));
    for (k, track) in axis.tracks.iter().enumerate() {
        // Percentages of a definite inner size are lengths; of an indefinite
        // one they behave as `auto` (a fit-content() percentage, unlimited).
        let min = match track.min {
            TrackMin::Px(px) => Min::Px(px),
            TrackMin::Auto => Min::Auto,
            TrackMin::MinContent => Min::MinContent,
            TrackMin::MaxContent => Min::MaxContent,
            TrackMin::Percent(fraction) => match axis.inner { Some(inner) => Min::Px(inner.scale(fraction)), None => Min::Auto },
        };
        let max = match track.max {
            TrackMax::Px(px) => Max::Px(px),
            TrackMax::Fr(fr) => Max::Fr(fr),
            TrackMax::Auto => Max::Auto,
            TrackMax::MinContent => Max::MinContent,
            TrackMax::MaxContent => Max::MaxContent,
            TrackMax::FitContent(px) => Max::FitContent(px),
            TrackMax::Percent(fraction) => match axis.inner { Some(inner) => Max::Px(inner.scale(fraction)), None => Max::Auto },
            TrackMax::FitContentPercent(fraction) => Max::FitContent(match axis.inner { Some(inner) => inner.scale(fraction), None => Lu::INFINITY }),
        };
        let mut state = State::new(min, max);
        // 11.4: fixed bounds, else a zero base and an infinite growth limit.
        state.base = state.min_fixed().unwrap_or(Lu::ZERO);
        state.limit = state.max_fixed().unwrap_or(Lu::INFINITY);
        if state.limit < state.base { state.limit = state.base; }
        if let Max::FitContent(cap) = max { state.fit_limit = cap; }
        tracks.push(state);
        tracks.push(State::gutter(if k + 1 < count { axis.gap } else { Lu::ZERO }));
    }
    let items: Vec<SizingItem> = items.iter().copied()
        .filter(|item| item.start < count)
        .map(|mut item| { item.span = item.span.max(1).min(count - item.start); item })
        .collect();

    let fixed = tracks.iter().all(|track| track.base == track.limit && track.min_fixed().is_some());
    if !fixed {
        resolve_intrinsic(&mut tracks, &items, axis.available);
        maximise(&mut tracks, axis.available);
        let expansion = match axis.inner {
            Some(inner) => Space::Definite(inner),
            None => match axis.available {
                Space::MinContent if axis.inline => Space::MinContent,
                _ => Space::MaxContent,
            },
        };
        expand_flexible(&mut tracks, &items, axis.min_size, axis.max_size, expansion);
        if axis.stretch { stretch_auto(&mut tracks, axis.min_size, expansion); }
    }
    tracks.iter().skip(1).step_by(2).map(|track| track.base).collect()
}

/// 11.5: resolve intrinsic track sizes.
fn resolve_intrinsic(tracks: &mut [State], items: &[SizingItem], available: Space) {
    // Items in order of span, those crossing a flexible track last, together.
    let mut order: Vec<(bool, usize, usize)> = items.iter().enumerate()
        .map(|(i, item)| (crosses_flexible(tracks, item), item.span, i)).collect();
    order.sort_by_key(|&(flex, span, i)| (flex, if flex { 0 } else { span }, i));
    let mut at = 0;
    while at < order.len() {
        let (flex, span, _) = order[at];
        let mut end = at;
        while end < order.len() && order[end].0 == flex && (flex || order[end].1 == span) { end += 1; }
        let batch: Vec<&SizingItem> = order[at..end].iter().map(|&(_, _, i)| &items[i]).collect();
        if !flex && span == 1 {
            single_span(tracks, &batch, available);
        } else {
            spanning(tracks, &batch, flex, available);
        }
        at = end;
    }
    // Step 5: an infinite growth limit becomes the base size.
    for track in tracks.iter_mut() {
        if track.limit == Lu::INFINITY { track.limit = track.base; }
    }
}

/// 11.5 step 2: tracks sized by their single-track items.
fn single_span(tracks: &mut [State], batch: &[&SizingItem], available: Space) {
    for &item in batch {
        let index = 2 * item.start + 1;
        let track = tracks[index];
        let base = match track.min {
            Min::MinContent => track.base.max(item.min_content),
            Min::MaxContent => track.base.max(item.max_content),
            Min::Auto => {
                let space = match available {
                    Space::MinContent | Space::MaxContent if !item.scroll => {
                        let minimum = minimum_contribution(tracks, item);
                        let limited = match track.max_limit() { Some(limit) => item.min_content.min(limit), None => item.min_content };
                        limited.max(minimum)
                    }
                    _ => minimum_contribution(tracks, item),
                };
                track.base.max(space)
            }
            // Percentages are lengths or `auto` by now.
            Min::Px(_) => track.base,
        };
        tracks[index].base = base;
        let track = tracks[index];
        let min_content = if track.intrinsic() { Some(item.min_content) } else { None };
        let planned = match track.max {
            Max::FitContent(cap) => {
                let max_content = item.max_content.min(cap);
                match min_content {
                    Some(min_content) if !item.scroll => Some(min_content.max(max_content)),
                    _ => Some(max_content),
                }
            }
            Max::Auto | Max::MaxContent => Some(item.max_content),
            Max::MinContent => min_content,
            _ => None,
        };
        if let Some(planned) = planned {
            tracks[index].planned_limit = tracks[index].planned_limit.max(planned);
        }
    }
    for track in tracks.iter_mut() {
        if track.planned_limit > Lu::ZERO {
            track.limit = if track.limit == Lu::INFINITY { track.planned_limit } else { track.limit.max(track.planned_limit) };
        }
        track.infinitely_growable = false;
        track.planned_limit = Lu::ZERO;
        if track.limit < track.base { track.limit = track.base; }
    }
}

fn flex_sum(tracks: &[State]) -> Factor { tracks.iter().filter(|track| track.flexible()).map(State::flex_factor).sum() }

/// For an item crossing flexible tracks: its contribution beyond the
/// spanned inflexible tracks, scaled by the crossed `fr` sum clamped at one.
fn flex_scaled(tracks: &[State], item: &SizingItem, space: Lu) -> Lu {
    let spanned = &tracks[range(item)];
    let inflexible: Lu = spanned.iter().filter(|track| !track.flexible()).map(|track| track.base).sum();
    let scale = flex_sum(spanned).min(Factor::ONE);
    inflexible + (space - inflexible).max(Lu::ZERO).scale(scale)
}

/// 11.5 steps 3 and 4: one batch of items spanning several tracks, or all
/// the items crossing a flexible track.
fn spanning(tracks: &mut [State], batch: &[&SizingItem], flex: bool, available: Space) {
    let intrinsic = matches!(available, Space::MinContent | Space::MaxContent);
    // 1. Intrinsic minimums: the base sizes of tracks with an intrinsic minimum.
    let crossing: Vec<&SizingItem> = batch.iter().copied().filter(|item| crosses_intrinsic(tracks, item)).collect();
    for item in crossing {
        let space = if intrinsic && !item.scroll {
            let minimum = minimum_contribution(tracks, item);
            let limited = match spanned_limit(tracks, item) { Some(limit) => item.min_content.min(limit), None => item.min_content }.max(minimum);
            if flex { minimum.max(flex_scaled(tracks, item, limited)) } else { limited }
        } else { minimum_contribution(tracks, item) };
        if space > Lu::ZERO {
            let limit = |track: &State| if item.scroll { track.fit_limited() } else { track.limit };
            to_base(flex, space, &mut tracks[range(item)], &|track: &State| track.min_intrinsic(), &limit, Contribution::Minimum);
        }
    }
    flush_base(tracks);
    // 2. Content-based minimums: min- and max-content minimums take min-content contributions.
    let content_min = |track: &State| matches!(track.min, Min::MinContent | Min::MaxContent);
    for &item in batch {
        if !tracks[range(item)].iter().any(content_min) { continue; }
        let space = item.min_content;
        if space > Lu::ZERO {
            let limit = |track: &State| if item.scroll { track.fit_limited() } else { track.limit };
            to_base(flex, space, &mut tracks[range(item)], &content_min, &limit, Contribution::Minimum);
        }
    }
    flush_base(tracks);
    // 3. Max-content minimums, under a max-content constraint: auto and max-content minimums.
    let max_content_min = |track: &State| matches!(track.min, Min::MaxContent);
    if available == Space::MaxContent {
        let auto_min = |track: &State| matches!(track.min, Min::Auto) && !matches!(track.max, Max::MinContent);
        for &item in batch {
            if !tracks[range(item)].iter().any(|track| auto_min(track) || max_content_min(track)) { continue; }
            let mut space = match spanned_limit(tracks, item) { Some(limit) => item.max_content.min(limit), None => item.max_content };
            if flex { space = flex_scaled(tracks, item, space); }
            if space > Lu::ZERO {
                if tracks[range(item)].iter().any(max_content_min) {
                    to_base(flex, space, &mut tracks[range(item)], &max_content_min, &|_: &State| Lu::INFINITY, Contribution::Maximum);
                } else {
                    to_base(flex, space, &mut tracks[range(item)], &auto_min, &|track: &State| track.fit_limited(), Contribution::Maximum);
                }
            }
        }
        flush_base(tracks);
    }
    // In all cases, max-content minimums take max-content contributions.
    for &item in batch {
        if !tracks[range(item)].iter().any(max_content_min) { continue; }
        let space = item.max_content;
        if space > Lu::ZERO {
            to_base(flex, space, &mut tracks[range(item)], &max_content_min, &|track: &State| track.limit, Contribution::Maximum);
        }
    }
    flush_base(tracks);
    // 4. No growth limit below its base size.
    for track in tracks.iter_mut() {
        if track.limit < track.base { track.limit = track.base; }
    }
    if !flex {
        // 5. Intrinsic maximums take min-content contributions.
        let intrinsic_max = |track: &State| track.max_fixed().is_none() && !track.flexible();
        for &item in batch {
            if !tracks[range(item)].iter().any(intrinsic_max) { continue; }
            let space = item.min_content;
            if space > Lu::ZERO { to_limit(space, &mut tracks[range(item)], &intrinsic_max); }
        }
        flush_limit(tracks, true);
        // 6. Max-content maximums take max-content contributions.
        let max_content_max = |track: &State| track.max_content_alike();
        for &item in batch {
            if !tracks[range(item)].iter().any(max_content_max) { continue; }
            let space = item.max_content;
            if space > Lu::ZERO { to_limit(space, &mut tracks[range(item)], &max_content_max); }
        }
        flush_limit(tracks, false);
    }
}

fn flush_base(tracks: &mut [State]) {
    for track in tracks.iter_mut() {
        track.base += track.planned_base;
        track.planned_base = Lu::ZERO;
    }
}

fn flush_limit(tracks: &mut [State], infinitely_growable: bool) {
    for track in tracks.iter_mut() {
        if track.planned_limit > Lu::ZERO {
            track.limit = if track.limit == Lu::INFINITY { track.base + track.planned_limit } else { track.limit + track.planned_limit };
            track.infinitely_growable = infinitely_growable;
        } else {
            track.infinitely_growable = false;
        }
        track.planned_limit = Lu::ZERO;
    }
}

/// 11.5.1: distribute an item's `space` beyond the spanned tracks to the
/// base sizes of the `affected` ones.
fn to_base(flex: bool, space: Lu, tracks: &mut [State], affected: &dyn Fn(&State) -> bool,
    limit: &dyn Fn(&State) -> Lu, contribution: Contribution,
) {
    if flex {
        let filter = |track: &State| track.flexible() && affected(track);
        let sum: Factor = tracks.iter().filter(|track| filter(track)).map(State::flex_factor).sum();
        if sum > Factor::ZERO {
            to_base_by(space, tracks, &filter, &|track: &State| track.flex_factor(), limit, contribution);
        } else {
            to_base_by(space, tracks, &filter, &|_: &State| Factor::ONE, limit, contribution);
        }
    } else {
        to_base_by(space, tracks, affected, &|_: &State| Factor::ONE, limit, contribution);
    }
}

fn to_base_by(space: Lu, tracks: &mut [State], affected: &dyn Fn(&State) -> bool, share: &dyn Fn(&State) -> Factor,
    limit: &dyn Fn(&State) -> Lu, contribution: Contribution,
) {
    if space == Lu::ZERO || !tracks.iter().any(|track| affected(track)) { return; }
    let sizes: Lu = tracks.iter().map(|track| track.base).sum();
    let extra = (space - sizes).max(Lu::ZERO);
    let base = |track: &State| track.base;
    let extra = up_to_limits(extra, tracks, affected, share, &base, limit);
    if extra > ITEM_THRESHOLD {
        // Beyond limits: tracks with an intrinsic (or, for maximums, a
        // max-content) upper bound, or all affected ones without such.
        let beyond: fn(&State) -> bool = match contribution {
            Contribution::Minimum => |track: &State| track.max_intrinsic(),
            Contribution::Maximum => |track: &State| track.max_or_fit_content(),
        };
        let any = tracks.iter().any(|track| affected(track) && beyond(track));
        let filter = |track: &State| affected(track) && (!any || beyond(track));
        up_to_limits(extra, tracks, &filter, share, &base, &|track: &State| track.fit_limit);
    }
    for track in tracks.iter_mut() {
        if track.incurred > track.planned_base { track.planned_base = track.incurred; }
        track.incurred = Lu::ZERO;
    }
}

/// 11.5.1 for growth limits.
fn to_limit(space: Lu, tracks: &mut [State], affected: &dyn Fn(&State) -> bool) {
    if space == Lu::ZERO || !tracks.iter().any(|track| affected(track)) { return; }
    let sized = |track: &State| if track.limit == Lu::INFINITY { track.base } else { track.limit };
    let sizes: Lu = tracks.iter().map(sized).sum();
    let extra = (space - sizes).max(Lu::ZERO);
    let growable = |track: &State| affected(track) && (track.infinitely_growable || track.limit == Lu::INFINITY);
    let extra = up_to_limits(extra, tracks, &growable, &|_: &State| Factor::ONE, &sized, &|track: &State| track.fit_limit);
    if extra > Lu::ZERO {
        up_to_limits(extra, tracks, affected, &|_: &State| Factor::ONE, &sized, &|track: &State| track.fit_limit);
    }
    for track in tracks.iter_mut() {
        if track.incurred > track.planned_limit { track.planned_limit = track.incurred; }
        track.incurred = Lu::ZERO;
    }
}

/// Share `space` among the affected tracks (in proportion to `share`),
/// each up to `limit` on its `size`; what could not be placed.
fn up_to_limits(space: Lu, tracks: &mut [State], affected: &dyn Fn(&State) -> bool, share: &dyn Fn(&State) -> Factor,
    size: &dyn Fn(&State) -> Lu, limit: &dyn Fn(&State) -> Lu,
) -> Lu {
    let mut space = space;
    for _ in 0..tracks.len() + 1 {
        if space <= SPACE_THRESHOLD { break; }
        let open = |track: &State| affected(track) && size(track) + track.incurred < limit(track);
        let sum: Factor = tracks.iter().filter(|track| open(track)).map(share).sum();
        if sum == Factor::ZERO { break; }
        // Pixels per unit of share, at 16 fractional bits.
        let step = tracks.iter().filter(|track| open(track))
            .map(|track| (limit(track) - size(track) - track.incurred).per(share(track)))
            .fold(Factor::INFINITY, Factor::min)
            .min(space.per(sum));
        for track in tracks.iter_mut().filter(|track| affected(track)) {
            let increase = step.apportion(share(track));
            if increase > Lu::ZERO && size(track) + track.incurred + increase <= limit(track) + SPACE_THRESHOLD {
                track.incurred += increase;
                space -= increase;
            }
        }
    }
    space
}

/// 11.6: grow the base sizes into the free space, up to the growth limits.
fn maximise(tracks: &mut [State], available: Space) {
    let used: Lu = tracks.iter().map(|track| track.base).sum();
    let free = match available {
        Space::Definite(space) => space - used,
        Space::MinContent => Lu::ZERO,
        Space::MaxContent => Lu::INFINITY,
    };
    if free == Lu::INFINITY {
        for track in tracks.iter_mut() { track.base = track.limit; }
    } else if free > Lu::ZERO {
        let base = |track: &State| track.base;
        up_to_limits(free, tracks, &|_: &State| true, &|_: &State| Factor::ONE, &base, &|track: &State| track.fit_limited());
        for track in tracks.iter_mut() {
            track.base += track.incurred;
            track.incurred = Lu::ZERO;
        }
    }
}

/// 11.7.1: the largest `fr` size that keeps the tracks within `space`, as a
/// share (pixels per `fr`, at 16 fractional bits).
fn size_of_fr(tracks: &[State], space: Lu) -> Factor {
    if space == Lu::ZERO { return Factor::ZERO; }
    let mut size = Factor::INFINITY;
    for _ in 0..tracks.len() + 1 {
        let mut used = Lu::ZERO;
        let mut factors = Factor::ZERO;
        for track in tracks {
            if track.flexible() && size.apportion(track.flex_factor()) >= track.base { factors += track.flex_factor(); }
            else { used += track.base; }
        }
        let previous = size;
        size = (space - used).per(factors.max(Factor::ONE));
        let valid = tracks.iter().all(|track| !track.flexible()
            || size.apportion(track.flex_factor()) >= track.base || previous.apportion(track.flex_factor()) < track.base);
        if valid { break; }
    }
    size
}

/// 11.7: expand the flexible tracks.
fn expand_flexible(tracks: &mut [State], items: &[SizingItem], min_size: Option<Lu>, max_size: Option<Lu>, space: Space) {
    let fraction = match space {
        Space::Definite(space) => {
            let used: Lu = tracks.iter().map(|track| track.base).sum();
            if space - used <= Lu::ZERO { Factor::ZERO } else { size_of_fr(tracks, space) }
        }
        Space::MinContent => Factor::ZERO,
        Space::MaxContent => {
            let by_tracks = tracks.iter().filter(|track| track.flexible())
                .map(|track| if track.flex_factor() > Factor::ONE { track.base.per(track.flex_factor()) } else { track.base.per(Factor::ONE) })
                .fold(Factor::ZERO, Factor::max);
            let by_items = items.iter().filter(|item| crosses_flexible(tracks, item))
                .map(|item| size_of_fr(&tracks[range(item)], item.max_content))
                .fold(Factor::ZERO, Factor::max);
            let fraction = by_tracks.max(by_items);
            let size: Lu = tracks.iter()
                .map(|track| if track.flexible() { track.base.max(fraction.apportion(track.flex_factor())) } else { track.base })
                .sum();
            if size < min_size.unwrap_or(Lu::ZERO) { size_of_fr(tracks, min_size.unwrap_or(Lu::ZERO)) }
            else if size > max_size.unwrap_or(Lu::INFINITY) { size_of_fr(tracks, max_size.unwrap_or(Lu::INFINITY)) }
            else { fraction }
        }
    };
    for track in tracks.iter_mut().filter(|track| track.flexible()) {
        track.base = track.base.max(fraction.apportion(track.flex_factor()));
    }
}

/// 11.8: share what is still free equally among the `auto` tracks.
fn stretch_auto(tracks: &mut [State], min_size: Option<Lu>, space: Space) {
    let count = tracks.iter().filter(|track| matches!(track.max, Max::Auto)).count();
    if count == 0 { return; }
    let used: Lu = tracks.iter().map(|track| track.base).sum();
    let free = match space {
        Space::Definite(space) => space - used,
        _ => match min_size { Some(size) => size - used, None => Lu::ZERO },
    };
    if free > Lu::ZERO {
        let share = free / Lu::count(count as u32);
        for track in tracks.iter_mut().filter(|track| matches!(track.max, Max::Auto)) { track.base += share; }
    }
}

/// A grid axis's track sizes as sized, with where the first track starts
/// in the inner size and the gap between tracks, after content alignment.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SizedTracks {
    pub sizes: Vec<Lu>,
    pub lead: Lu,
    pub gap: Lu,
}

impl SizedTracks {
    /// Place `sizes` in `inner` with `align` (CSS content distribution and
    /// its fallbacks: without room, or with one track, distributed alignment
    /// falls back to the start or the center).
    pub(crate) fn aligned(sizes: Vec<Lu>, gap: Lu, inner: Option<Lu>, align: Option<crate::placement_geometry::Arrange>) -> Self {
        use crate::placement_geometry::Arrange;
        let count = sizes.len();
        let used: Lu = sizes.iter().sum::<Lu>() + gap * Lu::count(count.saturating_sub(1) as u32);
        let (Some(inner), Some(align)) = (inner, align) else { return SizedTracks { sizes, lead: Lu::ZERO, gap } };
        let free = inner - used;
        let align = if count <= 1 || free <= Lu::ZERO {
            match align {
                Arrange::SpaceBetween => Arrange::Start,
                Arrange::SpaceAround | Arrange::SpaceEvenly if free <= Lu::ZERO => Arrange::Start,
                Arrange::SpaceAround | Arrange::SpaceEvenly => Arrange::Center,
                other => other,
            }
        } else { align };
        let (lead, extra) = match align {
            Arrange::Start => (Lu::ZERO, Lu::ZERO),
            Arrange::End => (free, Lu::ZERO),
            Arrange::Center => (free / Lu::px(2), Lu::ZERO),
            Arrange::SpaceBetween => (Lu::ZERO, free / Lu::count(count as u32 - 1)),
            Arrange::SpaceAround => (free / Lu::count(count as u32) / Lu::px(2), free / Lu::count(count as u32)),
            Arrange::SpaceEvenly => (free / Lu::count(count as u32 + 1), free / Lu::count(count as u32 + 1)),
        };
        SizedTracks { sizes, lead, gap: gap + extra }
    }

    /// The offset (from the inner start) and extent of `span` tracks from `start`.
    pub(crate) fn edges(&self, start: usize, span: usize) -> (Lu, Lu) {
        (self.lead + track_offset(&self.sizes, self.gap, start), span_extent(&self.sizes, self.gap, start, span))
    }
}

/// The extent of `span` tracks from `start` and the gaps between them.
pub(crate) fn span_extent(sizes: &[Lu], gap: Lu, start: usize, span: usize) -> Lu {
    let span = span.max(1);
    if start >= sizes.len() { return Lu::ZERO; }
    let end = (start + span).min(sizes.len());
    sizes[start..end].iter().sum::<Lu>() + gap * Lu::count((end - start - 1) as u32)
}

/// Where track `index` starts: the tracks before it and a gap after each.
pub(crate) fn track_offset(sizes: &[Lu], gap: Lu, index: usize) -> Lu {
    let end = index.min(sizes.len());
    sizes[..end].iter().map(|size| *size + gap).sum()
}

#[cfg(all(test, not(verus_keep_ghost)))]
mod tests {
    use crate::Lu;
    use super::*;

    fn item(start: usize, span: usize, size: Lu) -> SizingItem {
        SizingItem { start, span, minimum: size, auto_minimum: false, min_content: size, max_content: size, scroll: false, padding: Lu::ZERO }
    }

    fn axis<'a>(tracks: &'a [Track], inner: Option<Lu>) -> Axis<'a> {
        Axis { tracks, gap: Lu::ZERO, available: inner.map_or(Space::MaxContent, Space::Definite), inner, min_size: None, max_size: None, stretch: true, inline: true }
    }

    #[test]
    fn flexible_tracks_grow_to_a_spanning_item() {
        let fr = Track::between(TrackMin::Auto, TrackMax::Fr(Factor::ONE));
        // 1fr 1fr in 44, one item of 100 across both: 50 each.
        assert_eq!(size_tracks(axis(&[fr, fr], Some(Lu::px(44))), &[item(0, 2, Lu::px(100))]), [Lu::px(50), Lu::px(50)]);
        // 1fr 1fr 1fr: a 60 item in the first, a 150 item across all three.
        assert_eq!(size_tracks(axis(&[fr, fr, fr], Some(Lu::px(44))), &[item(0, 1, Lu::px(60)), item(0, 3, Lu::px(150))]), [Lu::px(60), Lu::px(50), Lu::px(50)]);
    }

    #[test]
    fn auto_tracks_share_what_is_left() {
        let auto = Track::auto();
        assert_eq!(size_tracks(axis(&[auto, auto], Some(Lu::px(300))), &[item(0, 1, Lu::px(50)), item(1, 1, Lu::px(30))]), [Lu::px(160), Lu::px(140)]);
        assert_eq!(size_tracks(axis(&[auto, auto], None), &[item(0, 1, Lu::px(50)), item(1, 1, Lu::px(30))]), [Lu::px(50), Lu::px(30)]);
    }

    #[test]
    fn fixed_and_flexible_tracks() {
        assert_eq!(size_tracks(axis(&[Track::px(Lu::px(100)), Track::fr(Factor::ONE), Track::fr(Factor::whole(3))], Some(Lu::px(500))), &[]), [Lu::px(100), Lu::px(100), Lu::px(300)]);
        let tracks = [Track::px(Lu::px(100)), Track::fr(Factor::ONE)];
        let mut a = axis(&tracks, Some(Lu::px(500)));
        a.gap = Lu::px(10);
        assert_eq!(size_tracks(a, &[]), [Lu::px(100), Lu::px(390)]);
        assert_eq!(span_extent(&[Lu::px(100), Lu::px(390)], Lu::px(10), 0, 2), Lu::px(500));
        assert_eq!(track_offset(&[Lu::px(100), Lu::px(390)], Lu::px(10), 1), Lu::px(110));
    }
}
