use super::navigation::Search;
use super::resizable::{Metrics, Resize, resize_grip};
use super::{HasParts, PartStyles, ThemedComponent, Binding, Bound, Ctx, IntoBinding, IntoView, Prop, Ui, View, div};
use crate::style::{StyleRefinement, Styled};
use crate::a11y::{Role, State};
use crate::components::IconName;
use crate::rx::{Nested, Text};
use crate::view::arrange::{ItemBuilder, OverlayItem};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::{borrow::Cow, boxed::Box, string::String};
use alloc::vec::Vec;

/// An item in a [`Sidebar`].
pub struct SidebarItem<'b, K = ()> {
    key: Option<K>,
    keyword: Cow<'static, str>,
    label: Text,
    leading: Option<View<'b>>,
    id: Option<crate::name::NameId>,
    hidden: Option<Prop<'b, bool>>,
    active: Option<Prop<'b, bool>>,
    disabled: bool,
    on_click: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    suffix: Option<View<'b>>,
    children: Vec<SidebarItem<'b, K>>,
    open: Binding<'b, bool>,
}

impl<'b> SidebarItem<'b> {
    /// An item labelled `label`.
    pub fn new(label: impl Into<Text>) -> Self {
        SidebarItem { key: None, keyword: Cow::Borrowed(""), label: label.into(), leading: None, id: None, hidden: None, active: None, disabled: false, on_click: None, suffix: None, children: Vec::new(), open: Binding::own(false) }
    }
    // Until a value is attached, old unkeyed rows are just actions.
    fn keyed<K>(self, key: Option<K>) -> SidebarItem<'b, K> {
        SidebarItem {
            key, keyword: self.keyword, label: self.label, leading: self.leading,
            id: self.id, hidden: self.hidden, active: self.active, disabled: self.disabled,
            on_click: self.on_click, suffix: self.suffix, open: self.open,
            children: self.children.into_iter().map(|item| item.keyed(None)).collect(),
        }
    }
    /// Select this destination on activation. Its key must match the sidebar selection.
    pub fn value<K>(self, key: K) -> SidebarItem<'b, K> { self.keyed(Some(key)) }
    /// Items under it, which a click on the parent opens and closes.
    pub fn children<K>(self, children: impl IntoIterator<Item = SidebarItem<'b, K>>) -> SidebarItem<'b, K> {
        let mut parent = self.keyed(None);
        parent.children.extend(children);
        parent
    }
}

