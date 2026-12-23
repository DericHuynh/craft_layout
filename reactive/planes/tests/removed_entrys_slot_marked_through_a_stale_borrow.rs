//! Fails under Miri (`cargo +nightly miri test --features std --test ..`):
//! `Cx::left_slot` (a new key taking a removed key's slot) holds a `&mut` to
//! the family across `slot_owed`, which reads the graph, and then writes
//! through it.
use craft_planes::root;

#[test]
fn a_new_key_in_a_removed_keys_slot() {
    root(|cx| {
        let rows = cx.keyed::<u32, String>();
        let kept = rows.incremental_iter().filter(|_, _, v| !v.is_empty()).count(cx);
        for k in 0..12 {
            cx.insert(rows, k, k.to_string());
            if k > 1 { cx.remove(rows, &(k - 2)); }
            assert_eq!(cx[kept], if k == 0 { 1 } else { 2 });
        }
    });
}
