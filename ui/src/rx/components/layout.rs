//! Layout and navigation: headers, tab bars, collapsibles, breadcrumbs, accordions, pagination.

#[allow(unused_imports)]
use super::*;
#[allow(unused_imports)]
use crate::rx::{IntoView, Sub};

/// A header with slots: `start` (a back button), a centered `title` (the
/// header's heading) and `end` (actions). The title stays centered in the
/// header whatever the slots hold, as GTK's `HeaderBar` keeps it.
pub struct Header<'b> { start: Option<View<'b>>, title: Option<String>, end: Option<View<'b>>, id: Option<crate::name::NameId>, style: StyleRefinement }

impl Styled for Header<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Header<'b> {
    pub fn new() -> Self { Header { start: None, title: None, end: None, id: None, style: StyleRefinement::default() } }
    /// Before the title: navigation (a back button, a menu).
    pub fn start(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.start = Some(view.into_view()); self }
    /// The title, centered: the header's heading.
    pub fn title(mut self, text: &str) -> Self { self.title = Some(String::from(text)); self }
    /// After the title: actions.
    pub fn end(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.end = Some(view.into_view()); self }
    pub fn id(mut self, key: impl crate::name::IdKey) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl Default for Header<'_> {
    fn default() -> Self { Self::new() }
}

impl<'b> From<Header<'b>> for View<'b> {
    fn from(h: Header<'b>) -> View<'b> {
        let Header { start, title, end, id, style } = h;
        // The sides share what the title leaves equally (basis 0), so the
        // title sits at the header's center.
        use crate::style::px;
        let side = || crate::rx::row().items_center().gap_2();
        let mut start_box = side().justify_start();
        if let Some(v) = start { start_box = start_box.child(v); }
        let mut end_box = side().justify_end();
        if let Some(v) = end { end_box = end_box.child(v); }
        let mut root = crate::rx::row().w_full().items_center().gap_2().px(px(8.0)).py(px(6.0)).item(start_box, |it| it.flex_1());
        if let Some(t) = title {
            root = root.child(div().role(Role::Heading(2)).font_semibold().text_no_wrap().child(label(&t)));
        }
        root = root.item(end_box, |it| it.flex_1());
        root.style.refine(&style);
        root.id = id;
        root.into()
    }
}

/// What a tab shows.
enum TabContent<'b> { Text(String), View(View<'b>), Icon(crate::components::IconName, String) }