impl<'b, K> SidebarItem<'b, K> {
    /// Additional searchable words, such as an English alias for a translated label.
    pub fn keyword(mut self, words: impl Into<Cow<'static, str>>) -> Self { self.keyword = words.into(); self }
    /// An icon before its label; all that shows while the sidebar is collapsed.
    pub fn icon(self, icon: IconName) -> Self { self.leading(crate::rx::icon(icon).size_4()) }
    /// A custom leading view, also shown alone in the rail.
    pub fn leading(mut self, view: impl IntoView<'b>) -> Self { self.leading = Some(view.into_view()); self }
    /// Filter this branch out of the list and tab order, preserving its open state.
    pub fn hidden_when(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.hidden = Some(Prop::Rule(Box::new(f))); self }
    /// The active item (the page shown) while `f` holds.
    pub fn active(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.active = Some(Prop::Rule(Box::new(f))); self }
    /// Runs `f` when clicked.
    pub fn on_click(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_click = Some(Box::new(f)); self }
    /// Something at its end: a count, a badge.
    pub fn suffix(mut self, view: impl IntoView<'b>) -> Self { self.suffix = Some(view.into_view()); self }
    /// Shown, but neither clicked nor focused.
    pub fn disabled(mut self) -> Self { self.disabled = true; self }
    /// Whether its items are open, kept where the app says (else its own,
    /// starting closed).
    pub fn open(self, open: impl IntoBinding<'b, bool>) -> Self { super::Changes::with_value(self, open) }
}

/// A titled group of items in a [`Sidebar`].
pub struct SidebarGroup<'b, K = ()> {
    label: Option<Text>,
    items: Vec<SidebarItem<'b, K>>,
}

impl<'b, K> SidebarGroup<'b, K> {
    /// Items under `label`.
    pub fn new(label: impl Into<Text>) -> Self { SidebarGroup { label: Some(label.into()), items: Vec::new() } }
    /// Items under no heading.
    pub fn untitled() -> Self { SidebarGroup { label: None, items: Vec::new() } }
    /// Adds `item` to the group.
    pub fn child(mut self, item: SidebarItem<'b, K>) -> Self { self.items.push(item); self }
    /// Adds each of `items` to the group, in order.
    pub fn children(mut self, items: impl IntoIterator<Item = SidebarItem<'b, K>>) -> Self { self.items.extend(items); self }
}

/// A source of keys awaiting a label or item renderer. Attaching a renderer
/// consumes the iterator once. Each rendered row gets its source key.
#[must_use = "set label_by or render_item to build the sidebar items"]
pub struct SidebarItems<C, I> {
    container: C,
    source: I,
}

impl<C, I: IntoIterator> SidebarItems<C, I> {
    /// Show each key's typed label. Use [render_item](Self::render_item)
    /// when a destination also needs custom content or metadata.
    pub fn label_by<'b, L: Into<Text>>(self, label: impl FnMut(I::Item) -> L) -> C
    where
        I::Item: Clone,
        C: Extend<SidebarItem<'b, I::Item>>,
    {
        let mut label = label;
        self.render_item(move |key| SidebarItem::new(label(key)))
    }

    /// Render each destination, retaining the key for selection.
    pub fn render_item<'b>(mut self, mut render: impl FnMut(I::Item) -> SidebarItem<'b>) -> C
    where
        I::Item: Clone,
        C: Extend<SidebarItem<'b, I::Item>>,
    {
        self.container.extend(self.source.into_iter().map(|key| render(key.clone()).value(key)));
        self.container
    }
}

impl<'b, K: Clone + PartialEq + 'static, I: IntoIterator<Item = K>> SidebarItems<Sidebar<'b, K>, I> {
    /// Share the selected key with the application.
    pub fn selection(mut self, value: impl IntoBinding<'b, K>) -> Self {
        self.container.selected = Some(value.into_binding());
        self
    }

    /// Use this field to narrow the list of generated items.
    pub fn search(mut self, query: impl IntoBinding<'b, String>) -> Self {
        self.container = self.container.search(query);
        self
    }
}

impl<'b, K> Extend<SidebarItem<'b, K>> for SidebarGroup<'b, K> {
    fn extend<I: IntoIterator<Item = SidebarItem<'b, K>>>(&mut self, items: I) {
        self.items.extend(items);
    }
}

impl<'b, K> Extend<SidebarItem<'b, K>> for Sidebar<'b, K> {
    fn extend<I: IntoIterator<Item = SidebarItem<'b, K>>>(&mut self, items: I) {
        self.groups.push(SidebarGroup::untitled().children(items));
    }
}

impl<'b, K> SidebarGroup<'b, K> {
    /// Generate rows from these keys.
    pub fn items<I: IntoIterator<Item = K>>(self, source: I) -> SidebarItems<Self, I> {
        SidebarItems { container: self, source }
    }

    /// Add an icon to each destination already in this group.
    pub fn icon_by(mut self, mut icon: impl FnMut(K) -> IconName) -> Self where K: Clone {
        self.set_icons(&mut icon);
        self
    }

