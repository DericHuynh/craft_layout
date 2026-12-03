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
use crate::units::Num;
use alloc::vec::Vec;
use crate::declarations::{Track, TrackMax, TrackMin};

/// The space a grid's tracks are sized in along one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Space {
    Definite(Num),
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
    pub minimum: Num,
    pub auto_minimum: bool,
    pub min_content: Num,
    pub max_content: Num,
    /// A scroll container: its automatic minimum is zero and its
    /// contributions are not raised to its min-content.
    pub scroll: bool,
    /// Its padding on the axis: a content-based minimum clamped by fixed
    /// tracks never goes below it.
    pub padding: Num,
}

/// The grid's axis: its tracks, the gap between them, the space it sizes
/// them in, its inner size when definite, its inner minimum and maximum,
/// and whether free space stretches its `auto` tracks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Axis<'a> {
    pub tracks: &'a [Track],
    pub gap: Num,
    pub available: Space,
    pub inner: Option<Num>,
    pub min_size: Option<Num>,
    pub max_size: Option<Num>,
    pub stretch: bool,
    /// The inline axis (columns): sized under a min-content constraint,
    /// its flexible tracks do not expand.
    pub inline: bool,
}

#[derive(Clone, Copy, Debug)]
struct State {
    min: TrackMin,
    max: TrackMax,
    base: Num,
    limit: Num,
    fit_limit: Num,
    planned_base: Num,
    planned_limit: Num,
    incurred: Num,
    infinitely_growable: bool,
}