/// A bar of tabs choosing one value of the app's type `V`, after the kit's
/// `TabBar`: Left, Right, Home and End move the choice and focus, skipping
/// disabled tabs; the chosen tab is the bar's one Tab stop.
pub struct TabBar<'b, V> {
    tabs: Vec<(V, TabContent<'b>, bool)>,
    get: Rc<dyn Fn(&Ctx) -> V + 'b>,
    set: Rc<dyn Fn(&mut Ui<'b>, V) + 'b>,
    variant: crate::components::TabVariant,
    /// Before and after the tabs, in the bar.
    prefix: Option<View<'b>>,
    suffix: Option<View<'b>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<V> Styled for TabBar<'_, V> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, V: Clone + PartialEq + 'b> TabBar<'b, V> {
    pub fn new<H: craft_reactive::PlaceMut<'static, Value = V> + ?Sized>(selected: &'b H) -> Self {
        TabBar { tabs: Vec::new(), get: Rc::new(move |cx: &Ctx| cx[selected].clone()), set: Rc::new(move |cx: &mut Ui<'b>, v: V| cx[selected] = v), variant: Default::default(), prefix: None, suffix: None, id: None, style: StyleRefinement::default() }
    }
    pub fn tab(mut self, value: V, label: &str) -> Self { self.tabs.push((value, TabContent::Text(String::from(label)), false)); self }
    /// Shown in the bar before the tabs.
    pub fn prefix(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.prefix = Some(view.into_view()); self }
    /// Shown in the bar after the tabs.
    pub fn suffix(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.suffix = Some(view.into_view()); self }
    pub fn disabled_tab(mut self, value: V, label: &str) -> Self { self.tabs.push((value, TabContent::Text(String::from(label)), true)); self }
    /// A tab labelled by a message (found by its key).
    pub fn message_tab(mut self, value: V, message: impl crate::name::Message) -> Self { self.tabs.push((value, TabContent::View(crate::rx::msg(message).into()), false)); self }
    /// A disabled tab labelled by a message.
    pub fn disabled_message_tab(mut self, value: V, message: impl crate::name::Message) -> Self { self.tabs.push((value, TabContent::View(crate::rx::msg(message).into()), true)); self }
    /// A tab showing only an icon, named `name` for assistive technology.
    pub fn icon_tab(mut self, value: V, icon: crate::components::IconName, name: &str) -> Self { self.tabs.push((value, TabContent::Icon(icon, String::from(name)), false)); self }
    pub fn pill(self) -> Self { self.with_variant(crate::components::TabVariant::Pill) }
    pub fn segmented(self) -> Self { self.with_variant(crate::components::TabVariant::Segmented) }
    pub fn with_variant(mut self, variant: crate::components::TabVariant) -> Self { self.variant = variant; self }
    pub fn id(mut self, key: impl crate::name::IdKey) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl<'b, V: Clone + PartialEq + 'b> From<TabBar<'b, V>> for View<'b> {
    fn from(bar: TabBar<'b, V>) -> View<'b> { crate::rx::view(move |cx| tab_bar(cx, bar)) }
}

fn tab_bar<'b, V: Clone + PartialEq + 'b>(cx: &mut Ui<'b>, bar: TabBar<'b, V>) -> View<'b> {
    use crate::looks::{TabPart, TabsOptions};
    let TabBar { tabs, get, set, variant, prefix, suffix, id, style } = bar;
    let look = |part| kit::<crate::looks::Tabs>(&TabsOptions { variant, part });
    let tab_look = look(TabPart::Tab);
    let values: Rc<Vec<V>> = Rc::new(tabs.iter().map(|(v, _, _)| v.clone()).collect());
    let disabled: Rc<Vec<bool>> = Rc::new(tabs.iter().map(|(_, _, off)| *off).collect());
    let refs: Rc<Vec<_>> = Rc::new(tabs.iter().map(|_| cx.node_ref()).collect());
    let index_of = { let (get, values) = (get.clone(), values.clone()); Rc::new(move |cx: &Ctx| { let v = get(cx); values.iter().position(|x| *x == v).unwrap_or(0) }) };
    // The next enabled tab from `from` in `step`'s direction, wrapping.
    let next_enabled = { let disabled = disabled.clone(); move |from: usize, step: isize| -> Option<usize> {
        let count = disabled.len() as isize;
        (1..=count).map(|k| (from as isize + step * k).rem_euclid(count) as usize).find(|&i| !disabled[i])
    } };
    let (k_index, k_set, k_values, k_refs, k_count) = (index_of.clone(), set.clone(), values.clone(), refs.clone(), tabs.len());
    let mut list = crate::rx::row().items_center().role(Role::TabList).look(&look(TabPart::List))
        .on_key_down(move |cx, event| {
            if k_count == 0 { return; }
            let current = k_index(cx.cx()).min(k_count - 1);
            let next = match event.kit_action() {
                Some(crate::keymap::KitAction::Left) => next_enabled(current, -1),
                Some(crate::keymap::KitAction::Right) => next_enabled(current, 1),
                Some(crate::keymap::KitAction::First) => next_enabled(k_count - 1, 1),
                Some(crate::keymap::KitAction::Last) => next_enabled(0, -1),
                _ => return,
            };
            if let Some(next) = next {
                k_set(cx, k_values[next].clone());
                if let Some(el) = cx[k_refs[next]] { el.focus(); }
            }
            event.stop_propagation();
        });
    for (index, (value, content, off)) in tabs.into_iter().enumerate() {
        let (i1, i2, i3, set) = (index_of.clone(), index_of.clone(), index_of.clone(), set.clone());
        let selected_style = tab_look.selected.clone();
        let mut tab = crate::rx::row().items_center().role(Role::Tab).node_ref(refs[index]).look(&tab_look)
            .state(State::Selected, move |cx| i1(cx) == index)
            .tab_stop(move |cx| i2(cx) == index)
            .style_with(move |cx, s| { let mut s = s; if i3(cx) == index { s.refine(&selected_style) } s })
            ;
        tab = match content {
            TabContent::Text(text) => tab.child(label(&text)),
            TabContent::View(view) => tab.child(view),
            TabContent::Icon(icon, name) => tab.aria_label(&name).child(crate::rx::icon(icon)),
        };
        if off {
            tab = tab.state(State::Disabled, |_| true);
            tab.style.refine(&tab_look.disabled);
        } else {
            tab = tab.focusable().cursor_pointer().on_click(move |cx| set(cx, value.clone()));
        }
        list = list.item(tab, |it| it.flex_shrink_0());
    }
    let mut root = crate::rx::row().items_center().look(&look(TabPart::Bar));
    if let Some(prefix) = prefix { root = root.child(prefix); }
    root = root.child(list);
    if let Some(suffix) = suffix { root = root.child(suffix); }
    root.style.refine(&style);
    root.id = id;
    root.into()
}

/// Content shown while a cell is true, under a trigger, after the kit's
/// `Collapsible`. The content is built in its own scope while open.
pub struct Collapsible<'b> {
    open: &'b craft_reactive::Input<'static, bool>,
    trigger: Option<View<'b>>,
    content: Option<Part<'b>>,
    style: StyleRefinement,
}

impl Styled for Collapsible<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Collapsible<'b> {
    pub fn new(open: &'b craft_reactive::Input<'static, bool>) -> Self { Collapsible { open, trigger: None, content: None, style: StyleRefinement::default() } }
    pub fn trigger(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.trigger = Some(view.into_view()); self }
    pub fn content(mut self, f: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> View<'c> + 'b) -> Self { self.content = Some(Box::new(f)); self }
}

impl<'b> From<Collapsible<'b>> for View<'b> {
    fn from(c: Collapsible<'b>) -> View<'b> {
        crate::rx::view(move |cx| {
            let Collapsible { open, trigger, content, style } = c;
            let content = cx.alloc(content);
            let mut root = div();
            if let Some(trigger) = trigger { root = root.child(crate::rx::row().items_center().child(trigger)); }
            root = root.child(crate::rx::show(move |cx| cx[open], move |cx| match content { Some(f) => f(cx), None => View::empty() }));
            root.style.refine(&style);
            root.into()
        })
    }
}

/// Where the user is, as steps they can go back to, after the kit's
/// `Breadcrumb`. The last step is the current page.
pub struct Breadcrumb<'b> { steps: Vec<(Step<'b>, Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>)>, label: Option<String>, style: StyleRefinement }

