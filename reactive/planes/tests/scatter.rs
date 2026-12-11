//! `Pool::each_sorted` / `each_distinct`: writing a level of a slot column
//! in place on several threads, against the gather-then-write it replaces.

use craft_planes::Pool;

/// Some work a slot's value takes (a style step's worth): `rounds` of a
/// xorshift.
fn work(s: u32, rounds: u32) -> u64 {
    let mut x = s as u64 | 1;
    for _ in 0..rounds { x ^= x << 13; x ^= x >> 7; x ^= x << 17; }
    x
}

/// A level: every `stride`th slot of `n`.
fn level(n: u32, stride: u32) -> Vec<u32> { (0..n).step_by(stride as usize).collect() }

/// The same slots in another order (distinct, not sorted).
fn shuffled(mut v: Vec<u32>) -> Vec<u32> {
    let mut x = 0x2545_f491_4f6c_dd1du64;
    for i in (1..v.len()).rev() {
        x ^= x << 13; x ^= x >> 7; x ^= x << 17;
        v.swap(i, (x % (i as u64 + 1)) as usize);
    }
    v
}

fn expected(n: u32, slots: &[u32], rounds: u32) -> Vec<u64> {
    let mut out = vec![0u64; n as usize];
    for &s in slots { out[s as usize] = work(s, rounds); }
    out
}

#[test]
fn sorted_and_distinct_write_each_slot_once() {
    for threads in [1, 2, 4] {
        let pool = Pool::of(threads);
        for (n, stride) in [(0, 1), (1, 1), (1000, 1), (1000, 3), (4097, 7), (100_000, 2)] {
            let slots = level(n, stride);
            let want = expected(n, &slots, 4);
            let mut out = vec![0u64; n as usize];
            pool.each_sorted(&slots, &mut out, 16, |s, o| *o = work(s, 4));
            assert_eq!(out, want, "sorted n={n} stride={stride} threads={threads}");
            let mixed = shuffled(slots.clone());
            let mut out = vec![0u64; n as usize];
            assert!(pool.each_distinct_checked(&mixed, &mut out, 16, |s, o| *o = work(s, 4)));
            assert_eq!(out, want, "distinct n={n} stride={stride} threads={threads}");
            let mapped = pool.map(&slots, 16, |&s| work(s, 4));
            assert_eq!(mapped, slots.iter().map(|&s| work(s, 4)).collect::<Vec<_>>());
        }
    }
}

#[test]
fn checked_refuses_a_repeat_or_a_slot_past_the_column() {
    let pool = Pool::of(4);
    let mut out = vec![0u64; 100];
    let mut slots: Vec<u32> = (0..100).collect();
    slots[50] = 7;
    assert!(!pool.each_distinct_checked(&slots, &mut out, 4, |_, o| *o = 1));
    assert!(!pool.each_distinct_checked(&[1, 100], &mut out, 1, |_, o| *o = 1));
    assert!(out.iter().all(|&v| v == 0), "nothing written when refused");
}

#[test]
#[should_panic]
fn sorted_panics_on_slots_out_of_order() {
    let pool = Pool::of(4);
    let mut out = vec![0u64; 10_000];
    let mut slots: Vec<u32> = (0..10_000).collect();
    slots.swap(10, 9000);
    pool.each_sorted(&slots, &mut out, 16, |_, o| *o = 1);
}

#[test]
#[should_panic]
fn sorted_panics_past_the_column() {
    let pool = Pool::of(1);
    let mut out = vec![0u64; 10];
    pool.each_sorted(&[3, 10], &mut out, 1, |_, o| *o = 1);
}

/// Wall times, ms (best of `SC_REPS`): `SC_N` slots, every `SC_STRIDE`th in
/// the level, `SC_ROUNDS` of work each. `cargo test --release --features std
/// --test scatter -- --ignored --nocapture`.
#[test]
#[ignore]
fn scatter_times() {
    let var = |k: &str, d: u32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (n, stride, reps) = (var("SC_N", 1_000_000), var("SC_STRIDE", 1), var("SC_REPS", 15));
    let slots = level(n, stride);
    let mixed = shuffled(slots.clone());
    for rounds in [1, 8, 64] {
        for threads in [1, 4] {
            let pool = Pool::of(threads);
            let mut out = vec![0u64; n as usize];
            let best = |f: &mut dyn FnMut(&mut Vec<u64>)| -> f64 {
                let mut out = vec![0u64; n as usize];
                (0..reps).map(|_| { let t = std::time::Instant::now(); f(&mut out); std::hint::black_box(&out); t.elapsed().as_secs_f64() * 1e3 }).fold(f64::MAX, f64::min)
            };
            let gather = best(&mut |out| {
                let vals = pool.map(&slots, 64, |&s| work(s, rounds));
                for (&s, v) in slots.iter().zip(vals) { out[s as usize] = v; }
            });
            let sorted = best(&mut |out| pool.each_sorted(&slots, out, 64, |s, o| *o = work(s, rounds)));
            let distinct = best(&mut |out| unsafe { pool.each_distinct(&slots, out, 64, |s, o| *o = work(s, rounds)) });
            let mixed_t = best(&mut |out| unsafe { pool.each_distinct(&mixed, out, 64, |s, o| *o = work(s, rounds)) });
            let checked = best(&mut |out| { pool.each_distinct_checked(&mixed, out, 64, |s, o| *o = work(s, rounds)); });
            pool.each_sorted(&slots, &mut out, 64, |s, o| *o = work(s, rounds));
            println!("n={n} stride={stride} rounds={rounds:>2} threads={threads}: gather+write {gather:7.3}  each_sorted {sorted:7.3}  each_distinct {distinct:7.3}  shuffled {mixed_t:7.3}  shuffled+checked {checked:7.3}");
        }
    }
}
