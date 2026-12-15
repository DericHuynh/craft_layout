//! Grids: a template's tracks, where the items go, and how long the tracks
//! they span are, as craft_layout lays them out (its `grid_template`,
//! `grid_place` and `GridTrack`).

use crate::{Len, Track, nearest_even};
use alloc::vec::Vec;

/// The most tracks a template has, as craft_layout's.
pub const MAX_TRACKS: usize = 8;

/// A template: one to [`MAX_TRACKS`] tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tracks {
    len: u8,
    list: [Track; MAX_TRACKS],
}

impl Tracks {
    /// `tracks` as a template; `None` for none or more than [`MAX_TRACKS`].
    pub const fn new(tracks: &[Track]) -> Option<Tracks> {
        if tracks.is_empty() || tracks.len() > MAX_TRACKS { return None; }
        let mut list = [Track::Px(0); MAX_TRACKS];
        let mut k = 0;
        while k < tracks.len() {
            list[k] = tracks[k];
            k += 1;
        }
        Some(Tracks { len: tracks.len() as u8, list })
    }

    /// Its tracks, in order.
    pub fn as_slice(&self) -> &[Track] { &self.list[..self.len as usize] }

    /// How many tracks it has.
    #[allow(clippy::len_without_is_empty)]
    pub const fn len(&self) -> usize { self.len as usize }

    /// Whether a track is sized by its items.
    pub(crate) fn reads_items(&self) -> bool { self.as_slice().contains(&Track::Content) }
}

/// The tracks along one axis of a grid laid out.
#[derive(Clone, Debug)]
pub(crate) enum Lines {
    /// `count` equal tracks `cell` long, `gap` apart; a span past them
    /// is cut to them.
    Even { count: usize, cell: Len, gap: Len },
    /// Tracks of the lengths given, `gap` apart; past them, tracks of
    /// nothing with no gap of their own.
    Sized { sizes: Vec<Len>, gap: Len },
}

impl Lines {
    /// `count` (at least one) equal tracks sharing `inner` less the gaps.
    pub(crate) fn even(inner: Len, count: usize, gap: Len) -> Lines {
        let count = count.max(1);
        let n = count as Len;
        Lines::Even { count, cell: nearest_even((inner - gap * (n - 1)).max(0), n), gap }
    }

    /// `template`'s tracks in `inner`, `gap` apart: a fixed track as
    /// given, the flexible ones sharing by weight what those and the gaps
    /// leave (the unit per weight rounded, then multiplied). Not for one
    /// with a track sized by its items.
    pub(crate) fn template(template: &[Track], inner: Len, gap: Len) -> Lines {
        let budget = (inner - gap * (template.len() as Len - 1).max(0)).max(0);
        let fixed: Len = template.iter().map(|t| match t { Track::Px(px) => *px, _ => 0 }).sum();
        let weight: Len = template.iter().map(|t| match t { Track::Fr(w) => Len::from(*w), _ => 0 }).sum();
        let unit = if weight > 0 { nearest_even(budget - fixed, weight).max(0) } else { 0 };
        let sizes = template.iter().map(|t| match t { Track::Px(px) => *px, Track::Fr(w) => unit * Len::from(*w), Track::Content => 0 }).collect();
        Lines::Sized { sizes, gap }
    }

    /// How many tracks it has (at least one where they are equal).
    pub(crate) fn count(&self) -> usize {
        match self { Lines::Even { count, .. } => *count, Lines::Sized { sizes, .. } => sizes.len() }
    }

    /// The length of `span` tracks from track `start`, with the gaps
    /// between them.
    pub(crate) fn extent(&self, start: usize, span: usize) -> Len {
        let span = span.max(1);
        match self {
            &Lines::Even { count, cell, gap } => {
                let n = span.min(count) as Len;
                n * cell + (n - 1) * gap
            }
            Lines::Sized { sizes, gap } => {
                if start >= sizes.len() { return 0; }
                let n = span.min(sizes.len() - start);
                sizes[start..start + n].iter().sum::<Len>() + gap * (n as Len - 1)
            }
        }
    }

    /// Where track `start` starts: the tracks before it, a gap after each.
    pub(crate) fn offset(&self, start: usize) -> Len {
        match self {
            &Lines::Even { cell, gap, .. } => start as Len * (cell + gap),
            Lines::Sized { sizes, gap } => sizes[..start.min(sizes.len())].iter().map(|s| s + gap).sum(),
        }
    }

    /// Its tracks as `[start, end]` from the content box's start.
    pub(crate) fn edges(&self) -> Vec<[Len; 2]> {
        (0..self.count()).map(|k| { let at = self.offset(k); [at, at + self.extent(k, 1)] }).collect()
    }
}

/// The extent of a template of fixed and flexible tracks where each
/// flexible track is `cell` per unit of weight, the gaps between.
pub(crate) fn content_extent(template: &[Track], cell: Len, gap: Len) -> Len {
    let sizes: Len = template.iter().map(|t| match t { Track::Px(px) => *px, Track::Fr(w) => (cell * Len::from(*w)).max(0), Track::Content => 0 }).sum();
    sizes + gap * (template.len() as Len - 1).max(0)
}

/// The tracks of a template from `start`, `span` of them (at least one),
/// cut to it; none where it starts past them.
pub(crate) fn window(template: &[Track], start: usize, span: usize) -> &[Track] {
    if start >= template.len() { return &[]; }
    &template[start..start + span.max(1).min(template.len() - start)]
}

/// An item to place: its first column and row, 1-based (0: placed
/// automatically), and its spans.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placing {
    pub start: [u16; 2],
    pub span: [u16; 2],
}

