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

/// A run, taken down if a panic unwinds it (forgotten when it returns): it
/// is to run again, afresh, and is off the graph's list.
pub(crate) struct Running<'a, M: Mode, B: Brand> { pub(crate) cx: &'a Cx<M, B>, pub(crate) frame: &'a Frame, pub(crate) outer: (Id, usize), pub(crate) start: usize, pub(crate) had: bool }

impl<M: Mode, B: Brand> Drop for Running<'_, M, B> {
    #[cold]
    fn drop(&mut self) {
        let g = self.cx.g();
        g.frame = self.frame.outer;
        (g.running, g.running_from) = self.outer;
        let x = self.frame.x;
        // Its value is as it was, unless a sink's: a fold may be half done,
        // and starts over (the value it showed is leaked).
        let fam = &mut g.fams[fam_of(x) as usize];
        let whole = !matches!(fam.kind, Kind::Derived | Kind::Member);
        let had = !whole && self.had;
        let (b, bit) = fam.marks.block(slot_of(x));
        b[COMPUTING] &= !bit;
        b[CHECK] &= !bit;
        b[DIRTY] |= bit;
        if !had { b[PRESENT] &= !bit; }
        // A rule that catches this has seen that `x` cannot be made: it
        // depends on what `x` read on the way (`x` itself, dirty still,
        // tells its readers nothing).
        // They stay on the list, the outer rule's from here on: a panic goes
        // through a deep chain without a look at each at every rule of it.
        if outside(g.running) {
            // Nothing will read what was made for it alone.
            for x in g.reads.split_off(self.start) { Cx::left_unread(&mut g.fams[fam_of(x) as usize], slot_of(x)); }
        }
        else if g.reads.len() - g.running_from <= SMALL {
            // As few are each there once (`record_in`).
            let (from, mut i) = (g.running_from, self.start);
            while i < g.reads.len() { if g.reads[from..i].contains(&g.reads[i]) { g.reads.remove(i); } else { i += 1; } }
        }
        self.cx.abandon(self.frame.checked as usize);
    }
}

impl<M: Mode, B: Brand> Cx<M, B> {
    /// Whether rule `x` catches cycles: it runs where another would have its
    /// sources looked at first, so that a loop among them is found in its
    /// `catch_cycle`, not on the way to it.
    #[inline(always)]
    pub(crate) fn catches(g: &Graph<M, B>, x: Id) -> bool {
        #[cfg(feature = "std")]
        { !g.catchers.is_empty() && g.catchers.contains(&x) }
        #[cfg(not(feature = "std"))]
        { let _ = (g, x); false }
    }

    /// The slots being checked past the first `to` are not, by a panic: a
    /// rule that catches it depends on the sources they had looked at.
    fn abandon(&self, to: usize) {
        while self.gr().checks.len() > to {
            let (n, seen) = self.g().checks.pop().unwrap();
            let sources = Self::sources_of(self.gr(), n);
            for x in sources[..(seen as usize).min(sources.len())].to_vec() { self.record_ended(x); }
        }
    }

    /// The running rule depends on `x`, read for it by a rule that panicked,
    /// if `x` is up to date (one that is not is what panicked, or was to
    /// run after).
    fn record_ended(&self, x: Id) {
        let g = self.gr();
        if outside(g.running) { return; }
        let marks = &g.fams[fam_of(x) as usize].marks;
        let s = slot_of(x);
        if marks.get(DIRTY, s) || marks.get(CHECK, s) || marks.get(COMPUTING, s) { return; }
        // (Many are sorted out at the run's end, as `record_in`'s.)
        let reads = &g.reads[g.running_from..];
        if !(reads.len() <= SMALL && reads.contains(&x)) { self.g().reads.push(x); }
    }

