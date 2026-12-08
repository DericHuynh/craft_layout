//! Which of craft_layout's features craft_ui's elements use that
//! craft_flat does not have yet (`STORAGE.md` §6f's parity items), counted
//! over every element the scene mirror sees: what to build first for
//! craft_ui to lay out on craft_flat.
//!
//! `CRAFT_FLAT_CENSUS=<dir>` (with the mirror on, `CRAFT_SCENE=1`) writes,
//! per test process, how many distinct elements use each feature, and how
//! many are blocked by nothing else.

use super::El;
use crate::alloc_prelude::*;
use craft_layout::{ChildrenLayout, LayoutParams, Size, TextContent};

#[cfg(feature = "std")]
std::thread_local! {
    static DIR: Option<String> = std::env::var("CRAFT_FLAT_CENSUS").ok();
    static DIRTY: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    static SEEN: core::cell::RefCell<hashbrown::HashSet<El>> = core::cell::RefCell::new(hashbrown::HashSet::new());
    /// Elements using each feature; elements by their only missing one.
    static COUNTS: core::cell::RefCell<(alloc::collections::BTreeMap<String, u64>, alloc::collections::BTreeMap<String, u64>, u64)> = core::cell::RefCell::new(Default::default());
}

/// The features `params` uses that craft_flat lacks, by parity item.
pub(crate) fn missing(p: &LayoutParams, has_children: bool) -> Vec<String> {
    let d = LayoutParams::DEFAULT;
    let mut out: Vec<String> = Vec::new();
    let mut add = |s: &str| if !out.iter().any(|o| o == s) { out.push(s.into()) };
    let size_ok = |s: &Size| matches!(s, Size::Pixels(_) | Size::Fill | Size::FitContent | Size::Frac(_) | Size::AspectRatio(_));
    for s in [p.rules.size.x, p.rules.size.y] {
        if !size_ok(&s) { add(&format!("10 size {}", variant(&s))); }
    }
    for b in [p.rules.min.x, p.rules.min.y, p.rules.max.x, p.rules.max.y].into_iter().flatten() {
        if !matches!(b, Size::Pixels(_)) { add(&format!("10 bound {}", variant(&b))); }
    }
    if p.rules.rule != d.rules.rule { add("17 size rule (basis, shrink, fill unit)"); }
    if p.rules.scrolls.x || p.rules.scrolls.y { add("25 scrolling boxes"); }
    if p.measure.image.is_some() { add("24 images"); }
    if p.measure.custom != d.measure.custom { add("24 custom content"); }
    match p.measure.text {
        TextContent::None => {}
        // craft_flat's text is words a space apart at one line height;
        // craft_ui's is shaped and measured by the text system.
        TextContent::Wrapping => add("6+ text measured by a callback"),
        TextContent::Fixed => add("6+ fixed text measured by a callback"),
    }
    match &p.layout.arrangement {
        ChildrenLayout::Free => if has_children { add("14 free layout") },
        ChildrenLayout::Sequence { arrange, lines, .. } => {
            let a = format!("{arrange:?}");
            if !matches!(a.as_str(), "Start" | "Center" | "End" | "SpaceBetween") { add(&format!("13 arrange {a}")); }
            if let Some(lines) = lines && *lines != craft_layout::Lines::new(lines.gap) { add("18 line options"); }
        }
        ChildrenLayout::Grid { columns, main_axis, backfill, lanes, .. } => {
            let c = format!("{columns:?}");
            if !(c.starts_with("Count") || c.starts_with("Tracks")) { add(&format!("19 grid columns {}", c.split(['(', ' ', '{']).next().unwrap_or(""))); }
            if c.contains("MinContent") || c.contains("Auto") || c.contains("FitContent") || c.contains("Minmax") { add("21 track kinds"); }
            if *main_axis != craft_layout::Axis::X { add("19 grid along y"); }
            if *backfill { add("19 grid backfill"); }
            if *lanes { add("28 lanes (masonry)"); }
        }
    }
    let l = &p.layout;
    if l.grid_rows.is_some() || l.implicit_tracks != d.layout.implicit_tracks || l.track_align != d.layout.track_align { add("20 grid rows, implicit tracks, track alignment"); }
    if l.subgrid_rows { add("27 subgrids"); }
    if l.origin_flipped != d.layout.origin_flipped { add("23 flipped origins"); }
    if l.containment != d.layout.containment { add("29 containment"); }
    let i = &p.item;
    let pos = format!("{:?}", i.position);
    let anchor = format!("{:?}", i.anchor);
    let aligned = |pos: &str, anchor: &str| matches!((pos, anchor), ("Start", "Start") | ("Center", "Center") | ("End", "End"));
    let (px, py, ax, ay) = (format!("{:?}", i.position.x), format!("{:?}", i.position.y), format!("{:?}", i.anchor.x), format!("{:?}", i.anchor.y));
    if !(aligned(&px, &ax) && aligned(&py, &ay)) { add("14 positions and anchors"); } else if px != py { add("5 alignment per axis"); }
    let _ = (pos, anchor);
    if i.margin != d.item.margin { add("11 margins"); }
    if i.fill_weight != d.item.fill_weight { add("12 fill weights"); }
    if i.grid_span != d.item.grid_span || i.grid_start != d.item.grid_start { add("19 grid spans and starts"); }
    if i.free_placement || i.free_margins || i.static_position { add("16 free placement in a flow"); }
    if i.offset != d.item.offset { add("15 relative offset"); }
    if i.auto_margins != d.item.auto_margins || i.safe != d.item.safe { add("22 auto margins, safe alignment"); }
    if i.window_overflow != d.item.window_overflow { add("26 window overflow"); }
    let n = &p.node;
    if n.turned || n.transform.is_some() || n.outline != d.node.outline { add("29 geometry (turned, transforms, outlines)"); }
    out
}

