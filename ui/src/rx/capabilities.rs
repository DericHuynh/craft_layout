//! Shared control behavior. Configuration belongs to a builder. A handle
//! belongs to the caller and follows the mounted target across remounts.
use super::{Click, Ctx, Element, Input, Text, Ui};
use crate::{graph, view::ElementRef};
use alloc::boxed::Box;
use core::time::Duration;

pub(super) type Slot<'b> = Input<'b, Option<ElementRef>>;

/// A focus target. Requests while unmounted, disabled or outside the active
/// focus scope leave the current focus alone.
#[derive(Clone, Copy)]
pub struct FocusHandle<'b>(Slot<'b>);

/// A viewport's mounted scroll position in logical pixels.
#[derive(Clone, Copy)]
pub struct ScrollHandle<'b>(Slot<'b>);

impl<'b> Ui<'b> {
    /// Create a target for [`Focusable::focus_handle`].
    pub fn focus_handle(&mut self) -> FocusHandle<'b> {
        FocusHandle(self.node_ref())
    }
    /// Create a target for [`Scrollable::scroll_handle`].
    pub fn scroll_handle(&mut self) -> ScrollHandle<'b> {
        ScrollHandle(self.node_ref())
    }
}

impl<'b> FocusHandle<'b> {
    /// Request keyboard focus. Returns whether the target has focus.
    pub fn request(&self, cx: &mut Ctx<'b>) -> bool {
        let Some(el) = cx[self.0] else { return false };
        if !el.exposed_to_focus() {
            return false;
        }
        let Some(target) = graph::with(|g| {
            let node = g.data(el.0)?;
            if !graph::Graph::takes_focus(node) {
                return None;
            }
            // Roving collections give their active row the Tab stop.
            let role = node
                .extra()
                .and_then(|e| e.semantics.as_deref())
                .and_then(|s| s.role);
            if node.skip_tab
                && matches!(
                    role,
                    Some(crate::a11y::Role::Listbox | crate::a11y::Role::Grid)
                )
            {
                g.entry_focus(el.0).map(ElementRef)
            } else {
                Some(el)
            }
        })
        .flatten() else {
            return false;
        };
        target.focus();
        target.is_focused()
    }
    /// Whether the mounted control or one of its children has focus.
    pub fn is_focused(&self, cx: &Ctx<'b>) -> bool {
        cx[self.0].is_some_and(|el| el.is_focused() || el.focused_inside().is_some())
    }
    /// Reveal the target without changing keyboard focus.
    pub fn reveal(&self, cx: &mut Ctx<'b>) {
        if let Some(el) = cx[self.0] {
            el.scroll_into_view();
        }
    }
    /// Use this handle in a shorter child scope.
    pub fn within<'c>(self) -> FocusHandle<'c>
    where
        'b: 'c,
    {
        FocusHandle(self.0.within())
    }
}

type Offset = (f32, f32);

