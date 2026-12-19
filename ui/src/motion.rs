//! Motion tokens and the reduced-motion preference (`docs/history/STYLING.md` §4.6).
//!
//! Durations are [`Motion`] keys resolved by the theme's [`MotionTokens`],
//! so a theme retunes every transition at once, and reduced motion (set by
//! the host from the platform's preference) turns them all to zero: content
//! appears and leaves at rest, in one frame. Delays (`TooltipDelay`) are not
//! motion and keep their length.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::open_enum;


/// A duration token.
#[open_enum]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Motion {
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
    /// A toast coming in.
    ToastEnter,
    /// A toast leaving.
    ToastExit,
    /// The wait before a tooltip shows (a delay, not motion).
    TooltipDelay,
}

impl crate::name::Names<crate::name::kind::Token<f64>> for Motion {}

/// A theme's motion: durations in milliseconds, distances in pixels. The
/// defaults are GPUI-Kit's (and Sonner's for toasts).
#[derive(Clone, Debug, PartialEq)]
pub struct MotionTokens {
    /// Small state changes: hover, press, a popover's fade (120 ms by default).
    pub fast: f64,
    /// Most enter and exit transitions (180 ms).
    pub normal: f64,
    /// Large surfaces: a sheet sliding in (280 ms).
    pub slow: f64,
    /// A dialog's entrance and exit (250 ms).
    pub dialog: f64,
    /// A toast coming in (400 ms).
    pub toast_enter: f64,
    /// A toast leaving (200 ms).
    pub toast_exit: f64,
    /// The wait before a tooltip shows (500 ms); not turned off by reduced
    /// motion.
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

crate::local::app_local! {
    static REDUCED: core::cell::Cell<bool> = core::cell::Cell::new(false);
}

/// Whether the user asked for reduced motion (`rx` follows it as the
/// `Pref::ReducedMotion` preference).
pub fn reduced_motion() -> bool {
    REDUCED.with(|r| r.get())
}

/// Set the reduced-motion preference: the host does, from the platform's
/// setting (`prefers-reduced-motion` on the web).
pub(crate) fn set_reduced_motion(reduced: bool) {
    REDUCED.with(|r| r.set(reduced));
    // Styles ask for it as a preference (`.when(env::Pref(Pref::ReducedMotion), …)`).
    crate::condition::set_pref(crate::condition::Pref::ReducedMotion, reduced);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduced_motion_zeroes_durations_but_not_delays() {
        let set = |on| set_reduced_motion(on);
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
    /// Opacity.
    pub const OPACITY: Props = Props(1);
    /// Background, text, border and outline colors.
    pub const COLORS: Props = Props(2);
    /// The paint-time translate and scale.
    pub const TRANSFORM: Props = Props(4);

    /// Whether every property in `other` is also in `self`.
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


/// The displayed style at `now` and whether it has reached its target.
/// A zero duration ends any motion already in progress.
pub(crate) fn transitioned_at(state: &core::cell::RefCell<Option<Transition>>, target: crate::style::Style, props: Props, duration: f64, now: f64) -> (crate::style::Style, bool) {
    let mut state = state.borrow_mut();
    let transition = match state.take().filter(|_| duration > 0.0) {
        None => Transition { from: target.clone(), to: target, start: now, duration: 0.0 },
        Some(current) if !same(&current.to, &target, props) => {
            let shown = blend(&current, fraction(&current, now).0, props);
            Transition { from: shown, to: target, start: now, duration }
        }
        Some(current) => Transition { to: target, ..current },
    };
    let (p, done) = fraction(&transition, now);
    let shown = blend(&transition, p, props);
    *state = Some(transition);
    (shown, done)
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
    if p == 1.0 { return t.to.clone(); }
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
