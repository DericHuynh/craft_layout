//! Motion tokens and the reduced-motion preference (`STYLING.md` §4.6).
//!
//! Durations are [`Motion`] keys resolved by the theme's [`MotionTokens`],
//! so a theme retunes every transition at once, and reduced motion (set by
//! the host from the platform's preference) turns them all to zero: content
//! appears and leaves at rest, in one frame. Delays (`TooltipDelay`) are not
//! motion and keep their length.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::reactive::RawSignal;
use core::cell::OnceCell;

crate::open_enum! {
/// A duration token.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Motion in motion_views {
    /// No motion.
    Instant,
    /// Small state changes: hover, press, a popover's fade.
    Fast,
    /// Most enter and exit transitions.
    Normal,
    /// Large surfaces: a sheet sliding in.
    Slow,
    /// A dialog's entrance and exit.
    Dialog,
    /// A toast coming in, and leaving.
    ToastEnter,
    ToastExit,
    /// The wait before a tooltip shows (a delay, not motion).
    TooltipDelay,
}
}

impl crate::name::TokenKey<f64> for Motion {}

/// A theme's motion: durations in milliseconds, distances in pixels. The
/// defaults are GPUI-Kit's (and Sonner's for toasts).
#[derive(Clone, Debug, PartialEq)]
pub struct MotionTokens {
    pub fast: f64,
    pub normal: f64,
    pub slow: f64,
    pub dialog: f64,
    pub toast_enter: f64,
    pub toast_exit: f64,
    pub tooltip_delay: f64,
    /// How far content travels as it enters (a fade-slide's offset).
    pub distance_short: f32,
}

impl Default for MotionTokens {
    fn default() -> Self {
        MotionTokens { fast: 120.0, normal: 180.0, slow: 280.0, dialog: 250.0, toast_enter: 400.0, toast_exit: 200.0, tooltip_delay: 500.0, distance_short: 8.0 }
    }
}

impl MotionTokens {
    /// The duration `token` names, in milliseconds.
    pub fn duration(&self, token: Motion) -> f64 {
        match token {
            Motion::Instant => 0.0,
            Motion::Fast => self.fast,
            Motion::Normal => self.normal,
            Motion::Slow => self.slow,
            Motion::Dialog => self.dialog,
            Motion::ToastEnter => self.toast_enter,
            Motion::ToastExit => self.toast_exit,
            Motion::TooltipDelay => self.tooltip_delay,
        }
    }
}

impl Motion {
    /// This token's duration now, in milliseconds: from the current theme,
    /// and zero under reduced motion (a delay keeps its length). Reactive.
    pub fn ms(self) -> f64 {
        if self != Motion::TooltipDelay && reduced_motion() {
            return 0.0;
        }
        crate::theme::theme().motion.duration(self)
    }

    /// Whether this is a delay rather than motion.
    pub fn is_delay(self) -> bool {
        self == Motion::TooltipDelay
    }
}

crate::local::ui_local! {
    static REDUCED: OnceCell<RawSignal<bool>> = OnceCell::new();
}

fn reduced_signal() -> RawSignal<bool> {
    REDUCED.with(|cell| *cell.get_or_init(|| RawSignal::new(false)))
}

/// Whether the user asked for reduced motion. Reactive.
pub fn reduced_motion() -> bool {
    reduced_signal().get().unwrap_or(false)
}

/// Set the reduced-motion preference: the host does, from the platform's
/// setting (`prefers-reduced-motion` on the web).
pub fn set_reduced_motion(reduced: bool) {
    reduced_signal().set(reduced);
    // Styles ask for it as a preference (`when_pref(Pref::ReducedMotion, …)`).
    crate::condition::set_pref(crate::condition::Pref::ReducedMotion, reduced);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduced_motion_zeroes_durations_but_not_delays() {
        let set = |on| {
            set_reduced_motion(on);
            crate::reactive::flush();
        };
        set(false);
        assert_eq!(Motion::Dialog.ms(), 250.0);
        assert_eq!(Motion::Instant.ms(), 0.0);
        set(true);
        assert_eq!(Motion::Dialog.ms(), 0.0);
        assert_eq!(Motion::ToastExit.ms(), 0.0);
        assert_eq!(Motion::TooltipDelay.ms(), 500.0, "a delay is not motion");
        set(false);
    }
}

/// Which resolved properties a transition eases (`Div::transition`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Props(u8);

impl Props {
    pub const OPACITY: Props = Props(1);
    /// Background, text, border and outline colors.
    pub const COLORS: Props = Props(2);
    /// The paint-time translate and scale.
    pub const TRANSFORM: Props = Props(4);