/// Where each item goes (its first column and row) in `columns` columns,
/// and how many rows they take, as CSS places a grid's items sparsely: an
/// item placed on both axes where it says (its span cut to the columns, its
/// column moved back until it fits), then each placed on its row alone at
/// the first columns from where the last on that row ended that are free,
/// then the rest in order from a cursor that only moves on: one placed on
/// its column alone at the first rows from the cursor's (the next where
/// its column is behind the cursor) free there, one placed on neither
/// wherever it first fits, a row at a time.
pub(crate) fn place(items: &[Placing], columns: usize) -> (Vec<[usize; 2]>, usize) {
    struct Board { columns: usize, rows: Vec<Vec<bool>> }
    impl Board {
        fn fits(&self, main: usize, cross: usize, span: [usize; 2]) -> bool {
            (cross..cross + span[1]).all(|row| match self.rows.get(row) {
                Some(cells) => (main..main + span[0]).all(|column| !cells.get(column).copied().unwrap_or(false)),
                None => true,
            })
        }
        fn mark(&mut self, main: usize, cross: usize, span: [usize; 2]) {
            self.columns = self.columns.max(main + span[0]);
            while self.rows.len() < cross + span[1] { self.rows.push(Vec::new()); }
            for row in &mut self.rows[cross..cross + span[1]] {
                if row.len() < main + span[0] { row.resize(main + span[0], false); }
                for cell in &mut row[main..main + span[0]] { *cell = true; }
            }
        }
    }
    let columns = columns.max(1);
    let span = |item: &Placing| [(item.span[0].max(1) as usize).min(columns), item.span[1].max(1) as usize];
    let main = |item: &Placing| (item.start[0] != 0).then(|| (item.start[0] as usize - 1).min(columns - span(item)[0]));
    let cross = |item: &Placing| (item.start[1] != 0).then(|| item.start[1] as usize - 1);
    let mut board = Board { columns, rows: Vec::new() };
    let mut placed = alloc::vec![[0; 2]; items.len()];
    for (i, item) in items.iter().enumerate() {
        if let (Some(m), Some(c)) = (main(item), cross(item)) {
            board.mark(m, c, span(item));
            placed[i] = [m, c];
        }
    }
    let mut row_ends: Vec<(usize, usize)> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let (None, Some(c)) = (main(item), cross(item)) else { continue };
        let span = span(item);
        let mut m = row_ends.iter().find(|(row, _)| *row == c).map_or(0, |&(_, end)| end);
        while !board.fits(m, c, span) { m += 1; }
        board.mark(m, c, span);
        placed[i] = [m, c];
        match row_ends.iter_mut().find(|(row, _)| *row == c) {
            Some(entry) => entry.1 = m + span[0],
            None => row_ends.push((c, m + span[0])),
        }
    }
    let mut cursor = (0, 0);
    for (i, item) in items.iter().enumerate() {
        if cross(item).is_some() { continue; }
        let span = span(item);
        let (m, c) = match main(item) {
            Some(m) => {
                let mut c = if m < cursor.0 { cursor.1 + 1 } else { cursor.1 };
                while !board.fits(m, c, span) { c += 1; }
                (m, c)
            }
            None => {
                let (mut m, mut c) = cursor;
                loop {
                    if m + span[0] > board.columns {
                        if m == 0 { break; }
                        m = 0;
                        c += 1;
                        continue;
                    }
                    if board.fits(m, c, span) { break; }
                    m += 1;
                }
                (m, c)
            }
        };
        board.mark(m, c, span);
        placed[i] = [m, c];
        cursor = (m + span[0], c);
    }
    (placed, board.rows.len())
}

/// The most lanes a grid lays out, as craft_layout's.
pub const MAX_LANES: usize = 64;

/// Lanes: where each of `items` (its extent across the lanes and how many
/// it spans) lands, in order: its first lane and the top it starts at, the
/// lanes it spans whose highest end is lowest, the earliest on a tie; in
/// `count` lanes `gap` apart; and how far the lanes reach. A lane's end is
/// read as at least its start (an item's negative margins pull it back no
/// further), as craft_layout's.
pub(crate) fn lanes(count: usize, items: impl Iterator<Item = (Len, u16)>, gap: Len) -> (Vec<(usize, Len)>, Len) {
    let items: Vec<(Len, u16)> = items.collect();
    lanes_by(count, items.iter().map(|i| i.1), gap, |k, _| items[k].0)
}

/// [`lanes`], each item's extent asked once its lane is chosen (which its
/// extent does not choose): `extent(k, lane)` for the `k`th of `spans`.
/// Over a template, an item's lane gives its width, and so its height.
pub(crate) fn lanes_by(count: usize, spans: impl Iterator<Item = u16>, gap: Len, mut extent: impl FnMut(usize, usize) -> Len) -> (Vec<(usize, Len)>, Len) {
    let count = count.clamp(1, MAX_LANES);
    let mut tops = [0 as Len; MAX_LANES];
    let top = |tops: &[Len; MAX_LANES], start: usize, w: usize| tops[start..start + w].iter().fold(0, |m, &t| m.max(t));
    let mut placed = Vec::new();
    for (k, span) in spans.enumerate() {
        let w = (span.max(1) as usize).min(count);
        let mut best = 0;
        let mut best_top = top(&tops, 0, w);
        for start in 1..count - w + 1 {
            let t = top(&tops, start, w);
            if t < best_top { best = start; best_top = t; }
        }
        placed.push((best, best_top));
        let extent = extent(k, best);
        for t in &mut tops[best..best + w] { *t = best_top + extent + gap; }
    }
    let reach = if placed.is_empty() { 0 } else { (top(&tops, 0, count) - gap).max(0) };
    (placed, reach)
}
