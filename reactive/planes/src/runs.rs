//! Sibling runs: a value kept per child of a long list (a layout offset,
//! a rectangle's corner) that a later stretch of siblings can move all at
//! once. Each parent with such a list holds its children in runs of about
//! √n, in order; each run carries a shift its members' values add. Moving
//! every sibling from one on by the same amount (a row inserted above
//! them) adds to the shifts of the runs after it and to the few members
//! of its own run: O(√n), not O(n). A member's value is read in O(1).
//!
//! The holder keeps each slot's *base*: its value less its run's shift
//! ([`SlotRuns::shift_of`]). Slots are dense `u32`s (an element's slot);
//! the caller tells the runs of every link change under a parent that has
//! them ([`SlotRuns::insert`], [`SlotRuns::remove`], [`SlotRuns::fold`]).

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::ops::{Add, Sub};

const NONE: u32 = u32::MAX;

/// The smallest run length aimed at; runs aim at √n past it.
const MIN_RUN: usize = 64;

struct Run<V> {
    parent: u32,
    shift: V,
    members: Vec<u32>,
    /// Changed with its members or their bases (never its shift alone):
    /// what a holder folds over a run's bases stands while it does.
    stamp: u32,
}

/// Runs of siblings with shared shifts, by parent (see the module).
pub struct SlotRuns<V> {
    /// Each slot's run, or `NONE`.
    of: Vec<u32>,
    /// Each slot's place in its run, as last known.
    at: Vec<u32>,
    runs: Vec<Run<V>>,
    spare: Vec<u32>,
    /// Each parent's runs, in order, and how many children they hold.
    lists: BTreeMap<u32, (Vec<u32>, usize)>,
    /// The last stamp given.
    stamps: u32,
}

impl<V> Default for SlotRuns<V> {
    fn default() -> Self {
        SlotRuns { of: Vec::new(), at: Vec::new(), runs: Vec::new(), spare: Vec::new(), lists: BTreeMap::new(), stamps: 0 }
    }
}

impl<V: Copy + Default + PartialEq + Add<Output = V> + Sub<Output = V>> SlotRuns<V> {
    /// Whether `parent`'s children are held in runs.
    pub fn has(&self, parent: u32) -> bool {
        self.lists.contains_key(&parent)
    }

    /// The parents whose children are held in runs.
    pub fn parents(&self) -> Vec<u32> {
        self.lists.keys().copied().collect()
    }

    /// Whether any parent's are.
    pub fn is_empty(&self) -> bool {
        self.lists.is_empty()
    }

    /// The shift `slot`'s value adds to its base (zero outside runs).
    #[inline]
    pub fn shift_of(&self, slot: u32) -> V {
        match self.of.get(slot as usize) {
            Some(&r) if r != NONE => self.runs[r as usize].shift,
            _ => V::default(),
        }
    }

    /// The parent of the runs `slot` is in, if it is in any.
    pub fn parent_of(&self, slot: u32) -> Option<u32> {
        match self.of.get(slot as usize) {
            Some(&r) if r != NONE => Some(self.runs[r as usize].parent),
            _ => None,
        }
    }

    fn run_len(count: usize) -> usize {
        let mut root = 1usize;
        while root * root < count { root += 1; }
        root.max(MIN_RUN)
    }

    fn new_run(&mut self, parent: u32, shift: V) -> u32 {
        self.stamps = self.stamps.wrapping_add(1);
        let run = Run { parent, shift, members: Vec::new(), stamp: self.stamps };
        match self.spare.pop() {
            Some(r) => { self.runs[r as usize] = run; r }
            None => { self.runs.push(run); (self.runs.len() - 1) as u32 }
        }
    }

    fn place(&mut self, slot: u32, run: u32, at: usize) {
        let s = slot as usize;
        if self.of.len() <= s { self.of.resize(s + 1, NONE); self.at.resize(s + 1, 0); }
        self.of[s] = run;
        self.at[s] = at as u32;
    }