/// Operations on a scrollable viewport. Offsets are (x, y) in logical pixels.
/// The primitive sets an absolute position, clamped to the current range.
pub trait ScrollControl<'b> {
    /// Current position, or zero before mounting.
    fn offset(&self, cx: &Ctx<'b>) -> Offset;
    /// Maximum position on each axis.
    fn max_offset(&self, cx: &Ctx<'b>) -> Offset;
    /// Move immediately. Returns whether the offset changed.
    fn scroll_to(&self, cx: &mut Ctx<'b>, to: Offset) -> bool;
    /// Move relative to the current position.
    fn scroll_by(&self, cx: &mut Ctx<'b>, delta: Offset) -> bool {
        let (x, y) = self.offset(cx);
        self.scroll_to(cx, (x + delta.0, y + delta.1))
    }
    /// Preserve horizontal position while going to the top.
    fn scroll_to_top(&self, cx: &mut Ctx<'b>) -> bool {
        self.scroll_to(cx, (self.offset(cx).0, 0.0))
    }
    /// Preserve horizontal position while going to the bottom.
    fn scroll_to_bottom(&self, cx: &mut Ctx<'b>) -> bool {
        self.scroll_to(cx, (self.offset(cx).0, self.max_offset(cx).1))
    }
    /// Within half a logical pixel of the top.
    fn is_at_top(&self, cx: &Ctx<'b>) -> bool {
        self.offset(cx).1 <= 0.5
    }
    /// Within half a logical pixel of the bottom.
    fn is_at_bottom(&self, cx: &Ctx<'b>) -> bool {
        self.max_offset(cx).1 - self.offset(cx).1 <= 0.5
    }
}

impl<'b> ScrollHandle<'b> {
    /// Use this handle in a shorter child scope.
    pub fn within<'c>(self) -> ScrollHandle<'c>
    where
        'b: 'c,
    {
        ScrollHandle(self.0.within())
    }
}

// Read the actual viewport, including layout clamping and virtual scrolling.
// These imperative queries are snapshots. Use scroll_offset for a reactive binding.
impl<'b> ScrollControl<'b> for ScrollHandle<'b> {
    fn offset(&self, cx: &Ctx<'b>) -> Offset {
        cx[self.0]
            .and_then(|el| graph::with(|g| g.data(el.0)?.scroll().map(|s| s.offset)).flatten())
            .unwrap_or_default()
    }
    fn max_offset(&self, cx: &Ctx<'b>) -> Offset {
        cx[self.0]
            .and_then(|el| graph::with(|g| g.scroll_max(el.0)))
            .unwrap_or_default()
    }
    fn scroll_to(&self, cx: &mut Ctx<'b>, to: Offset) -> bool {
        let Some(el) = cx[self.0] else { return false };
        if !to.0.is_finite() || !to.1.is_finite() {
            return false;
        }
        graph::with(|g| {
            let Some(before) = g.data(el.0).and_then(|n| n.scroll()).map(|s| s.offset) else {
                return false;
            };
            g.scroll_to(el.0, to);
            g.data(el.0)
                .and_then(|n| n.scroll())
                .is_some_and(|s| before != s.offset)
        })
        .unwrap_or(false)
    }
}

/// A control with a viewport. Bind to the scrolling surface even if the
/// surrounding component also has a fixed header or toolbar.
pub trait Scrollable<'b>: Sized {
    /// Connect the caller's scroll handle to this viewport.
    fn scroll_handle(self, handle: ScrollHandle<'b>) -> Self;
}

impl<'b> Scrollable<'b> for Element<'b> {
    fn scroll_handle(mut self, handle: ScrollHandle<'b>) -> Self {
        if self.scrolling_part().scroll.is_none() {
            self = self.scroll_y();
        }
        self.node_ref(handle.0)
    }
}

type Press<'b> = Box<dyn Fn(&mut Ui<'b>) + 'b>;

/// Optional shared builder state. No allocation until a capability is set.
/// Apply to the semantic control itself, before surrounding it with labels,
/// tooltips or other layout.
#[derive(Default)]
pub struct Capabilities<'b>(Option<Box<Options<'b>>>);

#[derive(Default)]
struct Options<'b> {
    field: Option<Box<FieldLinks<'b>>>,
    focus: Option<FocusHandle<'b>>,
    scroll: Option<ScrollHandle<'b>>,
    autofocus: bool,
    tab_stop: Option<bool>,
    label: Option<Text>,
    description: Option<Text>,
    press: Option<Press<'b>>,
    long_press: Option<Press<'b>>,
    threshold: Option<f64>,
}

/// A field is attached to the control's actual semantic target. Node
/// references are local to the mount and are cleared on branch disposal.
pub(crate) struct FieldLinks<'b> {
    pub control: Slot<'b>,
    pub label: Text,
    pub description: Option<Slot<'b>>,
    pub error_text: Option<Slot<'b>>,
    pub error: Option<super::Derived<'b, Option<Text>>>,
    pub required: bool,
    pub native: bool,
}

impl<'b> FieldLinks<'b> {
    fn apply(self, target: Element<'b>) -> Element<'b> {
        use crate::a11y::State;
        let mut target = target.node_ref(self.control).aria_label(self.label);
        if let Some(hint) = self.description {
            target = target.aria_described_by_ref(hint);
        }
        if let Some(message) = self.error_text {
            target = target.aria_also_described_by_ref(message);
        }
        if self.required {
            target.flags.retain(|(state, _)| *state != State::Required);
            target = target.state(State::Required, |_| true);
        }
        if let Some(error) = self.error {
            // A field validator adds to any validation the control does itself.
            let existing = target.flags.iter().position(|(s, _)| *s == State::Invalid)
                .map(|at| target.flags.remove(at).1);
            target = target.state(State::Invalid, move |cx| {
                cx[error].is_some() || existing.as_ref().is_some_and(|f| f(cx))
            });
        }
        if self.native { target = target.blocks_submit(); }
        target
    }
}

/// Storage shared by the opt-in capability traits. Custom controls can
/// delegate this to an inner control or own a [`Capabilities`] value.
pub trait CapabilityTarget<'b>: Sized {
    /// Configuration applied to the control's semantic target.
    fn capabilities_mut(&mut self) -> &mut Capabilities<'b>;
}

/// A control with an accessible name and description. Neither property
/// changes its visible caption, role, value, or state.
pub trait Accessible<'b>: Sized {
    /// Override the accessible name.
    fn accessibility_label(self, text: impl Into<Text>) -> Self;
    /// Additional text announced after the name.
    fn accessibility_description(self, text: impl Into<Text>) -> Self;
}

