//! Layout and navigation: headers, tab bars, collapsibles, breadcrumbs, accordions, pagination.

#[allow(unused_imports)]
#[allow(unused_imports)]
use super::{Control, Disable};
use super::*;
#[allow(unused_imports)]
use crate::rx::{IntoView, Sub};
use crate::rx::{Input};

/// A header with slots: `start` (a back button), a centered `title` (the
/// header's heading) and `end` (actions). The title stays centered in the
/// header whatever the slots hold, as GTK's `HeaderBar` keeps it.
pub struct Header<'b> {
    metadata: crate::rx::Metadata, start: Option<View<'b>>, title: Option<View<'b>>, end: Option<View<'b>>, id: Option<crate::name::NameId>, style: StyleRefinement }

impl Styled for Header<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Header<'b> {
    /// An empty header.
    pub fn new() -> Self { Header { metadata: Default::default(), start: None, title: None, end: None, id: None, style: StyleRefinement::default() } }
    /// Before the title: navigation (a back button, a menu).
    pub fn start(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.start = Some(view.into_view()); self }
    /// The title, centered: the header's heading.
    pub fn title(mut self, text: impl Into<crate::rx::Text>) -> Self { self.title = Some(text.into().element().into()); self }
    /// Keep the header actions mounted when the active page changes.
    pub fn title_with<T: Into<crate::rx::Text>>(mut self, title: impl Fn(&Ctx<'b>) -> T + 'b) -> Self {
        self.title = Some(crate::rx::text(title).into());
        self
    }
    /// After the title: actions.
    pub fn end(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.end = Some(view.into_view()); self }
}

impl Default for Header<'_> {
    fn default() -> Self { Self::new() }
}

accessible!(Header, metadata);

impl<'b> crate::rx::Component<'b> for Header<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        let Header { metadata, start, title, end, id, style } = self;
        // The sides share what the title leaves equally (basis 0), so the
        // title sits at the header's center.
        use crate::style::px;
        let side = || crate::rx::row().items_center().gap_2();
        let mut start_box = side().justify_start();
        if let Some(v) = start { start_box = start_box.child(v); }
        let mut end_box = side().justify_end();
        if let Some(v) = end { end_box = end_box.child(v); }
        let mut root = crate::rx::row().w_full().items_center().gap_2().px(px(8.0)).py(px(6.0)).child(start_box.flex_1());
        if let Some(t) = title {
            root = root.child(div().role(Role::Heading(2)).font_semibold().min_w_0().truncate().child(t));
        }
        root = root.child(end_box.flex_1());
        root.take_app_style(&style);
        root.id = id;
        metadata.apply(root).into()
    }
}

/// What a tab shows.
enum TabContent { Text(crate::rx::Text), Icon(crate::components::IconName, crate::rx::Text) }

struct TabSpec<'b, V> {
    value: V,
    content: TabContent,
    disabled: bool,
    id: Option<crate::name::NameId>,
    tooltip: Option<crate::rx::Text>,
    href: Option<crate::url::Url<'b>>,
}

/// How a tab bar's arrow keys choose (React Aria's `keyboardActivation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activation {
    /// The arrows choose the tab they move to.
    #[default]
    Automatic,
    /// The arrows move focus alone; Enter or Space chooses the focused
    /// tab (tabs whose panels are slow to show).
    Manual,
}

