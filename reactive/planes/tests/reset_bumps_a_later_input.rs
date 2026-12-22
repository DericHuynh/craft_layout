//! `resource` records its reload counter by input id and never forgets it:
//! an ordinary `u64` input that takes the slot after the resource's scope
//! ended is taken for the counter. `reset` over a cell that reads it adds
//! one to the program's value, then panics on the resource's old cell.
use craft_planes::root;

#[test]
fn reset_leaves_a_later_input_alone() {
    root(|cx| {
        let (s, _) = cx.scope(|cx| cx.resource(|_| 1u32, |_| async { 1u32 }));
        cx.dispose(s);
        let n = cx.input(10u64);
        let shown = cx.catch(move |cx| if cx[n] > 5 { Err(()) } else { Ok(1) }, |_, _| 0);
        assert_eq!(cx[shown], 0);
        let went = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.reset(shown))).is_ok();
        assert_eq!((cx[n], went), (10, true));
    });
}
