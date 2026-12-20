//! Bars: toolbars (roving arrow-key focus) and status bars.

#[allow(unused_imports)]
#[allow(unused_imports)]
use super::{Control, Disable};
use super::*;

/// Controls in a row that the arrow keys move between, after the kit's
/// `Toolbar` (ARIA's toolbar pattern): Left and Right (Up and Down when
/// [`vertical`](Self::vertical)) move focus to the next or previous control
/// inside it, wrapping at the ends. Each control stays a Tab stop, so Tab
/// enters and leaves through them. A field inside keeps its arrows for its
/// caret; put fields at the end. A row of [`Toggle`]s is a toggle group;
/// [`ToolbarGroup`] names a run of related controls.
pub struct Toolbar<'b> {
    caps: crate::rx::Capabilities<'b>,
    children: Vec<View<'b>>,
    vertical: bool,
    single_tab_stop: bool,
    focus_wrap: bool,
    disabled: Option<super::Prop<'b, bool>>,
    label: Option<crate::rx::Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Toolbar<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Toolbar<'b> {
    /// An empty horizontal toolbar.
    pub fn new() -> Self { Toolbar { caps: Default::default(), children: Vec::new(), vertical: false, single_tab_stop: false, focus_wrap: true, disabled: None, label: None, id: None, style: StyleRefinement::default() } }
    /// Adds a control at the end.
    pub fn child(mut self, child: impl IntoView<'b>) -> Self { self.children.push(child.into_view()); self }
    /// Controls run down, and Up and Down move between them.
    pub fn vertical(mut self) -> Self { self.vertical = true; self }
    /// Tab enters at the last focused tool, or the first available tool.
    /// Tab then continues outside the toolbar. Each tool can still be
    /// focused directly using the pointer or assistive technology.
    pub fn roving_tab_stop(mut self) -> Self { self.single_tab_stop = true; self }
    /// Arrow focus stops at the ends.
    pub fn no_wrap(mut self) -> Self { self.focus_wrap = false; self }
}

impl Default for Toolbar<'_> {
    fn default() -> Self { Toolbar::new() }
}

capabilities!(Toolbar, caps => );

impl<'b> crate::rx::Component<'b> for Toolbar<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Toolbar { caps, children, vertical, single_tab_stop, focus_wrap, disabled, label, id, style } = self;
        let disabled = cx.disabled_flag(disabled);
        let mut bar = roving_with_wrap(cx, div().role(Role::Toolbar).look(&kit::<crate::looks::Toolbar>(&vertical)), vertical, disabled, focus_wrap);
        bar.semantics_part().declared.toolbar_tab_stop = single_tab_stop;
        if let Some(label) = label { bar = bar.aria_label(label.clone()); }
        bar = bar.children(children);
        bar.take_app_style(&style);
        bar = caps.apply(bar);
        bar.id = id;
        bar
    }
}

/// `el` with a toolbar's arrow keys (React Aria's `useToolbar`, on the
/// collection core's [`LinearDelegate`](crate::rx::collection::LinearDelegate)):
/// Left and Right (Up and Down when `vertical`; Left and Right swapped
/// right to left) move focus among the controls inside it, passing over
/// disabled ones and going round past the ends; Home and End go to the
/// first and last. Nothing, while `disabled` holds.
pub(crate) fn roving<'b>(cx: &mut Ui<'b>, el: Element<'b>, vertical: bool, disabled: Flag<'b>) -> Element<'b> {
    roving_with_wrap(cx, el, vertical, disabled, true)
}

