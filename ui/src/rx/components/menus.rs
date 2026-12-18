//! Menus: popup, dropdown and context menus, submenus, the menu bar.

#[allow(unused_imports)]
#[allow(unused_imports)]
use super::{Control, Disable};
use super::*;
#[allow(unused_imports)]
use crate::rx::{IntoView, Sub};
use crate::rx::{Input};

enum Entry<'b> {
    Item { label: crate::rx::Text, on_click: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>, disabled: bool, checked: Option<Box<dyn Fn(&Ctx<'b>) -> bool + 'b>>, radio: bool, action: Option<(crate::name::NameId, Option<crate::keymap::Shortcut>)>, extra: ItemExtra },
    /// An item that opens a menu beside it.
    Submenu { label: crate::rx::Text, menu: PopupMenu<'b> },
    Separator,
    Label(crate::rx::Text),
}

/// A menu's entries, after the kit's `PopupMenu`.
pub struct PopupMenu<'b> { entries: Vec<Entry<'b>>, min_width: f32 }

impl<'b> PopupMenu<'b> {
    /// An empty menu.
    pub fn new() -> Self { PopupMenu { entries: Vec::new(), min_width: 160.0 } }
    /// An item that runs `f` and closes the menu.
    pub fn item(mut self, label: impl Into<crate::rx::Text>, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.entries.push(Entry::Item { label: label.into(), on_click: Some(Box::new(f)), disabled: false, checked: None, radio: false, action: None, extra: ItemExtra::default() }); self }
    /// An item that is checked or not on its own (`menuitemcheckbox`),
    /// shown checked while `checked` holds.
    pub fn check_item(mut self, label: impl Into<crate::rx::Text>, checked: impl Fn(&Ctx<'b>) -> bool + 'b, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.entries.push(Entry::Item { label: label.into(), on_click: Some(Box::new(f)), disabled: false, checked: Some(Box::new(checked)), radio: false, action: None, extra: ItemExtra::default() }); self }
    /// One of a group of items of which one is checked (`menuitemradio`),
    /// shown checked while `checked` holds: a choice made from a menu
    /// (a view's sort order).
    pub fn radio_item(mut self, label: impl Into<crate::rx::Text>, checked: impl Fn(&Ctx<'b>) -> bool + 'b, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.entries.push(Entry::Item { label: label.into(), on_click: Some(Box::new(f)), disabled: false, checked: Some(Box::new(checked)), radio: true, action: None, extra: ItemExtra::default() }); self }
    /// An item that opens `build`'s menu beside it: on hover, Right, Enter
    /// or Space; Left or Escape close it and return to the item. Choosing
    /// an item inside closes every menu. At the window's edge it opens on
    /// the other side.
    pub fn submenu(mut self, label: impl Into<crate::rx::Text>, build: impl FnOnce(PopupMenu<'b>) -> PopupMenu<'b>) -> Self {
        self.entries.push(Entry::Submenu { label: label.into(), menu: build(PopupMenu::new()) });
        self
    }
    /// An item shown but not clickable.
    pub fn disabled_item(mut self, label: impl Into<crate::rx::Text>) -> Self { self.entries.push(Entry::Item { label: label.into(), on_click: None, disabled: true, checked: None, radio: false, action: None, extra: ItemExtra::default() }); self }
    /// An item that runs `action` (`keymap::Action`) and shows its
    /// shortcut, after the kit's `MenuItem::action`.
    pub fn action_item(mut self, label: impl Into<crate::rx::Text>, action: impl crate::keymap::Action) -> Self {
        let shortcut = crate::keymap::shortcut_for(action.clone());
        self.entries.push(Entry::Item { label: label.into(), on_click: None, disabled: false, checked: None, radio: false, action: Some((crate::name::intern(&action), shortcut)), extra: ItemExtra::default() });
        self
    }
    /// An item named by its action's own words ([`NamedAction`](crate::rx::NamedAction)),
    /// running it and showing its shortcut.
    pub fn action_of(self, action: impl crate::rx::NamedAction) -> Self { let label = action.label(); self.action_item(label, action) }
    /// An item built with [`MenuItem`]: an icon, a shortcut hint, a name
    /// for assistive technology.
    pub fn entry(mut self, item: MenuItem<'b>) -> Self {
        let MenuItem { label, on_click, disabled, icon, shortcut, name, destructive } = item;
        self.entries.push(Entry::Item { label, on_click, disabled, checked: None, radio: false, action: None, extra: ItemExtra { icon, shortcut, name, destructive } });
        self
    }
    /// A line between groups of items. One that would lead the menu,
    /// follow another or follow a heading is dropped, as is one left last
    /// (see [`is_empty`](Self::is_empty)): a menu built from optional
    /// groups need not track which of them ended up present.
    pub fn separator(mut self) -> Self {
        if !matches!(self.entries.last(), None | Some(Entry::Separator | Entry::Label(_))) { self.entries.push(Entry::Separator); }
        self
    }
    /// A heading over the items after it; it cannot be chosen. One left
    /// last, with no items after it (a trailing group that turned out
    /// empty), is dropped.
    pub fn label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.entries.push(Entry::Label(text.into())); self }
    /// The menu's minimum width (default 160 pixels).
    pub fn min_width(mut self, width: crate::style::Px) -> Self { self.min_width = width.0; self }
    /// Whether it has no items (headings and separators alone count as
    /// none): such a menu does not open.
    pub fn is_empty(&self) -> bool { self.shown().is_empty() }
    /// The entries it shows: up to its last item, so the separators and
    /// headings of a trailing group that turned out empty are dropped.
    fn shown(&self) -> &[Entry<'b>] {
        let end = self.entries.iter().rposition(|e| matches!(e, Entry::Item { .. } | Entry::Submenu { .. })).map_or(0, |at| at + 1);
        &self.entries[..end]
    }
}

/// What an item has beyond its label and click.
#[derive(Default, Clone)]
struct ItemExtra {
    icon: Option<crate::components::IconName>,
    /// Shown at the end; it does not bind the keys (see `action_item`).
    shortcut: Option<crate::keymap::Shortcut>,
    /// What assistive technology reads instead of the label.
    name: Option<crate::rx::Text>,
    /// It destroys something: in the danger color.
    destructive: bool,
}

/// A menu item with more than a label, after the kit's `MenuItem`, for
/// [`PopupMenu::entry`].
pub struct MenuItem<'b> {
    label: crate::rx::Text,
    on_click: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    disabled: bool,
    icon: Option<crate::components::IconName>,
    shortcut: Option<crate::keymap::Shortcut>,
    name: Option<crate::rx::Text>,
    destructive: bool,
}

impl<'b> MenuItem<'b> {
    /// An item showing `label`.
    pub fn new(label: impl Into<crate::rx::Text>) -> Self { MenuItem { label: label.into(), on_click: None, disabled: false, icon: None, shortcut: None, name: None, destructive: false } }
    /// Runs `f` when the item is chosen; the menu then closes.
    pub fn on_click(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.on_click = Some(Box::new(f)); self }
    /// Shows the item but makes it unclickable.
    pub fn disabled(mut self, disabled: bool) -> Self { self.disabled = disabled; self }
    /// An icon before the label.
    pub fn icon(mut self, icon: crate::components::IconName) -> Self { self.icon = Some(icon); self }
    /// A shortcut hint at the end of the row (none for `None`, so
    /// `ContextKeymap::shortcut_for(action)` passes straight in).
    pub fn shortcut(mut self, keys: impl Into<Option<crate::keymap::Shortcut>>) -> Self { self.shortcut = keys.into(); self }
    /// The hint of the shortcut the app's keymap binds `action` to
    /// (`keymap::shortcut_for`), if any; it does not run the action (see
    /// `PopupMenu::action_item`).
    pub fn shortcut_for(self, action: impl crate::keymap::Action) -> Self { self.shortcut(crate::keymap::shortcut_for(action)) }
    /// What assistive technology reads instead of the label.
    pub fn accessibility_label(mut self, text: impl Into<crate::rx::Text>) -> Self { self.name = Some(text.into()); self }
    /// It destroys something (Delete, Remove): shown in the danger color.
    pub fn destructive(mut self) -> Self { self.destructive = true; self }
}

impl Default for PopupMenu<'_> {
    fn default() -> Self { Self::new() }
}

