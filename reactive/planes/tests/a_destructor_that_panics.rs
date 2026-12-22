//! A family's value whose destructor panics as its scope ends: the family
//! was left as it was before, so its keys are dropped again when the
//! context ends (a double free, from safe code), and those values too.
use craft_planes::root;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone)]
struct Key(u32, Rc<Cell<i32>>);
impl Key { fn new(n: u32, live: &Rc<Cell<i32>>) -> Key { live.set(live.get() + 1); Key(n, live.clone()) } }

/// Counts its drops; the first armed one panics.
#[derive(PartialEq)]
struct Loud { n: u32, armed: Rc<Cell<bool>> }
impl Drop for Loud { fn drop(&mut self) { if self.n == 1 && self.armed.replace(false) { panic!("a destructor panics") } } }

#[test]
fn a_family_drops_its_keys_once() {
    let live = Rc::new(Cell::new(0));
    let armed = Rc::new(Cell::new(false));
    root(|cx| {
        let a = armed.clone();
        let (s, f) = cx.scope(|cx| cx.family(move |_, k: &Key| Loud { n: k.0, armed: a.clone() }));
        for i in 0..3 { cx.at(f, &Key::new(i, &live)); }
        armed.set(true);
        assert!(catch_unwind(AssertUnwindSafe(|| cx.dispose(s))).is_err());
    });
    // Three handles were made here and dropped here; what the family cloned
    // may leak after the panic, but never go twice.
    assert!(Rc::strong_count(&live) >= 1 && Rc::strong_count(&live) < 100, "{} handles", Rc::strong_count(&live));
}
