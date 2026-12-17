//! Myers' O(ND) diff in linear space: the shortest edit script between two
//! sequences, found by meeting in the middle ("An O(ND) Difference
//! Algorithm and Its Variations", 1986, section 4b).
//!
//! The histogram diff falls back to it where no element is rare enough to
//! anchor on; the intra-line diff uses it on atoms.

use alloc::vec;
use alloc::vec::Vec;

/// Appends to `out` the pairs `(i, j)` (offset by `bo`, `ao`) of a longest
/// common subsequence of `b` and `a` that a shortest edit script keeps, in
/// increasing order.
pub fn diff<T: PartialEq>(b: &[T], a: &[T], bo: u32, ao: u32, out: &mut Vec<(u32, u32)>) {
    let size = b.len() + a.len() + 3;
    let mut fwd = vec![0isize; 2 * size + 1];
    let mut bwd = vec![0isize; 2 * size + 1];
    region(b, a, bo, ao, &mut fwd, &mut bwd, out);
}

fn region<T: PartialEq>(mut b: &[T], mut a: &[T], mut bo: u32, mut ao: u32, fwd: &mut [isize], bwd: &mut [isize], out: &mut Vec<(u32, u32)>) {
    // The common prefix and suffix are kept as they are.
    while let (Some(x), Some(y)) = (b.first(), a.first()) {
        if x != y { break; }
        out.push((bo, ao));
        b = &b[1..]; a = &a[1..]; bo += 1; ao += 1;
    }
    let mut tail = 0;
    while tail < b.len() && tail < a.len() && b[b.len() - 1 - tail] == a[a.len() - 1 - tail] { tail += 1; }
    let (bm, am) = (&b[..b.len() - tail], &a[..a.len() - tail]);
    if !bm.is_empty() && !am.is_empty() {
        let (x0, y0, x1, y1) = middle_snake(bm, am, fwd, bwd);
        region(&bm[..x0], &am[..y0], bo, ao, fwd, bwd, out);
        for k in 0..x1 - x0 { out.push((bo + (x0 + k) as u32, ao + (y0 + k) as u32)); }
        region(&bm[x1..], &am[y1..], bo + x1 as u32, ao + y1 as u32, fwd, bwd, out);
    }
    let (bt, at) = ((b.len() - tail) as u32, (a.len() - tail) as u32);
    for k in 0..tail as u32 { out.push((bo + bt + k, ao + at + k)); }
}

/// The middle snake of a shortest edit script between `b` and `a` (both
/// non-empty, their first and last elements differing): its start
/// `(x0, y0)` and end `(x1, y1)`. The two halves each take at most half
/// the edits, so the recursion ends.
fn middle_snake<T: PartialEq>(b: &[T], a: &[T], fwd: &mut [isize], bwd: &mut [isize]) -> (usize, usize, usize, usize) {
    let (n, m) = (b.len() as isize, a.len() as isize);
    let delta = n - m;
    let odd = delta & 1 != 0;
    let off = (n + m + 1) as usize;
    let max = (n + m + 1) / 2;
    fwd[off + 1] = 0;
    bwd[off + 1] = 0;
    for d in 0..=max {
        // Forward: the furthest x on each diagonal k = x - y.
        let mut k = -d;
        while k <= d {
            let i = (off as isize + k) as usize;
            let mut x = if k == -d || (k != d && fwd[i - 1] < fwd[i + 1]) { fwd[i + 1] } else { fwd[i - 1] + 1 };
            let mut y = x - k;
            let (sx, sy) = (x, y);
            while x < n && y < m && b[x as usize] == a[y as usize] { x += 1; y += 1; }
            fwd[i] = x;
            // The backward search on diagonal k reached x' from the end.
            let kr = delta - k;
            if odd && kr >= -(d - 1) && kr <= d - 1 {
                let xr = bwd[(off as isize + kr) as usize];
                if x + xr >= n { return (sx as usize, sy as usize, x as usize, y as usize); }
            }
            k += 2;
        }
        // Backward: the same on the reversed sequences.
        let mut k = -d;
        while k <= d {
            let i = (off as isize + k) as usize;
            let mut x = if k == -d || (k != d && bwd[i - 1] < bwd[i + 1]) { bwd[i + 1] } else { bwd[i - 1] + 1 };
            let mut y = x - k;
            let (sx, sy) = (x, y);
            while x < n && y < m && b[(n - 1 - x) as usize] == a[(m - 1 - y) as usize] { x += 1; y += 1; }
            bwd[i] = x;
            let kf = delta - k;
            if !odd && kf >= -d && kf <= d {
                let xf = fwd[(off as isize + kf) as usize];
                if x + xf >= n { return ((n - x) as usize, (m - y) as usize, (n - sx) as usize, (m - sy) as usize); }
            }
            k += 2;
        }
    }
    unreachable!("a shortest edit script has at most n + m edits")
}