/// A breadcrumb step's text, and its icon.
struct Step<'b> { text: Option<Caption>, text_with: Option<Box<dyn Fn(&Ctx) -> String + 'b>>, icon: Option<crate::components::IconName> }

impl Styled for Breadcrumb<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Breadcrumb<'b> {
    pub fn new() -> Self { Breadcrumb { steps: Vec::new(), label: None, style: StyleRefinement::default() } }
    /// A step that goes back when clicked.
    pub fn step(mut self, text: impl Into<Caption>, on_click: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.steps.push((Step { text: Some(text.into()), text_with: None, icon: None }, Some(Box::new(on_click)))); self }
    /// A step with an icon before its text.
    pub fn icon_step(mut self, icon: crate::components::IconName, text: impl Into<Caption>, on_click: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.steps.push((Step { text: Some(text.into()), text_with: None, icon: Some(icon) }, Some(Box::new(on_click)))); self }
    /// The current page.
    pub fn current(mut self, text: impl Into<Caption>) -> Self { self.steps.push((Step { text: Some(text.into()), text_with: None, icon: None }, None)); self }
    /// The current page, its text following cells.
    pub fn current_with(mut self, f: impl Fn(&Ctx) -> String + 'b) -> Self { self.steps.push((Step { text: None, text_with: Some(Box::new(f)), icon: None }, None)); self }
    pub fn label(mut self, text: &str) -> Self { self.label = Some(String::from(text)); self }
}

