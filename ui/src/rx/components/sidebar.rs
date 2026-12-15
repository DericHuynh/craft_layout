use super::{Binding, Bound, Ctx, IntoBinding, IntoView, Prop, Ui, View, div};
use crate::style::{StyleRefinement, Styled};
use crate::a11y::{Role, State};
use crate::components::IconName;
use crate::rx::{Element, Text};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::vec::Vec;

/// An item in a [`Sidebar`].
pub struct SidebarItem<'b> {
    label: Text,
    icon: Option<IconName>,
    active: Option<Prop<'b, bool>>,
    disabled: bool,
    on_click: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    suffix: Option<View<'b>>,
    children: Vec<SidebarItem<'b>>,
    open: Option<Binding<'b, bool>>,
}

impl<'b> SidebarItem<'b> {
    /// An item labelled `label`.
    pub fn new(label: impl Into<Text>) -> Self {
        SidebarItem { label: label.into(), icon: None, active: None, disabled: false, on_click: None, suffix: None, children: Vec::new(), open: None }
    }
    /// An icon before its label; all that shows while the sidebar is collapsed.
    pub fn icon(mut self, icon: IconName) -> Self { self.icon = Some(icon); self }
    /// The active item (the page shown) while `f` holds.
    pub fn active(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.active = Some(Prop::Rule(Box::new(f))); self }
    /// Runs `f` when clicked.
    pub fn on_click(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_click = Some(Box::new(f)); self }
    /// Something at its end: a count, a badge.
    pub fn suffix(mut self, view: impl IntoView<'b>) -> Self { self.suffix = Some(view.into_view()); self }
    /// Shown, but neither clicked nor focused.
    pub fn disabled(mut self) -> Self { self.disabled = true; self }
    /// Items under it, which a click on it opens and closes.
    pub fn children(mut self, children: impl IntoIterator<Item = SidebarItem<'b>>) -> Self { self.children.extend(children); self }
    /// Whether its items are open, kept where the app says (else its own,
    /// starting closed).
    pub fn open(mut self, open: impl IntoBinding<'b, bool>) -> Self { self.open = Some(open.into_binding()); self }
}

/// A titled group of items in a [`Sidebar`].
pub struct SidebarGroup<'b> {
    label: Option<Text>,
    items: Vec<SidebarItem<'b>>,
}

impl<'b> SidebarGroup<'b> {
    /// Items under `label`.
    pub fn new(label: impl Into<Text>) -> Self { SidebarGroup { label: Some(label.into()), items: Vec::new() } }
    /// Items under no heading.
    pub fn untitled() -> Self { SidebarGroup { label: None, items: Vec::new() } }
    /// Adds `item` to the group.
    pub fn child(mut self, item: SidebarItem<'b>) -> Self { self.items.push(item); self }
    /// Adds each of `items` to the group, in order.
    pub fn children(mut self, items: impl IntoIterator<Item = SidebarItem<'b>>) -> Self { self.items.extend(items); self }
}

/// A sidebar.
///
/// A sidebar of navigation, after the kit's `Sidebar`: a header, groups of
/// items, a footer. An item has an icon and a label, may be the active one
/// (the page shown), may hold items of its own that open and close under
/// it, and may carry something at its end (a count). Collapsed, the
/// sidebar narrows to its icons: labels, group headings and open items
/// hide, and an item's label shows as a tooltip.
pub struct Sidebar<'b> {
    header: Option<View<'b>>,
    footer: Option<View<'b>>,
    groups: Vec<SidebarGroup<'b>>,
    collapsed: Option<Prop<'b, bool>>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> Styled for Sidebar<'b> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

/// Its width open, and collapsed to its icons.
const WIDE: f32 = 256.0;
const NARROW: f32 = 56.0;

impl<'b> Sidebar<'b> {
    /// An empty sidebar, open.
    pub fn new() -> Self { Sidebar { header: None, footer: None, groups: Vec::new(), collapsed: None, name: None, id: None, style: StyleRefinement::default() } }
    /// What shows at its top, above the groups.
    pub fn header(mut self, view: impl IntoView<'b>) -> Self { self.header = Some(view.into_view()); self }
    /// What shows at its bottom, below the groups.
    pub fn footer(mut self, view: impl IntoView<'b>) -> Self { self.footer = Some(view.into_view()); self }
    /// Adds `group` below the groups before it.
    pub fn group(mut self, group: SidebarGroup<'b>) -> Self { self.groups.push(group); self }
    /// Narrowed to its icons while `f` holds.
    pub fn collapsed(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.collapsed = Some(Prop::Rule(Box::new(f))); self }
}

impl Default for Sidebar<'_> {
    fn default() -> Self { Sidebar::new() }
}

impl<'b> From<Sidebar<'b>> for View<'b> {
    fn from(mut sidebar: Sidebar<'b>) -> View<'b> {
        let style = core::mem::take(&mut sidebar.style);
        // A width the app gives replaces its own wide one (collapsed, it
        // is still narrow).
        let wide = style.width;
        super::restyle(crate::rx::view(move |cx| {
            let Sidebar { header, footer, groups, collapsed, name, id, style: _ } = sidebar;
            let collapsed = cx.flag(collapsed);
            let narrow = move |cx: &Ctx<'b>| collapsed.holds(cx);
            let colors = crate::theme::colors();
            let mut root = crate::rx::column().role(Role::Navigation).gap_4().p_2()
                .bg(colors.sidebar).border_r_1().border_color(crate::style::Sides::ALL, colors.sidebar_border)
                .style_with(move |cx, s| if narrow(cx) { s.w(crate::style::px(NARROW)) } else if let Some(w) = wide { s.w(w) } else { s.w(crate::style::px(WIDE)) });
            if let Some(name) = name { root = root.aria_label(name); }
            if let Some(header) = header { root = root.child(header); }
            let mut body = crate::rx::column().gap_4();
            for group in groups {
                let mut column = crate::rx::column().gap_1();
                if let Some(label) = group.label {
                    column = column.child(div().px_2().h_8().flex_row().items_center().text_xs().font_medium().text_color(colors.sidebar_foreground.opacity(0.7))
                        .style_with(move |cx, s| if narrow(cx) { s.hidden() } else { s })
                        .child(label.element()));
                }
                for item in group.items { column = column.child(entry(cx, item, 0, narrow)); }
                body = body.child(column);
            }
            root = root.child(body.scroll_y().min_h_0().flex_1());
            if let Some(footer) = footer { root = root.child(footer); }
            root.id = id;
            root
        }), style)
    }
}

/// An item, and under it its own items while open.
fn entry<'b>(cx: &mut Ui<'b>, item: SidebarItem<'b>, depth: usize, narrow: impl Fn(&Ctx<'b>) -> bool + Copy + 'b) -> Element<'b> {
    let SidebarItem { label, icon, active, disabled, on_click, suffix, children, open } = item;
    let colors = crate::theme::colors();
    let active = cx.flag(active);
    let has_children = !children.is_empty();
    let open: Bound<'b, bool> = cx.place(open.unwrap_or_else(|| Binding::own(false)));
    let on_click: Option<&'b dyn Fn(&mut Ui<'b>)> = match on_click { Some(f) => Some(&**cx.alloc(f)), None => None };
    let mut row = crate::rx::row().items_center().gap_2().h_8().px_2().rounded_md().text_sm()
        .role(Role::Button).aria_label(label.clone())
        .state(State::Selected, move |cx| active.holds(cx))
        .text_color(colors.sidebar_foreground)
        .style_with(move |cx, s| if active.holds(cx) { s.bg(colors.sidebar_accent).text_color(colors.sidebar_accent_foreground).font_medium() } else { s });
    if has_children { row = row.state(State::Expanded, move |cx| cx[open]); }
    if disabled {
        row = row.state(State::Disabled, |_| true).opacity(0.5);
    } else {
        row = row.focusable().cursor_pointer()
            .when(State::Hover, move |s| s.bg(colors.sidebar_accent).text_color(colors.sidebar_accent_foreground))
            .on(crate::rx::Click, move |cx, _| {
                if has_children { cx[open] = !cx[open]; }
                if let Some(f) = on_click { f(cx); }
            });
    }
    if let Some(icon) = icon { row = row.child(div().size_4().child(crate::rx::icon(icon)).flex_shrink_0()); }
    let hide_narrow = move |cx: &Ctx<'b>, s: crate::style::StyleRefinement| if narrow(cx) { s.hidden() } else { s };
    row = row.child(div().min_w_0().text_no_wrap().overflow_hidden().text_ellipsis().style_with(hide_narrow).child(label.element()).flex_1());
    if let Some(suffix) = suffix { row = row.child(div().style_with(hide_narrow).child(suffix)); }
    if has_children {
        row = row.child(div().size_4().style_with(hide_narrow)
            .child(crate::rx::show(move |cx| cx[open]).then(|_| crate::rx::icon(IconName::ChevronDown).into()).otherwise(|_| crate::rx::icon(IconName::ChevronRight).into())));
    }
    // Collapsed, the label shows as a tooltip.
    let row: View<'b> = super::display::tooltip_if(row, label, narrow);
    if !has_children { return div().child(row); }
    // Its items, indented along a line, while open and not collapsed.
    let mut under = crate::rx::column().gap_1().pl_2p5().border_l_1().border_color(crate::style::Sides::ALL, colors.sidebar_border);
    for child in children { under = under.child(entry(cx, child, depth + 1, narrow)); }
    let under = div().pl_3p5().style_with(move |cx, s| if cx[open] && !narrow(cx) { s } else { s.hidden() }).child(under);
    crate::rx::column().gap_1().child(row).child(under)
}

impl<'b> IntoView<'b> for Sidebar<'b> { fn into_view(self) -> View<'b> { self.into() } }

controls! {
    { ['b] Sidebar<'b> => id: id; label: name }
}
