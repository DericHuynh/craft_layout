//! One workload of the prototype, for callgrind: `PROFILE=scalar|diamond|chain|insert`.
use std::hint::black_box;
fn main() {
    let which = std::env::var("PROFILE").unwrap_or_default();
    // `settle1`, `settle16`: 100,000 cheap cells, write + settle + read all.
    #[cfg(feature = "std")]
    if let Some(n) = which.strip_prefix("settle") {
        let threads: usize = n.parse().unwrap();
        let mut cx = craft_planes::Cx::<craft_planes::Shared>::new();
        let x = cx.input(1u64);
        let ds: Vec<_> = (0..100_000u64).map(|i| cx.derive(move |cx| cx[x] ^ i)).collect();
        cx.settle_on(threads);
        for r in 0..10 { cx[x] = r + 2; cx.settle_on(threads); for &d in &ds { black_box(cx[d]); } }
        return;
    }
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
        "shared" => { let a = cx.input(0u64); let ds: Vec<_> = (0..10_000u64).map(|i| cx.derive(move |cx| cx[a] ^ i)).collect(); for r in 0..20 { cx[a] = r; for &d in &ds { black_box(cx[d]); } } }
        "effects" => { let a = cx.input(0u64); for i in 0..10_000u64 { cx.effect(move |cx| cx[a] ^ i, |_, v| { black_box(v); }); } cx.flush(); for r in 0..20 { cx.transaction(|cx| cx[a] = r + 1); } }
        "members" => { let a = cx.input(1u64); let m = cx.family(move |cx, &k: &u32| cx[a] * k as u64); let all = cx.derive(move |cx| (0..10_000u32).map(|k| *cx.at(m, &k)).sum::<u64>()); for r in 0..20 { cx[a] = r + 2; black_box(cx[all]); } }
        // A value per entry: a map (step C) against a family reading its
        // entry (`get`, an edge per member). A cell change reruns all;
        // single-entry writes rerun one.
        "map" => { let c = cx.keyed::<u32, u64>(); for k in 0..10_000 { cx.insert(c, k, k as u64); } let a = cx.input(1u64); let m = cx.map(c, move |cx, _: &u32, v: &u64| v * cx[a]); let all = cx.derive(move |cx| cx.map_iter(m).map(|(_, v)| *v).sum::<u64>()); for r in 0..20 { cx[a] = r + 2; black_box(cx[all]); } }
        "mapfam" => { let c = cx.keyed::<u32, u64>(); for k in 0..10_000 { cx.insert(c, k, k as u64); } let a = cx.input(1u64); let m = cx.family(move |cx, k: &u32| cx.get(c, k).copied().unwrap_or(0) * cx[a]); let all = cx.derive(move |cx| (0..10_000u32).map(|k| *cx.at(m, &k)).sum::<u64>()); for r in 0..20 { cx[a] = r + 2; black_box(cx[all]); } }
        "mapwrite" => { let c = cx.keyed::<u32, u64>(); for k in 0..1000 { cx.insert(c, k, k as u64); } let m = cx.map(c, |_, _: &u32, v: &u64| v * 2); for k in 0..1000 { black_box(cx.map_get(m, &k)); } for i in 0..200_000u32 { let k = i % 1000; *cx.get_mut(c, &k).unwrap() = i as u64; black_box(cx.map_get(m, &k)); } }
        "mapwritefam" => { let c = cx.keyed::<u32, u64>(); for k in 0..1000 { cx.insert(c, k, k as u64); } let m = cx.family(move |cx, k: &u32| cx.get(c, k).copied().unwrap_or(0) * 2); for k in 0..1000 { black_box(cx.at(m, &k)); } for i in 0..200_000u32 { let k = i % 1000; *cx.get_mut(c, &k).unwrap() = i as u64; black_box(cx.at(m, &k)); } }
        // A fold over a map (step D) against a rule summing the map: one
        // weight of 100 changes, its 100 members rerun; the fold applies
        // their differences, the rule sums all 10,000 again.
        "mapfold" | "mapsum" => { let c = cx.keyed::<u32, u64>(); for k in 0..10_000 { cx.insert(c, k, k as u64); } let ws: Vec<_> = (0..100u64).map(|i| cx.input(i)).collect(); let w2 = ws.clone(); let m = cx.map(c, move |cx, k: &u32, v: &u64| v * cx[w2[*k as usize % 100]]); let s = if which == "mapfold" { m.iter().sum(cx) } else { cx.derive(move |cx| cx.map_iter(m).map(|(_, v)| *v).sum::<u64>()) }; black_box(cx[s]); for r in 0..200u64 { cx[ws[(r % 100) as usize]] = r + 1000; black_box(cx[s]); } }
        "sum" => { let c = cx.keyed::<u32, u64>(); for k in 0..1000 { cx.insert(c, k, k as u64); } let s = c.iter().sum(cx); black_box(cx[s]); for i in 0..200_000u32 { let k = i % 1000; *cx.get_mut(c, &k).unwrap() = i as u64; black_box(cx[s]); } }
        "msum" => { let c = cx.keyed::<u32, u64>(); for k in 0..10_000 { cx.insert(c, k, k as u64); } let a = cx.input(1u64); let s = c.iter().map(move |cx: &craft_planes::Cx, _: &u32, v: &u64| v * cx[a]).sum(cx); for r in 0..20 { cx[a] = r + 2; black_box(cx[s]); } for i in 0..100_000u32 { let k = i % 10_000; *cx.get_mut(c, &k).unwrap() = i as u64; black_box(cx[s]); } }
        _ => panic!("PROFILE"),
    });
}
