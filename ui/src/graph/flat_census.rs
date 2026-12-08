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
use craft_layout::LayoutParams;

#[cfg(feature = "std")]
std::thread_local! {
    static DIR: Option<String> = std::env::var("CRAFT_FLAT_CENSUS").ok();
    static DIRTY: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    static SEEN: core::cell::RefCell<hashbrown::HashSet<El>> = core::cell::RefCell::new(hashbrown::HashSet::new());
    /// Elements using each feature; elements by their only missing one.
    static COUNTS: core::cell::RefCell<(alloc::collections::BTreeMap<String, u64>, alloc::collections::BTreeMap<String, u64>, u64)> = core::cell::RefCell::new(Default::default());
}

/// The fields of `params` craft_flat cannot carry: the reasons
/// `craft_flat::layout_params::spec_of` gives (its declarations' round trip
/// through `LayoutParams`), so the census follows craft_flat as it grows.
/// Text is shaped and measured by the text system: craft_flat's own text is
/// words a space apart at one line height.
pub(crate) fn missing(p: &LayoutParams, has_children: bool) -> Vec<String> {
    use craft_flat::layout_params::{spec_of, Content};
    spec_of(p, Content::Measured, has_children as usize).err().unwrap_or_default()
}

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
