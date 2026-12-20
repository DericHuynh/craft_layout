use super::{Binding, Bound, Ctx, IntoBinding, IntoView, Prop, Ui, View, div};
use crate::style::{StyleRefinement, Styled};
use crate::a11y::{Role, State};
use crate::components::IconName;
use crate::rx::{Element, Nested, Text};
use crate::view::arrange::{ItemBuilder, OverlayItem};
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
    open: Binding<'b, bool>,
}

impl<'b> SidebarItem<'b> {
    /// An item labelled `label`.
    pub fn new(label: impl Into<Text>) -> Self {
        SidebarItem { label: label.into(), icon: None, active: None, disabled: false, on_click: None, suffix: None, children: Vec::new(), open: Binding::own(false) }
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
    pub fn open(self, open: impl IntoBinding<'b, bool>) -> Self { super::Changes::with_value(self, open) }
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

/// Which side of the window a [`Sidebar`] is docked to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidebarEdge {
    /// Its left (the default): its border is on its right.
    #[default]
    Left,
    /// Its right: its border is on its left.
    Right,
}

/// A sidebar.
///
/// A sidebar of navigation, after the kit's `Sidebar`: a header, groups of
/// items, a footer. An item has an icon and a label, may be the active one
/// (the page shown), may hold items of its own that open and close under
/// it, and may carry something at its end (a count). Collapsed, the
/// sidebar narrows to its icons: labels, group headings and open items
/// hide, and an item's label shows as a tooltip. Its width (256 pixels,
/// or the app's `w`) is held within the window, and never below the
/// rail's 56.
///
/// Docked to either edge ([`Sidebar::right`]). Below a window width
/// ([`Sidebar::overlay_below`]) it no longer pushes what is beside it:
/// it keeps a rail of its icons in the flow, and open, it is a drawer over
/// the content, with a scrim that a press dismisses as Escape does
/// ([`Sidebar::on_dismiss`]). A [`SidebarTrigger`] opens and closes it
/// from anywhere.
pub struct Sidebar<'b> {
    caps: crate::rx::Capabilities<'b>,
    header: Option<View<'b>>,
    footer: Option<View<'b>>,
    groups: Vec<SidebarGroup<'b>>,
    collapsed: Option<Prop<'b, bool>>,
    edge: SidebarEdge,
    overlay_below: Option<f32>,
    on_dismiss: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Sidebar<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

/// Its width open, and collapsed to its icons.
const WIDE: f32 = 256.0;
const NARROW: f32 = 56.0;

impl<'b> Sidebar<'b> {
    /// An empty sidebar, open.
    pub fn new() -> Self { Sidebar { caps: Default::default(), header: None, footer: None, groups: Vec::new(), collapsed: None, edge: SidebarEdge::Left, overlay_below: None, on_dismiss: None, name: None, id: None, style: StyleRefinement::default() } }
    /// What shows at its top, above the groups.
    pub fn header(mut self, view: impl IntoView<'b>) -> Self { self.header = Some(view.into_view()); self }
    /// What shows at its bottom, below the groups.
    pub fn footer(mut self, view: impl IntoView<'b>) -> Self { self.footer = Some(view.into_view()); self }
    /// Adds `group` below the groups before it.
    pub fn group(mut self, group: SidebarGroup<'b>) -> Self { self.groups.push(group); self }
    /// Narrowed to its icons while `f` holds.
    pub fn collapsed(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.collapsed = Some(Prop::Rule(Box::new(f))); self }
    /// Docked to `edge`.
    pub fn edge(mut self, edge: SidebarEdge) -> Self { self.edge = edge; self }
    /// Docked to the window's right.
    pub fn right(self) -> Self { self.edge(SidebarEdge::Right) }
    /// A drawer over the content while the window is narrower than `px`
    /// logical pixels, its rail kept in the flow.
    pub fn overlay_below(mut self, px: f32) -> Self { self.overlay_below = Some(px); self }
    /// Runs `f` when the drawer is dismissed (a press on its scrim, or
    /// Escape): the app collapses it.
    pub fn on_dismiss(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_dismiss = Some(Box::new(f)); self }
}

/// A button that opens and closes a [`Sidebar`]: it flips `collapsed` (the
/// cell the sidebar's [`Sidebar::collapsed`] reads) and tells assistive
/// technology whether the sidebar is open. Disabled
/// ([`Disable::disabled`](super::Disable::disabled), or inside a disabled
/// subtree), it is dimmed, out of the tab order, and a click flips
/// nothing.
pub struct SidebarTrigger<'b> {
    caps: crate::rx::Capabilities<'b>,
    collapsed: Binding<'b, bool>,
    edge: SidebarEdge,
    disabled: Option<Prop<'b, bool>>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for SidebarTrigger<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> SidebarTrigger<'b> {
    /// A trigger over `collapsed`.
    pub fn new(collapsed: impl IntoBinding<'b, bool>) -> Self {
        SidebarTrigger { caps: Default::default(), collapsed: collapsed.into_binding(), edge: SidebarEdge::Left, disabled: None, name: None, id: None, style: StyleRefinement::default() }
    }
    /// The edge of the sidebar it opens (its icon's side).
    pub fn edge(mut self, edge: SidebarEdge) -> Self { self.edge = edge; self }
}

capabilities!(SidebarTrigger, caps => Focusable, Pressable);

impl<'b> crate::rx::Component<'b> for SidebarTrigger<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let SidebarTrigger { caps, collapsed, edge, disabled, name, id, style } = self;
        let root = {
            let collapsed: Bound<'b, bool> = cx.place(collapsed);
            let disabled = cx.disabled_flag(disabled);
            let icon = match edge { SidebarEdge::Left => IconName::PanelLeft, SidebarEdge::Right => IconName::PanelRight };
            let look = super::kit::<crate::looks::Button>(&crate::looks::ButtonOptions { variant: crate::components::ButtonVariant::Ghost, outline: false, size: crate::components::Size::Medium, compact: true, icon_only: true });
            let when_disabled = look.disabled.clone();
            let mut button = div().role(Role::Button).focusable()
                .aria_label(name.unwrap_or_else(|| Text::from(crate::strings::KitMessage::ToggleSidebar)))
                .state(State::Expanded, move |cx| !cx[collapsed])
                .state(State::Disabled, move |cx| disabled.holds(cx))
                .look(&look)
                .style_with(move |cx, mut s| { if disabled.holds(cx) { s.refine(&when_disabled); } else { s = s.cursor_pointer(); } s })
                .on(crate::rx::Click, move |cx, _| if !disabled.holds(cx) { cx[collapsed] = !cx[collapsed] })
                .child(crate::rx::icon(icon));
            button.id = id;
            caps.apply_when(button, move |cx| !disabled.holds(cx))
        };
        super::restyle(root.into(), style)
    }
}


impl Default for Sidebar<'_> {
    fn default() -> Self { Sidebar::new() }
}

capabilities!(Sidebar, caps => Scrollable);

impl<'b> crate::rx::Component<'b> for Sidebar<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Sidebar { mut caps, header, footer, groups, collapsed, edge, overlay_below, on_dismiss, name, id, style } = self;
        // A width the app gives replaces its own wide one (collapsed, it
        // is still narrow).
        let wide = style.width;
        let root = {
            let collapsed = cx.flag(collapsed);
            // The window, measured by a probe over all of it that takes no
            // input: the panel is held within it, and below `overlay_below`
            // it is a drawer.
            let window = cx.bounds_cell();
            let probe = crate::rx::portal(div().pointer_events_none().bounds(window).place(crate::rx::At::overlay(|at| at.inset_0())));
            let drawer = overlay_below.map(|below| cx.derive(move |cx| { let w = cx[window].width; w > 0.0 && w < below }));
            let open_drawer = move |cx: &Ctx<'b>| drawer.is_some_and(|small| cx[small]) && !collapsed.holds(cx);
            let narrow = move |cx: &Ctx<'b>| collapsed.holds(cx);
            let colors = crate::theme::colors();
            let right = edge == SidebarEdge::Right;
            let mut root = crate::rx::column().role(Role::Navigation).gap_4().p_2()
                .bg(colors.sidebar).border_color(crate::style::Sides::ALL, colors.sidebar_border)
                .style_with(move |cx, s| {
                    let s = if right { s.border_l_1() } else { s.border_r_1() };
                    let s = if narrow(cx) { s.w(crate::style::px(NARROW)) } else if let Some(w) = wide { s.w(w) } else { s.w(crate::style::px(WIDE)) };
                    // Its width held within the window, and never below
                    // the rail (which wins in a window narrower still).
                    let room = cx[window].width;
                    let s = if room > 0.0 { s.max_w(crate::style::px(room.max(NARROW))) } else { s };
                    s.min_w(crate::style::px(NARROW))
                });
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
            root = root.child(caps.viewport(body.scroll_y()).min_h_0().flex_1());
            if let Some(footer) = footer { root = root.child(footer); }
            root = caps.apply(root);
            root.id = id;
            if drawer.is_none() { return root.child(probe).into(); }
            // A drawer: the rail holds its place in the flow, and the panel
            // lies over the content from its edge, above a scrim that
            // covers the rest of the window.
            let on_dismiss: Option<&'b dyn Fn(&mut Ui<'b>)> = match on_dismiss { Some(f) => Some(&**cx.alloc(f)), None => None };
            let dismiss = move |cx: &mut Ui<'b>| if let Some(f) = on_dismiss { f(cx) };
            let root = root
                .on(crate::rx::KeyDown, move |cx, event| if event.key == crate::events::Key::Escape && open_drawer(cx) { dismiss(cx.nested()); })
                .style_with(move |cx, s| {
                    if !open_drawer(cx) { return s; }
                    let at = OverlayItem::out_of_flow().top(crate::style::px(0.0)).bottom(crate::style::px(0.0));
                    let at = if right { at.right(crate::style::px(0.0)) } else { at.left(crate::style::px(0.0)) };
                    let mut s = s.z_order(2).shadow_lg();
                    s.refine(&at.into_spec().base);
                    s
                });
            let scrim = div().bg(crate::style::rgb(0x000000).with_alpha(0.3)).z_order(1)
                .on(crate::rx::Click, move |cx, _| dismiss(cx.nested()))
                .style_with(move |cx, s| {
                    if !open_drawer(cx) { return s.hidden(); }
                    let at = OverlayItem::out_of_flow().top(crate::style::px(0.0)).bottom(crate::style::px(0.0));
                    let at = if right { at.right(crate::style::px(0.0)) } else { at.left(crate::style::px(0.0)) };
                    let mut s = s.w(crate::style::px(cx[window].width));
                    s.refine(&at.into_spec().base);
                    s
                });
            crate::rx::column().flex_shrink_0()
                // Open, it and its scrim stack above the content beside it.
                .style_with(move |cx, s| if open_drawer(cx) { s.w(crate::style::px(NARROW)).z_order(1) } else if drawer.is_some_and(|small| cx[small]) { s.w(crate::style::px(NARROW)) } else { s })
                .child(scrim).child(root).child(probe)
        };
        super::restyle(root.into(), style)
    }
}

/// An item, and under it its own items while open.
fn entry<'b>(cx: &mut Ui<'b>, item: SidebarItem<'b>, depth: usize, narrow: impl Fn(&Ctx<'b>) -> bool + Copy + 'b) -> Element<'b> {
    let SidebarItem { label, icon, active, disabled, on_click, suffix, children, open } = item;
    let colors = crate::theme::colors();
    let active = cx.flag(active);
    let has_children = !children.is_empty();
    let open: Bound<'b, bool> = cx.place(open);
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


controls! {
    { Sidebar => id: id; label: name }
    { SidebarTrigger => value(bool): collapsed; id: id; disabled: disabled; label: name }
}

controls! { { SidebarItem => value(bool): open } }