/// A trigger that opens a menu below it, after the kit's `DropdownMenu`.
pub struct DropdownMenu<'b> { trigger: Option<View<'b>>, menu: PopupMenu<'b>, open: Option<super::Binding<'b, bool>>, id: Option<crate::name::NameId>, style: StyleRefinement }

/// Styles the box around its trigger (the menu opens under it).
impl<'b> Styled for DropdownMenu<'b> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> DropdownMenu<'b> {
    /// A dropdown with no trigger and an empty menu.
    pub fn new() -> Self { DropdownMenu { trigger: None, menu: PopupMenu::new(), open: None, id: None, style: StyleRefinement::default() } }
    /// Whether its menu is open, kept where the app says: the app reads
    /// it, and writes it to open or close the menu.
    pub fn open(mut self, open: impl super::IntoBinding<'b, bool>) -> Self { self.open = Some(open.into_binding()); self }
    /// The view that opens the menu when clicked, such as a button.
    pub fn trigger(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.trigger = Some(view.into_view()); self }
    /// Builds the menu's entries.
    pub fn menu(mut self, build: impl FnOnce(PopupMenu<'b>) -> PopupMenu<'b>) -> Self { self.menu = build(self.menu); self }
}

impl Default for DropdownMenu<'_> {
    fn default() -> Self { Self::new() }
}