/// A bar of tabs choosing one value of the app's type `V`, after the kit's
/// `TabBar` and React Aria's `Tabs`: Left and Right (Up and Down when
/// [`vertical`](Self::vertical); swapped right to left), Home and End move
/// focus, skipping disabled tabs and going round past the ends (unless
/// [`no_wrap`](Self::no_wrap)); the tab moved to is chosen, or, with
/// [`Activation::Manual`], waits for Enter or Space. The chosen tab is the
/// bar's one Tab stop.
pub struct TabBar<'b, V: 'static> {
    caps: crate::rx::Capabilities<'b>,
    tabs: Vec<TabSpec<'b, V>>,
    panels: Vec<(V, Option<crate::rx::Text>, View<'b>)>,
    value: super::Binding<'b, V>,
    variant: crate::components::TabVariant,
    /// Before and after the tabs, in the bar.
    prefix: Option<View<'b>>,
    suffix: Option<View<'b>>,
    /// The tabs go on to more lines when they do not fit.
    wrap: bool,
    orientation: crate::a11y::Orientation,
    activation: Activation,
    focus_wrap: bool,
    disabled: Option<super::Prop<'b, bool>>,
    size: Option<Size>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<V: 'static> Styled for TabBar<'_, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, V: Clone + PartialEq + 'static> TabBar<'b, V> {
    /// A tab bar bound to the cell holding the selected tab's value.
    pub fn new(selected: impl super::IntoBinding<'b, V>) -> Self {
        TabBar { caps: Default::default(), tabs: Vec::new(), panels: Vec::new(), value: selected.into_binding(), variant: Default::default(), prefix: None, suffix: None, wrap: false, orientation: crate::a11y::Orientation::Horizontal, activation: Activation::Automatic, focus_wrap: true, disabled: None, size: None, id: None, style: StyleRefinement::default() }
    }
    /// Adds a tab with `value` and a text label.
    pub fn tab(self, value: V, label: impl Into<crate::rx::Text>) -> Self { self.add_tab(value, TabContent::Text(label.into()), false) }
    /// Adds a tab that opens `href` through the application's platform when selected.
    pub fn link_tab(mut self, value: V, label: impl Into<crate::rx::Text>, href: crate::url::Url<'b>) -> Self {
        self.tabs.push(TabSpec { value, content: TabContent::Text(label.into()), disabled: false, id: None, tooltip: None, href: Some(href) });
        self
    }
    /// The content shown when this tab is selected. The panel takes its name from the tab.
    pub fn panel(mut self, value: V, content: impl crate::rx::IntoView<'b>) -> Self {
        self.panels.push((value, None, content.into_view()));
        self
    }
    /// A panel with its own accessible name.
    pub fn named_panel(mut self, value: V, label: impl Into<crate::rx::Text>, content: impl crate::rx::IntoView<'b>) -> Self {
        self.panels.push((value, Some(label.into()), content.into_view()));
        self
    }
    /// The id of the tab added last, for a test or a script to find it by
    /// (`click:#Ids::CodeTab`) whatever its label says.
    pub fn tab_id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self {
        if let Some(tab) = self.tabs.last_mut() { tab.id = Some(crate::name::intern(&key)); }
        self
    }
    /// A description shown on focus or hover, for the tab added last.
    pub fn tab_tooltip(mut self, tooltip: impl Into<crate::rx::Text>) -> Self {
        if let Some(tab) = self.tabs.last_mut() { tab.tooltip = Some(tooltip.into()); }
        self
    }
    /// Shown in the bar before the tabs.
    pub fn prefix(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.prefix = Some(view.into_view()); self }
    /// Shown in the bar after the tabs.
    pub fn suffix(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.suffix = Some(view.into_view()); self }
    /// Adds a tab that cannot be selected.
    pub fn disabled_tab(self, value: V, label: impl Into<crate::rx::Text>) -> Self { self.add_tab(value, TabContent::Text(label.into()), true) }
    /// A tab showing only an icon, named `name` for assistive technology.
    pub fn icon_tab(self, value: V, icon: crate::components::IconName, name: impl Into<crate::rx::Text>) -> Self { self.add_tab(value, TabContent::Icon(icon, name.into()), false) }

    fn add_tab(mut self, value: V, content: TabContent, disabled: bool) -> Self {
        self.tabs.push(TabSpec { value, content, disabled, id: None, tooltip: None, href: None });
        self
    }
    /// Tabs as pills.
    pub fn pill(self) -> Self { self.with_variant(crate::components::TabVariant::Pill) }
    /// Tabs as a segmented control.
    pub fn segmented(self) -> Self { self.with_variant(crate::components::TabVariant::Segmented) }
    /// The tabs go on to more lines when the bar is narrower than they are
    /// (a phone), rather than past its edge.
    pub fn wrap(mut self) -> Self { self.wrap = true; self }
    /// The tab bar's variant.
    pub fn with_variant(mut self, variant: crate::components::TabVariant) -> Self { self.variant = variant; self }
    /// The tabs run down, and Up and Down move between them
    /// (`aria-orientation="vertical"`).
    pub fn vertical(mut self) -> Self { self.orientation = crate::a11y::Orientation::Vertical; self }
    /// Whether the arrows choose the tab they move to
    /// ([`Activation::Automatic`], the default) or move focus alone.
    pub fn activation(mut self, activation: Activation) -> Self { self.activation = activation; self }
    /// The arrows stop at the first and last tabs rather than going round
    /// (React Aria's `shouldFocusWrap={false}`).
    pub fn no_wrap(mut self) -> Self { self.focus_wrap = false; self }
}

capabilities!([V: Clone + PartialEq + 'static] TabBar<V>, caps => );

impl<'b, V: Clone + PartialEq + 'static> crate::rx::Component<'b> for TabBar<'b, V> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        tab_bar(cx, self)
    }
}

#[crate::view]
fn tab_bar<'b, V: Clone + PartialEq + 'static>(cx: &mut Ui<'b>, bar: TabBar<'b, V>) {
    use crate::a11y::Orientation;
    use crate::looks::{TabPart, TabsOptions};
    use crate::rx::collection::{self, KeyOptions, LinearDelegate, Typeahead};
    let TabBar { caps, tabs, panels, value, variant, prefix, suffix, wrap, orientation, activation, focus_wrap, disabled, size, id, style } = bar;
    let size = crate::env::control_size(cx, size);
    let disabled = cx.disabled_flag(disabled);
    // At a size the bar is that tall: a segmented list's tabs sit inside
    // its padding, underlined tabs over the bar's line.
    let segmented = variant == crate::components::TabVariant::Segmented;
    let inset = match variant { crate::components::TabVariant::Segmented => 8.0, crate::components::TabVariant::Underline => 1.0, _ => 0.0 };
    let tab_height = move |size: Size| crate::style::px(size.height() - inset);
    let value = cx.place(value);
    let get = move |cx: &Ctx<'b>| cx[value].clone();

    let look = |part| kit::<crate::looks::Tabs>(&TabsOptions { variant, part });
    let tab_look = sized::maybe(look(TabPart::Tab), size, |l, size| sized::text(l.h(tab_height(size)), size).selected(|s| s.h(tab_height(size))));
    let values: &'b [V] = cx.alloc(tabs.iter().map(|tab| tab.value.clone()).collect::<Vec<V>>());
    let hrefs: &'b [_] = cx.alloc(tabs.iter().map(|tab| tab.href.clone()).collect::<Vec<_>>());
    let usable: &'b [bool] = cx.alloc(tabs.iter().map(|tab| !tab.disabled).collect::<Vec<bool>>());
    let refs: Vec<_> = tabs.iter().map(|_| cx.node_ref()).collect();
    let refs: &'b [_] = cx.alloc(refs);
    let mut panel_refs = alloc::vec![None; tabs.len()];
    let mut panel_views = Vec::new();
    let activate = move |cx: &mut Ui<'b>, index: usize| {
        if cx[value] != values[index] { cx[value] = values[index].clone(); }
        if let Some(href) = &hrefs[index] { crate::platform::platform().open_url(href); }
    };
    let typeahead: &'b core::cell::RefCell<Typeahead<usize>> = cx.alloc(core::cell::RefCell::new(Typeahead::new()));
    // The chosen tab: what every tab reads. With nothing chosen that is
    // there, the first tab that can be (React Aria's first enabled tab).
    let first = usable.iter().position(|&u| u).unwrap_or(0);
    let chosen = cx.derive(move |cx| { let v = get(cx); values.iter().position(|x| *x == v).unwrap_or(first) });
    for (value, name, content) in panels {
        let Some(index) = values.iter().position(|tab| *tab == value) else { continue };
        if panel_refs[index].is_some() { continue; }
        let target = cx.node_ref();
        panel_refs[index] = Some(target);
        let panel = div().role(Role::TabPanel).node_ref(target).child(content)
            .style_with(move |cx, s| if cx[chosen] == index { s } else { s.hidden() });
        panel_views.push(match name { Some(name) => panel.aria_label(name), None => panel.named_by_controller() });
    }
    let vertical = orientation == Orientation::Vertical;
    let list = if vertical { crate::rx::column().items_stretch() } else { crate::rx::row().items_center() };
    let mut list = sized::maybe(list.role(Role::TabList).look(&look(TabPart::List)), size.filter(|_| segmented && !vertical), |l, size| l.h(crate::style::px(size.height())))
        .disabled(move |cx| disabled.holds(cx))
        .on(crate::rx::KeyDown, move |cx, event| {
            if values.is_empty() || disabled.holds(cx) { return; }
            // The tab focus is on (the arrows go on from it), else the
            // chosen one.
            let here = refs.iter().position(|r| cx[*r].is_some_and(|el| el.is_focused())).unwrap_or(cx[chosen]);
            let rtl = super::rtl_here();
            let delegate = LinearDelegate::new(usable).orientation(orientation).rtl(rtl).along_only();
            let options = KeyOptions::stops(focus_wrap, false, rtl);
            let Some((key, modifiers)) = super::stop_key(event) else { return };
            let outcome = collection::on_stop_key(key, modifiers, &delegate, Some(here), &mut typeahead.borrow_mut(), crate::tasks::now(), &options);
            if let Some(next) = outcome.focus {
                if activation == Activation::Automatic { activate(cx, next); }
                if let Some(el) = cx[refs[next]] { el.focus(); }
            }
            if outcome.handled { event.stop_propagation(); }
        });
    if vertical { list = list.aria_orientation(Orientation::Vertical); }
    if wrap { list = list.flex_wrap().min_w_0(); }
    for (index, TabSpec { content, disabled: off, id: tab_id, tooltip, .. }) in tabs.into_iter().enumerate() {
        let selected_style = tab_look.selected.clone();
        let mut tab = crate::rx::row().items_center().role(Role::Tab).node_ref(refs[index]).look(&tab_look)
            .state(State::Selected, move |cx| cx[chosen] == index)
            .tab_stop(move |cx| cx[chosen] == index && !disabled.holds(cx))
            .state(State::Disabled, move |cx| off || disabled.holds(cx))
            .style_with(move |cx, mut s| { if cx[chosen] == index { s.refine(&selected_style) } s });
        if let Some(target) = panel_refs[index] { tab = tab.aria_controls(target); }
        if let Some(href) = &hrefs[index] { tab = tab.href(href.as_str()); }
        tab = match content {
            TabContent::Text(text) => tab.child(text.element()),
            TabContent::Icon(icon, name) => tab.aria_label(name.clone()).child(crate::rx::icon(icon)),
        };
        if off {
            tab.style.refine(&tab_look.disabled);
        } else {
            // A press, Enter or Space chooses it (with manual activation,
            // the arrows only bring focus here).
            tab = tab.focusable().cursor_pointer().on(crate::rx::Click, move |cx, _| {
                if !disabled.holds(cx) { activate(cx, index); }
            });
        }
        tab.id = tab_id;
        tab = tab.flex_shrink_0();
        list = list.child(match tooltip { Some(tip) => super::with_tooltip(tab, tip), None => tab.into() });
    }
    let mut root = if vertical { crate::rx::column() } else { crate::rx::row().items_center() }.look(&look(TabPart::Bar));
    if let Some(prefix) = prefix { root = root.child(prefix); }
    root = root.child(caps.apply(list));
    if let Some(suffix) = suffix { root = root.child(suffix); }
    if !panel_views.is_empty() {
        let mut tabs = if vertical { crate::rx::row().items_start() } else { crate::rx::column() };
        tabs = tabs.child(root);
        for panel in panel_views { tabs = tabs.child(panel); }
        root = tabs;
    }
    root.take_app_style(&style);
    root.id = id;
    root
}

/// Content shown while a cell is true, under a trigger, after the kit's
/// `Collapsible`. The content is built in its own scope while open. The
/// trigger is the app's view ([`trigger`](Self::trigger), which opens it
/// as it likes), or the kit's ([`trigger_label`](Self::trigger_label)): a
/// button that opens and closes it, read as expanded or not, with a
/// chevron that turns, in a heading (React Aria's `Disclosure`). Its open
/// content is a group named by the trigger's words.
pub struct Collapsible<'b> {
    metadata: crate::rx::Metadata,
    open: super::Binding<'b, bool>,
    trigger: Option<View<'b>>,
    trigger_id: Option<crate::name::NameId>,
    label: Option<crate::rx::Text>,
    indicator: bool,
    content: Option<Part<'b>>,
    /// The kit's trigger does nothing while it holds; the content still
    /// follows the open cell.
    disabled: Option<super::Prop<'b, bool>>,
    /// The content's name, over the trigger's words.
    panel_label: Option<crate::rx::Text>,
    /// Controls beside the kit's trigger, outside it (a menu button).
    beside: Option<View<'b>>,
    style: StyleRefinement,
}

