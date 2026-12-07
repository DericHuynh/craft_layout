//! One workload of the prototype, for callgrind: `PROFILE=scalar|diamond|chain|insert`.
use std::hint::black_box;
fn main() {
    let which = std::env::var("PROFILE").unwrap_or_default();
    craft_planes::root(|cx| match which.as_str() {
        "scalar" => { let a = cx.input(0u64); let d = cx.derive(move |cx| cx[a] + 1); for i in 0..200_000 { cx[a] = i; black_box(cx[d]); } }
        "diamond" => {
            let n = cx.input(0u64);
            let doubled = cx.derive(move |cx| cx[n] * 2);
            let tripled = cx.derive(move |cx| cx[n] * 3);
            let sum = cx.derive(move |cx| cx[doubled] + cx[tripled]);
            cx.effect(move |cx| cx[sum], move |_, v| { black_box(v); });
            cx.flush();
            for i in 0..200_000 { cx.transaction(|cx| cx[n] = i); }
        }
        "chain" => {
            let head = cx.input(0u64);
            let mut last = cx.derive(move |cx| cx[head] + 1);
            for _ in 0..999 { let prev = last; last = cx.derive(move |cx| cx[prev] + 1); }
            for i in 0..200 { cx[head] = i; black_box(cx[last]); }
        }
        "new" => { let a = cx.input(0u64); let d = cx.derive(move |cx| cx[a] + 1); for i in 0..200_000 { cx[a] = i + 1; black_box(cx[d]); } }
        "same" => { let a = cx.input(7u64); let d = cx.derive(move |cx| cx[a] + 1); for _ in 0..200_000 { cx[a] = 7; black_box(cx[d]); } }
        "setnew" => { let a = cx.input(0u64); let d = cx.derive(move |cx| cx[a] + 1); for i in 0..200_000 { cx.set(a, i + 1); black_box(cx[d]); } }
        "insert" => { let rows = cx.keyed::<u32, u64>(); for k in 0..200_000 { cx.insert(rows, k, 0); } }
        _ => panic!("PROFILE"),
    });
}