// Layout-only boxes do not appear in the accessibility tree. Give them
// a group role only when named or described. Leave implicit buttons,
// text, scrolling surfaces and explicit roles to the normal role resolver.
fn expose_metadata(target: &mut Element<'_>) {
    if target.kind == crate::style::NodeKind::Box
        && !target.focusable
        && !target
            .scrolling
            .as_ref()
            .is_some_and(|part| part.scroll.is_some())
    {
        target
            .semantics_part()
            .role
            .get_or_insert(crate::a11y::Role::Group);
    }
}

impl<'b> Accessible<'b> for Element<'b> {
    fn accessibility_label(mut self, text: impl Into<Text>) -> Self {
        expose_metadata(&mut self);
        let semantics = self.semantics_part();
        semantics.label_rule = None;
        semantics.label_source = None;
        semantics.declared.labelled_by = None;
        self.aria_label(text)
    }
    fn accessibility_description(mut self, text: impl Into<Text>) -> Self {
        expose_metadata(&mut self);
        self.semantics_part().description_rule = None;
        self.aria_description(text)
    }
}

// Display-only builders are independent of the mounted scope. Keep them
// Send when their content is Send and avoid reserving space for callbacks.
#[derive(Default)]
pub(crate) struct Metadata(Option<Box<Labels>>);

#[derive(Default)]
pub(crate) struct Labels {
    pub label: Option<Text>,
    pub description: Option<Text>,
}

impl Metadata {
    pub(crate) fn edit(&mut self) -> &mut Labels {
        self.0.get_or_insert_with(Default::default)
    }

    pub(crate) fn apply<'b>(&self, mut target: Element<'b>) -> Element<'b> {
        if let Some(labels) = &self.0 {
            if let Some(name) = &labels.label {
                target = target.accessibility_label(name.clone());
            }
            if let Some(description) = &labels.description {
                target = target.accessibility_description(description.clone());
            }
        }
        target
    }
}

impl<'b, C: CapabilityTarget<'b>> Accessible<'b> for C {
    /// Override the accessible name.
    fn accessibility_label(mut self, text: impl Into<Text>) -> Self {
        self.capabilities_mut().options().label = Some(text.into());
        self
    }
    /// Additional text announced after the name.
    fn accessibility_description(mut self, text: impl Into<Text>) -> Self {
        self.capabilities_mut().options().description = Some(text.into());
        self
    }
}

/// A control with a single keyboard focus target.
pub trait Focusable<'b>: CapabilityTarget<'b> {
    /// Connect the handle to the actual focus target.
    fn focus_handle(mut self, handle: FocusHandle<'b>) -> Self {
        self.capabilities_mut().options().focus = Some(handle);
        self
    }
    /// Request initial focus on mount. Off by default.
    fn autofocus(mut self) -> Self {
        self.capabilities_mut().options().autofocus = true;
        self
    }
    /// Remove from Tab traversal without suppressing programmatic focus.
    /// True preserves the control's normal traversal and disabled rules.
    fn tab_stop(mut self, enabled: bool) -> Self {
        self.capabilities_mut().options().tab_stop = Some(enabled);
        self
    }
}

/// Activation through the control's existing pointer and keyboard events.
/// A held pointer consumes the click when the long press succeeds.
pub trait Pressable<'b>: CapabilityTarget<'b> {
    /// Observe activation without replacing the control's own behavior.
    fn on_press(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self {
        self.capabilities_mut().options().press = Some(Box::new(f));
        self
    }
    /// A held pointer, with the platform's shared threshold by default.
    fn on_long_press(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self {
        self.capabilities_mut().options().long_press = Some(Box::new(f));
        self
    }
    /// Configure the hold time before or after registering the handler.
    fn long_press_duration(mut self, duration: Duration) -> Self {
        self.capabilities_mut().options().threshold = Some(duration.as_secs_f64() * 1000.);
        self
    }
}

/// An accessible control that accepts focus and activation. Implement the
/// individual capabilities and Rust supplies this bound automatically.
pub trait Interactive<'b>: Accessible<'b> + Focusable<'b> + Pressable<'b> {}

impl<'b, C> Interactive<'b> for C where C: Accessible<'b> + Focusable<'b> + Pressable<'b> {}

/// An interactive child that can also be styled and disabled. Use this
/// bound for helpers that apply a disabled rule and mount the result.
pub trait InteractiveControl<'b>:
    Interactive<'b> + super::components::Disable<'b> + crate::style::Styled + super::IntoView<'b>
{
}

impl<'b, C> InteractiveControl<'b> for C where
    C: Interactive<'b>
        + super::components::Disable<'b>
        + crate::style::Styled
        + super::IntoView<'b>
{
}

/// A named scrolling child. A raw scroll surface and a structured
/// component with a viewport can both be passed to the same helper.
pub trait ScrollableView<'b>: Accessible<'b> + Scrollable<'b> + super::IntoView<'b> {}

impl<'b, C> ScrollableView<'b> for C where C: Accessible<'b> + Scrollable<'b> + super::IntoView<'b> {}

impl<'b> Capabilities<'b> {
    // Forward through compositions without adding a wrapper element or scope.
    pub(crate) fn forward<C: CapabilityTarget<'b>>(self, mut child: C) -> C {
        if self.0.is_some() {
            *child.capabilities_mut() = self;
        }
        child
    }

    // A field already needs a reference. Reuse the caller's slot unless
    // the control also has an explicit node_ref.
    pub(crate) fn take_focus_ref(&mut self) -> Option<Slot<'b>> {
        self.0.as_mut()?.focus.take().map(|h| h.0)
    }