fn variant(s: &Size) -> String { format!("{s:?}").split(['(', ' ', '{']).next().unwrap_or("").into() }

/// Counts `el` once, by the features its parameters use.
pub(crate) fn note(el: El, p: &LayoutParams, has_children: bool) {
    #[cfg(feature = "std")]
    {
        if DIR.with(|d| d.is_none()) { return; }
        if !SEEN.with(|s| s.borrow_mut().insert(el)) { return; }
        DIRTY.with(|d| d.set(true));
        let missing = missing(p, has_children);
        COUNTS.with(|c| {
            let (all, only, total) = &mut *c.borrow_mut();
            *total += 1;
            for m in &missing { *all.entry(m.clone()).or_default() += 1; }
            match missing.len() {
                0 => *only.entry("(nothing missing)".into()).or_default() += 1,
                1 => *only.entry(missing[0].clone()).or_default() += 1,
                _ => *only.entry("(several)".into()).or_default() += 1,
            }
        });
    }
    #[cfg(not(feature = "std"))]
    let _ = (el, p, has_children);
}

/// Writes this process's counts (`CRAFT_FLAT_CENSUS`).
pub(crate) fn flush() {
    #[cfg(feature = "std")]
    DIR.with(|d| {
        let Some(dir) = d else { return };
        if !DIRTY.with(|d| d.replace(false)) { return; }
        let text = COUNTS.with(|c| {
            let (all, only, total) = &*c.borrow();
            let mut t = format!("total {total}\n");
            for (k, v) in all { t += &format!("uses\t{v}\t{k}\n"); }
            for (k, v) in only { t += &format!("only\t{v}\t{k}\n"); }
            t
        });
        let name = std::env::args().next().unwrap_or_default();
        let name = name.rsplit('/').next().unwrap_or("x").split('-').next().unwrap_or("x").to_string();
        let _ = std::fs::write(format!("{dir}/{name}-{}.txt", std::process::id()), text);
    });
}
