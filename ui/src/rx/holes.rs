//! A template's holes (`docs/design/HoleComponentRearchictecture.md`, step
//! 1): the points where its rows may differ, found when it is compiled,
//! and for each of its subtrees the holes it reads.
//!
//! Analysis only: nothing here changes how rows are made. Turned on with
//! [`record_holes`], each template compiled since is listed by
//! [`take_holes`].

use crate::alloc_prelude::*;
use alloc::rc::Rc;
use core::cell::{Cell, RefCell};

/// What a row may hold differently at one site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HoleKind {
    /// Its words, computed per row (`text(move |cx| ...)`).
    Text,
    /// Its style, computed per row by a rule (`style_with`, reactive styles).
    Style,
    /// Its condition styles, chosen per element by its state and its
    /// group's, peer's or children's (`hover`, `focus`, `has`, ...).
    Conditions,
    /// A state flag or app state set per row: read by conditions.
    State,
    /// A tab stop or inertness set per row: input only.
    Input,
    /// Accessibility words or a value set per row: neither layout nor
    /// paint.
    Semantics,
}

/// One hole of a template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hole {
    /// The site it is at (an index into [`TemplateHoles::sites`]).
    pub site: usize,
    /// What a row may hold differently here.
    pub kind: HoleKind,
    /// Whether a value of it can change a layout (a size or a place).
    pub layout: bool,
    /// Whether a value of it can change what is drawn.
    pub paint: bool,
}

/// A template's element, in preorder.
#[derive(Clone, Debug)]
pub struct SiteHoles {
    /// Its depth in the template (its top sites at 0).
    pub depth: usize,
    /// Its kind, as `NodeKind` prints.
    pub kind: String,
    /// Where it was built, for the inspector.
    pub made_at: &'static core::panic::Location<'static>,
    /// One past the last site of its subtree.
    pub end: usize,
    /// Its text is the same in every row (`label("...")`): no hole.
    pub fixed_text: bool,
    /// That fixed text is a message: the same in every row, but not in
    /// every locale (a locale's change relays the fragments holding it, as
    /// a theme's does).
    pub message: bool,
}

/// A template's sites and holes.
#[derive(Clone, Debug, Default)]
pub struct TemplateHoles {
    /// Its elements, in preorder.
    pub sites: Vec<SiteHoles>,
    /// By site, in preorder.
    pub holes: Vec<Hole>,
    /// Why its rows are built each on its own (no sites, no holes), if
    /// they are: the first element that cannot be shared.
    pub unshareable: Option<&'static str>,
    /// A list whose rows are each built on their own (`ForEach::row`),
    /// where it is: no sites are listed, only whether its first row could
    /// be a template's (`unshareable` none).
    pub own_rows: Option<&'static core::panic::Location<'static>>,
}

/// A site's own holes, as `template::site` finds them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Own {
    pub kind: HoleKind,
    pub layout: bool,
    pub paint: bool,
}