impl<'b> From<DropdownMenu<'b>> for View<'b> {
    fn from(mut d: DropdownMenu<'b>) -> View<'b> {
        let style = core::mem::take(&mut d.style);
        super::restyle(crate::rx::view(move |cx| {
            let DropdownMenu { trigger, menu, open, id, style: _ } = d;
            let open = cx.bound_or(open, false);
            let dismissed_by = cx.input(None::<u64>);
            let anchor = cx.node_ref();
            let panel_ref = cx.node_ref();
            // A menu with no items does not open.
            let empty = menu.is_empty();
            let menu = cx.alloc(menu);
            // The items' actions are this scope's: they run here, re-entered
            // from the panel's.
            let this = cx.this();
            let from_end = cx.input(false);
            // Its button opens a menu, and says whether it is open (React
            // Aria's `MenuTrigger`: `aria-haspopup`, `aria-expanded`).
            let mut root = div().node_ref(anchor).lend_to_control().aria_haspopup(crate::a11y::Popup::Menu).aria_controls(panel_ref).state(State::Expanded, move |cx| cx[open]).on(crate::rx::Click, move |cx, _| {
                if empty { return; }
                let press = crate::events::current_press();
                if press.is_some() && cx[dismissed_by] == press { return; }
                let now = !cx[open];
                if now && cx[from_end] { cx[from_end] = false; }
                cx[open] = now;
            })
            // Down or Up on the trigger opens it, as a native menu button:
            // Down with its first item focused, Up with its last.
            .on(crate::rx::KeyDown, move |cx, event| {
                let action = event.kit_action();
                if matches!(action, Some(crate::keymap::KitAction::Down | crate::keymap::KitAction::Up)) && !cx[open] && !empty {
                    cx[from_end] = action == Some(crate::keymap::KitAction::Up);
                    cx[open] = true;
                    event.stop_propagation();
                }
            });
            if let Some(trigger) = trigger { root = root.child(trigger); }
            root = root.child(crate::rx::show(move |cx| cx[open] && !empty).presence(crate::motion::Motion::Fast).then(move |crate::rx::Row { cx, presence: shown, .. }| {
                let close: crate::rx::Callback<'_, '_> = cx.alloc(crate::rx::callback(move |cx| cx[open] = false));
                crate::rx::portal(menu_panel(cx, menu, this, MenuAnchor::Element(anchor.within()), open, dismissed_by.within(), close, shown, None, None, Some(from_end.within()), Some(panel_ref.within())))
            }));
            root.id = id;
            root
        }), style)
    }
}