    /// Runs `f`, a cycle in what it reads caught: the rules on the loop have
    /// no value, and `f`'s caller can say so, where reading one of them
    /// panics.
    ///
    /// Only a loop `f` goes into from outside is caught here. In a rule that
    /// is on the loop itself, the cycle goes on to whoever reads that rule,
    /// so what is caught, and where, does not depend on which cell of the
    /// loop is read first. A rule that catches a cycle runs again when a
    /// cell the loop goes by changes. (It also runs whenever something
    /// under it was written, its sources not looked at first.)
    ///
    /// ```
    /// use craft_planes::root;
    /// root(|cx| {
    ///     let next = cx.keyed::<u32, u32>();
    ///     for (k, to) in [(1, 2), (2, 3), (3, 0)] { cx.insert(next, k, to); }
    ///     // How many steps to 0, each key's from the next's.
    ///     let steps = cx.recursive_family(move |cx, steps, k: &u32| match cx.get(next, k) {
    ///         Some(to) => 1 + *cx.at(steps, to),
    ///         None => 0u32,
    ///     });
    ///     let shown = cx.derive(move |cx| match cx.catch_cycle(|cx| *cx.at(steps, &1)) {
    ///         Ok(n) => n.to_string(),
    ///         Err(_) => "goes round".to_string(),
    ///     });
    ///     assert_eq!(cx[shown], "3");
    ///     cx.insert(next, 3, 1);
    ///     assert_eq!(cx[shown], "goes round");
    ///     cx.insert(next, 3, 0);
    ///     assert_eq!(cx[shown], "3");
    /// });
    /// ```
    #[cfg(feature = "std")]
    pub fn catch_cycle<R>(&self, f: impl FnOnce(&Self) -> R) -> Result<R, Cycle> {
        // On a thread of `settle`: left to this one, after.
        if self.gr().running == PAR { crate::par::conflict() }
        let checks = self.gr().checks.len();
        let g = self.g();
        if !outside(g.running) { g.catchers.insert(g.running); }
        g.catching_cycles += 1;
        let r = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| f(self)));
        self.g().catching_cycles -= 1;
        let p = match r { Ok(v) => return Ok(v), Err(p) => p };
        crate::trace::caught();
        self.abandon(checks);
        let Thrown { x, cycle } = match p.downcast::<Thrown>() { Ok(t) => *t, Err(p) => crate::trace::rethrow(p) };
        // Does this rule, or one it runs in, take part?
        let mut at = self.gr().frame;
        // SAFETY: a frame is on the list only while its run is on the stack.
        while let Some(frame) = unsafe { at.as_ref() } {
            if frame.x == x { self.throw(x, cycle) }
            at = frame.outer;
        }
        Err(cycle)
    }

    /// Unwinds with a cycle through cell `x`: to a `catch_cycle`, else a
    /// panic.
    #[cfg(feature = "std")]
    fn throw(&self, x: Id, cycle: Cycle) -> ! {
        if self.gr().catching_cycles == 0 { panic!("{cycle}") }
        crate::trace::stop(Box::new(Thrown { x, cycle }))
    }
}

/// A cycle on its way to a [`Cx::catch_cycle`]: through cell `x`.
#[cfg(feature = "std")]
pub(crate) struct Thrown { x: Id, cycle: Cycle }

/// Rules that read each other in a loop ([`Cx::catch_cycle`]). Shown, it
/// names each rule on the way, its key, and its cell's family and slot, as
/// the panic does.
#[cfg(feature = "std")]
#[derive(Clone, PartialEq, Eq)]
pub struct Cycle { text: String }

#[cfg(feature = "std")]
impl core::fmt::Display for Cycle { fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { f.write_str(&self.text) } }
#[cfg(feature = "std")]
impl core::fmt::Debug for Cycle { fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { f.write_str(&self.text) } }
#[cfg(feature = "std")]
impl core::error::Error for Cycle {}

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
        #[cfg(feature = "std")]
        self.throw(x, Cycle { text });
        #[cfg(not(feature = "std"))]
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