impl Styled for Collapsible<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Collapsible<'b> {
    /// A collapsible bound to the cell that says whether it is open.
    pub fn new(open: impl super::IntoBinding<'b, bool>) -> Self { Collapsible { metadata: Default::default(), open: open.into_binding(), trigger: None, trigger_id: None, label: None, indicator: true, content: None, disabled: None, panel_label: None, beside: None, style: StyleRefinement::default() } }
    /// Its trigger does nothing while `f` holds (read as disabled); the
    /// app may still open it.
    pub fn disabled(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.disabled = Some(super::Prop::Rule(Box::new(f))); self }
    /// The open content's name, in place of the trigger's words.
    pub fn panel_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.panel_label = Some(text.into()); self }
    /// A control beside the kit's trigger, which does not open or close it.
    pub fn beside(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.beside = Some(view.into_view()); self }
    /// The view that sits above the content, such as a button.
    pub fn trigger(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.trigger = Some(view.into_view()); self }
    /// The kit's trigger, saying `text`: a press, Enter or Space opens
    /// and closes it.
    pub fn trigger_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.label = Some(text.into()); self }
    /// Name the built-in disclosure button for focus or automation.
    pub fn trigger_id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self {
        self.trigger_id = Some(crate::name::intern(&key));
        self
    }
    /// Whether the kit's trigger shows a chevron that turns as it opens
    /// (it does by default).
    pub fn show_indicator(mut self, show: bool) -> Self { self.indicator = show; self }
    /// Builds an element directly while open.
    pub fn content_element(self, build: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> Element<'c> + 'b) -> Self {
        self.content(move |cx| build(cx).into())
    }
    /// Builds the content while open.
    pub fn content(mut self, f: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> View<'c> + 'b) -> Self { self.content = Some(Box::new(f)); self }
}