/// A menu's panel: `menu`'s entries, whose actions run in `this` (the
/// scope that owns the menu, `'b`); everything the panel itself holds
/// lives as long as it does (`'c`), so a submenu's panel is built the same
/// way, one level down.
#[crate::view]
fn menu_panel<'c, 'p, 'b: 'c, 'o: 'c>(
    cx: &mut crate::rx::Sub<'c, 'p>,
    menu: &'b PopupMenu<'b>,
    this: Option<crate::rx::Scope<'b>>,
    anchor: MenuAnchor<'c>,
    open: super::Bound<'o, bool>,
    dismissed_by: Input<'c, Option<u64>>,
    close: &'c dyn for<'x> Fn(&mut crate::rx::Sub<'x, 'o>),
    shown: crate::rx::Presence<'c>,
    parent: Option<Parent<'c>>,
    sideways: Option<&'c dyn for<'x> Fn(&mut crate::rx::Sub<'x, 'o>, isize)>,
    from_end: Option<Input<'c, bool>>,
    panel_ref: Option<Input<'c, Option<crate::view::ElementRef>>>,
) {
    use crate::looks::ListPart;
    let look = |part| kit::<crate::looks::List>(&part);
    let row_look = look(ListPart::MenuItem);
    // The panel's items, kept in its scope: whether each takes focus, and
    // its element.
    let enabled: Vec<bool> = menu.shown().iter().filter_map(|e| match e {
        Entry::Item { disabled, .. } => Some(!*disabled),
        Entry::Submenu { .. } => Some(true),
        _ => None,
    }).collect();
    let enabled: &'c [bool] = cx.alloc(enabled);
    // Each item's words, as typing finds it.
    let words: Vec<String> = menu.shown().iter().filter_map(|e| match e {
        Entry::Item { label, .. } | Entry::Submenu { label, .. } => Some(label.words()),
        _ => None,
    }).collect();
    let words: &'c [String] = cx.alloc(words);
    let refs: Vec<_> = enabled.iter().map(|_| cx.node_ref()).collect();
    let refs: &'c [_] = cx.alloc(refs);
    let typeahead: &'c core::cell::RefCell<crate::rx::collection::Typeahead<usize>> = cx.alloc(core::cell::RefCell::new(crate::rx::collection::Typeahead::new()));
    let rtl = super::rtl_here();
    let delegate = move || crate::rx::collection::LinearDelegate::new(enabled).along_only();
    let focus = move |cx: &Ctx<'c>, i: usize| if let Some(el) = cx[refs[i]] { el.focus(); };
    // Opened from the keyboard, a submenu's first item takes focus.
    if let Some(Parent { by_key, .. }) = parent && let Some(first) = crate::rx::collection::Delegate::first(&delegate()) {
        let r = refs[first];
        cx.effect(move |cx| cx[by_key] && cx[r].is_some(), move |cx, go| if go { if let Some(el) = cx[r] { el.focus(); } });
    }
    // Opened by Up on its trigger, its last item takes focus (React Aria's
    // `autoFocus: 'last'`).
    // The last item is then the menu's Tab stop, which an opening menu
    // focuses.
    let last = crate::rx::collection::Delegate::last(&delegate());
    let entry_at = move |cx: &Ctx<'c>, at: usize| last == Some(at) && from_end.is_some_and(|f| cx[f]);
    // The way into a submenu and back out of it: Right and Left, the other
    // way round right to left.
    let (back, on) = if rtl { (crate::keymap::KitAction::Right, crate::keymap::KitAction::Left) } else { (crate::keymap::KitAction::Left, crate::keymap::KitAction::Right) };
    // The submenus open here: hovering another item closes them.
    let subs: &'c core::cell::RefCell<Vec<Input<'c, bool>>> = cx.alloc(core::cell::RefCell::new(Vec::new()));
    let mut panel = div().part(crate::name::Part::Content).role(Role::Menu).focus_scope().look(&kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Menu)).p_1()
        .min_w(crate::style::px(menu.min_width))
        .on(crate::rx::Dismiss, move |cx, _| { cx[dismissed_by] = crate::events::current_press(); cx[open] = false; })
        .on(crate::rx::KeyDown, move |cx, event| {
            let current = refs.iter().position(|r| cx[*r].is_some_and(|el| el.is_focused()));
            match event.kit_action() {
                Some(crate::keymap::KitAction::FocusNext | crate::keymap::KitAction::FocusPrevious) => { close(cx.nested()); event.stop_propagation(); return; }
                // Left (Right, right to left) leaves a submenu for the item
                // that opened it.
                Some(a) if a == back && let Some(Parent { item, .. }) = parent => {
                    cx[open] = false;
                    if let Some(el) = cx[item] { el.focus(); }
                    event.stop_propagation();
                    return;
                }
                // In a menu bar's menu, Left and Right open the next menu.
                Some(a) if (a == back || a == on) && let Some(f) = sideways => {
                    f(cx.nested(), if a == on { 1 } else { -1 });
                    event.stop_propagation();
                    return;
                }
                _ => {}
            }
            // The arrows, Home, End and typing, as React Aria's menu moves
            // focus: past disabled items, round past the ends.
            let text = |i: usize| words[i].clone();
            let delegate = delegate().text(&text);
            let options = crate::rx::collection::KeyOptions::stops(true, true, rtl);
            let Some((key, modifiers)) = super::stop_key(event) else { return };
            let outcome = crate::rx::collection::on_stop_key(key, modifiers, &delegate, current, &mut typeahead.borrow_mut(), crate::tasks::now(), &options);
            if let Some(t) = outcome.focus { focus(cx, t); }
            if outcome.handled { event.stop_propagation(); }
        });
    if let Some(slot) = panel_ref { panel = panel.node_ref(slot); }
    panel = match anchor {
        MenuAnchor::Element(to) => panel.place(crate::rx::At::anchored(to, crate::graph::Placement::BottomStart).gap(crate::style::px(4.0))),
        MenuAnchor::Point(at) => panel.place(crate::rx::At::at_point(at, crate::graph::Placement::BottomStart)),
        MenuAnchor::Beside(to) => panel.place(crate::rx::At::anchored(to, crate::graph::Placement::RightStart).gap(crate::style::px(4.0))),
    };
    // A menu taller than the window fits it and scrolls: its last item
    // stays reachable.
    panel = panel.max_h(crate::style::relative(1.0)).overflow_y_scroll();
    let mut index = 0;
    for entry in menu.shown() {
        match entry {
            // A separator in a menu, as WAI-ARIA's: read as one, not chosen.
            Entry::Separator => panel = panel.child(div().role(Role::Separator).look(&look(ListPart::Separator))),
            Entry::Label(text) => panel = panel.child(div().look(&look(ListPart::Label)).child(text.element())),
            Entry::Item { label: text, on_click, disabled, checked, radio, action, extra } => {
                let at = index;
                index += 1;
                // The pointer over a row moves the highlight (focus) onto
                // it, a disabled one's too, as WAI-ARIA's menu has it: Enter
                // there runs nothing, where the row the pointer left would
                // have run. The arrows still pass disabled rows over.
                // A checked item is a menu item checkbox, or one of a group
                // of radios (WAI-ARIA's `menuitemcheckbox`, `menuitemradio`).
                let role = match (checked.is_some(), *radio) { (false, _) => Role::MenuItem, (true, false) => Role::MenuItemCheckbox, (true, true) => Role::MenuItemRadio };
                let mut row = crate::rx::row().items_center().role(role).node_ref(refs[at])
                    .on(crate::rx::Hover, move |cx, &over| if over {
                        if let Some(el) = cx[refs[at]] { el.focus(); }
                        for open in subs.borrow().iter() { if cx[*open] { cx[*open] = false; } }
                    });
                row.style.refine(&row_look.base);
                if let Some(checked) = checked {
                    row = row.state(State::Checked, move |cx| checked(crate::rx::outer(cx)))
                        .child(div().size_4().child(crate::rx::show(move |cx| checked(crate::rx::outer(cx))).then(|_| crate::rx::icon(crate::components::IconName::Check).into())).flex_shrink_0());
                }
                if *disabled {
                    row = row.state(State::Disabled, |_| true);
                    row.style.refine(&row_look.disabled);
                } else {
                    row = row.focusable().tab_stop(move |cx| entry_at(cx, at)).cursor_pointer().look(&row_look.interactions())
                        .on(crate::rx::Click, move |cx, _| {
                            if let Some((name, _)) = action && !crate::rx::enabled(cx, *name) { return; }
                            close(cx.nested());
                            if let Some(f) = on_click { crate::rx::enter(cx, this, |cx| f(cx)); }
                            if let Some((name, _)) = action { crate::rx::queue_action(*name); }
                        });
                    // An action's item is disabled while it is unavailable.
                    if let Some((name, _)) = *action {
                        let dim = row_look.disabled.clone();
                        row = row.state(State::Disabled, move |cx| !crate::rx::enabled(cx, name)).when(State::Disabled, move |mut s| { s.refine(&dim); s });
                    }
                }
                // Its icon and label in the danger color, over the row's
                // own (a highlight's too).
                let danger = extra.destructive && !*disabled;
                let tint = move |el: crate::rx::Element<'c>| if danger { el.text_color(crate::theme::colors().danger) } else { el };
                if let Some(icon) = extra.icon {
                    row = row.child(tint(div().size_4().child(crate::rx::icon(icon)).flex_shrink_0().mr_2()));
                }
                row = row.child(tint(div().text_no_wrap().child(text.element()).flex_1()));
                let keys = action.as_ref().and_then(|(_, keys)| *keys).or(extra.shortcut);
                if let Some(keys) = keys {
                    row = row.aria_label(text.clone()).child(div().child(Kbd::new(crate::rx::Text::data(keys.symbols()))).ml_4());
                }
                if let Some(name) = &extra.name { row = row.aria_label(name.clone()); }
                panel = panel.child(row);
            }
            Entry::Submenu { label: text, menu: sub } => {
                let at = index;
                index += 1;
                let item = refs[at];
                let sub_open = cx.input(false);
                let sub_ref = cx.node_ref();
                let sub_dismissed = cx.input(None::<u64>);
                let by_key = cx.input(false);
                subs.borrow_mut().push(sub_open);
                let others = subs;
                let mut row = crate::rx::row().items_center().role(Role::MenuItem).node_ref(item)
                    .focusable().tab_stop(move |cx| entry_at(cx, at)).cursor_pointer().look(&row_look.interactions())
                    .aria_haspopup(crate::a11y::Popup::Menu).aria_controls(sub_ref)
                    .expanded(move |cx| cx[sub_open])
                    .on(crate::rx::Hover, move |cx, &over| if over {
                        if let Some(el) = cx[item] { el.focus(); }
                        for open in others.borrow().iter() { if *open != sub_open && cx[*open] { cx[*open] = false; } }
                        cx[by_key] = false;
                        cx[sub_open] = true;
                    })
                    .on(crate::rx::Click, move |cx, _| { cx[by_key] = true; cx[sub_open] = true; })
                    .on(crate::rx::KeyDown, move |cx, event| {
                        if event.kit_action() == Some(on) {
                            cx[by_key] = true;
                            cx[sub_open] = true;
                            event.stop_propagation();
                        }
                    });
                row.style.refine(&row_look.base);
                row = row.child(div().text_no_wrap().child(text.element()).flex_1())
                    .child(div().size_4().child(crate::rx::icon(if rtl { crate::components::IconName::ChevronLeft } else { crate::components::IconName::ChevronRight })).flex_shrink_0().ml_4());
                row = row.child(crate::rx::show(move |cx| cx[sub_open]).presence(crate::motion::Motion::Fast).then(move |crate::rx::Row { cx, presence: shown, .. }| {
                    // Choosing inside closes this submenu and every menu above.
                    let close_all: crate::rx::Callback<'_, '_> = cx.alloc(crate::rx::callback(move |cx| { cx[sub_open] = false; close(cx.nested()); }));
                    let sub_open: Input<'_, bool> = sub_open.within();
                    let sub_place: super::Bound<'_, bool> = cx.alloc(sub_open);
                    crate::rx::portal(menu_panel(cx, sub, this, MenuAnchor::Beside(item.within()), sub_place, sub_dismissed.within(), close_all, shown, Some(Parent { item: item.within(), by_key: by_key.within() }), None, None, Some(sub_ref.within())))
                }));
                panel = panel.child(row);
            }
        }
    }
    // In and out with a fade; inert while leaving.
    panel = panel.inert(move |cx| shown.leaving(cx)).style_with(move |cx, st| st.opacity(shown.progress(cx)));
    panel
}

