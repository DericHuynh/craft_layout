//! Bars: toolbars (roving arrow-key focus) and status bars.

#[allow(unused_imports)]
use super::*;

/// Controls in a row that the arrow keys move between, after the kit's
/// `Toolbar` (ARIA's toolbar pattern): Left and Right (Up and Down when
/// [`vertical`](Self::vertical)) move focus to the next or previous control
/// inside it, wrapping at the ends. Each control stays a Tab stop, so Tab
/// enters and leaves through them. A field inside keeps its arrows for its
/// caret; put fields at the end. A row of [`Toggle`]s is a toggle group;
/// [`ToolbarGroup`] names a run of related controls.
pub struct Toolbar<'b> {
    children: Vec<View<'b>>,
    vertical: bool,
    disabled: Option<super::Prop<'b, bool>>,
    label: Option<String>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Toolbar<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Toolbar<'b> {
    pub fn new() -> Self { Toolbar { children: Vec::new(), vertical: false, disabled: None, label: None, id: None, style: StyleRefinement::default() } }
    pub fn child(mut self, child: impl IntoView<'b>) -> Self { self.children.push(child.into_view()); self }
    /// Controls run down, and Up and Down move between them.
    pub fn vertical(mut self) -> Self { self.vertical = true; self }
    /// The arrows do nothing while `f` holds (the controls are the app's to
    /// disable).
    pub fn disabled(mut self, f: impl Fn(&Ctx) -> bool + 'b) -> Self { self.disabled = Some(super::Prop::Rule(Box::new(f))); self }
    /// Its accessible name ("Formatting").
    pub fn label(mut self, text: &str) -> Self { self.label = Some(String::from(text)); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl<'b> Default for Toolbar<'b> {
    fn default() -> Self { Toolbar::new() }
}

impl<'b> From<Toolbar<'b>> for View<'b> {
    fn from(t: Toolbar<'b>) -> View<'b> {
        let Toolbar { children, vertical, disabled, label, id, style } = t;
        crate::rx::view(move |cx| {
            let disabled = cx.flag(disabled);
            let mut bar = roving(cx, div().role(Role::Toolbar).look(&kit::<crate::looks::Toolbar>(&vertical)), vertical, disabled);
            if let Some(label) = label { bar = bar.aria_label(&label); }
            for child in children { bar = bar.child(child); }
            bar.style.refine(&style);
            bar.id = id;
            bar.into()
        })
    }
}

/// `el` with a toolbar's arrow keys: Left and Right (Up and Down when
/// `vertical`) move focus among the focusable elements inside it, wrapping,
/// unless `disabled` holds.
pub(crate) fn roving<'b>(cx: &mut Ui<'b>, el: Element<'b>, vertical: bool, disabled: Flag<'b>) -> Element<'b> {
    use crate::keymap::KitAction;
    let me = cx.input(None::<crate::view::ElementRef>);
    el.node_ref(me).on_key_down(move |cx, event| {
        if disabled.holds(cx.cx()) { return; }
        let forward = match (event.kit_action(), vertical) {
            (Some(KitAction::Right), false) | (Some(KitAction::Down), true) => true,
            (Some(KitAction::Left), false) | (Some(KitAction::Up), true) => false,
            _ => return,
        };
        if cx[me].is_some_and(|el| el.focus_step(forward)) { event.stop_propagation(); }
    })
}

/// A named run of related controls inside a [`Toolbar`] ("History": Undo,
/// Redo), read out as one group; the toolbar's arrows move through it like
/// any of its controls.
pub struct ToolbarGroup<'b> { label: String, children: Vec<View<'b>>, style: StyleRefinement }

impl Styled for ToolbarGroup<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> ToolbarGroup<'b> {
    pub fn new(label: &str) -> Self { ToolbarGroup { label: String::from(label), children: Vec::new(), style: StyleRefinement::default() } }
    pub fn child(mut self, child: impl IntoView<'b>) -> Self { self.children.push(child.into_view()); self }
}

impl<'b> From<ToolbarGroup<'b>> for View<'b> {
    fn from(g: ToolbarGroup<'b>) -> View<'b> {
        let mut group = crate::rx::row().items_center().gap_1().role(Role::Group).aria_label(&g.label);
        for child in g.children { group = group.child(child); }
        group.style.refine(&g.style);
        group.into()
    }
}

/// A bar of status along a window's or pane's edge, after the kit's
/// `StatusBar`: items pinned [`left`](Self::left) and
/// [`right`](Self::right), and the rest ([`child`](Self::child)) between
/// them: centered with both ends, at the end with only `left`, else at the
/// start, so a bar of children alone reads like a plain row.
pub struct StatusBar<'b> { left: Vec<View<'b>>, right: Vec<View<'b>>, children: Vec<View<'b>>, id: Option<crate::name::NameId>, style: StyleRefinement }

impl Styled for StatusBar<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> StatusBar<'b> {
    pub fn new() -> Self { StatusBar { left: Vec::new(), right: Vec::new(), children: Vec::new(), id: None, style: StyleRefinement::default() } }
    pub fn left(mut self, item: impl IntoView<'b>) -> Self { self.left.push(item.into_view()); self }
    pub fn right(mut self, item: impl IntoView<'b>) -> Self { self.right.push(item.into_view()); self }
    pub fn child(mut self, item: impl IntoView<'b>) -> Self { self.children.push(item.into_view()); self }
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl<'b> Default for StatusBar<'b> {
    fn default() -> Self { StatusBar::new() }
}

impl<'b> From<StatusBar<'b>> for View<'b> {
    fn from(b: StatusBar<'b>) -> View<'b> {
        let StatusBar { left, right, children, id, style } = b;
        let region = |items: Vec<View<'b>>| {
            let mut row = crate::rx::row().items_center().gap_2().min_w_0().overflow_hidden();
            for item in items { row = row.child(item); }
            row
        };
        let (has_left, has_right) = (!left.is_empty(), !right.is_empty());
        let center = region(children);
        let center = if has_left && has_right { center.justify_center() } else if has_left { center.justify_end() } else { center };
        let mut bar = crate::rx::row().look(&kit::<crate::looks::StatusBar>(&()));
        if has_left { bar = bar.child(region(left)); }
        bar = bar.item(center, |it| it.flex_1());
        if has_right { bar = bar.child(region(right)); }
        bar.style.refine(&style);
        bar.id = id;
        bar.into()
    }
}
