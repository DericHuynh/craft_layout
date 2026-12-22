//! A key's slot, by sorted blocks: what families and collections find
//! their keys' slots by, in place of a `BTreeMap`.
//!
//! Blocks of at most `BLOCK` keys, sorted, every key of one before every key
//! of the next, each with its keys' slots apart; each block's last key in
//! one contiguous list (`fences`). A lookup finds its block among the fences
//! and its place in the block the same way: halving down to a window of
//! `WINDOW` keys, then counting the keys before it, a compare and add a key
//! with no branch, which the compiler vectorizes for plain keys (numbers,
//! small tuples of them). An insert moves at most a block's keys; a full
//! block splits in two, but a key past every other starts a new block
//! (keys made in rising order fill their blocks). A key is removed only
//! when its slot goes to another (a removed entry's, or one made by a
//! missing key's read, once nothing needs it).
//!
//! A lookup first tries where the last one found its key, and the places
//! next to it: a pass over a tree reads its elements' keys mostly in
//! order. A key past every other goes straight to the last block.

use alloc::vec::Vec;

/// Keys a block, at most.
#[cfg(not(kani))]
const BLOCK: usize = 128;
/// Under Kani, small: bounded runs reach splits and emptied blocks.
#[cfg(kani)]
const BLOCK: usize = 4;
/// Halving stops at this many keys; then they are counted.
#[cfg(not(kani))]
const WINDOW: usize = 8;
/// Under Kani, small: bounded runs reach the window.
#[cfg(kani)]
const WINDOW: usize = 2;

/// How many of `sorted` come before `key`: its place.
#[inline]
fn place<K: Ord>(sorted: &[K], key: &K) -> usize {
    let (mut lo, mut n) = (0, sorted.len());
    // Everything before `lo` is before `key`, everything from `lo + n` on is
    // not: the place is in `lo..=lo + n`.
    while n > WINDOW {
        let half = n / 2;
        // SAFETY: `lo + half < lo + n <= len`.
        if unsafe { sorted.get_unchecked(lo + half) } < key { lo += half; }
        n -= half;
    }
    if sorted.len() >= WINDOW {
        // A window of exactly `WINDOW` keys around `lo..lo + n`, moved back
        // to fit: keys before `lo` are before `key` (counted as such) and
        // keys from `lo + n` on are not. A fixed count: unrolled, vectorized.
        let start = lo.min(sorted.len() - WINDOW);
        // SAFETY: `start + WINDOW <= len`.
        let window: &[K; WINDOW] = unsafe { &*(sorted.as_ptr().add(start) as *const [K; WINDOW]) };
        return start + window.iter().map(|k| (k < key) as usize).sum::<usize>();
    }
    // SAFETY: `lo + n <= len`.
    lo + unsafe { sorted.get_unchecked(lo..lo + n) }.iter().map(|k| (k < key) as usize).sum::<usize>()
}

struct Block<K> { keys: Vec<K>, slots: Vec<u32> }

/// Local to one fixed-index pass. A backward block jump disables
/// galloping for the rest of the pass, bounding overhead on shuffled keys.
#[derive(Default)]
pub(crate) struct Cursor {
    block: usize,
    next: usize,
    unordered: bool,
}

pub(crate) struct Sorted<K> {
    blocks: Vec<Block<K>>,
    fences: Vec<K>,
    /// Where the last lookup found its key: its block, shifted, and its
    /// place in the block (`hint`). Only a guess, checked before use;
    /// atomic because lookups take `&self` (relaxed: plain loads and
    /// stores).
    hint: core::sync::atomic::AtomicU32,
    /// Keys that are their own dense numbers (`dense`): each key's slot by
    /// its number, plus one (0: none), and no blocks.
    direct: Option<fn(&K) -> u32>,
    table: Vec<u32>,
}

/// A block's index and a place in it, as one `hint` word (a place is at
/// most `BLOCK`, under 256).
#[inline(always)]
fn hint(b: usize, i: usize) -> u32 { ((b as u32) << 8) | i as u32 }