/// Where a menu opens: below an element, or at a point.
#[derive(Clone, Copy)]
enum MenuAnchor<'b> {
    Element(Input<'b, Option<crate::view::ElementRef>>),
    Point(Input<'b, (f32, f32)>),
    /// Beside a menu's item: a submenu.
    Beside(Input<'b, Option<crate::view::ElementRef>>),
}

/// A submenu's way back to its parent: the item that opened it (Left
/// returns focus there), and whether the keyboard opened it (then its first
/// item takes focus).
#[derive(Clone, Copy)]
struct Parent<'b> {
    item: Input<'b, Option<crate::view::ElementRef>>,
    by_key: Input<'b, bool>,
}

/// An area whose menu opens where it is right-clicked, or from the
/// keyboard's context-menu key at its corner, after the kit's
/// `ContextMenu`.
pub struct ContextMenu<'b> { children: Vec<View<'b>>, menu: PopupMenu<'b>, open: Option<super::Binding<'b, bool>>, id: Option<crate::name::NameId>, style: StyleRefinement }

impl Styled for ContextMenu<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> ContextMenu<'b> {
    /// An empty area with an empty menu.
    pub fn new() -> Self { ContextMenu { children: Vec::new(), menu: PopupMenu::new(), open: None, id: None, style: StyleRefinement::default() } }
    /// Whether its menu is open, kept where the app says (written `true`
    /// from outside, it opens at the area's corner).
    pub fn open(mut self, open: impl super::IntoBinding<'b, bool>) -> Self { self.open = Some(open.into_binding()); self }
    /// Adds a child to the area.
    pub fn child(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.children.push(view.into_view()); self }
    /// Builds the menu's entries.
    pub fn menu(mut self, build: impl FnOnce(PopupMenu<'b>) -> PopupMenu<'b>) -> Self { self.menu = build(self.menu); self }
}

impl Default for ContextMenu<'_> {
    fn default() -> Self { Self::new() }
}