impl TemplateHoles {
    /// The holes `site`'s subtree reads, itself included.
    pub fn reads(&self, site: usize) -> impl Iterator<Item = &Hole> + '_ {
        let end = self.sites[site].end;
        self.holes.iter().filter(move |h| h.site >= site && h.site < end)
    }

    /// The holes a layout of `site`'s subtree reads: what a fragment of
    /// it is keyed by.
    pub fn layout_reads(&self, site: usize) -> impl Iterator<Item = &Hole> + '_ {
        self.reads(site).filter(|h| h.layout)
    }

    /// Sites whose subtree reads no hole: one layout for every row.
    pub fn fixed_subtrees(&self) -> usize {
        (0..self.sites.len()).filter(|&s| self.reads(s).next().is_none()).count()
    }

    /// How many holes of `kind`.
    pub fn count(&self, kind: HoleKind) -> usize { self.holes.iter().filter(|h| h.kind == kind).count() }

    /// One line a site: its kind, where it is made, its own holes, and its
    /// subtree's layout reads.
    pub fn render(&self) -> String {
        use core::fmt::Write;
        let mut out = String::new();
        if let Some(at) = self.own_rows {
            let file = at.file().rsplit('/').next().unwrap_or("");
            let _ = writeln!(out, "rows of their own at {file}:{}: {}", at.line(), self.unshareable.map_or("could be a template".into(), |why| format!("not shareable: {why}")));
            return out;
        }
        if let Some(why) = self.unshareable { let _ = writeln!(out, "template not shared: {why}"); return out; }
        let short = |k: HoleKind| match k {
            HoleKind::Text => "text",
            HoleKind::Style => "style",
            HoleKind::Conditions => "cond",
            HoleKind::State => "state",
            HoleKind::Input => "input",
            HoleKind::Semantics => "a11y",
        };
        for (i, site) in self.sites.iter().enumerate() {
            let own: Vec<String> = self.holes.iter().enumerate().filter(|(_, h)| h.site == i)
                .map(|(n, h)| format!("h{n}:{}{}", short(h.kind), if h.layout { "" } else if h.paint { "(paint)" } else { "(none)" })).collect();
            let reads: Vec<String> = self.holes.iter().enumerate().filter(|(_, h)| h.site >= i && h.site < site.end && h.layout).map(|(n, _)| format!("h{n}")).collect();
            let file = site.made_at.file().rsplit('/').next().unwrap_or("");
            let _ = writeln!(out, "{:>3} {}{}{} {}:{} own [{}] layout reads [{}]",
                i, "  ".repeat(site.depth), site.kind, if site.message { " (fixed message)" } else if site.fixed_text { " (fixed text)" } else { "" },
                file, site.made_at.line(), own.join(" "), reads.join(" "));
        }
        let _ = writeln!(out, "sites {}, holes {} (text {}, style {}, cond {}, state {}, input {}, a11y {}), layout holes {}, subtrees reading none {}",
            self.sites.len(), self.holes.len(), self.count(HoleKind::Text), self.count(HoleKind::Style), self.count(HoleKind::Conditions),
            self.count(HoleKind::State), self.count(HoleKind::Input), self.count(HoleKind::Semantics),
            self.holes.iter().filter(|h| h.layout).count(), self.fixed_subtrees());
        out
    }
}

/// Style fields that only change what is drawn, not sizes or places
/// (`StyleRefinement::set_fields`'s names). Every other field counts as
/// layout.
const PAINT_ONLY: &[&str] = &[
    "bg", "dashed", "outline", "outline_offset", "outline_color", "outline_dashed", "opacity", "clip", "text_color",
    "decoration", "transform", "cursor_pointer", "pointer_events", "radius", "border_color", "shadow", "hit_slop", "z", "visible",
];

