//! What the Polonius borrow checker (nightly, `.cargo/config.toml`) accepts
//! that NLL rejects (E0499): returning a borrow on one path and writing on
//! the other.

use craft_reactive::{root, Cx, Keyed};

/// Get-or-insert over `&mut Cx`, written the obvious way.
fn entry<'c, 's>(cx: &'c mut Cx<'s, '_>, counts: &'s Keyed<'s, &'static str, u32>, word: &'static str) -> &'c mut u32 {
    if let Some(n) = cx.get_mut(counts, &word) { return n; }
    cx.insert(counts, word, 0);
    cx.get_mut(counts, &word).expect("just inserted")
}

#[test]
fn get_or_insert_returns_a_borrow_conditionally() {
    root(|cx| {
        let counts = cx.keyed::<&'static str, u32>();
        for word in "a b a c a".split(' ') { *entry(cx, counts, word) += 1; }
        let a = cx.derive(|cx| cx.get(counts, &"a").copied());
        assert_eq!(cx[a], Some(3));
        assert_eq!(cx.len(counts), 3);
    });
}
