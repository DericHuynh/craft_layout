//! The panic of a rule that reads its own value, by way of others or not:
//! it names every rule on the way, so the loop can be found without a
//! debugger.
//!
//! ```text
//! cycle: a rule reads its own value
//!   app::depth::{{closure}} for key 1 (3:0)
//!   reads app::depth::{{closure}} for key 2 (3:1)
//!   reads app::depth::{{closure}} for key 1 (3:0)
//! ```
//!
//! A rule is named by its closure's type (the function that made it), and
//! by its cell as the cell's handle shows (`{:?}`: its family and slot).

use super::*;
use alloc::{format, string::String};

/// Rules named at each end of a long loop.
const ENDS: usize = 8;

/// A key as text, if it is of a type that is always worth reading: keys
/// need not be `Debug`.
pub(crate) fn show<K>(key: &K) -> Option<String> {
    let key_type = type_key::<K>();
    macro_rules! as_one_of {
        ($($t:ty),*) => {$(
            // SAFETY: `K` is `$t`, up to a lifetime the text does not keep.
            if key_type == TypeId::of::<$t>() { return Some(format!("{:?}", unsafe { &*(key as *const K as *const $t) })); }
        )*};
    }
    as_one_of!(u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, char, bool, &'static str, String);
    None
}

/// A rule running, on the stack of its run: how many slots were being
/// checked when it started, and the rule it runs in.
pub(crate) struct Frame { pub(crate) x: Id, pub(crate) checked: u32, pub(crate) outer: *const Frame }

/// Takes a frame off the graph's list when its run ends or unwinds.
pub(crate) struct Running<'a, M: Mode, B: Brand>(pub(crate) &'a Cx<M, B>, pub(crate) *const Frame);

impl<M: Mode, B: Brand> Drop for Running<'_, M, B> {
    #[inline(always)]
    fn drop(&mut self) { self.0.g().frame = self.1; }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Cell `x` was read while it runs.
    #[cold]
    #[inline(never)]
    pub(crate) fn cycle(&self, x: Id) -> ! {
        // Each rule running, then the slots being checked on its behalf
        // (each a source of the one before), then the next rule.
        let g = self.gr();
        let mut frames = Vec::new();
        let mut at = g.frame;
        // SAFETY: a frame is on the list only while its run is on the stack
        // (`Running`).
        while let Some(frame) = unsafe { at.as_ref() } {
            frames.push((frame.x, frame.checked));
            if frame.x == x { break; }
            at = frame.outer;
        }
        frames.reverse();
        let mut path = Vec::new();
        for (i, &(run, checked)) in frames.iter().enumerate() {
            if path.last() != Some(&run) { path.push(run); }
            let end = frames.get(i + 1).map_or(g.checks.len(), |next| next.1 as usize);
            path.extend(g.checks.get(checked as usize..end).unwrap_or_default().iter().map(|c| c.0));
        }
        if path.len() == 1 || path.last() != Some(&x) { path.push(x); }
        let mut text = String::from("cycle: a rule reads its own value");
        for (i, &cell) in path.iter().enumerate() {
            if path.len() > 2 * ENDS && i == ENDS { text += &format!("\n  ... {} more ...", path.len() - 2 * ENDS); }
            if path.len() > 2 * ENDS && (ENDS..path.len() - ENDS).contains(&i) { continue; }
            text += if i == 0 { "\n  " } else { "\n  reads " };
            text += &self.name_cell(cell);
        }
        panic!("{text}")
    }

    /// Cell `x`'s rule, key and place.
    fn name_cell(&self, x: Id) -> String {
        let (f, s) = (fam_of(x), slot_of(x));
        // SAFETY: a family's column lives with the graph.
        let ops = unsafe { &*self.gr().fams[f as usize].ops };
        let mut name = String::new();
        #[cfg(feature = "diagnostics")]
        if let Some(given) = self.gr().diagnostics.name(x) { name += &format!("{given}, "); }
        name += ops.site();
        if let Some(key) = ops.describe(self, s) { name += &format!(" for key {key}"); }
        name + &format!(" ({f}:{s})")
    }
}