    pub fn contains(self, other: Props) -> bool {
        self.0 & other.0 == other.0
    }
}

impl core::ops::BitOr for Props {
    type Output = Props;
    fn bitor(self, other: Props) -> Props {
        Props(self.0 | other.0)
    }
}

/// A transition in flight: from what showed when its target changed to the
/// target, over the motion's duration then.
#[derive(Clone)]
pub(crate) struct Transition {
    from: crate::style::Style,
    to: crate::style::Style,
    start: f64,
    duration: f64,
}

/// The style to show for `target` under transitions of `props`: the same
/// style, unless a transitioned property changed, which then eases from
/// what showed. Reads the animation clock (tracked) only while moving.
pub(crate) fn transitioned(state: &core::cell::RefCell<Option<Transition>>, target: crate::style::Style, props: Props, motion: Motion) -> crate::style::Style {
    let clock = crate::reactive::untrack(crate::app::animation_time);
    let mut state = state.borrow_mut();
    let transition = match state.take() {
        None => Transition { from: target.clone(), to: target, start: clock, duration: 0.0 },
        Some(current) if !same(&current.to, &target, props) => {
            let shown = blend(&current, fraction(&current, clock).0, props);
            Transition { from: shown, to: target, start: clock, duration: motion.ms() }
        }
        // Properties it does not ease change at once.
        Some(current) => Transition { to: target, ..current },
    };
    let (mut p, done) = fraction(&transition, clock);
    if !done {
        p = fraction(&transition, crate::app::animation_time()).0;
    }
    let shown = blend(&transition, p, props);
    *state = Some(transition);
    shown
}

fn fraction(t: &Transition, now: f64) -> (f32, bool) {
    let elapsed = (now - t.start).max(0.0) as u64;
    let eased = crate::tween::ease_out(crate::tween::progress(elapsed, t.duration.max(0.0) as u64));
    (eased as f32 / crate::tween::FULL as f32, eased == crate::tween::FULL)
}

fn same(a: &crate::style::Style, b: &crate::style::Style, props: Props) -> bool {
    (!props.contains(Props::OPACITY) || a.opacity == b.opacity)
        && (!props.contains(Props::COLORS) || (a.bg == b.bg && a.text.color == b.text.color && a.border_color == b.border_color && a.outline_color == b.outline_color))
        && (!props.contains(Props::TRANSFORM) || a.transform == b.transform)
}

fn mix(a: crate::style::Rgba, b: crate::style::Rgba, p: f32) -> crate::style::Rgba {
    let at = |x: f32, y: f32| x + (y - x) * p;
    crate::style::Rgba { r: at(a.r, b.r), g: at(a.g, b.g), b: at(a.b, b.b), a: at(a.a, b.a) }
}

/// The target with its eased properties `p` of the way from `from`.
fn blend(t: &Transition, p: f32, props: Props) -> crate::style::Style {
    use crate::style::Background;
    let (from, mut out) = (&t.from, t.to.clone());
    let at = |x: f32, y: f32| x + (y - x) * p;
    if props.contains(Props::OPACITY) {
        out.opacity = at(from.opacity, t.to.opacity);
    }
    if props.contains(Props::COLORS) {
        if let (Some(Background::Solid(a)), Some(Background::Solid(b))) = (&from.bg, &t.to.bg) {
            out.bg = Some(Background::Solid(mix(*a, *b, p)));
        }
        if let (Some(a), Some(b)) = (from.text.color, t.to.text.color) {
            out.text.color = Some(mix(a, b, p));
        }
        for side in 0..4 {
            if let (Some(a), Some(b)) = (from.border_color[side], t.to.border_color[side]) {
                out.border_color[side] = Some(mix(a, b, p));
            }
        }
        if let (Some(a), Some(b)) = (from.outline_color, t.to.outline_color) {
            out.outline_color = Some(mix(a, b, p));
        }
    }
    if props.contains(Props::TRANSFORM) && from.transform != t.to.transform {
        let (a, b) = (from.transform.unwrap_or_default(), t.to.transform.unwrap_or_default());
        let lerp2 = |x: [f32; 2], y: [f32; 2]| [at(x[0], y[0]), at(x[1], y[1])];
        let moving = crate::style::Transform2 { translate: lerp2(a.translate, b.translate), scale: lerp2(a.scale, b.scale), origin: b.origin, rotate: at(a.rotate, b.rotate) };
        out.transform = (moving != crate::style::Transform2::default()).then_some(moving);
    }
    out
}