    fn set_icons(&mut self, icon: &mut impl FnMut(K) -> IconName) where K: Clone {
        for item in &mut self.items {
            if let Some(key) = &item.key {
                item.leading = Some(crate::rx::icon(icon(key.clone())).size_4().into());
            }
        }
    }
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
/// rail's width (56 pixels by default).
///
/// Docked to either edge ([`Sidebar::right`]). Below a window width
/// ([`Sidebar::overlay_below`]) it no longer pushes what is beside it:
/// it keeps a rail of its icons in the flow, and open, it is a drawer over
/// the content, with a scrim that a press dismisses as Escape does
/// ([`Sidebar::on_dismiss`]). A [`SidebarTrigger`] opens and closes it
/// from anywhere.
pub struct Sidebar<'b, K: 'static = ()> {
    parts: PartStyles<SidebarPart>,
    selected: Option<Binding<'b, K>>,
    on_select: Option<super::Change<'b, K>>,
    query: Option<Binding<'b, String>>,
    caps: crate::rx::Capabilities<'b>,
    header: Option<View<'b>>,
    empty: Option<View<'b>>,
    resize: Option<Binding<'b, f32>>,
    resize_label: Option<Text>,
    scrim_id: Option<crate::name::NameId>,
    rail: Option<Binding<'b, bool>>,
    footer: Option<View<'b>>,
    groups: Vec<SidebarGroup<'b, K>>,
    collapsed: Option<Prop<'b, bool>>,
    edge: SidebarEdge,
    overlay_below: Option<f32>,
    on_dismiss: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<K> Styled for Sidebar<'_, K> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

/// Its width open, and collapsed to its icons.
const WIDE: f32 = 256.0;
const MIN_WIDTH: f32 = 240.0;
const MAX_WIDTH: f32 = 300.0;
/// The dimensions shared by sidebars in a theme. The app's explicit width
/// takes precedence over `width`, and resizing keeps its own preferred width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidebarStyle {
    /// Default open width in logical pixels.
    pub width: f32,
    /// Preferred collapsed width in logical pixels.
    pub rail_width: f32,
    /// Default row height including its padding.
    pub item_height: f32,
    /// The radius in logical pixels, or the standard large radius.
    pub item_radius: Option<f32>,
}

impl crate::theme::ThemeExtension for SidebarStyle {
    fn derive(_: &crate::theme::Theme) -> Self {
        Self { width: WIDE, rail_width: 56.0, item_height: 40.0, item_radius: None }
    }
}

impl SidebarStyle {
    /// The preferred width for a sidebar without a width binding.
    pub fn width(mut self, value: f32) -> Self { self.width = value.clamp(MIN_WIDTH, MAX_WIDTH); self }
    /// The icon rail's width. Leave room for a centered icon and padding.
    pub fn rail_width(mut self, value: f32) -> Self { self.rail_width = value.clamp(48.0, 64.0); self }
    /// Height of every navigation item, including nested rows.
    pub fn item_height(mut self, value: f32) -> Self { self.item_height = value.max(24.0); self }
    /// Rounded corners for navigation rows, in logical pixels.
    pub fn item_radius(mut self, value: f32) -> Self { self.item_radius = Some(value.max(0.0)); self }
}

impl<K> ThemedComponent for Sidebar<'_, K> {
    type Style = SidebarStyle;
}

/// Named parts of the navigation panel. Updates to the grip leave the
/// actual separator's pointer and keyboard behavior intact.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidebarPart {
    /// Leading content above the scrolling viewport.
    Header,
    /// Pinned content below the viewport.
    Footer,
    /// Every row, including descendants.
    Item,
    /// The mark at the center of a resizable edge.
    Grip,
    /// The backdrop behind an open drawer.
    Scrim,
}

impl<K> HasParts for Sidebar<'_, K> {
    type Part = SidebarPart;
    fn parts_mut(&mut self) -> &mut PartStyles<Self::Part> { &mut self.parts }
}

impl<K> Sidebar<'_, K> {
    /// Style the header's own view.
    pub fn style_header(self, edit: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.part(SidebarPart::Header, edit)
    }
    /// Style the footer's own view.
    pub fn style_footer(self, edit: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.part(SidebarPart::Footer, edit)
    }
    /// Style each navigation row, including selected and hovered states.
    pub fn style_item(self, edit: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.part(SidebarPart::Item, edit)
    }
    /// Style the handle at the center of the draggable edge.
    pub fn style_grip(self, edit: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.part(SidebarPart::Grip, edit)
    }
}

impl<'b> Sidebar<'b> {
    /// An empty sidebar, open.
    pub fn new() -> Self { Sidebar { parts: Default::default(), selected: None, on_select: None, query: None, caps: Default::default(), header: None, empty: None, resize: None, resize_label: None, scrim_id: None, rail: None, footer: None, groups: Vec::new(), collapsed: None, edge: SidebarEdge::Left, overlay_below: None, on_dismiss: None, name: None, id: None, style: StyleRefinement::default() } }
    /// Bind the active destination. A row with a matching [value](SidebarItem::value)
    /// is selected, and activating a destination dismisses an open drawer.
    pub fn selection<K: Clone + PartialEq + 'static>(self, value: impl IntoBinding<'b, K>) -> Sidebar<'b, K> {
        self.typed(Some(value.into_binding()))
    }
    /// Bind a fixed set of destinations. Supply [SidebarItems::label_by]
    /// or [SidebarItems::render_item] to choose how the rows look.
    pub fn items<I: IntoIterator>(self, source: I) -> SidebarItems<Sidebar<'b, I::Item>, I>
    where I::Item: 'static {
        SidebarItems { container: self.typed(None), source }
    }
    fn typed<K>(self, selected: Option<Binding<'b, K>>) -> Sidebar<'b, K> {
        Sidebar {
            selected, groups: self.groups.into_iter().map(|group| SidebarGroup {
                label: group.label, items: group.items.into_iter().map(|item| item.keyed(None)).collect(),
            }).collect(),
            parts: self.parts, caps: self.caps, header: self.header, footer: self.footer, empty: self.empty,
            resize: self.resize, resize_label: self.resize_label, scrim_id: self.scrim_id,
            rail: self.rail, collapsed: self.collapsed, edge: self.edge, overlay_below: self.overlay_below,
            on_dismiss: self.on_dismiss, query: self.query, on_select: None,
            name: self.name, id: self.id, style: self.style,
        }
    }
}