impl Default for Breadcrumb<'_> {
    fn default() -> Self { Self::new() }
}

impl<'b> From<Breadcrumb<'b>> for View<'b> {
    fn from(b: Breadcrumb<'b>) -> View<'b> {
        use crate::looks::BreadcrumbPart;
        let look = |part| kit::<crate::looks::Breadcrumb>(&part);
        let (step_look, current_look, separator_look) = (look(BreadcrumbPart::Step), look(BreadcrumbPart::Current), look(BreadcrumbPart::Separator));
        let count = b.steps.len();
        let mut root = crate::rx::row().items_center().role(Role::Navigation).look(&look(BreadcrumbPart::Root));
        // Its landmark's name: the app's, else the kit's message.
        root = match b.label.as_deref() { Some(name) => root.aria_label(name), None => root.aria_label_message(crate::strings::KitMessage::Breadcrumb) };
        for (index, (Step { text, text_with, icon }, on_click)) in b.steps.into_iter().enumerate() {
            let last = index + 1 == count;
            let mut step = crate::rx::row().items_center();
            if let Some(icon) = icon { step = step.child(crate::rx::icon(icon)); }
            step = match (text, text_with) {
                (Some(t), _) => step.child(t.view()),
                (None, Some(f)) => step.child(crate::rx::text(f)),
                (None, None) => step,
            };
            step.style.refine(if last { &current_look.base } else { &step_look.base });
            if let (Some(f), false) = (on_click, last) {
                step = step.look(&step_look.interactions()).role(Role::Link).focusable().cursor_pointer().on_click(move |cx| f(cx));
            }
            root = root.child(step);
            if !last {
                root = root.child(div().look(&separator_look).child(crate::rx::icon(crate::components::IconName::ChevronRight).size(crate::style::px(14.0))));
            }
        }
        root.style.refine(&b.style);
        root.into()
    }
}