    pub(crate) fn take_autofocus(&mut self) -> bool {
        self.0
            .as_mut()
            .is_some_and(|opts| core::mem::take(&mut opts.autofocus))
    }

    pub(crate) fn skips_tab(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|opts| opts.tab_stop == Some(false))
    }

    pub(crate) fn take_press(&mut self) -> Option<Press<'b>> {
        self.0.as_mut()?.press.take()
    }

    pub(crate) fn take_description(&mut self) -> Option<Text> {
        self.0.as_mut()?.description.take()
    }

    pub(crate) fn apply_viewport(self, mut viewport: Element<'b>) -> Element<'b> {
        if let Some(opts) = &self.0 {
            if opts.autofocus || opts.focus.is_some() || opts.tab_stop.is_some() {
                viewport = viewport.focusable().role(crate::a11y::Role::ScrollRegion);
            } else if opts.label.is_some() || opts.description.is_some() {
                viewport = viewport.role(crate::a11y::Role::ScrollRegion);
            }
        }
        self.apply(viewport)
    }

    pub(crate) fn field(&mut self, links: FieldLinks<'b>) {
        self.options().field = Some(Box::new(links));
    }

    pub(crate) fn field_error(&self) -> Option<super::Derived<'b, Option<Text>>> {
        self.0.as_ref()?.field.as_ref()?.error
    }

    fn options(&mut self) -> &mut Options<'b> {
        self.0.get_or_insert_with(Default::default)
    }

    /// Bind a scrolling target, including for a control with separate focus and scroll surfaces.
    pub fn set_scroll_handle(&mut self, handle: ScrollHandle<'b>) {
        self.options().scroll = Some(handle);
    }
    /// Apply the scrolling part to a dedicated viewport.
    pub fn viewport<V: Scrollable<'b>>(&mut self, viewport: V) -> V {
        match self.0.as_mut().and_then(|opts| opts.scroll.take()) {
            Some(h) => viewport.scroll_handle(h),
            None => viewport,
        }
    }

    /// Apply shared defaults to a control that is always enabled.
    pub fn apply(self, target: Element<'b>) -> Element<'b> {
        self.apply_when(target, |_| true)
    }

    /// Apply to a control with an activation guard. It is checked again
    /// when a held press would fire, including for a pending action.
    pub fn apply_when(
        self,
        mut target: Element<'b>,
        enabled: impl Fn(&Ctx<'b>) -> bool + Clone + 'b,
    ) -> Element<'b> {
        let Some(opts) = self.0 else { return target };
        let Options {
            field,
            focus,
            scroll,
            autofocus,
            tab_stop,
            label,
            description,
            press,
            long_press,
            threshold,
        } = *opts;
        if let Some(links) = field { target = links.apply(target); }
        if let Some(h) = focus {
            target = target.node_ref(h.0);
        }
        if let Some(h) = scroll {
            target = target.scroll_handle(h);
        }
        if autofocus {
            target = target.auto_focus();
        }
        if tab_stop == Some(false) {
            target = target.tab_stop(|_| false);
        }
        if let Some(label) = label {
            target = target.accessibility_label(label);
        }
        if let Some(description) = description {
            target = target.accessibility_description(description);
        }
        if let Some(f) = press {
            let enabled = enabled.clone();
            target = target.on(Click, move |cx, _| {
                if enabled(cx) {
                    f(cx)
                }
            });
        }
        if let Some(f) = long_press {
            target = target.on_long_press_when(
                threshold.unwrap_or(crate::events::LONG_PRESS_MS),
                move |cx, _| enabled(cx),
                f,
            );
        }
        target
    }

    pub(crate) fn set_threshold(&mut self, ms: f64) {
        if ms.is_finite() && ms >= 0. {
            self.options().threshold = Some(ms);
        }
    }
    pub(crate) fn has_long_press(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|opts| opts.long_press.is_some())
    }
}