impl<'b> From<ContextMenu<'b>> for View<'b> {
    fn from(c: ContextMenu<'b>) -> View<'b> {
        crate::rx::view(move |cx| {
            let ContextMenu { children, menu, open, id, style } = c;
            let open = cx.bound_or(open, false);
            let point = cx.input((0.0f32, 0.0f32));
            let dismissed_by = cx.input(None::<u64>);
            let area = cx.node_ref();
            // A menu with no items does not open.
            let empty = menu.is_empty();
            let menu = cx.alloc(menu);
            let this = cx.this();
            // Opened from outside (its `open` written by the app), it has no
            // point of its own: it opens at the area's corner, as from the
            // menu key.
            let placed = cx.alloc(core::cell::Cell::new(false));
            cx.effect(move |cx| cx[open], move |cx, on| {
                let cx = cx;
                if on && !placed.get() {
                    let b = cx[area].map(|el| el.bounds()).unwrap_or_default();
                    cx[point] = (b.x + 8.0, b.y + 8.0);
                }
                placed.set(false);
            });
            let mut root = div().node_ref(area)
                .on(crate::rx::MouseDown(crate::events::MouseButton::Right), move |cx, event| {
                    if empty { return; }
                    placed.set(true);
                    cx[point] = event.position;
                    cx[open] = true;
                    event.stop_propagation();
                })
                // A finger resting on it past the long-press threshold opens
                // the menu where it rests (iOS has no right click); lifted
                // sooner, it is an ordinary tap.
                .on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, event| {
                    if empty || !crate::events::pressed_by_touch() { return; }
                    let (press, at) = (crate::events::current_press(), event.position);
                    cx.task(crate::tasks::sleep(crate::events::LONG_PRESS_MS), move |cx, ()| {
                        if press.is_none() || crate::events::current_press() != press { return; }
                        crate::events::press_dragged();
                        placed.set(true);
                        cx[point] = at;
                        cx[open] = true;
                    });
                })
                .on(crate::rx::KeyDown, move |cx, event| {
                    if event.kit_action() == Some(crate::keymap::KitAction::ContextMenu) && !empty {
                        let b = cx[area].map(|el| el.bounds()).unwrap_or_default();
                        placed.set(true);
                        cx[point] = (b.x + 8.0, b.y + 8.0);
                        cx[open] = true;
                        event.stop_propagation();
                    }
                });
            for child in children { root = root.child(child); }
            root = root.child(crate::rx::show(move |cx| cx[open] && !empty).presence(crate::motion::Motion::Fast).then(move |crate::rx::Row { cx, presence: shown, .. }| {
                let close: crate::rx::Callback<'_, '_> = cx.alloc(crate::rx::callback(move |cx| cx[open] = false));
                crate::rx::portal(menu_panel(cx, menu, this, MenuAnchor::Point(point.within()), open, dismissed_by.within(), close, shown, None, None, None, None))
            }));
            root.take_app_style(&style);
            root.id = id;
            root
        })
    }
}

