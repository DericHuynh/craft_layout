//! A template's holes (`docs/design/HoleComponentRearchictecture.md`, step
//! 1): the points where its rows may differ, found when it is compiled,
//! and for each of its subtrees the holes it reads.
//!
//! Analysis only: nothing here changes how rows are made. Turned on with
//! [`record_holes`], each template compiled since is listed by
//! [`take_holes`].

use crate::alloc_prelude::*;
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
    pub made_at: &'static core::panic::Location<'static>,
    /// One past the last site of its subtree.
    pub end: usize,
    /// Its text is the same in every row (`label("...")`): no hole.
    pub fixed_text: bool,
}

/// A template's sites and holes.
#[derive(Clone, Debug, Default)]
pub struct TemplateHoles {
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
                i, "  ".repeat(site.depth), site.kind, if site.fixed_text { " (fixed text)" } else { "" },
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

crate::local::ui_local! {
    static RECORD: Cell<bool> = Cell::new(false);
    static RECORDED: RefCell<Vec<TemplateHoles>> = RefCell::new(Vec::new());
}

/// Whether to analyse each template compiled from now on ([`take_holes`]).
pub fn record_holes(on: bool) { RECORD.with(|r| r.set(on)); }

pub(crate) fn recording() -> bool { RECORD.with(|r| r.get()) }

/// The templates analysed since the last call, in the order compiled.
pub fn take_holes() -> Vec<TemplateHoles> { RECORDED.with(|r| core::mem::take(&mut *r.borrow_mut())) }

pub(crate) fn note(holes: TemplateHoles) { RECORDED.with(|r| r.borrow_mut().push(holes)); }