accessible!(Collapsible, metadata);

impl<'b> crate::rx::Component<'b> for Collapsible<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Collapsible { metadata, open, trigger, trigger_id, label, indicator, content, disabled, panel_label, beside, style } = self;
        let open = cx.place(open);
        let content = cx.alloc(content);
        let off = cx.disabled_flag(disabled);
        let expanded = move |cx: &Ctx<'b>| cx[open];
        let mut root = div();
        if let Some(trigger) = trigger { root = root.child(crate::rx::row().items_center().child(trigger)); }
        let (panel, labelled) = (cx.node_ref(), panel_label.is_none() && label.is_some());
        let name = panel_label.or_else(|| label.clone());
        if let Some(label) = label {
            // A press, Enter or Space activates it as a button: once,
            // however long a key is held.
            let mut button = disclosure_activation(disclosure_trigger(expanded), off, move |cx| cx[open] = !cx[open])
                .gap_1()
                .text_sm().font_medium().rounded_sm()
                .aria_controls(panel)
                .style_with(move |cx, s| if off.holds(cx) { s.opacity(0.5).cursor_default() } else { s });
            button.id = trigger_id;
            if indicator {
                // Right while closed, down while open.
                use crate::components::IconName;
                button = button.child(disclosure_indicator(div().role(Role::Presentation).text_color(crate::theme::colors().muted_foreground),
                    expanded, IconName::ChevronRight, IconName::ChevronDown));
            }
            // In a heading, named by its button's words.
            let heading = div().role(Role::Heading(3)).child(button.child(label.element()));
            root = root.child(match beside {
                Some(beside) => crate::rx::row().items_center().justify_between().gap_2().child(heading).child(beside).into(),
                None => View::from(heading),
            });
        }
        let name: &'b Option<crate::rx::Text> = cx.alloc(name);
        root = root.child(disclosure_panel(expanded, content, move |_, inner| {
            match name { Some(n) => {
                let mut group = div().role(Role::Group).node_ref(panel.within()).aria_label(n.clone()).child(inner);
                if labelled { group = group.named_by_controller(); }
                group.into()
            }, None => inner }
        }));
        root.take_app_style(&style);
        metadata.apply(root)
    }
}