    /// Holds `parent`'s `children` (in order) in runs, each with no shift:
    /// their bases are their values. Replaces any runs it had (folded).
    pub fn build(&mut self, parent: u32, children: &[u32], mut fold: impl FnMut(u32, V)) {
        self.fold(parent, &mut fold);
        let len = Self::run_len(children.len());
        let mut list = Vec::with_capacity(children.len() / len + 1);
        for chunk in children.chunks(len) {
            let r = self.new_run(parent, V::default());
            for (k, &c) in chunk.iter().enumerate() { self.place(c, r, k); }
            self.runs[r as usize].members = chunk.to_vec();
            list.push(r);
        }
        self.lists.insert(parent, (list, children.len()));
    }

    /// Lets `parent`'s runs go: each child's shift is handed to `fold` (to
    /// add to its base) first.
    pub fn fold(&mut self, parent: u32, mut fold: impl FnMut(u32, V)) {
        let Some((list, _)) = self.lists.remove(&parent) else { return };
        for r in list {
            let run = core::mem::replace(&mut self.runs[r as usize], Run { parent: NONE, shift: V::default(), members: Vec::new(), stamp: 0 });
            for c in run.members {
                if run.shift != V::default() { fold(c, run.shift); }
                self.of[c as usize] = NONE;
            }
            self.spare.push(r);
        }
    }

    /// Where `slot` is: its run's place in its parent's list, and its own
    /// in the run.
    fn find(&self, slot: u32) -> Option<(u32, usize, usize)> {
        let r = *self.of.get(slot as usize)?;
        if r == NONE { return None; }
        let run = &self.runs[r as usize];
        let hint = self.at[slot as usize] as usize;
        let k = if run.members.get(hint) == Some(&slot) { hint } else { run.members.iter().position(|&c| c == slot)? };
        let (list, _) = self.lists.get(&run.parent)?;
        let i = list.iter().position(|&x| x == r)?;
        Some((run.parent, i, k))
    }

    fn rehint(&mut self, r: u32, from: usize) {
        let run = &self.runs[r as usize];
        for k in from..run.members.len() {
            let c = run.members[k] as usize;
            self.at[c] = k as u32;
        }
    }

    /// `slot`, just linked under `parent` after `prev` (first if `None`),
    /// with its value `value`: its base set through `set_base`. False if
    /// `parent` has no runs or `prev` is not in them (the caller folds).
    pub fn insert(&mut self, parent: u32, slot: u32, prev: Option<u32>) -> bool {
        let Some((list, _)) = self.lists.get(&parent) else { return false };
        let (i, k) = match prev {
            None => match list.first() { Some(_) => (0, 0), None => return false },
            Some(p) => match self.find(p) { Some((pp, i, k)) if pp == parent => (i, k + 1), _ => return false },
        };
        let r = self.lists[&parent].0[i];
        self.runs[r as usize].members.insert(k, slot);
        self.restamp(r);
        self.place(slot, r, k);
        self.rehint(r, k);
        let count = { let entry = self.lists.get_mut(&parent).expect("has"); entry.1 += 1; entry.1 };
        if self.runs[r as usize].members.len() >= 2 * Self::run_len(count) { self.split(parent, i); }
        true
    }

    /// `slot`, just linked under `parent` before `next` (last if `None`):
    /// as [`insert`](Self::insert), but a parent with no children yet
    /// takes it in a run of its own. False if `next` is not in `parent`'s
    /// runs.
    pub fn insert_before(&mut self, parent: u32, slot: u32, next: Option<u32>) -> bool {
        if !self.lists.contains_key(&parent) {
            if next.is_some() { return false; }
            let r = self.new_run(parent, V::default());
            self.runs[r as usize].members.push(slot);
            self.place(slot, r, 0);
            self.lists.insert(parent, (alloc::vec![r], 1));
            return true;
        }
        let (i, k) = match next {
            Some(n) => match self.find(n) { Some((pp, i, k)) if pp == parent => (i, k), _ => return false },
            None => {
                let list = &self.lists[&parent].0;
                let i = list.len() - 1;
                (i, self.runs[list[i] as usize].members.len())
            }
        };
        let r = self.lists[&parent].0[i];
        self.runs[r as usize].members.insert(k, slot);
        self.restamp(r);
        self.place(slot, r, k);
        self.rehint(r, k);
        let count = { let entry = self.lists.get_mut(&parent).expect("has"); entry.1 += 1; entry.1 };
        if self.runs[r as usize].members.len() >= 2 * Self::run_len(count) { self.split(parent, i); }
        true
    }

