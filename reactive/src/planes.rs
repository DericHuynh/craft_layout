//! A family's bit planes (FAMILIES.md §3.1): a bit per slot, in words of
//! 64, with the list of words that may hold a bit, so taking what is set
//! costs the words set, not the family's size.

use alloc::vec::Vec;

#[derive(Default)]
pub(crate) struct Plane {
    words: Vec<u64>,
    /// Every word that holds a bit, listed when it went from empty to not:
    /// a word emptied by `remove` stays listed (removing is O(1)), so a
    /// word may be listed twice, and a listed word may be empty; taking
    /// skips those.
    set: Vec<u32>,
    /// How many bits are set.
    ones: u32,
}

impl Plane {

    /// Sets bit `i`; whether it was clear.
    #[inline(always)]
    pub(crate) fn insert(&mut self, i: u32) -> bool {
        let (w, bit) = ((i / 64) as usize, 1u64 << (i % 64));
        if w >= self.words.len() { self.words.resize(w + 1, 0); }
        let word = &mut self.words[w];
        if *word & bit != 0 { return false; }
        if *word == 0 { self.set.push(w as u32); }
        *word |= bit;
        self.ones += 1;
        true
    }

    /// Clears bit `i`.
    #[inline]
    pub(crate) fn remove(&mut self, i: u32) {
        let (w, bit) = ((i / 64) as usize, 1u64 << (i % 64));
        let Some(word) = self.words.get_mut(w) else { return };
        if *word & bit == 0 { return; }
        *word &= !bit;
        self.ones -= 1;
    }

    #[inline]
    pub(crate) fn contains(&self, i: u32) -> bool {
        self.words.get((i / 64) as usize).is_some_and(|word| word & (1u64 << (i % 64)) != 0)
    }

    #[inline]
    pub(crate) fn is_empty(&self) -> bool { self.ones == 0 }

    /// Sets the bits `bits` of word `w`; whether any was clear.
    #[inline]
    pub(crate) fn or_word(&mut self, w: u32, bits: u64) -> bool {
        let w = w as usize;
        if w >= self.words.len() { self.words.resize(w + 1, 0); }
        let new = bits & !self.words[w];
        if new == 0 { return false; }
        if self.words[w] == 0 { self.set.push(w as u32); }
        self.words[w] |= new;
        self.ones += new.count_ones();
        true
    }

    /// Takes a word that holds a bit: its first slot and its bits, now clear.
    #[inline]
    pub(crate) fn take_word(&mut self) -> Option<(u32, u64)> {
        while let Some(w) = self.set.pop() {
            let bits = core::mem::take(&mut self.words[w as usize]);
            if bits != 0 { self.ones -= bits.count_ones(); return Some((w * 64, bits)); }
        }
        None
    }

    /// Takes the bits of the word starting at slot `base` (cleared; it
    /// stays listed, empty, until taken).
    #[inline]
    pub(crate) fn take_bits(&mut self, base: u32) -> u64 {
        let Some(word) = self.words.get_mut((base / 64) as usize) else { return 0 };
        let bits = core::mem::take(word);
        self.ones -= bits.count_ones();
        bits
    }

    /// Sets the bits `bits` of the word starting at slot `base` (a word
    /// taken and not finished).
    pub(crate) fn put_back(&mut self, base: u32, bits: u64) {
        if bits != 0 { self.or_word(base / 64, bits); }
    }

    pub(crate) fn clear(&mut self) {
        for &w in &self.set { self.words[w as usize] = 0; }
        self.set.clear();
        self.ones = 0;
    }

    /// How many bits are set.
    #[cfg(test)]
    pub(crate) fn count(&self) -> u32 { self.ones }
}

#[cfg(test)]
mod tests {
    use super::Plane;
    use alloc::collections::BTreeSet;
    use alloc::vec::Vec;

    /// Against a set: inserts, removals, taking words and putting some back.
    #[test]
    fn a_plane_is_a_set() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let mut plane = Plane::default();
        let mut model = BTreeSet::new();
        for _ in 0..if cfg!(miri) { 500 } else { 50_000 } {
            let i = (next() % 700) as u32;
            match next() % 6 {
                0 | 1 => assert_eq!(plane.insert(i), model.insert(i)),
                2 => { plane.remove(i); model.remove(&i); }
                3 => if let Some((base, bits)) = plane.take_word() {
                    let taken: Vec<u32> = (0..64).filter(|b| bits & (1 << b) != 0).map(|b| base + b).collect();
                    for t in &taken { assert!(model.remove(t)); }
                    // Some go back, as a run that stopped part way.
                    let back = bits & (next() | next());
                    plane.put_back(base, back);
                    for t in taken { if back & (1 << (t - base)) != 0 { model.insert(t); } }
                },
                4 => { let w = i / 64; let bits = next() & next(); plane.or_word(w, bits); for b in 0..64 { if bits & (1 << b) != 0 { model.insert(w * 64 + b); } } }
                _ => assert_eq!(plane.contains(i), model.contains(&i)),
            }
            assert_eq!(plane.count() as usize, model.len());
            assert_eq!(plane.is_empty(), model.is_empty());
        }
        // Everything taken, by words.
        let mut all = BTreeSet::new();
        while let Some((base, bits)) = plane.take_word() { for b in 0..64 { if bits & (1 << b) != 0 { all.insert(base + b); } } }
        assert_eq!(all, model);
        assert!(plane.is_empty());
        plane.clear();
        assert!(plane.is_empty() && !plane.contains(3));
    }
}
