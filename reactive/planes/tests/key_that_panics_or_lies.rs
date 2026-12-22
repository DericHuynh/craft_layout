//! Safe keys the index trusts too far: a `Clone` that panics while a slot is
//! made or reused (columns of different lengths, a key dropped twice), and
//! an `Ord` that contradicts itself (`get_unchecked` past a block's end).
//! The standard maps promise wrong answers at worst for these, never
//! undefined behaviour.
use craft_planes::Cx;
use std::cell::Cell;
use std::cmp::Ordering;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Which clone panics, up to; keys made after. (Fewer under Miri.)
const PLACES: u32 = if cfg!(miri) { 4 } else { 6 };
const KEYS: u64 = if cfg!(miri) { 60 } else { 300 };

thread_local! {
    /// Clones left before one panics.
    static CLONES: Cell<u32> = const { Cell::new(u32::MAX) };
    static LIVE: Cell<i64> = const { Cell::new(0) };
    /// 0: orders hold.
    static RANDOM: Cell<u64> = const { Cell::new(0) };
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Key(u64);
impl Key { fn new(k: u64) -> Key { LIVE.set(LIVE.get() + 1); Key(k) } }
impl Drop for Key { fn drop(&mut self) { LIVE.set(LIVE.get() - 1); } }
impl Clone for Key {
    fn clone(&self) -> Key {
        match CLONES.get() { u32::MAX => {} 0 => { CLONES.set(u32::MAX); panic!("clone") } n => CLONES.set(n - 1) }
        Key::new(self.0)
    }
}
fn panicking(clones: u32, f: impl FnOnce()) { CLONES.set(clones); let _ = catch_unwind(AssertUnwindSafe(f)); CLONES.set(u32::MAX); }

/// A family member made, its key's clone panicking at each place.
#[test]
fn a_member_made() {
    for (clones, keys) in (0..PLACES).flat_map(|n| [(n, 0), (n, 3), (n, 128)]) {
        let mut cx: Cx = Cx::new();
        let f = cx.family(|_, k: &Key| k.0 * 2);
        for k in 0..keys { cx.at(f, &Key::new(k * 2)); }
        panicking(clones, || { cx.at(f, &Key::new(51)); });
        for k in 0..KEYS.max(keys * 2) { assert_eq!(*cx.at(f, &Key::new(k)), k * 2, "{clones} {keys}"); }
        drop(cx);
        assert_eq!(LIVE.get(), 0, "keys dropped once each: {clones} {keys}");
    }
}

/// The same in the slot of a forgotten member.
#[test]
fn a_member_reused() {
    for clones in 0..PLACES {
        let mut cx: Cx = Cx::new();
        let f = cx.family(|_, k: &Key| k.0 * 2);
        for k in 0..3 { cx.at(f, &Key::new(k)); }
        assert!(cx.forget(f, &Key::new(1)));
        panicking(clones, || { cx.at(f, &Key::new(51)); });
        for k in 0..60 { assert_eq!(*cx.at(f, &Key::new(k)), k * 2, "{clones}"); }
        drop(cx);
        assert_eq!(LIVE.get(), 0, "keys dropped once each: {clones}");
    }
}

/// A collection's entry, new and in the slot of a removed one.
#[test]
fn an_entry_made() {
    for (clones, keys, gone) in (0..PLACES).flat_map(|n| [(n, 0, false), (n, 3, false), (n, 3, true), (n, 128, false), (n, 128, true)]) {
        let mut cx: Cx = Cx::new();
        let c = cx.keyed::<Key, u64>();
        for k in 0..keys { cx.insert(c, Key::new(k * 2), k * 2); }
        if gone { cx.remove(c, &Key::new(2)); }
        panicking(clones, || cx.insert(c, Key::new(51), 51));
        let all = KEYS.max(keys * 2);
        for k in 0..all { cx.insert(c, Key::new(k), k); }
        for k in 0..all { assert_eq!(cx.get(c, &Key::new(k)), Some(&k), "{clones} {keys} {gone}"); }
        assert_eq!(cx.len(c) as u64, all);
        drop(cx);
        assert_eq!(LIVE.get(), 0, "keys dropped once each: {clones} {keys} {gone}");
    }
}

thread_local! { static DROPS: Cell<bool> = const { Cell::new(false) }; }
/// A value whose destructor panics once when told to.
struct Fused(#[allow(dead_code)] Key);
impl PartialEq for Fused { fn eq(&self, _: &Self) -> bool { false } }
impl Drop for Fused { fn drop(&mut self) { if DROPS.replace(false) { panic!("drop") } } }

/// The old value's drop panics as an entry is replaced, or a member
/// forgotten: it is not dropped again later.
#[test]
fn a_value_whose_drop_panics() {
    let mut cx: Cx = Cx::new();
    let c = cx.keyed::<u64, Fused>();
    let f = cx.family(|_, k: &u64| Fused(Key::new(*k)));
    cx.insert(c, 1, Fused(Key::new(1)));
    cx.at(f, &1);
    DROPS.set(true);
    assert!(catch_unwind(AssertUnwindSafe(|| cx.insert(c, 1, Fused(Key::new(2))))).is_err());
    DROPS.set(true);
    assert!(catch_unwind(AssertUnwindSafe(|| cx.forget(f, &1))).is_err());
    assert_eq!(cx.at(f, &1).0.0, 1);
    drop(cx);
    assert_eq!(LIVE.get(), 0, "values dropped once each");
}

/// An order that changes its mind: every so often, at random, a comparison
/// answers the other way.
#[derive(PartialEq, Eq, Clone, Debug)]
struct Fickle(u64);
impl PartialOrd for Fickle { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for Fickle {
    fn cmp(&self, o: &Self) -> Ordering {
        let real = self.0.cmp(&o.0);
        let r = RANDOM.get();
        if r == 0 { return real; }
        let r = (r ^ r << 13) ^ (r ^ r << 13) >> 7;
        RANDOM.set(r ^ r << 17);
        if r % 3 == 0 { real.reverse() } else { real }
    }
}

#[test]
fn an_order_that_contradicts_itself_reads_nothing_out_of_bounds() {
    let mut cx: Cx = Cx::new();
    let c = cx.keyed::<Fickle, u64>();
    for k in 0..4 { cx.insert(c, Fickle(k * 2), k); }
    RANDOM.set(0x9e3779b97f4a7c15);
    for n in 0..400 { let _ = cx.get(c, &Fickle(n % 9)); }
    RANDOM.set(0);
}