    /// The sibling after `slot` in its runs, if any.
    pub fn next_of(&self, slot: u32) -> Option<u32> {
        let (parent, i, k) = self.find(slot)?;
        let list = &self.lists[&parent].0;
        let run = &self.runs[list[i] as usize];
        if let Some(&c) = run.members.get(k + 1) { return Some(c); }
        list.get(i + 1).and_then(|&r| self.runs[r as usize].members.first().copied())
    }

    /// How many children `parent`'s runs hold.
    pub fn count(&self, parent: u32) -> usize {
        self.lists.get(&parent).map_or(0, |(_, n)| *n)
    }

    fn split(&mut self, parent: u32, i: usize) {
        let r = self.lists[&parent].0[i];
        let shift = self.runs[r as usize].shift;
        let mid = self.runs[r as usize].members.len() / 2;
        let back = self.runs[r as usize].members.split_off(mid);
        self.restamp(r);
        let h = self.new_run(parent, shift);
        for (k, &c) in back.iter().enumerate() { self.place(c, h, k); }
        self.runs[h as usize].members = back;
        self.lists.get_mut(&parent).expect("has").0.insert(i + 1, h);
    }

    /// `slot` leaves its runs (unlinked or moved away): its shift is handed
    /// to `fold` first. Nothing if it is in none.
    pub fn remove(&mut self, slot: u32, fold: impl FnOnce(u32, V)) {
        let Some((parent, i, k)) = self.find(slot) else {
            if let Some(r) = self.of.get_mut(slot as usize) { *r = NONE; }
            return;
        };
        let r = self.lists[&parent].0[i];
        let shift = self.runs[r as usize].shift;
        if shift != V::default() { fold(slot, shift); }
        self.runs[r as usize].members.remove(k);
        self.restamp(r);
        self.of[slot as usize] = NONE;
        self.rehint(r, k);
        let entry = self.lists.get_mut(&parent).expect("has");
        entry.1 -= 1;
        if self.runs[r as usize].members.is_empty() {
            entry.0.remove(i);
            self.spare.push(r);
            if entry.0.is_empty() { self.lists.remove(&parent); }
        }
    }

    /// Moves `first` and every sibling after it by `by`: whole runs by
    /// their shift, members of `first`'s own run before by `move_base`.
    /// False if `first` is in no runs.
    pub fn shift_from(&mut self, first: u32, by: V, mut move_base: impl FnMut(u32, V)) -> bool {
        let Some((parent, i, k)) = self.find(first) else { return false };
        let list = self.lists[&parent].0.clone();
        let r = list[i] as usize;
        if k == 0 {
            self.runs[r].shift = self.runs[r].shift + by;
        } else {
            for &c in &self.runs[r].members[k..] { move_base(c, by); }
            self.restamp(r as u32);
        }
        for &r in &list[i + 1..] {
            let run = &mut self.runs[r as usize];
            run.shift = run.shift + by;
        }
        true
    }

    fn restamp(&mut self, r: u32) {
        self.stamps = self.stamps.wrapping_add(1);
        self.runs[r as usize].stamp = self.stamps;
    }

    /// `slot`'s base changed (the holder wrote it): its run's stamp moves.
    pub fn touch(&mut self, slot: u32) {
        if let Some(&r) = self.of.get(slot as usize) && r != NONE { self.restamp(r); }
    }

    /// The run `slot` is in, if any.
    pub fn run_of(&self, slot: u32) -> Option<u32> {
        self.of.get(slot as usize).copied().filter(|&r| r != NONE)
    }

