//! `cx.filter_narrowing`: a filter by a query that usually narrows (a
//! search box while it is typed) re-tests only the entries still kept.
//! COLLECTIONS.md §8 Phase 7.

use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Step }
impl Names<kind::Id> for Ids {}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n }
}

fn word(rng: &mut Rng, letters: &[u8], max: u64) -> String {
    (0..1 + rng.below(max)).map(|_| letters[rng.below(letters.len() as u64) as usize] as char).collect()
}

/// Random typing, deleting, replacing the query and editing entries: the
/// narrowing filter's keys always equal a full filter's, in order.
#[test]
fn a_narrowing_filter_equals_a_full_refilter() {
    let checks = Rc::new(Cell::new(0usize));
    let seen = checks.clone();
    let mut app = Harness::rx(300.0, 200.0, move |cx| {
        let items = cx.keyed::<u32, String>();
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        for k in 0..300u32 { cx.insert(items, k, word(&mut rng, b"abc", 6)); }
        let query = cx.input(String::new());
        let narrowed = cx.filter_narrowing(items, move |cx| cx[query].clone(), |old, new| new.contains(old.as_str()), |q, v| v.contains(q.as_str()));
        let full = cx.filter(items, move |cx, v| v.contains(cx[query].as_str()));
        let seen = seen.clone();
        cx.effect(move |cx| (narrowed.keys(cx), full.keys(cx)), move |cx, (got, want)| {
            assert_eq!(got, want, "query {:?}", cx[query]);
            seen.set(seen.get() + 1);
        });
        let step = cx.input(0u64);
        column().child(Button::new(Text::untranslated("Step")).id(Ids::Step).on_click(move |cx| {
            cx[step] += 1;
            let mut rng = Rng(cx[step].wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            match rng.below(6) {
                0 | 1 => { let c = b"abc"[rng.below(3) as usize] as char; cx[query].push(c); }
                2 => { cx[query].pop(); }
                3 => { cx[query] = word(&mut rng, b"abc", 3); }
                4 => { cx[query].insert(0, b"abc"[rng.below(3) as usize] as char); }
                _ => { let k = rng.below(300) as u32; let w = word(&mut rng, b"abc", 6); cx.insert(items, k, w); }
            }
        })).into()
    });
    for _ in 0..400 { app.click(Ids::Step); }
    assert!(checks.get() > 100, "the check ran on the changes: {}", checks.get());
}

/// Typing 5 characters over 100k entries: each keystroke re-tests only
/// the entries the query kept before it, not all 100k; deleting one
/// tests every entry once more.
#[test]
fn typing_re_tests_only_the_kept_entries() {
    let tests = Rc::new(Cell::new(0usize));
    let counted = tests.clone();
    let kept_before: Rc<RefCell<Vec<usize>>> = Rc::default();
    let record = kept_before.clone();
    let typed = "abcab";
    let mut app = Harness::rx(300.0, 200.0, move |cx| {
        let items = cx.keyed::<u32, String>();
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for k in 0..100_000u32 { cx.insert(items, k, word(&mut rng, b"abcd", 10)); }
        let query = cx.input(String::new());
        let counted = counted.clone();
        let shown = cx.filter_narrowing(items, move |cx| cx[query].clone(), |old, new| new.starts_with(old.as_str()), move |q, v| { counted.set(counted.get() + 1); v.contains(q.as_str()) });
        let record = record.clone();
        cx.effect(move |cx| shown.len(cx), move |_, n| record.borrow_mut().push(n));
        let step = cx.input(0usize);
        column().child(Button::new(Text::untranslated("Step")).id(Ids::Step).on_click(move |cx| {
            cx[step] += 1;
            if cx[step] <= typed.len() { let c = typed.as_bytes()[cx[step] - 1] as char; cx[query].push(c); } else { cx[query].pop(); }
        })).into()
    });
    assert_eq!(tests.get(), 100_000, "the first pick tests each entry once");
    let mut narrow = 0;
    for i in 0..typed.len() {
        let before = tests.get();
        let kept = *kept_before.borrow().last().unwrap();
        app.click(Ids::Step);
        let tested = tests.get() - before;
        eprintln!("keystroke {}: {kept} kept before, {tested} tested", i + 1);
        // A change a quarter of the entries or more read runs the whole
        // projection again (craft_planes project.rs): cheaper than noting
        // each. Below that, only the kept entries are tested.
        if kept * 4 < 100_000 { assert_eq!(tested, kept, "keystroke {} re-tests the {kept} entries kept before it", i + 1); narrow += 1; }
        else { assert!(tested <= 100_000); }
    }
    assert!(narrow >= 3, "most keystrokes test only the kept entries ({narrow} of 5)");
    let shown: Vec<usize> = kept_before.borrow().clone();
    assert!(shown.windows(2).all(|w| w[1] <= w[0]) && *shown.last().unwrap() < 1_000, "each keystroke narrows: {shown:?}");
    let before = tests.get();
    app.click(Ids::Step);
    assert_eq!(tests.get() - before, 100_000, "a deletion widens: every entry is tested again");
}