impl<K> Sorted<K> {
    /// Every key with its slot, in order (the oracle's).
    #[cfg(feature = "oracle")]
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&K, u32)> { self.blocks.iter().flat_map(|b| b.keys.iter().zip(b.slots.iter().copied())) }
    /// Every key with its slot, in order; `None` for a dense index, whose
    /// table goes by number.
    pub(crate) fn in_order(&self) -> Option<impl Iterator<Item = (&K, u32)>> {
        self.direct.is_none().then(|| self.blocks.iter().flat_map(|b| b.keys.iter().zip(b.slots.iter().copied())))
    }
    pub(crate) const fn new() -> Self { Sorted { blocks: Vec::new(), fences: Vec::new(), hint: core::sync::atomic::AtomicU32::new(0), direct: None, table: Vec::new() } }

    /// An index of keys numbered densely by `number` (one key a number):
    /// a slot is found by its key's number, a table's entry.
    pub(crate) const fn dense(number: fn(&K) -> u32) -> Self { Sorted { blocks: Vec::new(), fences: Vec::new(), hint: core::sync::atomic::AtomicU32::new(0), direct: Some(number), table: Vec::new() } }

    /// The same index, emptied (dense where it was).
    pub(crate) fn emptied(&self) -> Self { Sorted { direct: self.direct, ..Sorted::new() } }

    /// `key`'s block and place, where the last lookup's or the next one
    /// holds it.
    #[inline(always)]
    fn guess(&self, key: &K) -> Option<(usize, usize)> where K: PartialEq {
        let h = self.hint.load(core::sync::atomic::Ordering::Relaxed);
        let (b, i) = ((h >> 8) as usize, (h & 0xff) as usize);
        let block = self.blocks.get(b)?;
        if block.keys.get(i) == Some(key) { return Some((b, i)); }
        if block.keys.get(i + 1) == Some(key) { return Some((b, i + 1)); }
        if i > 0 && block.keys.get(i - 1) == Some(key) { return Some((b, i - 1)); }
        if i + 1 >= block.keys.len() && self.blocks.get(b + 1).is_some_and(|next| next.keys.first() == Some(key)) { return Some((b + 1, 0)); }
        None
    }
}

impl<K: Ord + Clone> Sorted<K> {

    /// A cursor belongs to one pass with a fixed index. Move through the
    /// fences by exponential search, then bisect only the skipped interval.
    /// Misses also advance the cursor. A backward block jump switches to plain lookup.
    pub(crate) fn seek(&self, cursor: &mut Cursor, key: &K) -> Option<u32> {
        if self.direct.is_some() || cursor.unordered { return self.get(key); }
        let (mut b, i) = (cursor.block, cursor.next);
        if let Some(block) = self.blocks.get(b) {
            if block.keys.get(i) == Some(key) {
                cursor.next += 1;
                return Some(block.slots[i]);
            }
        }
        if b > 0 && key <= &self.fences[b - 1] {
            cursor.unordered = true;
            return self.get(key);
        }
        if b < self.fences.len() && &self.fences[b] < key {
            let mut lo = b + 1;
            let mut width = 1usize;
            while lo < self.fences.len() {
                let end = lo.saturating_add(width).min(self.fences.len());
                if key <= &self.fences[end - 1] {
                    lo += place(&self.fences[lo..end], key);
                    break;
                }
                lo = end;
                width = width.saturating_mul(2);
            }
            b = lo;
        }
        cursor.block = b;
        cursor.next = 0;
        let block = self.blocks.get(b)?;
        let i = place(&block.keys, key);
        let found = block.keys.get(i) == Some(key);
        cursor.next = i + usize::from(found);
        found.then(|| block.slots[i])
    }

    /// `key`'s slot.
    #[inline(always)]
    pub(crate) fn get(&self, key: &K) -> Option<u32> {
        if let Some(number) = self.direct { return self.table.get(number(key) as usize).and_then(|&s| s.checked_sub(1)); }
        self.get_ordered(key)
    }

