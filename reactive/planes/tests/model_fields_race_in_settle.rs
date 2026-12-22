//! `Cx::field_ptr` borrows the whole column `&mut` to find a field's place:
//! two rules reading fields of one model (or of one collection's entries) on
//! `settle`'s threads hold it `&mut` at once, and against a lookup by key
//! there: a data race. Under
//!
//! ```sh
//! MIRIFLAGS="-Zmiri-tree-borrows -Zmiri-ignore-leaks" cargo +nightly miri test --features std --test model_fields_race_in_settle
//! ```
#![cfg(feature = "std")]
use craft_planes::{Derived, Model, root_shared};

#[derive(Model, Clone, PartialEq, Debug)]
struct Profile { name: String, quota: u32 }
fn profile(i: u32) -> Profile { Profile { name: format!("name {i}"), quota: i } }

#[test]
fn fields_of_an_input() {
    root_shared(|cx| {
        let m = cx.model(profile(3));
        let reads: Vec<Derived<u32, _>> = (0..32).map(|i| cx.derive(move |cx| cx[m.quota] + cx[m.name].len() as u32 + i)).collect();
        cx.__settle_with(2, 1);
        for (i, &r) in reads.iter().enumerate() { assert_eq!(cx[r], 9 + i as u32); }
    });
}

#[test]
fn fields_of_entries() {
    root_shared(|cx| {
        let c = cx.keyed::<u32, Profile>();
        for i in 0..4 { cx.insert(c, i, profile(i)); }
        let _made = cx.cells_of(c, &0);
        let reads: Vec<Derived<u32, _>> = (0..32).map(|i| cx.derive(move |cx| cx[cx.cells_of(c, &(i % 4)).quota] + cx.get(c, &(i % 3)).unwrap().quota)).collect();
        cx.__settle_with(2, 1);
        for (i, &r) in reads.iter().enumerate() { assert_eq!(cx[r], i as u32 % 4 + i as u32 % 3); }
    });
}