/// Whether a style with these fields set can change a layout.
pub(crate) fn sets_layout(fields: &[&'static str]) -> bool { fields.iter().any(|f| !PAINT_ONLY.contains(f)) }

crate::local::app_local! {
    static RECORD: Cell<bool> = Cell::new(false);
    static RECORDED: RefCell<Vec<TemplateHoles>> = RefCell::new(Vec::new());
}

/// Whether to analyse each template compiled from now on ([`take_holes`]).
pub fn record_holes(on: bool) { RECORD.with(|r| r.set(on)); }

pub(crate) fn recording() -> bool { RECORD.with(|r| r.get()) }

/// The templates analysed since the last call, in the order compiled.
pub fn take_holes() -> Vec<TemplateHoles> { RECORDED.with(|r| core::mem::take(&mut *r.borrow_mut())) }

pub(crate) fn note(holes: TemplateHoles) { RECORDED.with(|r| r.borrow_mut().push(holes)); }

// ---------------------------------------------------------------------
// Step 2: fragments beside elements.
//
// With [`check_fragments`] on, each template compiled since keeps its rows'
// elements. [`fragments`] then keys every subtree of every row by what a
// fragment would be keyed by (its layout holes' values: a style hole's
// resolved style, a text hole's laid-out size; and the size its root was
// given), lays the elements' rectangles out relative to the subtree's root,
// and checks that two subtrees with one key were laid out alike. The
// elements are laid out as always: this only reads them.

/// A template whose rows [`fragments`] reads.
pub(crate) struct Checked {
    sites: Vec<Keyed>,
    /// Each row's top elements, by row slot.
    rows: RefCell<alloc::collections::BTreeMap<u32, Box<[crate::graph::El]>>>,
}

/// What a site gives a key: its subtree's end, and whether its style or
/// its laid-out size is part of the keys of the subtrees holding it.
#[derive(Clone, Copy)]
struct Keyed { end: usize, style: bool, text: bool, at: &'static core::panic::Location<'static> }

impl Checked {
    pub(crate) fn new(holes: &TemplateHoles) -> Rc<Checked> {
        let sites = holes.sites.iter().enumerate().map(|(i, s)| {
            let own = |k: &[HoleKind]| holes.holes.iter().any(|h| h.site == i && h.layout && k.contains(&h.kind));
            Keyed { end: s.end, style: own(&[HoleKind::Style, HoleKind::Conditions, HoleKind::State]), text: own(&[HoleKind::Text]), at: s.made_at }
        }).collect();
        let checked = Rc::new(Checked { sites, rows: RefCell::new(Default::default()) });
        CHECKED.with(|c| c.borrow_mut().push(Rc::downgrade(&checked)));
        checked
    }

    pub(crate) fn add(&self, row: u32, tops: &[crate::graph::El]) { self.rows.borrow_mut().insert(row, tops.into()); }

    pub(crate) fn remove(&self, row: u32) { self.rows.borrow_mut().remove(&row); }
}

crate::local::app_local! {
    static CHECK: Cell<bool> = Cell::new(false);
    static CHECKED: RefCell<Vec<alloc::rc::Weak<Checked>>> = RefCell::new(Vec::new());
}

/// Whether each template compiled from now on keeps its rows for
/// [`fragments`].
pub fn check_fragments(on: bool) { CHECK.with(|c| c.set(on)); }

pub(crate) fn checking() -> bool { CHECK.with(|c| c.get()) }

crate::local::app_local! {
    static SHOWN_FROM: Cell<Option<usize>> = Cell::new(Some(SHOWN_FROM_ROWS));
}

/// From how many rows a list of a shareable template's rows mounts only the
/// rows the window shows (`virtual_list::follow`), by default.
pub const SHOWN_FROM_ROWS: usize = 1000;

/// From how many rows (at mount) a list of a shareable template's rows,
/// stacked in a column, keeps the rows out of the window as keys and
/// heights, with no elements (step 3); `None`: never, every row mounted.
/// For lists made from now on.
pub fn rows_shown_from(rows: Option<usize>) { SHOWN_FROM.with(|c| c.set(rows)); }

pub(crate) fn shown_from() -> Option<usize> { SHOWN_FROM.with(|c| c.get()) }

/// One template's rows as fragments ([`fragments`]).
#[derive(Clone, Debug, Default)]
pub struct TemplateFragments {
    /// Rows read, and sites a row.
    pub rows: usize,
    /// Sites in each row.
    pub sites: usize,
    /// Distinct keys of whole rows: the row fragments a list would keep.
    pub row_fragments: usize,
    /// Distinct keys over every subtree: every fragment kept, each once.
    pub fragments: usize,
    /// Subtrees whose key was another row's (a fragment found, not laid
    /// out).
    pub hits: usize,
    /// Subtrees with one key laid out differently: what a fragment keyed so
    /// would have got wrong. Empty when the keys hold everything a layout
    /// reads.
    pub mismatches: Vec<String>,
}

impl TemplateFragments {
    /// The share of subtrees found, not laid out.
    pub fn hit_rate(&self) -> f64 { if self.rows == 0 { 0.0 } else { self.hits as f64 / (self.rows * self.sites) as f64 } }
}

/// The templates kept since [`check_fragments`] was turned on, as
/// fragments (see the section above). `text_sizes`: whether a text hole's
/// size is in its keys (off, to see the check catch a key that misses
/// what a layout reads).
pub fn fragments(text_sizes: bool) -> Vec<TemplateFragments> {
    let checked: Vec<Rc<Checked>> = CHECKED.with(|c| {
        let mut c = c.borrow_mut();
        c.retain(|w| w.strong_count() > 0);
        c.iter().filter_map(|w| w.upgrade()).collect()
    });
    crate::graph::peek(|graph| checked.iter().map(|t| fragments_of(graph, t, text_sizes)).collect()).unwrap_or_default()
}

fn fragments_of(graph: &mut crate::graph::Graph, t: &Checked, text_sizes: bool) -> TemplateFragments {
    use alloc::collections::BTreeMap;
    type Rect = Option<[i64; 4]>;
    let n = t.sites.len();
    let mut out = TemplateFragments { sites: n, ..Default::default() };
    // Per site: key -> (the row first laid out so, its subtree's rects).
    let mut kept: Vec<BTreeMap<Vec<i64>, (u32, Vec<Rect>)>> = (0..n).map(|_| BTreeMap::new()).collect();
    let rows = t.rows.borrow();
    for (&row, tops) in rows.iter() {
        // The row's elements in preorder: one a site.
        let mut els = Vec::with_capacity(n);
        let mut stack: Vec<crate::graph::El> = tops.iter().rev().copied().collect();
        while let Some(el) = stack.pop() {
            els.push(el);
            let kids = graph.children(el);
            stack.extend(kids.into_iter().rev());
        }
        if els.len() != n {
            out.mismatches.push(format!("row {row}: {} elements for {n} sites", els.len()));
            continue;
        }
        out.rows += 1;
        let rect = |el| -> Rect { graph.elements().layout(el).map(|r| [r.x[0].units(), r.y[0].units(), r.x[1].units(), r.y[1].units()]) };
        let rects: Vec<Rect> = els.iter().map(|&el| rect(el)).collect();
        // Each site's contribution to the keys holding it.
        let own: Vec<Vec<i64>> = (0..n).map(|i| {
            let s = t.sites[i];
            let mut k = Vec::new();
            if s.style {
                let style = graph.data(els[i]).map_or(0, |d| alloc::sync::Arc::as_ptr(&*d.style) as usize as i64);
                k.push(style);
            }
            if s.text && text_sizes {
                let r = rects[i].unwrap_or([0; 4]);
                k.extend([r[2] - r[0], r[3] - r[1]]);
            }
            k
        }).collect();
        for i in 0..n {
            let end = t.sites[i].end;
            let Some(root) = rects[i] else {
                // Not laid out (hidden): nothing to keep below it.
                continue;
            };
            let mut key = alloc::vec![(root[2] - root[0]), (root[3] - root[1])];
            for (j, o) in own.iter().enumerate().take(end).skip(i) { if !o.is_empty() { key.push(j as i64); key.extend(o); } }
            let local: Vec<Rect> = rects[i..end].iter().map(|r| r.map(|r| [r[0] - root[0], r[1] - root[1], r[2] - root[0], r[3] - root[1]])).collect();
            match kept[i].get(&key) {
                Some((first, was)) => {
                    out.hits += 1;
                    if *was != local && out.mismatches.len() < 8 {
                        let at = t.sites[i].at;
                        let differs = was.iter().zip(&local).position(|(a, b)| a != b).unwrap_or(0);
                        out.mismatches.push(format!("site {i} ({}:{}): rows {first} and {row} share a key but element {} of the subtree is at {:?} and {:?}",
                            at.file().rsplit('/').next().unwrap_or(""), at.line(), differs, was[differs], local[differs]));
                    }
                }
                None => { kept[i].insert(key, (row, local)); }
            }
        }
    }
    out.row_fragments = kept.first().map_or(0, |k| k.len());
    out.fragments = kept.iter().map(|k| k.len()).sum();
    out
}