    fn get_ordered(&self, key: &K) -> Option<u32> {
        if let Some((b, i)) = self.guess(key) {
            self.hint.store(hint(b, i), core::sync::atomic::Ordering::Relaxed);
            return Some(self.blocks[b].slots[i]);
        }
        let b = place(&self.fences, key);
        let block = self.blocks.get(b)?;
        let i = place(&block.keys, key);
        // `key` is at most the block's last key, so `i < len`, if `Ord` is
        // an order: checked, a key's `Ord` being safe code.
        let found = block.keys.get(i) == Some(key);
        if found { self.hint.store(hint(b, i), core::sync::atomic::Ordering::Relaxed); }
        found.then(|| block.slots[i])
    }


    /// `key`'s slot, made by `make` if it has none; whether it was made.
    /// What it clones, it clones before it changes anything: a clone (or a
    /// comparison) that panics leaves the index as it was.
    #[inline(always)]
    pub(crate) fn get_or_insert(&mut self, key: K, make: impl FnOnce() -> u32) -> (u32, bool) {
        if let Some(number) = self.direct {
            let n = number(&key) as usize;
            if self.table.len() <= n { self.table.resize(n + 1, 0); }
            if self.table[n] != 0 { return (self.table[n] - 1, false); }
            let s = make();
            self.table[n] = s + 1;
            return (s, true);
        }
        if self.blocks.is_empty() {
            let fence = key.clone();
            let s = make();
            self.fences.push(fence);
            self.blocks.push(Block { keys: alloc::vec![key], slots: alloc::vec![s] });
            return (s, true);
        }
        if let Some((b, i)) = self.guess(&key) {
            *self.hint.get_mut() = hint(b, i);
            return (self.blocks[b].slots[i], false);
        }
        // Past every key: the last block.
        let past = self.fences.last().is_some_and(|f| *f < key);
        let b = if past { self.blocks.len() - 1 } else { place(&self.fences, &key).min(self.blocks.len() - 1) };
        let last = b + 1 == self.blocks.len();
        let block = &mut self.blocks[b];
        // Keys made in rising order, the block not full: nothing moves.
        if past && block.keys.len() < BLOCK {
            let fence = key.clone();
            let s = make();
            block.keys.push(key);
            block.slots.push(s);
            let _past = core::mem::replace(&mut self.fences[b], fence);
            return (s, true);
        }
        let i = if past { block.keys.len() } else { place(&block.keys, &key) };
        if i < block.keys.len() && block.keys[i] == key { *self.hint.get_mut() = hint(b, i); return (block.slots[i], false); }
        // Past every key, the last block full: a new block (keys made in
        // rising order fill their blocks, not leave them half empty).
        if i == block.keys.len() && last && block.keys.len() == BLOCK {
            let fence = key.clone();
            let s = make();
            self.fences.push(fence);
            self.blocks.push(Block { keys: alloc::vec![key], slots: alloc::vec![s] });
            return (s, true);
        }
        let fence = (i == block.keys.len()).then(|| key.clone());
        // One key too many, the block splits: the last key of the half that
        // stays, once `key` is in (the other half's is the block's).
        let half = BLOCK / 2;
        let stays = (block.keys.len() == BLOCK).then(|| match i {
            _ if i < half - 1 => block.keys[half - 2].clone(),
            _ if i == half - 1 => key.clone(),
            _ => block.keys[half - 1].clone(),
        });
        let s = make();
        // The key it replaces is dropped last (a drop may panic).
        let _past = fence.map(|fence| core::mem::replace(&mut self.fences[b], fence));
        block.keys.insert(i, key);
        block.slots.insert(i, s);
        if let Some(stays) = stays {
            let upper = Block { keys: block.keys.split_off(half), slots: block.slots.split_off(half) };
            self.fences.insert(b, stays);
            self.blocks.insert(b + 1, upper);
        }
        (s, true)
    }

