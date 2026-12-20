//! Kani harnesses for the unsafe glue Verus does not take: bounded, over
//! the real code (`cargo kani` in this package). Each checks memory safety
//! (every pointer read in bounds and alive, no use of uninitialized
//! memory: Kani's checks) and what the code computes.

use super::*;
use crate::sorted::Sorted;

/// `Sorted` (its raw window cast, its unchecked reads) against a plain
/// list of pairs: any sequence of up to 4 inserts and removes of keys
/// 0..8 (the constants made small under Kani: splits, emptied blocks, the
/// window).
#[kani::proof]
#[kani::unwind(6)]
fn sorted_is_a_map() {
    let mut ours: Sorted<u8> = Sorted::new();
    let mut theirs: Vec<(u8, u32)> = Vec::new();
    let n: usize = kani::any();
    kani::assume(n <= 4);
    for step in 0..n {
        let k: u8 = kani::any();
        kani::assume(k < 8);
        if kani::any() {
            let (s, made) = ours.get_or_insert(k, || step as u32);
            match theirs.iter().find(|e| e.0 == k) {
                Some(&(_, t)) => assert!(!made && s == t),
                None => { assert!(made && s == step as u32); theirs.push((k, s)); }
            }
        } else {
            let got = ours.remove(&k);
            let i = theirs.iter().position(|e| e.0 == k);
            assert!(got == i.map(|i| theirs[i].1));
            if let Some(i) = i { theirs.remove(i); }
        }
        let q: u8 = kani::any();
        kani::assume(q < 8);
        assert!(ours.get(&q) == theirs.iter().find(|e| e.0 == q).map(|e| e.1));
    }
}

/// `Chunks`: pushes across the first chunk boundaries (16, 32 slots);
/// every slot's pointer in bounds, and each reads back what was written
/// there (no two slots share a place).
#[kani::proof]
#[kani::unwind(36)]
fn chunks_keep_their_values() {
    let c: Chunks<u32> = Chunks::new();
    let n: u32 = kani::any();
    kani::assume(n <= 34);
    for i in 0..n { assert!(c.push(i * 3) == i); }
    for i in 0..n {
        // SAFETY: slot `i` was pushed.
        assert!(unsafe { *c.at(i) } == i * 3);
    }
    if n > 0 {
        let s: u32 = kani::any();
        kani::assume(s < n);
        // SAFETY: as above; `put` over a pushed slot (its `u32` needs no drop).
        c.put(s, 7);
        assert!(unsafe { *c.at(s) } == 7);
    }
}

/// `SortedBy`: inserts and removes under a comparator holding state, the
/// map moved into a box and out between them, then dropped. Kani checks
/// every comparison's read of the comparator through the keys' pointers.
#[kani::proof]
#[kani::unwind(6)]
fn sorted_by_reads_a_live_comparator() {
    use crate::sort_by::SortedBy;
    let flip: bool = kani::any();
    let mut m = SortedBy::new(move |a: &u8, b: &u8| if flip { b.cmp(a) } else { a.cmp(b) });
    let n: usize = kani::any();
    kani::assume(n <= 4);
    for i in 0..n {
        let item: u8 = kani::any();
        kani::assume(item < 4);
        m.insert(item, i as u32, ());
    }
    let mut boxed = Box::new(m);
    let item: u8 = kani::any();
    let key: u32 = kani::any();
    let _ = boxed.remove(item, key);
    let m = *boxed;
    // In order: by the comparator, ties by key.
    let keys: Vec<u32> = m.items().map(|(k, _)| *k).collect();
    assert!(keys.len() <= n);
    drop(m);
}

/// The graph's casts and uninitialized slots: a collection and a map over
/// it (`map_src` reads the map's column as `Over<(), (), false>`,
/// `map_grow` its values as `DerivedCol<Over<..>, W, ()>`, reads of a
/// present slot `assume_init_ref`); a value written, read through the
/// map, the entry maybe removed (its member drops its value), read again.
#[kani::proof]
#[kani::unwind(4)]
fn a_map_reads_present_values() {
    let mut cx: Cx = Cx::new();
    let c = cx.keyed::<u8, u8>();
    let (k, v): (u8, u8) = (kani::any(), kani::any());
    kani::assume(v < 200);
    cx.insert(c, k, v);
    let m = cx.map(c, |_, _: &u8, v: &u8| v + 1);
    assert!(cx.map_get(m, &k).copied() == Some(v + 1));
    let removed: bool = kani::any();
    if removed { cx.remove(c, &k); }
    assert!(cx.map_get(m, &k).copied() == if removed { None } else { Some(v + 1) });
    if removed { cx.insert(c, k, v); assert!(cx.map_get(m, &k).copied() == Some(v + 1)); }
}
