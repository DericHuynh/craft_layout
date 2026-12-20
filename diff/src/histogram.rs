//! Histogram diff: match on the rarest common lines first.
//!
//! In a region, count each line's occurrences on the before side. Then,
//! for each after line that also occurs before at most `MAX_CHAIN` times,
//! grow a common run around each of its before occurrences. The best run
//! is the one whose rarest line is rarest, then the longest; it is kept,
//! and the parts before and after it are diffed the same way. Where no
//! line is rare enough (or the regions nest too deep), Myers' diff takes
//! over.
//!
//! Matching rare lines first keeps a diff from lining up on noise: blank
//! lines and closing braces match only where nothing better does.

use alloc::vec::Vec;
use hashbrown::HashMap;

/// Lines more frequent than this on the before side are not anchored on.
const MAX_CHAIN: usize = 64;
/// Past this depth of nested regions, Myers' diff does the rest.
const MAX_DEPTH: u32 = 48;

/// Appends to `out` the matched pairs `(i, j)` (offset by `bo`, `ao`) of
/// `b` and `a`, in increasing order.
pub fn diff(b: &[u32], a: &[u32], bo: u32, ao: u32, out: &mut Vec<(u32, u32)>) {
    region(b, a, bo, ao, out, 0);
}

fn region(mut b: &[u32], mut a: &[u32], mut bo: u32, mut ao: u32, out: &mut Vec<(u32, u32)>, depth: u32) {
    while let (Some(x), Some(y)) = (b.first(), a.first()) {
        if x != y { break; }
        out.push((bo, ao));
        b = &b[1..]; a = &a[1..]; bo += 1; ao += 1;
    }
    let mut tail = 0;
    while tail < b.len() && tail < a.len() && b[b.len() - 1 - tail] == a[a.len() - 1 - tail] { tail += 1; }
    let (bm, am) = (&b[..b.len() - tail], &a[..a.len() - tail]);
    if !bm.is_empty() && !am.is_empty() {
        match best_run(bm, am).filter(|_| depth < MAX_DEPTH) {
            Some((bs, as_, len)) => {
                region(&bm[..bs], &am[..as_], bo, ao, out, depth + 1);
                for k in 0..len { out.push((bo + (bs + k) as u32, ao + (as_ + k) as u32)); }
                region(&bm[bs + len..], &am[as_ + len..], bo + (bs + len) as u32, ao + (as_ + len) as u32, out, depth + 1);
            }
            None => crate::myers::diff(bm, am, bo, ao, out),
        }
    }
    let (bt, at) = ((b.len() - tail) as u32, (a.len() - tail) as u32);
    for k in 0..tail as u32 { out.push((bo + bt + k, ao + at + k)); }
}

/// The best common run of `b` and `a`: its start in each and its length.
/// `None` when no after line occurs before, or none rarely enough.
fn best_run(b: &[u32], a: &[u32]) -> Option<(usize, usize, usize)> {
    let mut occurs: HashMap<u32, Vec<u32>> = HashMap::new();
    for (i, &x) in b.iter().enumerate() { occurs.entry(x).or_default().push(i as u32); }
    let count = |x: u32| occurs.get(&x).map_or(usize::MAX, Vec::len);
    // (rarest count in the run, length, start before, start after)
    let mut best: Option<(usize, usize, usize, usize)> = None;
    let mut j = 0;
    while j < a.len() {
        let mut next = j + 1;
        if let Some(at) = occurs.get(&a[j]) && at.len() <= MAX_CHAIN && best.is_none_or(|b| at.len() <= b.0) {
            for &i in at {
                let (mut bs, mut as_) = (i as usize, j);
                while bs > 0 && as_ > 0 && b[bs - 1] == a[as_ - 1] { bs -= 1; as_ -= 1; }
                let (mut be, mut ae) = (i as usize + 1, j + 1);
                while be < b.len() && ae < a.len() && b[be] == a[ae] { be += 1; ae += 1; }
                let rarest = b[bs..be].iter().map(|&x| count(x)).min().unwrap_or(usize::MAX);
                let len = be - bs;
                if best.is_none_or(|(c, l, _, _)| rarest < c || (rarest == c && len > l)) { best = Some((rarest, len, bs, as_)); }
                next = next.max(ae);
            }
        }
        j = next;
    }
    best.map(|(_, len, bs, as_)| (bs, as_, len))
}