    /// Takes `key` off; its slot, if it had one. An emptied block goes.
    pub(crate) fn remove(&mut self, key: &K) -> Option<u32> {
        if let Some(number) = self.direct {
            let e = self.table.get_mut(number(key) as usize)?;
            let s = e.checked_sub(1)?;
            *e = 0;
            return Some(s);
        }
        let b = place(&self.fences, key);
        let block = self.blocks.get_mut(b)?;
        let i = place(&block.keys, key);
        if i == block.keys.len() || block.keys[i] != *key { return None; }
        // Cloned before the key goes, and what goes dropped last: a clone or
        // a drop that panics leaves the fences right.
        let fence = (i > 0 && i + 1 == block.keys.len()).then(|| block.keys[i - 1].clone());
        let _key = block.keys.remove(i);
        let s = block.slots.remove(i);
        let _fence = match fence {
            Some(fence) => Some(core::mem::replace(&mut self.fences[b], fence)),
            None if block.keys.is_empty() => { self.blocks.remove(b); Some(self.fences.remove(b)) }
            None => None,
        };
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::collections::BTreeMap;

    /// The dense index, against a `BTreeMap`.
    #[test]
    fn dense_as_a_btree_map() {
        let mut seed = 0x2545f4914f6cdd1du64;
        let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let mut sorted: Sorted<u32> = Sorted::dense(|k| *k);
        let mut model: BTreeMap<u32, u32> = BTreeMap::new();
        let mut made = 0u32;
        for _ in 0..20_000 {
            let k = (next() % 500) as u32;
            match next() % 3 {
                0 => { let got = sorted.get_or_insert(k, || { made += 1; made }); let want = match model.get(&k) { Some(&s) => (s, false), None => { model.insert(k, made); (made, true) } }; assert_eq!(got, want); }
                1 => assert_eq!(sorted.remove(&k), model.remove(&k)),
                _ => assert_eq!(sorted.get(&k), model.get(&k).copied()),
            }
        }
    }

    /// Against a `BTreeMap`: random, rising and falling keys, lookups of
    /// keys there and not.
    #[test]
    fn as_a_btree_map() {
        let mut seed = 0x9e3779b97f4a7c15u64;
        let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        for case in 0..3 {
            let (mut ours, mut map) = (Sorted::new(), BTreeMap::new());
            for n in 0..20_000u64 {
                let k = match case { 0 => next() % 50_000, 1 => n, _ => 1_000_000 - n };
                let fresh = map.len() as u32;
                let (s, made) = ours.get_or_insert(k, || fresh);
                match map.get(&k) {
                    Some(&t) => assert_eq!((s, made), (t, false)),
                    None => { assert_eq!((s, made), (fresh, true)); map.insert(k, s); }
                }
                let q = next() % 60_000;
                assert_eq!(ours.get(&q), map.get(&q).copied());
            }
            for (k, &s) in &map { assert_eq!(ours.get(k), Some(s)); }
        }
    }

    /// Inserts and removes mixed, against a `BTreeMap`: blocks emptied and
    /// last keys taken off keep the fences right.
    #[test]
    fn removes_as_a_btree_map() {
        let mut seed = 0x2545f4914f6cdd1du64;
        let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let (mut ours, mut map) = (Sorted::new(), BTreeMap::new());
        for n in 0..40_000u32 {
            let k = next() % 3_000;
            if next() % 3 == 0 { assert_eq!(ours.remove(&k), map.remove(&k)); }
            else { let (s, _) = ours.get_or_insert(k, || n); map.entry(k).or_insert(s); }
            let q = next() % 3_500;
            assert_eq!(ours.get(&q), map.get(&q).copied());
        }
        let keys: alloc::vec::Vec<u64> = map.keys().copied().collect();
        for k in keys { assert_eq!(ours.remove(&k), map.remove(&k)); }
        assert!(ours.get(&1).is_none() && ours.blocks.is_empty() && ours.fences.is_empty());
    }
}
