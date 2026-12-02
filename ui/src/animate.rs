//! Values that ease toward their target: transitions for any style.
//!
//! `cx.animated(target, duration)` follows `target`: when it changes, the
//! value eases from wherever it is to the new target over `duration`
//! milliseconds on the animation clock. Progress and easing come from
//! `tween` (verified: starting where it was, never reversing or
//! overshooting, and landing exactly on the target). It reads the clock
//! only while it moves, so a settled value costs nothing per frame.


use crate::tween::{FULL, ease_out, progress};


#[derive(Clone, Copy)]
pub(crate) struct Tween {
    pub(crate) from: f32,
    pub(crate) to: f32,
    pub(crate) start: f64,
    /// Read when the change started, so retuning motion never jumps a
    /// value in flight.
    pub(crate) duration: f64,
}

pub(crate) fn at(tween: Tween, now: f64) -> (f32, bool) {
    let elapsed = (now - tween.start).max(0.0) as u64;
    let eased = ease_out(progress(elapsed, tween.duration.max(0.0) as u64));
    if eased == FULL {
        (tween.to, true)
    } else {
        (tween.from + (tween.to - tween.from) * (eased as f32 / FULL as f32), false)
    }
}

