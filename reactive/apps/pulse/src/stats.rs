//! What a window of requests adds up to, kept by differences.

use craft_planes::reducers::{Reducer, Retract};

/// Buckets per doubling: a percentile is at most 9% above the true one.
const PER_OCTAVE: f64 = 8.0;
const BUCKETS: usize = 168;

/// One request in the window.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sample {
    pub failed: bool,
    pub ms: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stats {
    pub count: u32,
    pub failed: u32,
    buckets: [u32; BUCKETS],
}

impl Default for Stats {
    fn default() -> Self {
        Stats { count: 0, failed: 0, buckets: [0; BUCKETS] }
    }
}

impl Stats {
    pub fn failure_rate(&self) -> f64 {
        if self.count == 0 { 0.0 } else { self.failed as f64 / self.count as f64 }
    }

    /// The latency `q` of the requests are at or under, from 0 to 1.
    pub fn percentile(&self, q: f64) -> f64 {
        let rank = ((self.count as f64 * q).ceil() as u32).max(1);
        let mut below = 0;
        for (i, n) in self.buckets.iter().enumerate() {
            below += n;
            if below >= rank {
                return ceiling(i);
            }
        }
        0.0
    }
}

/// Bucket 0 is up to 1 ms; each next one is 2^(1/8) times as wide.
fn bucket(ms: f64) -> usize {
    ((ms.max(1.0).log2() * PER_OCTAVE).ceil() as usize).min(BUCKETS - 1)
}

fn ceiling(bucket: usize) -> f64 {
    (bucket as f64 / PER_OCTAVE).exp2()
}

/// Folds samples into [`Stats`]. All of it is counting, so a sample leaving
/// the window undoes exactly what it did.
pub struct Window;

impl Reducer for Window {
    type Item = Sample;
    type State = Stats;
    fn start(&self) -> Stats {
        Stats::default()
    }
    fn push(&self, s: &mut Stats, x: &Sample) {
        s.count += 1;
        s.failed += x.failed as u32;
        s.buckets[bucket(x.ms)] += 1;
    }
}

impl Retract for Window {
    fn remove(&self, s: &mut Stats, x: &Sample) {
        s.count -= 1;
        s.failed -= x.failed as u32;
        s.buckets[bucket(x.ms)] -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_planes::reducers::FoldWith;

    #[test]
    fn percentiles_are_close() {
        let of = |n: u32| (1..=n).map(|i| Sample { failed: i % 4 == 0, ms: i as f64 }).fold_with(Window);
        let s = of(1000);
        assert_eq!((s.count, s.failure_rate()), (1000, 0.25));
        for (q, want) in [(0.5, 500.0), (0.95, 950.0), (1.0, 1000.0)] {
            let got = s.percentile(q);
            assert!((want..want * 1.095).contains(&got), "{q}: {got}");
        }
        assert_eq!((of(1).percentile(0.95), Stats::default().percentile(0.95)), (1.0, 0.0));
        assert!(Sample { failed: false, ms: 1e12 }.ms > 0.0 && bucket(1e12) == BUCKETS - 1);
    }
}
