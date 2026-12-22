//! A handle to a map whose scope ended, over a collection that lives (or
//! one at its place since): the map is not told of the collection's
//! entries any more, but its members still run. One runs over a collection
//! that ended after it: an out-of-bounds read of the marks. One runs while
//! its entry is away, dropping its value, and is read as if it had it once
//! the entry is back: a use after free. Both from safe code.
use craft_planes::{Cx, Local};

// (A default context refuses the handle of an ended map.)
craft_planes::brand!(Later);
craft_planes::brand!(Back);

/// Says so once dropped.
#[derive(PartialEq, Clone)]
struct Value(u64);
impl Drop for Value { fn drop(&mut self) { unsafe { std::ptr::write_volatile(&mut self.0, 0xDEAD) } } }

#[test]
fn a_map_of_an_ended_scope_over_a_later_collection() {
    let cx = &mut Cx::<Local, Later>::new();
    {
        let x = cx.input(1u32);
        let (s, map) = cx.scope(|cx| { let c = cx.keyed::<u32, u32>(); cx.map(c, move |cx, _, v| v + cx[x]) });
        let shown = cx.derive(move |cx| cx.map_get(map, &5).copied());
        cx.dispose(s);
        assert_eq!(cx[shown], None);
        // At the place of the first scope's collection.
        let (s, c) = cx.scope(|cx| cx.keyed::<u32, u32>());
        for i in 0..100 { cx.insert(c, i, i); }
        let again = cx.derive(move |cx| cx.map_get(map, &90).copied());
        let _ = cx[again];
        cx.dispose(s);
        cx[x] = 2;
        assert_eq!(cx[again], None);
    }
}

#[test]
fn a_map_of_an_ended_scope_over_an_entry_that_came_back() {
    let cx = &mut Cx::<Local, Back>::new();
    {
        let x = cx.input(1u64);
        let c = cx.keyed::<u64, u64>();
        cx.insert(c, 1, 10);
        let (s, map) = cx.scope(|cx| cx.map(c, move |cx, _, v| Value(v + cx[x])));
        cx.dispose(s);
        let shown = cx.derive(move |cx| cx.map_get(map, &1).map(|v| v.0));
        assert_eq!(cx[shown], Some(11));
        cx.remove(c, &1);
        cx[x] = 2;
        assert_eq!(cx[shown], None);
        cx.insert(c, 1, 20);
        // The map ended: an old value will do, a dropped one will not.
        assert_ne!(cx[shown], Some(0xDEAD));
    }
}
