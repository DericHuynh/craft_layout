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
struct Motion {
    from: f32,
    to: f32,
    start: f64,
}

fn at(motion: Motion, now: f64, duration_ms: f64) -> (f32, bool) {
    let elapsed = (now - motion.start).max(0.0) as u64;
    let eased = ease_out(progress(elapsed, duration_ms.max(0.0) as u64));
    if eased == FULL {
        (motion.to, true)
    } else {
        (motion.from + (motion.to - motion.from) * (eased as f32 / FULL as f32), false)
    }
}

impl<'a, 'p> Scope<'a, 'p> {
    /// A value easing to `target()` over `duration_ms` whenever it changes,
    /// as CSS transitions do: `.reactive(move |s| s.w(px(width.get())))`
    /// with `let width = cx.animated(move || if open.get() { 240.0 } else { 0.0 }, 200.0)`.
    pub fn animated(self, target: impl Fn() -> f32 + 'a, duration_ms: f64) -> &'a Memo<f32> {
        let state = self.alloc(Cell::new(None::<Motion>));
        self.memo(move || {
            let to = target();
            let clock = untrack(animation_time);
            let motion = match state.get() {
                None => Motion { from: to, to, start: clock },
                Some(motion) if motion.to != to => Motion { from: at(motion, clock, duration_ms).0, to, start: clock },
                Some(motion) => motion,
            };
            state.set(Some(motion));
            let (_, done) = at(motion, clock, duration_ms);
            // While moving, follow the clock; once landed, stop reading it.
            let now = if done { clock } else { animation_time() };
            at(motion, now, duration_ms).0
        })
    }
}