    /// `parent`'s runs, in order: each's id, stamp, shift and members.
    /// `None` where it has none.
    pub fn runs_of(&self, parent: u32) -> Option<impl Iterator<Item = (u32, u32, V, &[u32])> + '_> {
        let (list, _) = self.lists.get(&parent)?;
        Some(list.iter().map(|&r| { let run = &self.runs[r as usize]; (r, run.stamp, run.shift, &run.members[..]) }))
    }

    /// `parent`'s children in runs from `first` on, in order, each with
    /// its shift; for checks.
    pub fn members_from(&self, first: u32) -> Vec<(u32, V)> {
        let mut out = Vec::new();
        let Some((parent, i, k)) = self.find(first) else { return out };
        for (j, &r) in self.lists[&parent].0.iter().enumerate().skip(i) {
            let run = &self.runs[r as usize];
            let from = if j == i { k } else { 0 };
            out.extend(run.members[from..].iter().map(|&c| (c, run.shift)));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_shift_and_follow_links() {
        let mut runs: SlotRuns<i64> = SlotRuns::default();
        let mut base: Vec<i64> = (0..300).map(|i| i * 10).collect();
        let order: Vec<u32> = (1..300).collect();
        runs.build(0, &order, |_, _| {});
        let value = |runs: &SlotRuns<i64>, base: &[i64], s: u32| base[s as usize] + runs.shift_of(s);
        // Everything from 100 on moves by 7.
        assert!(runs.shift_from(100, 7, |c, by| base[c as usize] += by));
        for s in 1..300u32 { assert_eq!(value(&runs, &base, s), s as i64 * 10 + if s >= 100 { 7 } else { 0 }); }
        // A new first child, then everything after it moves.
        assert!(runs.insert(0, 0, None));
        base[0] = 0 - runs.shift_of(0);
        assert!(runs.shift_from(1, 3, |c, by| base[c as usize] += by));
        for s in 1..300u32 { assert_eq!(value(&runs, &base, s), s as i64 * 10 + 3 + if s >= 100 { 7 } else { 0 }); }
        let mut gone = None;
        runs.remove(150, |c, by| gone = Some((c, by)));
        assert_eq!(gone, Some((150, 10)));
        let all = runs.members_from(0);
        assert_eq!(all.len(), 299);
        runs.fold(0, |c, by| base[c as usize] += by);
        for s in 1..300u32 { if s != 150 { assert_eq!(base[s as usize], s as i64 * 10 + 3 + if s >= 100 { 7 } else { 0 }); } }
        assert!(runs.is_empty());
    }

    #[test]
    fn positions_by_runs() {
        // Each slot's value its place in a list, kept as rows come and go.
        let mut runs: SlotRuns<i64> = SlotRuns::default();
        let mut base = alloc::vec![0i64; 2000];
        let mut order: Vec<u32> = Vec::new();
        let mut seed = 7u64;
        let mut next = |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n as u64) as usize };
        for slot in 0..1500u32 {
            let at = if order.is_empty() { 0 } else { next(order.len() + 1) };
            let after = order.get(at).copied();
            let p = after.map_or(runs.count(0) as i64, |a| base[a as usize] + runs.shift_of(a));
            assert!(runs.insert_before(0, slot, after));
            base[slot as usize] = p - runs.shift_of(slot);
            if let Some(a) = after { assert!(runs.shift_from(a, 1, |c, by| base[c as usize] += by)); }
            order.insert(at, slot);
            if slot % 7 == 0 && order.len() > 3 {
                let gone = order.remove(next(order.len()));
                let after = runs.next_of(gone);
                runs.remove(gone, |_, _| {});
                if let Some(a) = after { assert!(runs.shift_from(a, -1, |c, by| base[c as usize] += by)); }
            }
        }
        for (i, &s) in order.iter().enumerate() { assert_eq!(base[s as usize] + runs.shift_of(s), i as i64); }
        assert_eq!(runs.count(0), order.len());
    }
}
