//! The clone of the value an effect is given panics: the effect was told
//! nothing, and is told at the next flush.
use craft_planes::root;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

thread_local!(static FAIL: Cell<bool> = const { Cell::new(false) });
#[derive(PartialEq)]
struct V(u32);
impl Clone for V { fn clone(&self) -> V { assert!(!FAIL.get(), "no clone"); V(self.0) } }

#[test]
fn told_at_the_next_flush() {
    root(|cx| {
        let x = cx.input(1);
        let told = Rc::new(RefCell::new(Vec::new()));
        let (to, other) = (told.clone(), told.clone());
        cx.effect(move |cx| V(cx[x]), move |_, v| to.borrow_mut().push(v.0));
        cx.effect(move |cx| cx[x] * 10, move |_, v| other.borrow_mut().push(v));
        cx.flush();
        cx[x] = 2;
        FAIL.set(true);
        assert!(catch_unwind(AssertUnwindSafe(|| cx.flush())).is_err());
        assert_eq!(*told.borrow(), [1, 10, 20]);
        FAIL.set(false);
        cx.flush();
        cx.flush();
        assert_eq!(*told.borrow(), [1, 10, 20, 2]);
    });
}