/// An application's menu bar: a row of titles, each opening its menu. As
/// desktop menu bars do: a click opens a menu; while one is open, the
/// pointer moving onto another title opens that one; in an open menu,
/// Left and Right open the next menu; Down or Enter on a title opens it.
pub struct MenuBar<'b> { menus: Vec<(crate::rx::Text, PopupMenu<'b>)>, open: Option<super::Binding<'b, Option<usize>>>, id: Option<crate::name::NameId>, style: StyleRefinement }

impl<'b> Styled for MenuBar<'b> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> MenuBar<'b> {
    /// An empty menu bar.
    pub fn new() -> Self { MenuBar { menus: Vec::new(), open: None, id: None, style: StyleRefinement::default() } }
    /// Which menu is open (by its place in the bar), kept where the app
    /// says.
    pub fn open(mut self, open: impl super::IntoBinding<'b, Option<usize>>) -> Self { self.open = Some(open.into_binding()); self }
    /// A menu titled `title`.
    pub fn menu(mut self, title: impl Into<crate::rx::Text>, build: impl FnOnce(PopupMenu<'b>) -> PopupMenu<'b>) -> Self { self.menus.push((title.into(), build(PopupMenu::new()))); self }
}

impl Default for MenuBar<'_> {
    fn default() -> Self { Self::new() }
}

