//! An edited `writable` is not a rule that lies.
#![cfg(feature = "oracle")]
use craft_planes::root;

#[test]
fn the_audit_passes_over_a_written_value() {
    root(|cx| {
        let name = cx.input(1u64);
        let draft = cx.writable(move |cx| cx[name]);
        assert_eq!(cx[draft], 1);
        cx.set(draft, 7);
        assert_eq!(cx[draft], 7);
        assert_eq!(cx.__audit(), []);
        assert!(cx.__oracle().is_empty());
        // Reset by its source: its rule's value again, and checked again.
        cx[name] = 3;
        assert_eq!(cx[draft], 3);
        assert_eq!(cx.__audit(), []);
    });
}