fn disclosure_trigger<'b>(expanded: impl Fn(&Ctx<'b>) -> bool + 'b) -> Element<'b> {
    crate::rx::row().items_center().role(Role::Button).state(State::Expanded, expanded)
}

fn disclosure_activation<'b>(trigger: Element<'b>, disabled: Flag<'b>, toggle: impl Fn(&mut Ui<'b>) + 'b) -> Element<'b> {
    trigger.focusable().cursor_pointer().state(State::Disabled, move |cx| disabled.holds(cx))
        .on(crate::rx::Click, move |cx, _| { if !disabled.holds(cx) { toggle(cx); } })
}

fn disclosure_indicator<'b>(indicator: Element<'b>, expanded: impl Fn(&Ctx<'b>) -> bool + Copy + 'b,
    closed: crate::components::IconName, open: crate::components::IconName) -> Element<'b> {
    indicator.child(crate::rx::show(move |cx| !expanded(cx)).then(move |_| crate::rx::icon(closed).into()))
        .child(crate::rx::show(expanded).then(move |_| crate::rx::icon(open).into()))
}

fn disclosure_panel<'b>(expanded: impl Fn(&Ctx<'b>) -> bool + 'b, content: &'b Option<Part<'b>>,
    wrap: impl for<'c> Fn(&mut Sub<'c, 'b>, View<'c>) -> View<'c> + 'b) -> View<'b> {
    crate::rx::show(expanded).then(move |crate::rx::Row { cx, .. }| {
        let content = content.as_ref().map_or_else(View::empty, |build| build(cx));
        wrap(cx, content)
    }).into()
}

/// Where the user is, as steps they can go back to, after the kit's
/// `Breadcrumb`. The last step is the current page.
pub struct Breadcrumb<'b> {
    caps: crate::rx::Capabilities<'b>, steps: Vec<(Step<'b>, Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>)>, label: Option<crate::rx::Text>, separator: BreadcrumbSeparator, style: StyleRefinement }

/// What stands between a breadcrumb's steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BreadcrumbSeparator {
    /// `›`
    #[default]
    Chevron,
    /// `/`
    Slash,
    /// `→`
    Arrow,
    /// `·`
    Dot,
}

/// A breadcrumb step's text, and its icon.
struct Step<'b> { text: Option<crate::rx::Text>, text_with: Option<Box<dyn Fn(&Ctx<'b>) -> crate::rx::Text + 'b>>, icon: Option<crate::components::IconName>, disabled: bool }

impl Styled for Breadcrumb<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Breadcrumb<'b> {
    /// An empty breadcrumb.
    pub fn new() -> Self { Breadcrumb { caps: Default::default(), steps: Vec::new(), label: None, separator: BreadcrumbSeparator::Chevron, style: StyleRefinement::default() } }
    /// What stands between its steps (a chevron by default).
    pub fn separator(mut self, separator: BreadcrumbSeparator) -> Self { self.separator = separator; self }
    /// A step that goes back when clicked.
    pub fn step(mut self, text: impl Into<crate::rx::Text>, on_click: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.steps.push((Step { text: Some(text.into()), text_with: None, icon: None, disabled: false }, Some(Box::new(on_click)))); self }
    /// A step with an icon before its text.
    pub fn icon_step(mut self, icon: crate::components::IconName, text: impl Into<crate::rx::Text>, on_click: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.steps.push((Step { text: Some(text.into()), text_with: None, icon: Some(icon), disabled: false }, Some(Box::new(on_click)))); self }
    /// A previous step that is not currently navigable.
    pub fn disabled_step(mut self, text: impl Into<crate::rx::Text>) -> Self { self.steps.push((Step { text: Some(text.into()), text_with: None, icon: None, disabled: true }, None)); self }
    /// The current page.
    pub fn current(mut self, text: impl Into<crate::rx::Text>) -> Self { self.steps.push((Step { text: Some(text.into()), text_with: None, icon: None, disabled: false }, None)); self }
    /// The current page, its text following cells.
    pub fn current_with<T: Into<crate::rx::Text>>(mut self, f: impl Fn(&Ctx<'b>) -> T + 'b) -> Self { self.steps.push((Step { text: None, text_with: Some(Box::new(move |cx| f(cx).into())), icon: None, disabled: false }, None)); self }
}