impl State {
    fn new(min: TrackMin, max: TrackMax) -> Self {
        State { min, max, base: 0.0, limit: 0.0, fit_limit: Num::INFINITY, planned_base: 0.0, planned_limit: 0.0, incurred: 0.0, infinitely_growable: false }
    }
    fn gutter(size: Num) -> Self {
        let mut gutter = State::new(TrackMin::Px(size), TrackMax::Px(size));
        gutter.base = size;
        gutter.limit = size;
        gutter
    }
    fn flexible(&self) -> bool { matches!(self.max, TrackMax::Fr(_)) }
    fn flex_factor(&self) -> Num { match self.max { TrackMax::Fr(fr) => fr, _ => 0.0 } }
    fn min_fixed(&self) -> Option<Num> { match self.min { TrackMin::Px(px) => Some(px), _ => None } }
    fn max_fixed(&self) -> Option<Num> { match self.max { TrackMax::Px(px) => Some(px), _ => None } }
    /// A fixed upper bound or a `fit-content()` argument.
    fn max_limit(&self) -> Option<Num> { match self.max { TrackMax::Px(px) | TrackMax::FitContent(px) => Some(px), _ => None } }
    fn min_intrinsic(&self) -> bool { !matches!(self.min, TrackMin::Px(_)) }
    fn max_intrinsic(&self) -> bool { matches!(self.max, TrackMax::Auto | TrackMax::MinContent | TrackMax::MaxContent | TrackMax::FitContent(_)) }
    fn intrinsic(&self) -> bool { self.min_intrinsic() || self.max_intrinsic() }
    fn max_content_alike(&self) -> bool { matches!(self.max, TrackMax::Auto | TrackMax::MaxContent | TrackMax::FitContent(_)) }
    fn max_or_fit_content(&self) -> bool { matches!(self.max, TrackMax::MaxContent | TrackMax::FitContent(_)) }
    fn fit_limited(&self) -> Num { self.limit.min(self.fit_limit) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Contribution { Minimum, Maximum }

const SPACE_THRESHOLD: Num = 0.01;
const ITEM_THRESHOLD: Num = 0.000001;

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
fn spanned_limit(tracks: &[State], item: &SizingItem) -> Option<Num> {
    tracks[range(item)].iter().map(State::max_limit).sum()
}

/// The sum of the fixed upper bounds of the spanned tracks, when they all have one.
fn spanned_fixed_limit(tracks: &[State], item: &SizingItem) -> Option<Num> {
    tracks[range(item)].iter().map(State::max_fixed).sum()
}

/// CSS's minimum contribution: an automatic minimum is the content-based
/// minimum when the item spans an `auto`-minimum track and, spanning
/// several, no flexible one; clamped by the spanned fixed upper bounds.
fn minimum_contribution(tracks: &[State], item: &SizingItem) -> Num {
    if !item.auto_minimum { return item.minimum; }
    if item.scroll { return 0.0; }
    let spanned = &tracks[range(item)];
    let spans_auto = spanned.iter().any(|track| matches!(track.min, TrackMin::Auto));
    let one = item.span.max(1) == 1;
    if spans_auto && (one || !spanned.iter().any(State::flexible)) {
        match spanned_fixed_limit(tracks, item) {
            Some(limit) => item.min_content.min(limit.max(item.padding)),
            None => item.min_content,
        }
    } else { 0.0 }
}

/// The tracks' sizes along the axis.
pub(crate) fn size_tracks(axis: Axis<'_>, items: &[SizingItem]) -> Vec<Num> {
    let count = axis.tracks.len();
    let mut tracks: Vec<State> = Vec::with_capacity(2 * count + 1);
    tracks.push(State::gutter(0.0));
    for (k, track) in axis.tracks.iter().enumerate() {
        // Percentages of a definite inner size are lengths; of an indefinite
        // one they behave as `auto` (a fit-content() percentage, unlimited).
        let min = match track.min {
            TrackMin::Percent(fraction) => match axis.inner { Some(inner) => TrackMin::Px(fraction * inner), None => TrackMin::Auto },
            other => other,
        };
        let max = match track.max {
            TrackMax::Percent(fraction) => match axis.inner { Some(inner) => TrackMax::Px(fraction * inner), None => TrackMax::Auto },
            TrackMax::FitContentPercent(fraction) => TrackMax::FitContent(match axis.inner { Some(inner) => fraction * inner, None => Num::INFINITY }),
            other => other,
        };
        let track = &Track { min, max };
        let mut state = State::new(track.min, track.max);
        // 11.4: fixed bounds, else a zero base and an infinite growth limit.
        state.base = state.min_fixed().unwrap_or(0.0);
        state.limit = state.max_fixed().unwrap_or(Num::INFINITY);
        if state.limit < state.base { state.limit = state.base; }
        if let TrackMax::FitContent(cap) = track.max { state.fit_limit = cap; }
        tracks.push(state);
        tracks.push(State::gutter(if k + 1 < count { axis.gap } else { 0.0 }));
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
        if track.limit == Num::INFINITY { track.limit = track.base; }
    }
}

/// 11.5 step 2: tracks sized by their single-track items.
fn single_span(tracks: &mut [State], batch: &[&SizingItem], available: Space) {
    for &item in batch {
        let index = 2 * item.start + 1;
        let track = tracks[index];
        let base = match track.min {
            TrackMin::MinContent => track.base.max(item.min_content),
            TrackMin::MaxContent => track.base.max(item.max_content),
            TrackMin::Auto => {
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
            TrackMin::Px(_) | TrackMin::Percent(_) => track.base,
        };
        tracks[index].base = base;
        let track = tracks[index];
        let min_content = if track.intrinsic() { Some(item.min_content) } else { None };
        let planned = match track.max {
            TrackMax::FitContent(cap) => {
                let max_content = item.max_content.min(cap);
                match min_content {
                    Some(min_content) if !item.scroll => Some(min_content.max(max_content)),
                    _ => Some(max_content),
                }
            }
            TrackMax::Auto | TrackMax::MaxContent => Some(item.max_content),
            TrackMax::MinContent => min_content,
            _ => None,
        };
        if let Some(planned) = planned {
            tracks[index].planned_limit = tracks[index].planned_limit.max(planned);
        }
    }
    for track in tracks.iter_mut() {
        if track.planned_limit > 0.0 {
            track.limit = if track.limit == Num::INFINITY { track.planned_limit } else { track.limit.max(track.planned_limit) };
        }
        track.infinitely_growable = false;
        track.planned_limit = 0.0;
        if track.limit < track.base { track.limit = track.base; }
    }
}

fn flex_sum(tracks: &[State]) -> Num { tracks.iter().filter(|track| track.flexible()).map(State::flex_factor).sum() }

/// For an item crossing flexible tracks: its contribution beyond the
/// spanned inflexible tracks, scaled by the crossed `fr` sum clamped at one.
fn flex_scaled(tracks: &[State], item: &SizingItem, space: Num) -> Num {
    let spanned = &tracks[range(item)];
    let inflexible: Num = spanned.iter().filter(|track| !track.flexible()).map(|track| track.base).sum();
    let scale = flex_sum(spanned).min(1.0);
    inflexible + (space - inflexible).max(0.0) * scale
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
        if space > 0.0 {
            let limit = |track: &State| if item.scroll { track.fit_limited() } else { track.limit };
            to_base(flex, space, &mut tracks[range(item)], &|track: &State| track.min_intrinsic(), &limit, Contribution::Minimum);
        }
    }
    flush_base(tracks);
    // 2. Content-based minimums: min- and max-content minimums take min-content contributions.
    let content_min = |track: &State| matches!(track.min, TrackMin::MinContent | TrackMin::MaxContent);
    for &item in batch {
        if !tracks[range(item)].iter().any(content_min) { continue; }
        let space = item.min_content;
        if space > 0.0 {
            let limit = |track: &State| if item.scroll { track.fit_limited() } else { track.limit };
            to_base(flex, space, &mut tracks[range(item)], &content_min, &limit, Contribution::Minimum);
        }
    }
    flush_base(tracks);
    // 3. Max-content minimums, under a max-content constraint: auto and max-content minimums.
    let max_content_min = |track: &State| matches!(track.min, TrackMin::MaxContent);
    if available == Space::MaxContent {
        let auto_min = |track: &State| matches!(track.min, TrackMin::Auto) && !matches!(track.max, TrackMax::MinContent);
        for &item in batch {
            if !tracks[range(item)].iter().any(|track| auto_min(track) || max_content_min(track)) { continue; }
            let mut space = match spanned_limit(tracks, item) { Some(limit) => item.max_content.min(limit), None => item.max_content };
            if flex { space = flex_scaled(tracks, item, space); }
            if space > 0.0 {
                if tracks[range(item)].iter().any(max_content_min) {
                    to_base(flex, space, &mut tracks[range(item)], &max_content_min, &|_: &State| Num::INFINITY, Contribution::Maximum);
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
        if space > 0.0 {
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
            if space > 0.0 { to_limit(space, &mut tracks[range(item)], &intrinsic_max); }
        }
        flush_limit(tracks, true);
        // 6. Max-content maximums take max-content contributions.
        let max_content_max = |track: &State| track.max_content_alike();
        for &item in batch {
            if !tracks[range(item)].iter().any(max_content_max) { continue; }
            let space = item.max_content;
            if space > 0.0 { to_limit(space, &mut tracks[range(item)], &max_content_max); }
        }
        flush_limit(tracks, false);
    }
}

fn flush_base(tracks: &mut [State]) {
    for track in tracks.iter_mut() {
        track.base += track.planned_base;
        track.planned_base = 0.0;
    }
}

fn flush_limit(tracks: &mut [State], infinitely_growable: bool) {
    for track in tracks.iter_mut() {
        if track.planned_limit > 0.0 {
            track.limit = if track.limit == Num::INFINITY { track.base + track.planned_limit } else { track.limit + track.planned_limit };
            track.infinitely_growable = infinitely_growable;
        } else {
            track.infinitely_growable = false;
        }
        track.planned_limit = 0.0;
    }
}

/// 11.5.1: distribute an item's `space` beyond the spanned tracks to the
/// base sizes of the `affected` ones.
fn to_base(flex: bool, space: Num, tracks: &mut [State], affected: &dyn Fn(&State) -> bool,
    limit: &dyn Fn(&State) -> Num, contribution: Contribution,
) {
    if flex {
        let filter = |track: &State| track.flexible() && affected(track);
        let sum: Num = tracks.iter().filter(|track| filter(track)).map(State::flex_factor).sum();
        if sum > 0.0 {
            to_base_by(space, tracks, &filter, &|track: &State| track.flex_factor(), limit, contribution);
        } else {
            to_base_by(space, tracks, &filter, &|_: &State| 1.0, limit, contribution);
        }
    } else {
        to_base_by(space, tracks, affected, &|_: &State| 1.0, limit, contribution);
    }
}

fn to_base_by(space: Num, tracks: &mut [State], affected: &dyn Fn(&State) -> bool, share: &dyn Fn(&State) -> Num,
    limit: &dyn Fn(&State) -> Num, contribution: Contribution,
) {
    if space == 0.0 || !tracks.iter().any(|track| affected(track)) { return; }
    let sizes: Num = tracks.iter().map(|track| track.base).sum();
    let extra = (space - sizes).max(0.0);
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
        track.incurred = 0.0;
    }
}

/// 11.5.1 for growth limits.
fn to_limit(space: Num, tracks: &mut [State], affected: &dyn Fn(&State) -> bool) {
    if space == 0.0 || !tracks.iter().any(|track| affected(track)) { return; }
    let sized = |track: &State| if track.limit == Num::INFINITY { track.base } else { track.limit };
    let sizes: Num = tracks.iter().map(sized).sum();
    let extra = (space - sizes).max(0.0);
    let growable = |track: &State| affected(track) && (track.infinitely_growable || track.limit == Num::INFINITY);
    let extra = up_to_limits(extra, tracks, &growable, &|_: &State| 1.0, &sized, &|track: &State| track.fit_limit);
    if extra > 0.0 {
        up_to_limits(extra, tracks, affected, &|_: &State| 1.0, &sized, &|track: &State| track.fit_limit);
    }
    for track in tracks.iter_mut() {
        if track.incurred > track.planned_limit { track.planned_limit = track.incurred; }
        track.incurred = 0.0;
    }
}

/// Share `space` among the affected tracks (in proportion to `share`),
/// each up to `limit` on its `size`; what could not be placed.
fn up_to_limits(space: Num, tracks: &mut [State], affected: &dyn Fn(&State) -> bool, share: &dyn Fn(&State) -> Num,
    size: &dyn Fn(&State) -> Num, limit: &dyn Fn(&State) -> Num,
) -> Num {
    let mut space = space;
    for _ in 0..tracks.len() + 1 {
        if space <= SPACE_THRESHOLD { break; }
        let open = |track: &State| affected(track) && size(track) + track.incurred < limit(track);
        let sum: Num = tracks.iter().filter(|track| open(track)).map(share).sum();
        if sum == 0.0 { break; }
        let step = tracks.iter().filter(|track| open(track))
            .map(|track| (limit(track) - size(track) - track.incurred) / share(track))
            .fold(Num::INFINITY, Num::min)
            .min(space / sum);
        for track in tracks.iter_mut().filter(|track| affected(track)) {
            let increase = step * share(track);
            if increase > 0.0 && size(track) + track.incurred + increase <= limit(track) + SPACE_THRESHOLD {
                track.incurred += increase;
                space -= increase;
            }
        }
    }
    space
}

/// 11.6: grow the base sizes into the free space, up to the growth limits.
fn maximise(tracks: &mut [State], available: Space) {
    let used: Num = tracks.iter().map(|track| track.base).sum();
    let free = match available {
        Space::Definite(space) => space - used,
        Space::MinContent => 0.0,
        Space::MaxContent => Num::INFINITY,
    };
    if free == Num::INFINITY {
        for track in tracks.iter_mut() { track.base = track.limit; }
    } else if free > 0.0 {
        let base = |track: &State| track.base;
        up_to_limits(free, tracks, &|_: &State| true, &|_: &State| 1.0, &base, &|track: &State| track.fit_limited());
        for track in tracks.iter_mut() {
            track.base += track.incurred;
            track.incurred = 0.0;
        }
    }
}

/// 11.7.1: the largest `fr` size that keeps the tracks within `space`.
fn size_of_fr(tracks: &[State], space: Num) -> Num {
    if space == 0.0 { return 0.0; }
    let mut size = Num::INFINITY;
    for _ in 0..tracks.len() + 1 {
        let mut used = 0.0;
        let mut factors = 0.0;
        for track in tracks {
            if track.flexible() && track.flex_factor() * size >= track.base { factors += track.flex_factor(); }
            else { used += track.base; }
        }
        let previous = size;
        size = (space - used) / Num::max(factors, 1.0);
        let valid = tracks.iter().all(|track| !track.flexible()
            || track.flex_factor() * size >= track.base || track.flex_factor() * previous < track.base);
        if valid { break; }
    }
    size
}

/// 11.7: expand the flexible tracks.
fn expand_flexible(tracks: &mut [State], items: &[SizingItem], min_size: Option<Num>, max_size: Option<Num>, space: Space) {
    let fraction = match space {
        Space::Definite(space) => {
            let used: Num = tracks.iter().map(|track| track.base).sum();
            if space - used <= 0.0 { 0.0 } else { size_of_fr(tracks, space) }
        }
        Space::MinContent => 0.0,
        Space::MaxContent => {
            let by_tracks = tracks.iter().filter(|track| track.flexible())
                .map(|track| if track.flex_factor() > 1.0 { track.base / track.flex_factor() } else { track.base })
                .fold(0.0f32, Num::max);
            let by_items = items.iter().filter(|item| crosses_flexible(tracks, item))
                .map(|item| size_of_fr(&tracks[range(item)], item.max_content))
                .fold(0.0f32, Num::max);
            let fraction = by_tracks.max(by_items);
            let size: Num = tracks.iter()
                .map(|track| if track.flexible() { track.base.max(track.flex_factor() * fraction) } else { track.base })
                .sum();
            if size < min_size.unwrap_or(0.0) { size_of_fr(tracks, min_size.unwrap_or(0.0)) }
            else if size > max_size.unwrap_or(Num::INFINITY) { size_of_fr(tracks, max_size.unwrap_or(Num::INFINITY)) }
            else { fraction }
        }
    };
    for track in tracks.iter_mut().filter(|track| track.flexible()) {
        track.base = track.base.max(track.flex_factor() * fraction);
    }
}

/// 11.8: share what is still free equally among the `auto` tracks.
fn stretch_auto(tracks: &mut [State], min_size: Option<Num>, space: Space) {
    let count = tracks.iter().filter(|track| matches!(track.max, TrackMax::Auto)).count();
    if count == 0 { return; }
    let used: Num = tracks.iter().map(|track| track.base).sum();
    let free = match space {
        Space::Definite(space) => space - used,
        _ => match min_size { Some(size) => size - used, None => 0.0 },
    };
    if free > 0.0 {
        let share = free / count as Num;
        for track in tracks.iter_mut().filter(|track| matches!(track.max, TrackMax::Auto)) { track.base += share; }
    }
}

/// A grid axis's track sizes as sized, with where the first track starts
/// in the inner size and the gap between tracks, after content alignment.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SizedTracks {
    pub sizes: Vec<Num>,
    pub lead: Num,
    pub gap: Num,
}

impl SizedTracks {
    /// Place `sizes` in `inner` with `align` (CSS content distribution and
    /// its fallbacks: without room, or with one track, distributed alignment
    /// falls back to the start or the center).
    pub(crate) fn aligned(sizes: Vec<Num>, gap: Num, inner: Option<Num>, align: Option<crate::placement_geometry::Arrange>) -> Self {
        use crate::placement_geometry::Arrange;
        let count = sizes.len();
        let used: Num = sizes.iter().sum::<Num>() + gap * count.saturating_sub(1) as Num;
        let (Some(inner), Some(align)) = (inner, align) else { return SizedTracks { sizes, lead: 0.0, gap } };
        let free = inner - used;
        let align = if count <= 1 || free <= 0.0 {
            match align {
                Arrange::SpaceBetween => Arrange::Start,
                Arrange::SpaceAround | Arrange::SpaceEvenly if free <= 0.0 => Arrange::Start,
                Arrange::SpaceAround | Arrange::SpaceEvenly => Arrange::Center,
                other => other,
            }
        } else { align };
        let (lead, extra) = match align {
            Arrange::Start => (0.0, 0.0),
            Arrange::End => (free, 0.0),
            Arrange::Center => (free / 2.0, 0.0),
            Arrange::SpaceBetween => (0.0, free / (count - 1) as Num),
            Arrange::SpaceAround => (free / count as Num / 2.0, free / count as Num),
            Arrange::SpaceEvenly => (free / (count + 1) as Num, free / (count + 1) as Num),
        };
        SizedTracks { sizes, lead, gap: gap + extra }
    }

    /// The offset (from the inner start) and extent of `span` tracks from `start`.
    pub(crate) fn edges(&self, start: usize, span: usize) -> (Num, Num) {
        (self.lead + track_offset(&self.sizes, self.gap, start), span_extent(&self.sizes, self.gap, start, span))
    }
}

/// The extent of `span` tracks from `start` and the gaps between them.
pub(crate) fn span_extent(sizes: &[Num], gap: Num, start: usize, span: usize) -> Num {
    let span = span.max(1);
    if start >= sizes.len() { return 0.0; }
    let end = (start + span).min(sizes.len());
    sizes[start..end].iter().sum::<Num>() + gap * (end - start - 1) as Num
}

/// Where track `index` starts: the tracks before it and a gap after each.
pub(crate) fn track_offset(sizes: &[Num], gap: Num, index: usize) -> Num {
    let end = index.min(sizes.len());
    sizes[..end].iter().map(|size| size + gap).sum()
}

#[cfg(all(test, not(verus_keep_ghost)))]
mod tests {
    use super::*;

    fn item(start: usize, span: usize, size: Num) -> SizingItem {
        SizingItem { start, span, minimum: size, auto_minimum: false, min_content: size, max_content: size, scroll: false, padding: 0.0 }
    }

    fn axis<'a>(tracks: &'a [Track], inner: Option<Num>) -> Axis<'a> {
        Axis { tracks, gap: 0.0, available: inner.map_or(Space::MaxContent, Space::Definite), inner, min_size: None, max_size: None, stretch: true, inline: true }
    }

    #[test]
    fn flexible_tracks_grow_to_a_spanning_item() {
        let fr = Track::between(TrackMin::Auto, TrackMax::Fr(1.0));
        // 1fr 1fr in 44, one item of 100 across both: 50 each.
        assert_eq!(size_tracks(axis(&[fr, fr], Some(44.0)), &[item(0, 2, 100.0)]), [50.0, 50.0]);
        // 1fr 1fr 1fr: a 60 item in the first, a 150 item across all three.
        assert_eq!(size_tracks(axis(&[fr, fr, fr], Some(44.0)), &[item(0, 1, 60.0), item(0, 3, 150.0)]), [60.0, 50.0, 50.0]);
    }

    #[test]
    fn auto_tracks_share_what_is_left() {
        let auto = Track::auto();
        assert_eq!(size_tracks(axis(&[auto, auto], Some(300.0)), &[item(0, 1, 50.0), item(1, 1, 30.0)]), [160.0, 140.0]);
        assert_eq!(size_tracks(axis(&[auto, auto], None), &[item(0, 1, 50.0), item(1, 1, 30.0)]), [50.0, 30.0]);
    }

    #[test]
    fn fixed_and_flexible_tracks() {
        assert_eq!(size_tracks(axis(&[Track::px(100.0), Track::fr(1.0), Track::fr(3.0)], Some(500.0)), &[]), [100.0, 100.0, 300.0]);
        let tracks = [Track::px(100.0), Track::fr(1.0)];
        let mut a = axis(&tracks, Some(500.0));
        a.gap = 10.0;
        assert_eq!(size_tracks(a, &[]), [100.0, 390.0]);
        assert_eq!(span_extent(&[100.0, 390.0], 10.0, 0, 2), 500.0);
        assert_eq!(track_offset(&[100.0, 390.0], 10.0, 1), 110.0);
    }
}
