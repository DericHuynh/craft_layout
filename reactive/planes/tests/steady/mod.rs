//! For tests that compare times.
use std::time::Duration;

/// `large` takes under `times` as long as `small`, in one try of several:
/// what else the machine does slows one side of a try or the other, and a
/// cost that grows faster than that fails them all. (Give them sizes far
/// apart: caches alone make a linear cost some three times dearer.)
pub fn grows_less(times: u32, small: impl Fn() -> Duration, large: impl Fn() -> Duration) {
    let mut tries = Vec::new();
    for _ in 0..6 {
        let (few, many) = (small(), large());
        if many < few * times { return; }
        tries.push((few, many));
    }
    panic!("the large one took over {times} times the small one's time, in every try: {tries:?}");
}