impl Default for Breadcrumb<'_> {
    fn default() -> Self { Self::new() }
}

capabilities!(Breadcrumb, caps => );

impl<'b> crate::rx::Component<'b> for Breadcrumb<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        use crate::looks::BreadcrumbPart;
        let look = |part| kit::<crate::looks::Breadcrumb>(&part);
        let (step_look, current_look, separator_look) = (look(BreadcrumbPart::Step), look(BreadcrumbPart::Current), look(BreadcrumbPart::Separator));
        let count = self.steps.len();
        let separator = self.separator;
        let mut list = crate::rx::row().items_center().role(Role::List).look(&look(BreadcrumbPart::Root));
        let mut root = crate::rx::div().role(Role::Navigation);
        // Its landmark's name: the app's, else the kit's message.
        root = root.aria_label(self.label.clone().unwrap_or_else(|| crate::strings::KitMessage::Breadcrumb.into()));
        for (index, (Step { text, text_with, icon, disabled }, on_click)) in self.steps.into_iter().enumerate() {
            let last = index + 1 == count;
            let mut step = crate::rx::row().items_center();
            if let Some(icon) = icon { step = step.child(crate::rx::icon(icon)); }
            step = match (text, text_with) {
                (Some(t), _) => step.child(t.element()),
                (None, Some(f)) => step.child(crate::rx::text(f)),
                (None, None) => step,
            };
            step.style.refine(if last { &current_look.base } else { &step_look.base });
            if let (Some(f), false) = (on_click, last) {
                step = step.look(&step_look.interactions()).role(Role::Link).focusable().cursor_pointer().on(crate::rx::Click, move |cx, _| f(cx));
            }
            if disabled {
                step = step.role(Role::Link).state(State::Disabled, |_| true).not_focusable("disabled breadcrumb").opacity(0.5);
            } else if last {
                step = step.role(Role::Link).aria_current(crate::a11y::CurrentKind::Page, |_| true).not_focusable("the current page is not a navigation action");
            }
            list = list.child(div().role(Role::ListItem).child(step));
            if !last {
                let mark = match separator {
                    BreadcrumbSeparator::Chevron => crate::rx::icon(crate::components::IconName::ChevronRight).size(crate::style::Axes::BOTH, crate::style::px(14.0)),
                    BreadcrumbSeparator::Arrow => crate::rx::icon(crate::components::IconName::ArrowRight).size(crate::style::Axes::BOTH, crate::style::px(14.0)),
                    BreadcrumbSeparator::Slash => crate::rx::Text::data("/").element(),
                    BreadcrumbSeparator::Dot => crate::rx::Text::data("·").element(),
                };
                list = list.child(div().look(&separator_look).role(Role::Presentation).child(mark));
            }
        }
        root.style.refine(&self.style);
        self.caps.apply(root.child(list)).into()
    }
}