impl<'b> From<MenuBar<'b>> for View<'b> {
    fn from(mut bar: MenuBar<'b>) -> View<'b> {
        let style = core::mem::take(&mut bar.style);
        super::restyle(crate::rx::view(move |cx| {
            let MenuBar { menus, open, id, style: _ } = bar;
            let count = menus.len();
            let menus: &'b Vec<(crate::rx::Text, PopupMenu<'b>)> = cx.alloc(menus);
            let open = cx.bound_or(open, None);
            let this = cx.this();
            let look = kit::<crate::looks::Button>(&crate::looks::ButtonOptions { variant: crate::components::ButtonVariant::Ghost, outline: false, size: crate::components::Size::Small, compact: false, icon_only: false });
            let mut root = crate::rx::row().role(Role::MenuBar).gap_1();
            for (i, (title, menu)) in menus.iter().enumerate() {
                let anchor = cx.node_ref();
                let panel_ref = cx.node_ref();
                // A menu with no items does not open.
                let empty = menu.is_empty();
                let shown = cx.input(false);
                let dismissed_by = cx.input(None::<u64>);
                // This menu's open cell follows the bar's, both ways.
                cx.effect(move |cx| cx[open] == Some(i), move |cx, on| { let cx = cx; if cx[shown] != on { cx[shown] = on; } });
                cx.effect(move |cx| cx[shown], move |cx, on| { let cx = cx; if !on && cx[open] == Some(i) { cx[open] = None; } });
                let trigger = div().role(Role::MenuItem).focusable().node_ref(anchor).look(&look).aria_haspopup(crate::a11y::Popup::Menu).aria_controls(panel_ref).expanded(move |cx| cx[open] == Some(i))
                    .on(crate::rx::Click, move |cx, _| {
                        let press = crate::events::current_press();
                        if press.is_some() && cx[dismissed_by] == press { return; }
                        cx[open] = if cx[open] == Some(i) { None } else { Some(i) };
                    })
                    .on(crate::rx::Hover, move |cx, &over| if over && cx[open].is_some() && cx[open] != Some(i) {
                        cx[open] = Some(i);
                        if let Some(el) = cx[anchor] { el.focus(); }
                    })
                    .on(crate::rx::KeyDown, move |cx, event| {
                        if matches!(event.kit_action(), Some(crate::keymap::KitAction::Down)) && cx[open] != Some(i) {
                            cx[open] = Some(i);
                            event.stop_propagation();
                        }
                    })
                    .child(title.element())
                    .child(crate::rx::show(move |cx| cx[shown] && !empty).presence(crate::motion::Motion::Fast).then(move |crate::rx::Row { cx, presence, .. }| {
                        let close: crate::rx::Callback<'_, '_> = cx.alloc(crate::rx::callback(move |cx| cx[open] = None));
                        let sideways: crate::rx::CallbackWith<'_, '_, isize> = cx.alloc(crate::rx::callback_with(move |cx, step: isize| {
                            cx[open] = Some((i as isize + step).rem_euclid(count as isize) as usize);
                        }));
                        let shown: Input<'_, bool> = shown.within();
                        let place: super::Bound<'_, bool> = cx.alloc(shown);
                        crate::rx::portal(menu_panel(cx, menu, this, MenuAnchor::Element(anchor.within()), place, dismissed_by.within(), close, presence, None, Some(sideways), None, Some(panel_ref.within())))
                    }));
                root = root.child(trigger);
            }
            root.id = id;
            root
        }), style)
    }
}

controls! {
    { ['b] DropdownMenu<'b> => id: id }
    { ['b] ContextMenu<'b> => id: id }
    { ['b] MenuBar<'b> => id: id }
}
