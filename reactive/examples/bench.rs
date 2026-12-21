//! The §21 workloads: `cargo run --release --example bench`
//! (`BENCH=keyed` for the workloads whose names contain it).

use craft_reactive::Chain;
use craft_reactive::{root, Cx, Model};

/// An entry with fields, for the entry and `fields` workloads.
#[derive(Model, Clone, PartialEq)]
struct Row { label: String, score: u64 }
use std::hint::black_box;
use std::time::Instant;

/// `BENCH=<part of a name>` runs only the matching workloads' timed parts
/// (their setup still runs), for profiling one at a time.
#[inline(never)]
fn time(name: &str, ops: u64, f: impl FnOnce()) {
    if let Ok(only) = std::env::var("BENCH") && !name.contains(only.as_str()) { return; }
    let start = Instant::now();
    f();
    let ns = start.elapsed().as_nanos() as f64 / ops as f64;
    println!("{name:<44} {ns:>9.1} ns/op");
}

fn main() {
    // FAMILIES.md step 0: one cell many rules of the same code read.
    root(|cx| {
        let items = cx.keyed::<u32, u64>();
        for k in 0..10_000u32 { cx.insert(items, k, k as u64); }
        let factor = cx.input(1u64);
        let total = items.incremental().map(move |cx, _, &v| v * cx[factor]).sum(cx);
        black_box(cx[total]);
        time("shared cell read by 10,000 chain entries: write + sum (per entry)", 10_000 * 100, || for i in 0..100 { cx[factor] = 2 + i; black_box(cx[total]); });
    });
    root(|cx| {
        let factor = cx.input(1u64);
        let members = cx.family(move |cx, &k: &u32| cx[factor] * k as u64);
        // A rule reads every member, so none is collected.
        let all = cx.derive(move |cx| (0..10_000u32).map(|k| *cx.at(members, &k)).sum::<u64>());
        black_box(cx[all]);
        time("shared cell read by 10,000 family members: write + sum (per member)", 10_000 * 100, || for i in 0..100 { cx[factor] = 2 + i; black_box(cx[all]); });
    });
    root(|cx| {
        let theme = cx.input(0u64);
        let seen = std::rc::Rc::new(std::cell::Cell::new(0u64));
        for k in 0..10_000u64 { let seen = seen.clone(); cx.effect(move |cx| cx[theme] + k, move |_, v| seen.set(seen.get().wrapping_add(v))); }
        time("shared cell read by 10,000 effects: write + flush (per effect)", 10_000 * 100, || for i in 0..100 { cx.transaction(|cx| cx[theme] = 1 + i); });
        black_box(seen.get());
    });
    let (node, edge) = Cx::__sizes();
    println!("node {node} B, edge {edge} B, handle {} B\n", std::mem::size_of::<&craft_reactive::Input<u32>>());
    root(|cx| {
        let a = cx.input(0u64);
        let d = cx.derive(|cx| cx[a] + 1);
        time("scalar write + read through one derive", 1_000_000, || for i in 0..1_000_000 { cx[a] = i; black_box(cx[d]); });
        let v = cx.input(Vec::<u64>::new());
        let len = cx.derive(|cx| cx[v].len());
        time("in-place vector push + read", 1_000_000, || for i in 0..1_000_000 { cx[v].push(i); black_box(cx[len]); });
    });
    root(|cx| {
        let inputs: Vec<_> = (0..10_000u64).map(|i| cx.input(i)).collect();
        let derived: Vec<_> = inputs.iter().map(|&i| cx.derive(move |cx| cx[i] * 2)).collect();
        time("10,000 independent bindings: write all, read all", 10_000, || {
            for (k, &i) in inputs.iter().enumerate() { cx[i] = k as u64 + 1; }
            for &d in &derived { black_box(cx[d]); }
        });
    });
    root(|cx| {
        // Past the caches: 200,000 inputs and as many derived cells.
        let inputs: Vec<_> = (0..200_000u64).map(|i| cx.input(i)).collect();
        let derived: Vec<_> = inputs.iter().map(|&i| cx.derive(move |cx| cx[i] * 2)).collect();
        time("200,000 independent bindings: write all, read all", 200_000 * 5, || for round in 0..5 {
            for (k, &i) in inputs.iter().enumerate() { cx[i] = k as u64 + round; }
            for &d in &derived { black_box(cx[d]); }
        });
    });
    root(|cx| {
        let shared = cx.input(0u64);
        let derived: Vec<_> = (0..10_000u64).map(|k| cx.derive(move |cx| cx[shared] + k)).collect();
        time("10,000 shared bindings: one write, read all", 10_000, || {
            cx[shared] += 1;
            for &d in &derived { black_box(cx[d]); }
        });
    });
    root(|cx| {
        let inputs: Vec<_> = (0..10_000u64).map(|i| cx.input(i)).collect();
        let read = inputs.clone();
        let sum = cx.derive(move |cx| read.iter().map(|&i| cx[i]).sum::<u64>());
        time("one rule reading 10,000 inputs (per read)", 10_000 * 100, || for k in 0..100 { cx[inputs[k]] += 1; black_box(cx[sum]); });
    });
    root(|cx| {
        let head = cx.input(0u64);
        let mut last = cx.derive(|cx| cx[head] + 1);
        for _ in 0..999 { let prev = last; last = cx.derive(move |cx| cx[prev] + 1); }
        time("deep chain of 1,000: write + read end (per node)", 1000 * 100, || for i in 0..100 { cx[head] = i; black_box(cx[last]); });
    });
    let delivered = std::cell::Cell::new(0u64);
    root(|cx| {
        let n = cx.input(0u64);
        let doubled = cx.derive(|cx| cx[n] * 2);
        let tripled = cx.derive(|cx| cx[n] * 3);
        let sum = cx.derive(|cx| cx[doubled] + cx[tripled]);
        let delivered = &delivered;
        cx.effect(|cx| cx[sum], move |_, v| delivered.set(v));
        time("diamond through an effect, per transaction", 1_000_000, || for i in 0..1_000_000 { cx.transaction(|cx| cx[n] = i); });
        black_box(delivered.get());
    });
    root(|cx| {
        let flag = cx.input(true);
        let a = cx.input(1u64);
        let b = cx.input(2u64);
        let pick = cx.derive(|cx| if cx[flag] { cx[a] } else { cx[b] });
        time("dependency switching", 1_000_000, || for _ in 0..1_000_000 { cx[flag] = !cx[flag]; black_box(cx[pick]); });
    });
    root(|cx| {
        let rows = cx.keyed::<u32, u64>();
        time("keyed insertion", 100_000, || for k in 0..100_000 { cx.insert(rows, k, 0); });
        // Filtered out (`BENCH`), the rows are still needed below.
        if cx.get(rows, &0).is_none() { for k in 0..100_000 { cx.insert(rows, k, 0); } }
        let total = rows.incremental().sum(cx);
        let one = cx.derive(|cx| cx.get(rows, &500).copied());
        time("row mutation + fold + key reader", 1_000_000, || for i in 0..1_000_000u64 {
            *cx.get_mut(rows, &((i % 1000) as u32)).unwrap() += 1;
            black_box((cx[total], cx[one]));
        });
    });
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..10_000 { cx.insert(items, k, k % 100); }
        let size_of_7 = cx.project(|cx, out| out.reconcile([((), cx.iter(items).filter(|(_, g)| **g == 7).count())]));
        let size = cx.derive(|cx| cx.get(size_of_7, &()).copied().unwrap_or(0));
        time("regroup one of 10,000 entries + read a group (full re-run)", 100_000, || for i in 0..100_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() = (i / 10_000 + i) % 100;
            black_box(cx[size]);
        });
    });
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..10_000 { cx.insert(items, k, k % 100); }
        let in_7 = items.incremental().filter_map(|_, _, &g| (g == 7).then_some(())).collect(cx);
        let size = in_7.incremental().count(cx);
        time("regroup one of 10,000 entries + read a group (filter_map + fold)", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() = (i / 10_000 + i) % 100;
            black_box(cx[size]);
        });
        let doubled = items.incremental().filter_map(|_, _, &g| Some(g * 2)).collect(cx);
        let one = cx.derive(|cx| cx.get(doubled, &500).copied());
        time("filter_map: one entry changed + key reader", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() += 1;
            black_box(cx[one]);
        });
    });
    // One workload per collection method not timed above.
    root(|cx| {
        let rows = cx.keyed::<u32, u64>();
        for k in 0..10_000 { cx.insert(rows, k, 0); }
        let count = cx.derive(|cx| cx.len(rows));
        time("remove + insert one key + len reader (per pair)", 1_000_000, || for i in 0..1_000_000u32 {
            let k = i % 10_000;
            cx.remove(rows, &k);
            cx.insert(rows, k, i as u64);
            black_box(cx[count]);
        });
        let keys = cx.derive(|cx| cx.keys(rows).count());
        let _ = cx[keys];
        time("keys reader, one value changed (keys not re-run)", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(rows, &(i % 10_000)).unwrap() += 1;
            black_box(cx[keys]);
        });
        let sum = cx.derive(|cx| cx.iter(rows).map(|(_, v)| *v).sum::<u64>());
        time("iter over 10,000 re-run after one change", 10_000, || for i in 0..10_000u32 {
            *cx.get_mut(rows, &(i % 10_000)).unwrap() += 1;
            black_box(cx[sum]);
        });
        let absent = cx.derive(|cx| cx.get(rows, &u32::MAX).copied());
        let _ = cx[absent];
        time("absent-key reader, other keys inserted and removed", 1_000_000, || for i in 0..1_000_000u32 {
            let k = 10_000 + i % 1000;
            cx.insert(rows, k, 1);
            cx.remove(rows, &k);
            black_box(cx[absent]);
        });
        time("absent key arrives and leaves, its reader re-runs", 1_000_000, || for i in 0..1_000_000u64 {
            cx.insert(rows, u32::MAX, i);
            black_box(cx[absent]);
            cx.remove(rows, &u32::MAX);
            black_box(cx[absent]);
        });
        let (_, mut since) = cx.changed_since(rows, 0);
        time("changed_since after one change", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(rows, &(i % 10_000)).unwrap() += 1;
            let (changed, now) = cx.changed_since(rows, since);
            since = now;
            black_box(changed);
        });
    });
    root(|cx| {
        let rows = cx.keyed::<u32, Row>();
        for k in 0..10_000 { cx.insert(rows, k, Row { label: format!("row {k}"), score: 0 }); }
        let scores: Vec<_> = (0..1000u32).map(|k| { let e = cx.entry(rows, k); cx.derive(move |cx| cx[e.score]) }).collect();
        let labels: Vec<_> = (0..1000u32).map(|k| { let e = cx.entry(rows, k); cx.derive(move |cx| cx[e.label].len()) }).collect();
        for (&s, &l) in scores.iter().zip(&labels) { black_box((cx[s], cx[l])); }
        time("entry field write + its reader (label reader not re-run)", 1_000_000, || for i in 0..1_000_000u32 {
            let k = i % 1000;
            let e = cx.entry(rows, k);
            cx[e.score] += 1;
            black_box((cx[scores[k as usize]], cx[labels[k as usize]]));
        });
        time("fields: two fields of one entry at once", 1_000_000, || for i in 0..1_000_000u32 {
            let k = i % 1000;
            let e = cx.entry(rows, k);
            { let RowMut { mut score, label } = cx.fields(e); *score += label.len() as u64; }
            black_box(cx[scores[k as usize]]);
        });
    });
    root(|cx| {
        let chosen = cx.input(0u32);
        let selected = cx.which(move |cx| cx[chosen]);
        let rows: Vec<_> = (0..1000u32).map(|id| cx.derive(move |cx| selected.is(cx, &id))).collect();
        for &r in &rows { black_box(cx[r]); }
        time("which: move the selection among 1,000 rows", 1_000_000, || for i in 0..1_000_000u32 {
            let (old, new) = (i % 1000, (i + 1) % 1000);
            cx.transaction(|cx| cx[chosen] = new);
            black_box((cx[rows[old as usize]], cx[rows[new as usize]]));
        });
    });
    root(|cx| {
        let at = cx.input(0u32);
        let window = cx.project(move |cx, out| {
            // A window of 1,000 keys moving through 2,000.
            let n = cx[at];
            out.remove(&((n + 1000) % 2000));
            out.insert(n % 2000, n);
        });
        let newest = cx.derive(move |cx| cx.get(window, &(cx[at] % 2000)).copied());
        time("project: insert one key, remove one (draft insert/remove)", 100_000, || for i in 1..=100_000u32 {
            cx[at] = i;
            black_box(cx[newest]);
        });
        let round = cx.input(0u32);
        let refill = cx.project(move |cx, out| {
            let r = cx[round];
            out.clear();
            for k in 0..100u32 { out.insert(k, r); }
        });
        let first = cx.derive(move |cx| cx.get(refill, &0).copied());
        time("project: clear and refill 100 keys (per refill)", 100_000, || for i in 1..=100_000u32 {
            cx[round] = i;
            black_box(cx[first]);
        });
    });
    // FAMILIES.md step 4: a projection of 10,000 entries, one changed: a
    // rule that reads its source whole, and one given the delta.
    root(|cx| {
        let items = cx.keyed::<u32, u64>();
        for k in 0..10_000u32 { cx.insert(items, k, k as u64); }
        let whole = cx.project(move |cx, out| out.reconcile(cx.iter(items).filter(|(_, v)| **v % 2 == 0).map(|(k, v)| (*k, *v / 2))));
        let one = cx.derive(move |cx| cx.get(whole, &4).copied());
        black_box(cx[one]);
        time("project over 10,000, one change: whole (reconcile)", 2_000, || for i in 0..2_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() += 2;
            black_box(cx[one]);
        });
    });
    root(|cx| {
        let items = cx.keyed::<u32, u64>();
        for k in 0..10_000u32 { cx.insert(items, k, k as u64); }
        let delta = cx.project(move |cx, out| match out.changed(cx, items) {
            Some(keys) => for k in keys { match cx.get(items, &k) { Some(v) if v % 2 == 0 => out.insert(k, v / 2), _ => out.remove(&k) } },
            None => out.reconcile(cx.iter(items).filter(|(_, v)| **v % 2 == 0).map(|(k, v)| (*k, *v / 2))),
        });
        let one = cx.derive(move |cx| cx.get(delta, &4).copied());
        black_box(cx[one]);
        time("project over 10,000, one change: from the delta", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() += 2;
            black_box(cx[one]);
        });
    });
    // max_by over 10,000 entries: values below 1,000, and the case's own
    // maxima of 1,000 at the keys given.
    macro_rules! best {
        ($ties:expr, |$cx:ident, $items:ident, $top:ident| $body:expr) => {
            root(|$cx| {
                let $items = $cx.keyed::<u32, u32>();
                for k in 0..10_000u32 { $cx.insert($items, k, if $ties.contains(&k) { 1000 } else { k * 7 % 1000 }); }
                let $top = $items.incremental().max($cx);
                black_box($cx[$top]);
                $body;
            })
        };
    }
    best!([5000u32], |cx, items, top| time("max_by: one entry changed, winner kept", 1_000_000, || for i in 0..1_000_000u32 {
        *cx.get_mut(items, &(i % 5000)).unwrap() = i % 1000;
        black_box(cx[top]);
    }));
    best!([5000u32, 5001], |cx, items, top| time("max_by: winner removed, next tie adjacent", 1_000_000, || for _ in 0..1_000_000u32 {
        cx.remove(items, &5000);
        black_box(cx[top]);
        cx.insert(items, 5000, 1000);
        black_box(cx[top]);
    }));
    best!([5000u32, 6000], |cx, items, top| time("max_by: winner removed, next tie 1,000 keys on", 100_000, || for _ in 0..100_000u32 {
        cx.remove(items, &5000);
        black_box(cx[top]);
        cx.insert(items, 5000, 1000);
        black_box(cx[top]);
    }));
    best!([5000u32], |cx, items, top| time("max_by: the only max removed (full rescan)", 10_000, || for _ in 0..10_000u32 {
        cx.remove(items, &5000);
        black_box(cx[top]);
        cx.insert(items, 5000, 1000);
        black_box(cx[top]);
    }));
    root(|cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..10_000u32 { cx.insert(items, k, k * 7 % 10_007); }
        let low = items.incremental().sort_by_key(|_, _, &v| v).first(cx);
        let page = items.incremental().sort_by_key(|_, _, &v| v).take(20).collect(cx);
        let one = cx.derive(move |cx| cx[page].iter().any(|&(k, _)| k == 0));
        black_box((cx[low], cx[one]));
        time("sort_by: one entry changed + first (O(log n))", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() = (i * 13) % 10_007;
            black_box(cx[low]);
        });
        time("sort_by: one entry changed + top 20 window reader", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() = (i * 17) % 10_007;
            black_box(cx[one]);
        });
    });
    root(|cx| {
        let items = cx.keyed::<u32, u64>();
        for k in 0..10_000u32 { cx.insert(items, k, k as u64); }
        let direct = items.incremental().map(|_, _, &v| v * 3).sum(cx);
        let staged = items.incremental().map(|_, _, &v| v * 3).collect(cx).incremental().sum(cx);
        black_box((cx[direct], cx[staged]));
        time("map + sum: one entry changed (into the sink)", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() += 1;
            black_box(cx[direct]);
        });
        time("map + collect, then sum: one entry changed", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() += 1;
            black_box(cx[staged]);
        });
    });
    root(|cx| {
        let items = cx.keyed::<u32, u64>();
        for k in 0..10_000u32 { cx.insert(items, k, k as u64); }
        let bag = items.incremental().filter(|_, _, &v| v % 2 == 0).unordered().collect(cx);
        let keyed = items.incremental().filter(|_, _, &v| v % 2 == 0).collect(cx);
        let size = cx.derive(move |cx| cx[bag].len());
        let keyed_size = cx.derive(move |cx| cx.len(keyed));
        black_box((cx[size], cx[keyed_size]));
        time("unordered collect: one entry in or out (bag, swap-back)", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() += 1;
            black_box(cx[size]);
        });
        time("key-order collect: one entry in or out (by key)", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() += 1;
            black_box(cx[keyed_size]);
        });
    });
    root(|cx| {
        // A project feeding a chain: per step one key changes of 10,000.
        let at = cx.input(0u32);
        let window = cx.project(move |cx, out| { let i = cx[at]; out.insert(i % 10_000, i as u64); });
        let total = window.incremental().map(|_, _, &v| v * 2).sum(cx);
        for i in 0..10_000u32 { cx[at] = i; black_box(cx[total]); }
        time("project > map > sum: one key changed of 10,000", 100_000, || for i in 0..100_000u32 {
            cx[at] = 10_000 + i;
            black_box(cx[total]);
        });
    });
    root(|cx| {
        // Zero cost: three adapters against the same work fused by hand.
        let items = cx.keyed::<u32, u64>();
        for k in 0..10_000u32 { cx.insert(items, k, k as u64); }
        let chained = items.incremental().map(|_, _, &v| v + 1).filter(|_, _, &v| v % 3 != 0).map(|_, _, &v| v * 2).sum(cx);
        let fused = items.incremental().filter_map(|_, _, &v| { let v = v + 1; (v % 3 != 0).then_some(v * 2) }).sum(cx);
        black_box((cx[chained], cx[fused]));
        time("zero cost: map, filter, map into sum", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() += 1;
            black_box(cx[chained]);
        });
        time("zero cost: one fused filter_map into sum", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 10_000)).unwrap() += 1;
            black_box(cx[fused]);
        });
    });
    root(|cx| {
        // The std-style consumers, one entry changed of 10,000.
        let items = cx.keyed::<u32, u64>();
        for k in 0..10_000u32 { cx.insert(items, k, (k as u64 * 7) % 1000); }
        let any = items.incremental().any(cx, |_, _, &v| v > 990);
        let pos = items.incremental().position(cx, |_, _, &v| v > 995);
        let folded = items.incremental().fold(cx, 0, |a, b| a.wrapping_add(*b));
        let product = items.incremental().map(|_, _, &v| (v % 2) + 1).product(cx);
        let by_key = items.incremental().max_by_key(cx, |&v| v % 97);
        let by_cmp = items.incremental().map(|_, _, &v| v as f64 * 0.5).sort_by(|a, b| a.total_cmp(b)).first(cx);
        let back = items.incremental().rev().take(5).collect(cx);
        black_box((cx[any], cx[pos], cx[folded], cx[product], cx[by_key], cx[by_cmp], cx[back].len()));
        macro_rules! each { ($name:expr, $read:expr) => {
            time($name, 1_000_000, || for i in 0..1_000_000u32 {
                *cx.get_mut(items, &(i % 10_000)).unwrap() = ((i as u64) * 13) % 1000;
                black_box($read);
            });
        } }
        each!("any: one entry changed", cx[any]);
        each!("position(p): one entry changed (two orders)", cx[pos]);
        each!("fold: one entry changed (segment tree)", cx[folded]);
        each!("product: one entry changed (segment tree)", cx[product]);
        each!("max_by_key: one entry changed", cx[by_key]);
        each!("sort_by(compare) + first: one entry changed", cx[by_cmp]);
        each!("rev + take 5: one entry changed", cx[back].len());
    });
    root(|cx| {
        // Batches: every entry of 100,000 changed in one transaction, then
        // each consumer read (the bulk path: one sweep, not a change each).
        let items = cx.keyed::<u32, u64>();
        for k in 0..100_000u32 { cx.insert(items, k, k as u64); }
        let sum = items.incremental().sum(cx);
        let max = items.incremental().max(cx);
        let count = items.incremental().filter(|_, _, &v| v % 3 == 0).count(cx);
        let any = items.incremental().any(cx, |_, _, &v| v == 7);
        let first = items.incremental().sort_by_key(|_, _, &v| v).first(cx);
        black_box((cx[sum], cx[max], cx[count], cx[any], cx[first]));
        let mut round = 0u64;
        macro_rules! batch { ($name:expr, $read:expr) => {
            time($name, 100_000 * 10, || for _ in 0..10 {
                round += 1;
                cx.transaction(|cx| for k in 0..100_000u32 { *cx.get_mut(items, &k).unwrap() = (k as u64 * 31 + round) % 1_000_003; });
                black_box($read);
            });
        } }
        batch!("batch of all 100,000 + sum (per entry)", cx[sum]);
        batch!("batch of all 100,000 + max (per entry)", cx[max]);
        batch!("batch of all 100,000 + filter count (per entry)", cx[count]);
        batch!("batch of all 100,000 + any (per entry)", cx[any]);
        batch!("batch of all 100,000 + sort_by_key first (per entry)", cx[first]);
    });
    root(|cx| {
        // The order at size: 200,000 entries, one change, then first.
        let items = cx.keyed::<u32, u32>();
        for k in 0..200_000u32 { cx.insert(items, k, k.wrapping_mul(2_654_435_761) % 1_000_003); }
        let low = items.incremental().sort_by_key(|_, _, &v| v).first(cx);
        let at = items.incremental().sort_by_key(|_, _, &v| v).position_of(cx, 777);
        black_box((cx[low], cx[at]));
        time("sort_by_key over 200,000: one entry changed + first", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 200_000)).unwrap() = i.wrapping_mul(40_503) % 1_000_003;
            black_box(cx[low]);
        });
        time("position_of over 200,000: one entry changed", 1_000_000, || for i in 0..1_000_000u32 {
            *cx.get_mut(items, &(i % 200_000)).unwrap() = i.wrapping_mul(40_499) % 1_000_003;
            black_box(cx[at]);
        });
    });
        time("root setup and teardown (100 cells)", 10_000, || for _ in 0..10_000 {
        root(|cx| { let a = cx.input(0); for _ in 0..50 { let _ = cx.derive(move |cx| cx[a] + 1); } let _ = cx.input(1); });
    });
}