impl<'b, K> Sidebar<'b, K> {
    /// Run after user activation, even when the destination is already selected.
    /// For changes only, pass an observed binding to [selection](Sidebar::selection).
    pub fn on_select(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self {
        self.on_select = Some(Box::new(f));
        self
    }
    /// Bind an external search field. The rail always shows all destinations.
    pub fn search(mut self, query: impl IntoBinding<'b, String>) -> Self {
        self.query = Some(query.into_binding());
        self
    }
    /// Add an icon to each destination already in the sidebar.
    pub fn icon_by(mut self, mut icon: impl FnMut(K) -> IconName) -> Self where K: Clone {
        for group in &mut self.groups { group.set_icons(&mut icon); }
        self
    }
    /// Additional search terms for the destinations already in the sidebar.
    pub fn search_by<L: Into<Text>>(mut self, mut label: impl FnMut(K) -> L) -> Self where K: Clone {
        for item in self.groups.iter_mut().flat_map(|g| &mut g.items) {
            if let Some(key) = &item.key {
                item.keyword = Cow::Owned(label(key.clone()).into().into_words());
            }
        }
        self
    }
    /// Add a destination to an untitled group.
    pub fn child(mut self, item: SidebarItem<'b, K>) -> Self {
        if self.groups.last().is_none_or(|group| group.label.is_some()) {
            self.groups.push(SidebarGroup::untitled());
        }
        self.groups.last_mut().unwrap().items.push(item);
        self
    }
    /// What shows at its top, above the groups.
    pub fn header(mut self, view: impl IntoView<'b>) -> Self { self.header = Some(view.into_view()); self }
    /// What shows at its bottom, below the groups.
    pub fn footer(mut self, view: impl IntoView<'b>) -> Self { self.footer = Some(view.into_view()); self }
    /// Content to display when no top-level item passes the filter.
    pub fn empty(mut self, view: impl IntoView<'b>) -> Self { self.empty = Some(view.into_view()); self }
    /// Let the user drag the inner edge, or focus it and use the arrow
    /// keys. Takes an initial width or a binding in logical pixels, clamped
    /// to 240–300. Replaces the styled width. The rail and drawer hide the
    /// handle and preserve the preferred width.
    pub fn resizable(mut self, width: impl IntoBinding<'b, f32>) -> Self {
        let width = width.into_binding();
        self.resize = Some(match (self.resize, width) {
            (Some(Binding::Heard(_, first)), Binding::Heard(source, next)) => {
                Binding::Heard(source, first).on_change(next)
            }
            (Some(Binding::Heard(_, listeners)), source) => Binding::Heard(Box::new(source), listeners),
            (_, width) => width,
        });
        self
    }
    /// Observe each width change from the keyboard or pointer. The app's
    /// own writes stay silent. On its own, enables resizing from 256 px.
    pub fn on_resize(mut self, f: impl Fn(&mut Ui<'b>, f32) + 'b) -> Self {
        let width = self.resize.unwrap_or_else(|| Binding::own(WIDE));
        self.resize = Some(width.on_change(move |cx, &value| f(cx, value)));
        self
    }
    /// Accessible name for the resize handle (defaults to the kit's Resize).
    pub fn resize_label(mut self, label: impl Into<Text>) -> Self { self.resize_label = Some(label.into()); self }
    /// Name the dismissible backdrop for automation.
    pub fn scrim_id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self {
        self.scrim_id = Some(crate::name::intern(&key));
        self
    }
    /// Bind the collapsed state to the same field as [`SidebarTrigger`].
    /// Dismissing the drawer folds it, and activating a parent on the rail
    /// opens the sidebar with that parent's items visible. Use
    /// [`Self::collapsed`] instead for a read-only rule.
    pub fn rail(mut self, collapsed: impl IntoBinding<'b, bool>) -> Self {
        self.rail = Some(collapsed.into_binding());
        self.collapsed = None;
        self
    }
    /// Adds `group` below the groups before it.
    pub fn group(mut self, group: SidebarGroup<'b, K>) -> Self { self.groups.push(group); self }
    /// Narrowed to its icons while `f` holds.
    pub fn collapsed(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.rail = None; self.collapsed = Some(Prop::Rule(Box::new(f))); self }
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

impl<K: Clone + PartialEq + 'static> super::Collection for Sidebar<'_, K> {
    type Key = K;
}

impl<'b, K: Clone + PartialEq + 'static> super::Selectable<'b> for Sidebar<'b, K> {
    type Selection = K;
    fn selection(mut self, value: impl IntoBinding<'b, K>) -> Self {
        self.selected = Some(value.into_binding());
        self
    }
}

impl<'b, K: Clone + PartialEq + 'static> super::Searchable<'b> for Sidebar<'b, K> {
    fn search(self, query: impl IntoBinding<'b, String>) -> Self { self.search(query) }
}

capabilities!([K: 'static] Sidebar<K>, caps => Focusable, Scrollable);

impl<'b, K: Clone + PartialEq + 'static> crate::rx::Component<'b> for Sidebar<'b, K> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Sidebar { parts, selected, on_select, query, mut caps, empty, resize, resize_label, scrim_id, rail, header, footer, groups, collapsed, edge, overlay_below, on_dismiss, name, id, mut style } = self;
        // A width the app gives replaces its own wide one (collapsed, it
        // is still narrow).
        let wide = style.width.take();
        let theme = cx.derive(|cx| crate::env::get(cx, crate::env::Theme).extension::<SidebarStyle>());
        let width = resize.map(|width| cx.place(width));
        let preferred = move |cx: &Ctx<'b>, width: Bound<'b, f32>| cx[width].max(MIN_WIDTH).min(MAX_WIDTH);
        let rail = rail.map(|rail| cx.place(rail));
        let root = {
            let collapsed = cx.flag(collapsed);
            // Read the viewport before layout. A bounds probe here would
            // require a second pass whenever the host window changed.
            let window = cx.derive(|cx| {
                crate::rx::env::track(cx, crate::rx::env::Env::Window);
                crate::graph::window_size().x
            });
            let drawer = overlay_below.map(|below| cx.derive(move |cx| { let w = cx[window]; w > 0.0 && w < below }));
            let narrow = move |cx: &Ctx<'b>| rail.map_or_else(|| collapsed.holds(cx), |rail| cx[rail]);
            let open_drawer = move |cx: &Ctx<'b>| drawer.is_some_and(|small| cx[small]) && !narrow(cx);
            let colors = crate::theme::colors();
            let right = edge == SidebarEdge::Right;
            let mut root = crate::rx::column().role(Role::Navigation).flex_shrink_0()
                .bg(colors.sidebar).border_color(crate::style::Sides::ALL, colors.sidebar_border)
                .style_with(move |cx, s| {
                    let s = if right { s.border_l_1() } else { s.border_r_1() };
                    let metrics = cx[theme];
                    let s = if narrow(cx) { s.w(crate::style::px(metrics.rail_width)) }
                        else if let Some(width) = width { s.w(crate::style::px(preferred(cx, width))) }
                        else if let Some(w) = wide { s.w(w) }
                        else { s.w(crate::style::px(metrics.width)) };
                    // The preferred width never exceeds MAX_WIDTH. Keep
                    // the constraint stable on wider windows without
                    // restricting caller-specified non-resizable widths.
                    let room = if width.is_some() { cx[window].min(MAX_WIDTH) } else { cx[window] };
                    let s = if room > 0.0 { s.max_w(crate::style::px(room.max(metrics.rail_width))) } else { s };
                    s.min_w(crate::style::px(metrics.rail_width))
                });
            if let Some(name) = name { root = root.aria_label(name); }
            // Keep the border and grip on the outside of the padded content.
            let mut content = crate::rx::column().gap_2().p_2().flex_1().min_h_0();
            if let Some(mut view) = header {
                if let Some(style) = parts.get(SidebarPart::Header) { view = view.styled_tops(style); }
                content = content.child(view);
            }
            let selected = selected.map(|value| cx.place(value));
            let query = query.map(|binding| {
                let field = cx.place(binding);
                cx.derive(move |cx| if narrow(cx) { Search::default() } else { Search::new(cx, &cx[field]) })
            });
            let nav = &*cx.alloc(Navigation { parts, theme, selected, on_select, query, drawer, rail });
            let mut body = crate::rx::column().gap_2();
            let mut visible = Vec::new();
            for group in groups {
                let mut column = crate::rx::column().gap_1();
                if let Some(label) = group.label {
                    column = column.role(Role::Group).aria_label(label.clone())
                        .child(div().px_2().h_7().flex_row().items_center().text_xs().font_semibold().text_color(colors.sidebar_foreground.opacity(0.8))
                            .style_with(move |cx, s| if narrow(cx) { s.hidden() } else { s })
                            .child(label.element()));
                }
                let mut filters = Vec::new();
                for item in group.items {
                    let (branch, hidden) = entry(cx, item, narrow, nav);
                    filters.push(hidden);
                    column = column.child(branch);
                }
                let any = cx.derive(move |cx| filters.iter().any(|f| !f.holds(cx)));
                visible.push(any);
                body = body.child(column.style_with(move |cx, s| if cx[any] { s } else { s.hidden() }));
            }
            if let Some(empty) = empty {
                body = body.child(div().style_with(move |cx, s| {
                    if narrow(cx) || visible.iter().any(|&any| cx[any]) { s.hidden() } else { s }
                }).child(empty));
            }
            content = content.child(caps.viewport(super::ScrollArea::new(body)).h_auto().min_h_0().flex_1());
            if let Some(mut view) = footer {
                if let Some(style) = nav.parts.get(SidebarPart::Footer) { view = view.styled_tops(style); }
                content = content.child(view);
            }
            root = root.child(content);
            if let Some(width) = width {
                use crate::style::px;
                let start = cx.input(WIDE);
                let metrics = Metrics { step: 8.0, ..Metrics::at(crate::components::Size::Medium) };
                let label = resize_label.unwrap_or_else(|| crate::strings::KitMessage::ResizeHandle.into());
                let grip = resize_grip(cx, metrics, false, right, label, nav.parts.get(SidebarPart::Grip), move |cx, action| {
                    let current = preferred(cx, width);
                    let next = match action {
                        Resize::Start => { cx[start] = current; return; }
                        Resize::Drag(delta) => cx[start] + delta,
                        Resize::Cancel => cx[start],
                        Resize::End => return,
                        Resize::Key(delta) => current + delta,
                    }.clamp(MIN_WIDTH, MAX_WIDTH);
                    if next != current { cx[width] = next; }
                }).aria_value(move |cx| Some([preferred(cx, width), MIN_WIDTH, MAX_WIDTH]));
                let line = div().w(px(1.0)).z_order(1)
                    .place(crate::rx::At::overlay(move |at| {
                        let at = at.top(px(0.0)).bottom(px(0.0));
                        if right { at.left(px(-1.0)) } else { at.right(px(-1.0)) }
                    }))
                    .style_with(move |cx, s| if narrow(cx) || open_drawer(cx) || (cx[window] > 0.0 && cx[window] < MAX_WIDTH) { s.hidden() } else { s })
                    .child(grip);
                root = root.z_order(1).child(line);
            }
            root = caps.apply(root);
            root.id = id;
            if drawer.is_none() { return root.into(); }
            // A drawer: the rail holds its place in the flow, and the panel
            // lies over the content from its edge, above a scrim that
            // covers the rest of the window.
            let on_dismiss: Option<&'b dyn Fn(&mut Ui<'b>)> = match on_dismiss { Some(f) => Some(&**cx.alloc(f)), None => None };
            let dismiss = move |cx: &mut Ui<'b>| {
                if let Some(rail) = rail { cx[rail] = true; }
                if let Some(f) = on_dismiss { f(cx); }
            };
            // In the drawer host the panel is a column child, so its
            // flexible dimension is now height. Fill the host even with one
            // item and let the viewport shrink for a long navigation tree.
            let root = root.flex_1().flex_shrink().min_h_0()
                .on(crate::rx::KeyDown, move |cx, event| if event.key == crate::events::Key::Escape && open_drawer(cx) { dismiss(cx.nested()); event.stop_propagation(); })
                .style_with(move |cx, s| {
                    if !open_drawer(cx) { return s; }
                    let at = OverlayItem::out_of_flow().top(crate::style::px(0.0)).bottom(crate::style::px(0.0));
                    let at = if right { at.right(crate::style::px(0.0)) } else { at.left(crate::style::px(0.0)) };
                    let mut s = s.z_order(2).shadow_lg();
                    s.refine(&at.into_spec().base);
                    s
                });
            let mut scrim = div().bg(crate::style::rgb(0x000000).with_alpha(0.3)).z_order(1)
                .on(crate::rx::Click, move |cx, _| dismiss(cx.nested()))
                .style_with(move |cx, s| {
                    if !open_drawer(cx) { return s.hidden(); }
                    let at = OverlayItem::out_of_flow().top(crate::style::px(0.0)).bottom(crate::style::px(0.0));
                    let at = if right { at.right(crate::style::px(0.0)) } else { at.left(crate::style::px(0.0)) };
                    let mut s = s.w(crate::style::px(cx[window]));
                    s.refine(&at.into_spec().base);
                    s
                });
            if let Some(style) = nav.parts.get(SidebarPart::Scrim) { scrim.take_app_style(style); }
            scrim.id = scrim_id;
            crate::rx::column().flex_shrink_0()
                // Open, it and its scrim stack above the content beside it.
                .style_with(move |cx, s| if drawer.is_some_and(|small| cx[small]) {
                    let s = s.w(crate::style::px(cx[theme].rail_width));
                    if open_drawer(cx) { s.z_order(1) } else { s }
                } else if width.is_some() { s.z_order(1) } else { s })
                .child(scrim).child(root)
        };
        super::restyle(root.into(), style)
    }
}

struct Navigation<'b, K: 'static> {
    parts: PartStyles<SidebarPart>,
    theme: crate::rx::Derived<'b, SidebarStyle>,
    selected: Option<Bound<'b, K>>,
    on_select: Option<super::Change<'b, K>>,
    query: Option<crate::rx::Derived<'b, Search>>,
    drawer: Option<crate::rx::Derived<'b, bool>>,
    rail: Option<Bound<'b, bool>>,
}

/// An item, and under it its own items while open.
fn entry<'b, K: Clone + PartialEq + 'static>(cx: &mut Ui<'b>, item: SidebarItem<'b, K>, narrow: impl Fn(&Ctx<'b>) -> bool + Copy + 'b, nav: &'b Navigation<'b, K>) -> (View<'b>, super::Flag<'b>) {
    let SidebarItem { key, keyword, label, leading, id, hidden, active, disabled, on_click, suffix, children, open } = item;
    let rail = nav.rail;
    let colors = crate::theme::colors();
    let key = key.map(|k| &*cx.alloc(k));
    let active = match (active, key, nav.selected) {
        (None, Some(key), Some(selected)) => super::Flag::derived(cx, move |cx| &cx[selected] == key),
        (custom, _, _) => cx.flag(custom),
    };
    let has_children = !children.is_empty();
    let mut descendants = Vec::new();
    let mut under = crate::rx::column();
    for child in children {
        let (row, flag) = entry(cx, child, narrow, nav);
        under = under.child(row);
        descendants.push(flag);
    }
    let hidden = match nav.query {
        None => cx.flag(hidden),
        Some(query) => {
            let excluded = cx.flag(hidden);
            let title = label.clone();
            super::Flag::derived(cx, move |cx| {
                if excluded.holds(cx) { return true; }
                let q = &cx[query];
                if q.is_empty() || descendants.iter().any(|flag| !flag.holds(cx)) { return false; }
                if !keyword.is_empty() && q.matches(&keyword) { return false; }
                !q.matches_label(&title)
            })
        }
    };
    // Only folders need an expansion cell. Leave leaf bindings unmounted.
    let open = has_children.then(|| cx.place(open));
    let expanded = move |cx: &Ctx<'b>| !narrow(cx)
        && (open.is_some_and(|state| cx[state]) || nav.query.is_some_and(|q| !cx[q].is_empty()));
    let on_click: Option<&'b dyn Fn(&mut Ui<'b>)> = match on_click { Some(f) => Some(&**cx.alloc(f)), None => None };
    let item_style = nav.parts.get(SidebarPart::Item);
    let mut row = crate::rx::row().items_center().gap_2().h_10().px_2().rounded_lg().text_sm()
        .role(Role::Button).aria_label(label.clone())
        .state(State::Selected, move |cx| active.holds(cx))
        .text_color(colors.sidebar_foreground)
        .when(State::FocusVisible, move |s| s.outline(2.0, colors.ring))
        .style_with(move |cx, mut s| {
            let metrics = cx[nav.theme];
            if item_style.is_none_or(|style| style.height.is_none()) {
                s = s.h(crate::style::px(metrics.item_height));
            }
            if let Some(radius) = metrics.item_radius && item_style.is_none_or(|style| style.radius.iter().all(Option::is_none)) {
                s = s.radius(crate::style::Corners::ALL, crate::style::px(radius));
            }
            if narrow(cx) { s.justify_center().px_0() } else { s }
        })
        .style_with(move |cx, s| if active.holds(cx) { s.bg(colors.sidebar_accent).text_color(colors.sidebar_accent_foreground).font_semibold() } else { s });
    row.id = id;
    if has_children { row = row.state(State::Expanded, expanded); }
    if disabled {
        row = row.state(State::Disabled, |_| true).opacity(0.5);
    } else {
        row = row.focusable().cursor_pointer()
            .when(State::Hover, move |s| s.bg(colors.sidebar_accent).text_color(colors.sidebar_accent_foreground))
            .on(crate::rx::Click, move |cx, _| {
                if let Some(open) = open {
                    if narrow(cx) && let Some(rail) = rail {
                        cx[open] = true;
                        cx[rail] = false;
                    } else {
                        cx[open] = !cx[open];
                    }
                }
                if let Some(k) = key {
                    if let Some(value) = nav.selected && &cx[value] != k { cx[value] = k.clone(); }
                    if let Some(f) = &nav.on_select { f(cx, k); }
                    if nav.drawer.is_some_and(|d| cx[d]) && let Some(rail) = rail { cx[rail] = true; }
                }
                if let Some(f) = on_click { f(cx); }
            });
    }
    if let Some(style) = item_style { row.take_app_style(style); }
    if let Some(leading) = leading {
        row = row.child(leading.flex_shrink_0());
    } else {
        row = row.child(crate::rx::icon(IconName::File).size_4()
            .style_with(move |cx, s| if narrow(cx) { s } else { s.hidden() }));
    }
    // Keep selection distinct from hover even in icon-only mode.
    row = row.child(div().w(crate::style::px(3.0)).rounded_full().bg(colors.primary).pointer_events_none()
        .place(crate::rx::At::overlay_with(move |cx, at| {
            at.left(crate::style::px(if active.holds(cx) && narrow(cx) { 1.0 } else { -7.0 })).top_2().bottom_2()
        }))
        .style_with(move |cx, s| if active.holds(cx) { s } else { s.hidden() }));
    let hide_narrow = move |cx: &Ctx<'b>, s: crate::style::StyleRefinement| if narrow(cx) { s.hidden() } else { s };
    row = row.child(label.element().min_w_0().text_no_wrap().overflow_hidden().text_ellipsis().style_with(hide_narrow).flex_1());
    if let Some(suffix) = suffix { row = row.child(suffix.hidden_unless(move |cx| !narrow(cx))); }
    if has_children {
        row = row.child(div().size_4().style_with(hide_narrow)
            .child(crate::rx::show(expanded).then(|_| crate::rx::icon(IconName::ChevronDown).into()).otherwise(|_| crate::rx::icon(IconName::ChevronRight).into())));
    }
    // A leaf already hosts its tooltip. Filter the button directly so
    // resizing the sidebar need not lay out a one-child stack per row.
    // Keep an independent box for custom item styles (e.g. flex sizing).
    let filter = move |cx: &Ctx<'b>, s: crate::style::StyleRefinement| if hidden.holds(cx) { s.hidden() } else { s };
    if !has_children && item_style.is_none() {
        return (super::display::tooltip_if(row.style_with(filter), label, narrow), hidden);
    }
    let row: View<'b> = super::display::tooltip_if(row, label, narrow);
    let branch = crate::rx::column().gap_1().child(row).style_with(filter);
    if !has_children { return (branch.into(), hidden); }
    // Its items, indented along a line, while open and not collapsed.
    let under = under.gap_1().pl_2p5().border_l_1().border_color(crate::style::Sides::ALL, colors.sidebar_border);
    let under = div().pl_3p5().style_with(move |cx, s| if expanded(cx) { s } else { s.hidden() }).child(under);
    (branch.child(under).into(), hidden)
}


controls! {
    { [K: 'static] Sidebar<K> => id: id; label: name }
    { SidebarTrigger => value(bool): collapsed; id: id; disabled: disabled; label: name }
}

controls! { { [K] SidebarItem<K> => value(bool): open; id: id } }