/// Sections that open and close under their headers, after the kit's
/// `Accordion`. Which are open is a cell of values of the app's type `V`;
/// one at a time unless `multiple`. Each open body is built in its own
/// scope.
pub struct Accordion<'b, V: 'static> {
    metadata: crate::rx::Metadata,
    value: super::Binding<'b, Vec<V>>,
    sections: Vec<(V, crate::rx::Text, bool, Option<Part<'b>>)>,
    multiple: bool,
    bordered: bool,
    /// Every section's header disabled while it holds.
    disabled: Option<super::Prop<'b, bool>>,
    style: StyleRefinement,
}

impl<V: 'static> Styled for Accordion<'_, V> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, V: Clone + PartialEq + 'static> Accordion<'b, V> {
    /// An accordion bound to the cell holding the open sections' values.
    pub fn new(open: impl super::IntoBinding<'b, Vec<V>>) -> Self {
        Accordion { metadata: Default::default(), value: open.into_binding(), sections: Vec::new(), multiple: false, bordered: true, disabled: None, style: StyleRefinement::default() }
    }
    /// Every section's header disabled while `f` holds (React Aria's
    /// disabled `DisclosureGroup`): open sections stay open.
    pub fn disabled(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.disabled = Some(super::Prop::Rule(Box::new(f))); self }
    /// Adds a section with `value`, a title, and the content built while it is open.
    pub fn section(mut self, value: V, title: impl Into<crate::rx::Text>, content: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> View<'c> + 'b) -> Self { self.sections.push((value, title.into(), false, Some(Box::new(content)))); self }
    /// Adds a section that cannot be opened.
    pub fn disabled_section(mut self, value: V, title: impl Into<crate::rx::Text>) -> Self { self.sections.push((value, title.into(), true, None)); self }
    /// Whether more than one section can be open at once.
    pub fn multiple(mut self, multiple: bool) -> Self { self.multiple = multiple; self }
    /// A border around the accordion and between its sections (default on).
    pub fn bordered(mut self, bordered: bool) -> Self { self.bordered = bordered; self }
}

accessible!([V: Clone + PartialEq + 'static] Accordion<V>, metadata);

impl<'b, V: Clone + PartialEq + 'static> crate::rx::Component<'b> for Accordion<'b, V> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        use crate::looks::{AccordionOptions, AccordionPart};
        let Accordion { metadata, value, sections, multiple, bordered, disabled: all_off, style } = self;
        let all_off = cx.disabled_flag(all_off);
        let value = cx.place(value);
        let get = move |cx: &Ctx<'b>| cx[value].clone();
        let set = move |cx: &mut Ui<'b>, v: Vec<V>| cx[value] = v;

        let (open, set) = (cx.derive(get), cx.alloc(set));
        let look = |part| kit::<crate::looks::Accordion>(&AccordionOptions { bordered, part });
        let header_look = look(AccordionPart::Header);
        let count = sections.len();
        let mut root = div().look(&look(AccordionPart::Root));
        for (index, (value, title, disabled, content)) in sections.into_iter().enumerate() {
            let value: &'b V = cx.alloc(value);
            let content: &'b Option<Part<'b>> = cx.alloc(content);
            let is_open = cx.derive(move |cx| cx[open].contains(value));
            let expanded = move |cx: &Ctx<'b>| cx[is_open];
            let mut header = disclosure_trigger(expanded).look(&header_look);
            if disabled {
                header = header.state(State::Disabled, |_| true);
                header.style.refine(&header_look.disabled);
            } else {
                let when_off = header_look.disabled.clone();
                header = disclosure_activation(header, all_off, move |cx| {
                    let mut now = cx[open].clone();
                    if now.contains(value) { now.retain(|v| v != value); } else { if !multiple { now.clear(); } now.push(value.clone()); }
                    set(cx, now);
                }).style_with(move |cx, mut s| { if all_off.holds(cx) { s.refine(&when_off); } s });
            }
            use crate::components::IconName;
            header = header.child(div().child(title.element()).flex_1())
                .child(disclosure_indicator(div().look(&look(AccordionPart::Chevron)), expanded, IconName::ChevronDown, IconName::ChevronUp));
            let body_look = cx.alloc(look(AccordionPart::Body));
            let mut section = div().child(header).child(disclosure_panel(expanded, content, move |_, inner| div().look(body_look).child(inner).into()));
            if index + 1 < count { section = section.look(&look(AccordionPart::Divider)); }
            root = root.child(section);
        }
        root.take_app_style(&style);
        metadata.apply(root)
    }
}

/// Page numbers with previous and next, bound to a cell holding the
/// current page (from 1), after the kit's `Pagination`. Long runs of pages
/// fold into an ellipsis that jumps to the nearest hidden page.
pub struct Pagination<'b> {
    caps: crate::rx::Capabilities<'b>,
    value: super::Binding<'b, usize>,
    total_pages: usize,
    visible_pages: usize,
    label: Option<crate::rx::Text>,
    compact: bool,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Pagination<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Pagination<'b> {
    /// Pagination bound to the cell holding the current page (from 1), over `total_pages`.
    pub fn new(page: impl super::IntoBinding<'b, usize>, total_pages: usize) -> Self {
        Pagination { caps: Default::default(), value: page.into_binding(), total_pages, visible_pages: 5, label: None, compact: false, id: None, style: StyleRefinement::default() }
    }
    /// How many page buttons show before the rest fold into ellipses (default 5).
    pub fn visible_pages(mut self, n: usize) -> Self { self.visible_pages = n; self }
    /// Previous and next only, as icon buttons (their names in tooltips).
    pub fn compact(mut self) -> Self { self.compact = true; self }
}

capabilities!(Pagination, caps => );

impl<'b> crate::rx::Component<'b> for Pagination<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        pagination(cx, self)
    }
}

