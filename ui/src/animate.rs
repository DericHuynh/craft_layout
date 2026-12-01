//! Values that ease toward their target: transitions for any style.
//!
//! `cx.animated(target, duration)` follows `target`: when it changes, the
//! value eases from wherever it is to the new target over `duration`
//! milliseconds on the animation clock. Progress and easing come from
//! `tween` (verified: starting where it was, never reversing or
//! overshooting, and landing exactly on the target). It reads the clock
//! only while it moves, so a settled value costs nothing per frame.

use crate::app::animation_time;
use crate::reactive::{Memo, Scope, untrack};
use crate::tween::{FULL, ease_out, progress};
use core::cell::Cell;

#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    start: f64,
    /// Read when the change started, so retuning motion never jumps a
    /// value in flight.
    duration: f64,
}

fn at(tween: Tween, now: f64) -> (f32, bool) {
    let elapsed = (now - tween.start).max(0.0) as u64;
    let eased = ease_out(progress(elapsed, tween.duration.max(0.0) as u64));
    if eased == FULL {
        (tween.to, true)
    } else {
        (tween.from + (tween.to - tween.from) * (eased as f32 / FULL as f32), false)
    }
}

impl<'a, 'p> Scope<'a, 'p> {
    /// A value easing to `target()` over `duration_ms` whenever it changes,
    /// as CSS transitions do: `.reactive(move |s| s.w(px(width.get())))`
    /// with `let width = cx.animated(move || if open.get() { 240.0 } else { 0.0 }, 200.0)`.
    pub fn animated(self, target: impl Fn() -> f32 + 'a, duration_ms: f64) -> &'a Memo<f32> {
        self.animated_with(target, move || duration_ms)
    }

    /// `animated`, with the duration read (untracked) each time the target
    /// changes: from a motion token, `move || Motion::Normal.ms()`, so the
    /// theme and reduced motion apply.
    pub fn animated_with(self, target: impl Fn() -> f32 + 'a, duration_ms: impl Fn() -> f64 + 'a) -> &'a Memo<f32> {
        let state = self.alloc(Cell::new(None::<Tween>));
        self.memo(move || {
            let to = target();
            let clock = untrack(animation_time);
            let tween = match state.get() {
                None => Tween { from: to, to, start: clock, duration: 0.0 },
                Some(tween) if tween.to != to => Tween { from: at(tween, clock).0, to, start: clock, duration: untrack(&duration_ms) },
                Some(tween) => tween,
            };
            state.set(Some(tween));
            let (_, done) = at(tween, clock);
            // While moving, follow the clock; once landed, stop reading it.
            let now = if done { clock } else { animation_time() };
            at(tween, now).0
        })
    }
}