/// Sections that open and close under their headers, after the kit's
/// `Accordion`. Which are open is a cell of values of the app's type `V`;
/// one at a time unless `multiple`. Each open body is built in its own
/// scope.
pub struct Accordion<'b, V> {
    get: Rc<dyn Fn(&Ctx) -> Vec<V> + 'b>,
    set: Rc<dyn Fn(&mut Ui<'b>, Vec<V>) + 'b>,
    sections: Vec<(V, String, bool, Option<Part<'b>>)>,
    multiple: bool,
    bordered: bool,
    style: StyleRefinement,
}

impl<V> Styled for Accordion<'_, V> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, V: Clone + PartialEq + 'b> Accordion<'b, V> {
    pub fn new<H: craft_reactive::PlaceMut<'static, Value = Vec<V>> + ?Sized>(open: &'b H) -> Self {
        Accordion { get: Rc::new(move |cx: &Ctx| cx[open].clone()), set: Rc::new(move |cx: &mut Ui<'b>, v: Vec<V>| cx[open] = v), sections: Vec::new(), multiple: false, bordered: true, style: StyleRefinement::default() }
    }
    pub fn section(mut self, value: V, title: &str, content: impl for<'c> Fn(&mut crate::rx::Sub<'c, 'b>) -> View<'c> + 'b) -> Self { self.sections.push((value, String::from(title), false, Some(Box::new(content)))); self }
    pub fn disabled_section(mut self, value: V, title: &str) -> Self { self.sections.push((value, String::from(title), true, None)); self }
    pub fn multiple(mut self, multiple: bool) -> Self { self.multiple = multiple; self }
    pub fn bordered(mut self, bordered: bool) -> Self { self.bordered = bordered; self }
}

impl<'b, V: Clone + PartialEq + 'b> From<Accordion<'b, V>> for View<'b> {
    fn from(a: Accordion<'b, V>) -> View<'b> {
        crate::rx::view(move |cx| {
            use crate::looks::{AccordionOptions, AccordionPart};
            let Accordion { get, set, sections, multiple, bordered, style } = a;
            let look = |part| kit::<crate::looks::Accordion>(&AccordionOptions { bordered, part });
            let header_look = look(AccordionPart::Header);
            let count = sections.len();
            let mut root = div().look(&look(AccordionPart::Root));
            for (index, (value, title, disabled, content)) in sections.into_iter().enumerate() {
                let value: &'b V = cx.alloc(value);
                let content: &'b Option<Part<'b>> = cx.alloc(content);
                let is_open = { let get = get.clone(); Rc::new(move |cx: &Ctx| get(cx).contains(value)) };
                let (o1, o2, o3) = (is_open.clone(), is_open.clone(), is_open);
                let mut header = crate::rx::row().items_center().role(Role::Button).look(&header_look)
                    .state(State::Expanded, move |cx| o1(cx));
                if disabled {
                    header = header.state(State::Disabled, |_| true);
                    header.style.refine(&header_look.disabled);
                } else {
                    let (get, set) = (get.clone(), set.clone());
                    header = header.focusable().cursor_pointer().on_click(move |cx| {
                        let mut open = get(cx.cx());
                        if open.contains(value) { open.retain(|v| v != value); } else { if !multiple { open.clear(); } open.push(value.clone()); }
                        set(cx, open);
                    });
                }
                header = header.item(div().child(label(&title)), |it| it.flex_1())
                    .child(div().look(&look(AccordionPart::Chevron)).child(crate::rx::show(move |cx| o2(cx), |_| crate::rx::icon(crate::components::IconName::ChevronUp).into())).child(crate::rx::show(move |cx| !o3(cx), |_| crate::rx::icon(crate::components::IconName::ChevronDown).into())));
                let body_look = cx.alloc(look(AccordionPart::Body));
                let shown = { let get = get.clone(); move |cx: &Ctx| get(cx).contains(value) };
                let mut section = div().child(header).child(crate::rx::show(shown, move |cx| {
                    let inner = match content { Some(f) => f(cx), None => View::empty() };
                    div().look(body_look).child(inner).into()
                }));
                if index + 1 < count { section = section.look(&look(AccordionPart::Divider)); }
                root = root.child(section);
            }
            root.style.refine(&style);
            root.into()
        })
    }
}

/// Page numbers with previous and next, bound to a cell holding the
/// current page (from 1), after the kit's `Pagination`. Long runs of pages
/// fold into an ellipsis that jumps to the nearest hidden page.
pub struct Pagination<'b> {
    get: Rc<dyn Fn(&Ctx) -> usize + 'b>,
    set: Rc<dyn Fn(&mut Ui<'b>, usize) + 'b>,
    total_pages: usize,
    visible_pages: usize,
    label: Option<String>,
    compact: bool,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Pagination<'_> {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Pagination<'b> {
    pub fn new<H: craft_reactive::PlaceMut<'static, Value = usize> + ?Sized>(page: &'b H, total_pages: usize) -> Self {
        Pagination { get: Rc::new(move |cx: &Ctx| cx[page]), set: Rc::new(move |cx: &mut Ui<'b>, v: usize| cx[page] = v), total_pages, visible_pages: 5, label: None, compact: false, id: None, style: StyleRefinement::default() }
    }
    pub fn visible_pages(mut self, n: usize) -> Self { self.visible_pages = n; self }
    /// Previous and next only, as icon buttons (their names in tooltips).
    pub fn compact(mut self) -> Self { self.compact = true; self }
    pub fn id(mut self, key: impl crate::name::IdKey) -> Self { self.id = Some(crate::name::intern(&key)); self }
    pub fn label(mut self, text: &str) -> Self { self.label = Some(String::from(text)); self }
}

impl<'b> From<Pagination<'b>> for View<'b> {
    fn from(p: Pagination<'b>) -> View<'b> { crate::rx::view(move |cx| pagination(cx, p)) }
}

fn pagination<'b>(cx: &mut Ui<'b>, p: Pagination<'b>) -> View<'b> {
    {
        use crate::components::pagination::{PaginationItem, PaginationState};
        // The page buttons live in their rows' scopes; they write the page
        // from this one.
        let this = cx.this();
        // The page whose button takes focus once it mounts: an ellipsis
        // chosen from the keyboard is gone after its jump.
        let focus_to: &'b craft_reactive::Input<'static, Option<usize>> = cx.input(None);
        use crate::strings::{KitMessage, text as msg};
        let Pagination { get, set, total_pages, visible_pages, label: name, compact, id, style } = p;
        let state = { let get = get.clone(); Rc::new(move |cx: &Ctx| PaginationState::new(get(cx), total_pages).visible_pages(visible_pages)) };
        let nav = |previous: bool| {
            let (s1, s2, set) = (state.clone(), state.clone(), set.clone());
            let target = move |s: PaginationState| if previous { s.previous_page() } else { s.next_page() };
            let words = msg(if previous { &KitMessage::Previous } else { &KitMessage::Next });
            let icon = if previous { crate::components::IconName::ChevronLeft } else { crate::components::IconName::ChevronRight };
            let button = if compact { Button::new("").icon(icon).tooltip(&words) } else { Button::new(&words).icon(icon) };
            button.ghost().compact()
                .disabled(move |cx| target(s1(cx)).is_none())
                .on_click(move |cx| if let Some(page) = target(s2(cx.cx())) { set(cx, page) })
        };
        let (s_items, s_cur, set_page) = (state.clone(), state.clone(), set.clone());
        let pages = crate::rx::each(
            move |cx| s_items(cx).items(),
            |item: &PaginationItem| match item { PaginationItem::Page(p) => (0u8, *p), PaginationItem::Ellipsis(r) => (1u8, r.start) },
            move |row| {
                let item = row.cx.ctx()[row.item].clone();
                let (set, s_cur) = (set_page.clone(), s_cur.clone());
                match item {
                    PaginationItem::Page(page) => {
                        let s2 = s_cur.clone();
                        let slot = row.cx.node_ref();
                        row.cx.effect(move |cx| cx[focus_to] == Some(page) && cx[slot].is_some(), move |cx, now| if now {
                            if let Some(el) = cx[slot] { el.focus(); }
                            crate::rx::enter(cx.ctx(), this, move |cx| cx[focus_to] = None);
                        });
                        Button::new(&page.to_string()).compact().ghost().node_ref(slot)
                            .selected(move |cx| s2(cx).current_page() == page)
                            .on_click(move |cx| { let set = set.clone(); crate::rx::enter(cx.ctx(), this, move |cx| set(cx, page)); }).into()
                    }
                    PaginationItem::Ellipsis(hidden) => {
                        let s2 = s_cur.clone();
                        let slot = row.cx.node_ref();
                        // Named by the page it jumps to.
                        let to = { let current = s_cur(row.cx.ctx()).current_page(); if hidden.start > current { hidden.start } else { hidden.end - 1 } };
                        Button::new("").icon(crate::components::IconName::Ellipsis).part(crate::name::Part::Ellipsis(hidden.start as u32, hidden.end as u32))
                            .tooltip(&crate::strings::strip_isolates(&crate::strings::text(&crate::strings::KitMessage::Page(to))).0)
                            .node_ref(slot)
                            .compact().ghost().on_click(move |cx| {
                            let current = s2(cx.cx()).current_page();
                            let jump = if hidden.start > current { hidden.start } else { hidden.end - 1 };
                            let set = set.clone();
                            let focused = cx[slot].is_some_and(|el| el.is_focused());
                            crate::rx::enter(cx.ctx(), this, move |cx| { set(cx, jump); if focused { cx[focus_to] = Some(jump); } });
                        }).into()
                    }
                }
            },
        );
        let mut root = crate::rx::row().items_center().gap_1().role(Role::Navigation);
        // Its landmark's name: the app's, else the kit's message.
        root = match name.as_deref() { Some(name) => root.aria_label(name), None => root.aria_label_message(KitMessage::Pagination) };
        root = root.child(nav(true));
        if !compact { root = root.child(crate::rx::row().items_center().gap_1().child(pages)); }
        root = root.child(nav(false));
        root.style.refine(&style);
        root.id = id;
        root.into()
    }
}