#[crate::view]
fn pagination<'b>(cx: &mut Ui<'b>, p: Pagination<'b>) {
    {
        use crate::components::pagination::{PaginationItem, PaginationState};
        // The page buttons live in their rows' scopes; they write the page
        // from this one.
        let this = cx.this();
        // The page whose button takes focus once it mounts: an ellipsis
        // chosen from the keyboard is gone after its jump.
        let focus_to: Input<'b, Option<usize>> = cx.input(None);
        use crate::strings::KitMessage;
        let Pagination { caps, value, total_pages, visible_pages, label: name, compact, id, style } = p;
        let value = cx.place(value);
        let get = move |cx: &Ctx<'b>| cx[value].clone();
        let set = move |cx: &mut Ui<'b>, v: usize| cx[value] = v;

        let state = cx.derive(move |cx| PaginationState::new(get(cx), total_pages).visible_pages(visible_pages));
        let set: &'b dyn Fn(&mut Ui<'b>, usize) = cx.alloc(set);
        let nav = |previous: bool| {
            let target = move |s: PaginationState| if previous { s.previous_page() } else { s.next_page() };
            let words = crate::rx::Text::from(if previous { KitMessage::Previous } else { KitMessage::Next });
            let icon = if previous { crate::components::IconName::ChevronLeft } else { crate::components::IconName::ChevronRight };
            let button = if compact { Button::blank().icon(icon).tooltip(words) } else { Button::new(words).icon(icon) };
            button.ghost().compact()
                .disabled(move |cx| target(cx[state]).is_none())
                .on_click(move |cx| if let Some(page) = target(cx[state]) { set(cx, page) })
        };
        let pages = crate::rx::for_each(move |cx| cx[state].items()).key(|item: &PaginationItem| match item { PaginationItem::Page(p) => (0u8, *p), PaginationItem::Ellipsis(r) => (1u8, r.start) }).row(move |row| {
                let item = row.cx[row.item].clone();
                match item {
                    PaginationItem::Page(page) => {
                        let slot = row.cx.node_ref();
                        row.cx.effect(move |cx| cx[focus_to] == Some(page) && cx[slot].is_some(), move |cx, now| if now {
                            if let Some(el) = cx[slot] { el.focus(); }
                            crate::rx::enter(cx, this, move |cx| cx[focus_to] = None);
                        });
                        Button::new(crate::rx::Text::data(page.to_string())).compact().ghost().node_ref(slot)
                            .selected(move |cx| cx[state].current_page() == page)
                            .on_click(move |cx| { crate::rx::enter(cx, this, move |cx| set(cx, page)); }).into()
                    }
                    PaginationItem::Ellipsis(hidden) => {
                        let slot = row.cx.node_ref();
                        // Named by the page it jumps to.
                        let to = { let current = row.cx[state].current_page(); if hidden.start > current { hidden.start } else { hidden.end - 1 } };
                        Button::blank().icon(crate::components::IconName::Ellipsis).part(crate::name::Part::Ellipsis(hidden.start as u32, hidden.end as u32))
                            .tooltip(crate::strings::KitMessage::Page(to))
                            .node_ref(slot)
                            .compact().ghost().on_click(move |cx| {
                            let current = cx[state].current_page();
                            let jump = if hidden.start > current { hidden.start } else { hidden.end - 1 };
                            let focused = cx[slot].is_some_and(|el| el.is_focused());
                            crate::rx::enter(cx, this, move |cx| { set(cx, jump); if focused { cx[focus_to] = Some(jump); } });
                        }).into()
                    }
                }
            });
        // Its controls wrap onto another line where they do not fit.
        let mut root = crate::rx::row().items_center().gap_1().flex_wrap().role(Role::Navigation);
        // Its landmark's name: the app's, else the kit's message.
        root = root.aria_label(name.clone().unwrap_or_else(|| KitMessage::Pagination.into()));
        root = root.child(nav(true));
        if !compact { root = root.child(crate::rx::row().items_center().gap_1().child(pages)); }
        root = root.child(nav(false));
        root.take_app_style(&style);
        root = caps.apply(root);
        root.id = id;
        root
    }
}

controls! {
    { Collapsible => value(bool): open }
    { [V: Clone + PartialEq + 'static] Accordion<V> => value(Vec<V>): value }
    { Breadcrumb => label: label }
    { Header => id: id }
    { [V: Clone + PartialEq + 'static] TabBar<V> => value(V): value; id: id; size: size; disabled: disabled }
    { Pagination => value(usize): value; id: id; label: label }
}

/// A box whose height follows its width at a fixed ratio, after GPUI-Kit's
/// `AspectRatio`: as wide as its parent unless styled otherwise. Its child
/// covers it, clipped at its edges, or with [`contain`](Self::contain)
/// sits whole in its middle.
pub struct AspectRatio<'b> {
    metadata: crate::rx::Metadata, ratio: f32, child: Option<View<'b>>, contain: bool, style: StyleRefinement }

impl Styled for AspectRatio<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> AspectRatio<'b> {
    /// A box `ratio` times as wide as it is tall (`16.0 / 9.0`).
    pub fn new(ratio: f32) -> Self { AspectRatio { metadata: Default::default(), ratio, child: None, contain: false, style: StyleRefinement::default() } }
    /// As wide as it is tall.
    pub fn square() -> Self { Self::new(1.0) }
    /// 16 by 9, as video is.
    pub fn video() -> Self { Self::new(16.0 / 9.0) }
    /// 4 by 3, as photographs and older screens are.
    pub fn standard() -> Self { Self::new(4.0 / 3.0) }
    /// 3 by 4: taller than it is wide.
    pub fn portrait() -> Self { Self::new(3.0 / 4.0) }
    /// 21 by 9, as cinema is.
    pub fn ultrawide() -> Self { Self::new(21.0 / 9.0) }
    /// What it frames.
    pub fn child(mut self, view: impl IntoView<'b>) -> Self { self.child = Some(view.into_view()); self }
    /// The child keeps its own size, at most the box's, in the box's
    /// middle, rather than covering it.
    pub fn contain(mut self) -> Self { self.contain = true; self }
}

accessible!(AspectRatio, metadata);

impl<'b> crate::rx::Component<'b> for AspectRatio<'b> {
    fn view(self, _: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> { self.into_component_view() }

    fn into_component_view(self) -> View<'b> {
        let mut root = crate::rx::row().w_full().aspect_ratio(self.ratio).overflow_hidden().items_center().justify_center();
        if let Some(child) = self.child {
            root = root.child(if self.contain { child.max_w_full().max_h_full() } else { child.size_full() });
        }
        root.take_app_style(&self.style);
        self.metadata.apply(root).into()
    }
}