pub(crate) fn roving_with_wrap<'b>(cx: &mut Ui<'b>, el: Element<'b>, vertical: bool, disabled: Flag<'b>, wrap: bool) -> Element<'b> {
    use crate::rx::collection::{self, KeyOptions, LinearDelegate, Typeahead};
    let me = cx.input(None::<crate::view::ElementRef>);
    let orientation = if vertical { crate::a11y::Orientation::Vertical } else { crate::a11y::Orientation::Horizontal };
    el.node_ref(me).aria_orientation(orientation).on(crate::rx::KeyDown, move |cx, event| {
        if disabled.holds(cx) { return; }
        let Some(bar) = cx[me] else { return };
        let (stops, here) = bar.focus_stops();
        // Focus in no control of its own (the toolbar itself): no move.
        let Some(here) = here else { return };
        let usable: Vec<bool> = stops.iter().map(|(_, usable)| *usable).collect();
        let rtl = super::rtl_here();
        let delegate = LinearDelegate::new(&usable).orientation(orientation).rtl(rtl).along_only();
        let options = KeyOptions::stops(wrap, false, rtl);
        let Some((key, modifiers)) = super::stop_key(event) else { return };
        let outcome = collection::on_stop_key(key, modifiers, &delegate, Some(here), &mut Typeahead::new(), 0.0, &options);
        let Some(next) = outcome.focus else {
            if !wrap && outcome.handled { event.stop_propagation(); }
            return;
        };
        if next != here { stops[next].0.focus(); }
        event.stop_propagation();
    })
}

/// A named run of related controls inside a [`Toolbar`] ("History": Undo,
/// Redo), read out as one group; the toolbar's arrows move through it like
/// any of its controls.
pub struct ToolbarGroup<'b> {
    caps: crate::rx::Capabilities<'b>, label: crate::rx::Text, children: Vec<View<'b>>, style: StyleRefinement }

impl Styled for ToolbarGroup<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> ToolbarGroup<'b> {
    /// An empty group read out as `label`.
    pub fn new(label: impl Into<crate::rx::Text>) -> Self { ToolbarGroup { caps: Default::default(), label: label.into(), children: Vec::new(), style: StyleRefinement::default() } }
    /// Adds a control at the end.
    pub fn child(mut self, child: impl IntoView<'b>) -> Self { self.children.push(child.into_view()); self }
}

capabilities!(ToolbarGroup, caps => );

impl<'b> crate::rx::Component<'b> for ToolbarGroup<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        let mut group = crate::rx::row().items_center().gap_1().role(Role::Group).aria_label(self.label).children(self.children);
        group.style.refine(&self.style);
        self.caps.apply(group).into()
    }
}

/// A bar of status along a window's or pane's edge, after the kit's
/// `StatusBar`: items pinned [`left`](Self::left) and
/// [`right`](Self::right), and the rest ([`child`](Self::child)) between
/// them: centered with both ends, at the end with only `left`, else at the
/// start, so a bar of children alone reads like a plain row.
pub struct StatusBar<'b> {
    metadata: crate::rx::Metadata, left: Vec<View<'b>>, right: Vec<View<'b>>, children: Vec<View<'b>>, id: Option<crate::name::NameId>, style: StyleRefinement }

impl Styled for StatusBar<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> StatusBar<'b> {
    /// An empty status bar.
    pub fn new() -> Self { StatusBar { metadata: Default::default(), left: Vec::new(), right: Vec::new(), children: Vec::new(), id: None, style: StyleRefinement::default() } }
    /// Adds an item pinned at the start.
    pub fn left(mut self, item: impl IntoView<'b>) -> Self { self.left.push(item.into_view()); self }
    /// Adds an item pinned at the end.
    pub fn right(mut self, item: impl IntoView<'b>) -> Self { self.right.push(item.into_view()); self }
    /// Adds an item between the pinned ones.
    pub fn child(mut self, item: impl IntoView<'b>) -> Self { self.children.push(item.into_view()); self }
}

impl Default for StatusBar<'_> {
    fn default() -> Self { StatusBar::new() }
}

accessible!(StatusBar, metadata);

impl<'b> crate::rx::Component<'b> for StatusBar<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        let StatusBar { metadata, left, right, children, id, style } = self;
        let region = |items: Vec<View<'b>>| crate::rx::row().items_center().gap_2().min_w_0().overflow_hidden().children(items);
        let (has_left, has_right) = (!left.is_empty(), !right.is_empty());
        let center = region(children);
        let center = if has_left && has_right { center.justify_center() } else if has_left { center.justify_end() } else { center };
        let mut bar = crate::rx::row().look(&kit::<crate::looks::StatusBar>(&()));
        if has_left { bar = bar.child(region(left)); }
        bar = bar.child(center.flex_1());
        if has_right { bar = bar.child(region(right)); }
        bar.take_app_style(&style);
        bar.id = id;
        metadata.apply(bar).into()
    }
}

controls! {
    { Toolbar => id: id; disabled: disabled; label: label }
    { StatusBar => id: id }
}
