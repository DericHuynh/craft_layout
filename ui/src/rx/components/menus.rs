//! Menus: popup, dropdown and context menus, submenus, the menu bar.

#[allow(unused_imports)]
#[allow(unused_imports)]
use super::{Control, Disable};
use super::*;
#[allow(unused_imports)]
use crate::rx::{IntoView, Sub};
use crate::rx::{Input};
use crate::rx::collection::Mode;

enum Entry<'b> {
    Item { label: crate::rx::Text, on_click: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>, disabled: bool, checked: Option<Box<dyn Fn(&Ctx<'b>) -> bool + 'b>>, radio: bool, action: Option<(crate::name::NameId, Option<crate::keymap::Shortcut>)>, extra: ItemExtra<'b> },
    /// An item that opens a menu or dialog beside it.
    Submenu { label: crate::rx::Text, child: Submenu<'b>, disabled: bool },
    Section { title: crate::rx::Text, heading: bool, items: PopupMenu<'b> },
    Separator,
    Label(crate::rx::Text),
}

enum Submenu<'b> {
    Menu { menu: PopupMenu<'b>, dialog: bool },
    Dialog { title: crate::rx::Text, content: super::overlays::Part<'b> },
}

/// A menu's entries, after the kit's `PopupMenu`.
pub struct PopupMenu<'b> {
    metadata: crate::rx::Metadata,
    entries: Vec<Entry<'b>>,
    min_width: f32,
    selection: Option<Mode>,
    close_on_select: Option<bool>,
    contain_focus: bool,
    restore_focus: Option<Input<'b, Option<crate::view::ElementRef>>>,
    accessibility_label: Option<crate::rx::Text>,
    empty: Option<crate::rx::Text>,
    loading: Option<super::Rule<'b, bool>>,
    search: Option<crate::rx::Text>,
    focus_search: bool,
    virtualized: Option<(f32, f32)>,
}

impl<'b> PopupMenu<'b> {
    /// An empty menu.
    pub fn new() -> Self {
        PopupMenu { metadata: Default::default(), entries: Vec::new(), min_width: 160.0, selection: None, close_on_select: None, contain_focus: false, restore_focus: None, accessibility_label: None, empty: None, loading: None, search: None, focus_search: false, virtualized: None }
    }
    /// How checked items behave as a selection. Single selection closes on
    /// a click or Enter. Multiple selection stays open on click and closes
    /// on Enter. Space keeps either selection menu open.
    pub fn selection_mode(mut self, mode: Mode) -> Self { self.selection = Some(mode); self }
    /// Overrides whether activation by pointer, Enter or Space closes the menu.
    /// An item may override this policy.
    pub fn close_on_select(mut self, close: bool) -> Self { self.close_on_select = Some(close); self }
    /// Keeps focus in the open menu on Tab and Shift+Tab. Escape still
    /// dismisses the menu and returns focus to its trigger.
    pub fn contain_focus(mut self) -> Self { self.contain_focus = true; self }
    /// An accessible name for the menu itself.
    pub fn accessibility_label(mut self, label: impl Into<crate::rx::Text>) -> Self { self.accessibility_label = Some(label.into()); self }
    /// Return focus to this mounted node when the root menu closes, if possible.
    pub fn restore_focus_to(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.restore_focus = Some(target);
        self
    }
    /// Adds a search field that filters entries while keeping keyboard focus.
    pub fn searchable(mut self, label: impl Into<crate::rx::Text>) -> Self { self.search = Some(label.into()); self }
    /// Gives the search field focus when the menu appears.
    pub fn auto_focus_search(mut self) -> Self { self.focus_search = true; self }
    /// Window the menu's item rows in a scrolling viewport of at most
    /// `height` pixels. `estimate` is a row's height until it is measured.
    /// Searching uses its own filtered menu instead.
    pub fn virtualized(mut self, estimate: f32, height: crate::style::Px) -> Self {
        assert!(estimate.is_finite() && estimate > 0.0 && height.0.is_finite() && height.0 > 0.0);
        self.virtualized = Some((estimate, height.0));
        self
    }
    /// The message shown and exposed as an unavailable item when the menu is empty.
    pub fn empty(mut self, text: impl Into<crate::rx::Text>) -> Self { self.empty = Some(text.into()); self }
    /// Shows a loading row and marks the menu busy while `rule` holds.
    pub fn loading(mut self, rule: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.loading = Some(Box::new(rule)); self }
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
        self.entries.push(Entry::Submenu { label: label.into(), child: Submenu::Menu { menu: build(PopupMenu::new()), dialog: false }, disabled: false });
        self
    }
    /// A submenu displayed as unavailable, which cannot be opened.
    pub fn disabled_submenu(mut self, label: impl Into<crate::rx::Text>, build: impl FnOnce(PopupMenu<'b>) -> PopupMenu<'b>) -> Self {
        self.entries.push(Entry::Submenu { label: label.into(), child: Submenu::Menu { menu: build(PopupMenu::new()), dialog: false }, disabled: true });
        self
    }
    /// Opens a searchable menu in a dialog alongside its parent item.
    pub fn subdialog(mut self, label: impl Into<crate::rx::Text>, search: impl Into<crate::rx::Text>, build: impl FnOnce(PopupMenu<'b>) -> PopupMenu<'b>) -> Self {
        let menu = build(PopupMenu::new().searchable(search).contain_focus());
        self.entries.push(Entry::Submenu { label: label.into(), child: Submenu::Menu { menu, dialog: true }, disabled: false });
        self
    }
    /// A menu item that opens a named dialog beside it. The dialog builds
    /// its own content on each opening. Keyboard activation moves focus
    /// inside, and Tab stays within the dialog once focus enters it.
    pub fn dialog_item(mut self, label: impl Into<crate::rx::Text>, title: impl Into<crate::rx::Text>, content: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> Self {
        let child = Submenu::Dialog { title: title.into(), content: Box::new(content) };
        self.entries.push(Entry::Submenu { label: label.into(), child, disabled: false });
        self
    }
    /// Groups items under a visible heading that gives the group its accessible name.
    /// The section can override the menu's selection and dismissal policies.
    pub fn section(self, title: impl Into<crate::rx::Text>, build: impl FnOnce(PopupMenu<'b>) -> PopupMenu<'b>) -> Self {
        self.add_section(title.into(), true, build(PopupMenu::new()))
    }
    /// Groups items under an accessible name without drawing a heading.
    pub fn named_section(self, name: impl Into<crate::rx::Text>, build: impl FnOnce(PopupMenu<'b>) -> PopupMenu<'b>) -> Self {
        self.add_section(name.into(), false, build(PopupMenu::new()))
    }
    fn add_section(mut self, title: crate::rx::Text, heading: bool, items: PopupMenu<'b>) -> Self {
        if !items.is_empty() { self.entries.push(Entry::Section { title, heading, items }); }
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
    pub fn action_of(self, action: impl crate::rx::NamedAction) -> Self { self.entry(MenuItem::action(action)) }
    /// An item built with [`MenuItem`]: an icon, a shortcut hint, a name
    /// for assistive technology.
    pub fn entry(mut self, item: MenuItem<'b>) -> Self {
        let MenuItem { label, on_click, action, disabled, icon, shortcut, name, destructive, close_on_select, href } = item;
        self.entries.push(Entry::Item { label, on_click, disabled, checked: None, radio: false, action: action.map(|id| (id, shortcut)), extra: ItemExtra { icon, shortcut, name, destructive, close_on_select, href } });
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
    fn is_loading(&self, cx: &Ctx<'b>) -> bool { self.loading.as_ref().is_some_and(|rule| rule(cx)) }
    fn can_open(&self, cx: &Ctx<'b>) -> bool { !self.is_empty() || self.empty.is_some() || self.is_loading(cx) }
    /// The entries it shows: up to its last item, so the separators and
    /// headings of a trailing group that turned out empty are dropped.
    fn shown(&self) -> &[Entry<'b>] {
        let end = self.entries.iter().rposition(|e| matches!(e, Entry::Item { .. } | Entry::Submenu { .. } | Entry::Section { .. })).map_or(0, |at| at + 1);
        &self.entries[..end]
    }
    fn has_dialog_item(&self) -> bool {
        self.entries.iter().any(|entry| match entry {
            Entry::Submenu { child: Submenu::Dialog { .. }, disabled: false, .. } => true,
            Entry::Submenu { child: Submenu::Menu { menu, .. }, disabled: false, .. } | Entry::Section { items: menu, .. } => menu.has_dialog_item(),
            _ => false,
        })
    }
    fn panel_rows<'m>(&'m self, parent: ItemPolicy, out: &mut Vec<PanelRow<'m, 'b>>) {
        let policy = ItemPolicy {
            selection: self.selection.unwrap_or(parent.selection),
            close_on_select: self.close_on_select.or(parent.close_on_select),
        };
        for entry in self.shown() {
            if let Entry::Section { title, heading, items } = entry {
                out.push(PanelRow::Group(title, *heading));
                items.panel_rows(policy, out);
                out.push(PanelRow::EndGroup);
            } else {
                out.push(PanelRow::Entry(entry, policy));
            }
        }
    }
}

#[derive(Clone, Copy)]
struct ItemPolicy {
    selection: Mode,
    close_on_select: Option<bool>,
}

enum PanelRow<'m, 'b> {
    Group(&'m crate::rx::Text, bool),
    Entry(&'m Entry<'b>, ItemPolicy),
    EndGroup,
}

impl<'m, 'b> PanelRow<'m, 'b> {
    fn item(&self) -> Option<(&'m Entry<'b>, ItemPolicy)> {
        match self {
            Self::Entry(entry @ (Entry::Item { .. } | Entry::Submenu { .. }), policy) => Some((entry, *policy)),
            _ => None,
        }
    }
}

/// What an item has beyond its label and click.
#[derive(Default, Clone)]
struct ItemExtra<'b> {
    icon: Option<crate::components::IconName>,
    /// Shown at the end; it does not bind the keys (see `action_item`).
    shortcut: Option<crate::keymap::Shortcut>,
    /// What assistive technology reads instead of the label.
    name: Option<crate::rx::Text>,
    /// It destroys something: in the danger color.
    destructive: bool,
    close_on_select: Option<bool>,
    href: Option<crate::url::Url<'b>>,
}

/// A menu item with more than a label, after the kit's `MenuItem`, for
/// [`PopupMenu::entry`].
pub struct MenuItem<'b> {
    action: Option<crate::name::NameId>,
    label: crate::rx::Text,
    on_click: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    disabled: bool,
    icon: Option<crate::components::IconName>,
    shortcut: Option<crate::keymap::Shortcut>,
    name: Option<crate::rx::Text>,
    destructive: bool,
    close_on_select: Option<bool>,
    href: Option<crate::url::Url<'b>>,
}

impl<'b> MenuItem<'b> {
    /// An item showing `label`.
    pub fn new(label: impl Into<crate::rx::Text>) -> Self { MenuItem { label: label.into(), on_click: None, action: None, disabled: false, icon: None, shortcut: None, name: None, destructive: false, close_on_select: None, href: None } }
    /// Use the same metadata, availability and dispatch path as `Button::of`.
    pub fn action(action: impl crate::rx::NamedAction) -> Self {
        let mut item = Self::new(action.label());
        item.icon = action.icon();
        item.shortcut = crate::keymap::shortcut_for(action.clone());
        item.action = Some(crate::name::intern(&action));
        item
    }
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
    /// Whether activating this item closes its menu.
    pub fn close_on_select(mut self, close: bool) -> Self { self.close_on_select = Some(close); self }
    /// The address this item opens without changing the menu's selection.
    pub fn href(mut self, href: crate::url::Url<'b>) -> Self { self.href = Some(href); self }
}

impl Default for PopupMenu<'_> {
    fn default() -> Self { Self::new() }
}

accessible!(PopupMenu, metadata);

/// A menu can be shown directly, for example inside a dialog.
impl<'b> crate::rx::Component<'b> for PopupMenu<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let menu = self;
        let this = cx.this();
        let menu = cx.alloc(menu);
        let open = cx.input(true);
        let open = cx.alloc(open);
        let dismissed_by = cx.input(None::<u64>);
        let close: crate::rx::Callback<'_, '_> = cx.alloc(crate::rx::callback(|_| {}));
        crate::rx::show(|_| true).then(move |row| {
            menu_panel(row.cx, menu, this, MenuAnchor::Inline, open, dismissed_by.within(), close, row.presence, None, None, None, None)
        })
    }
}

/// A trigger that opens a menu below it, after the kit's `DropdownMenu`.
pub struct DropdownMenu<'b> {
    trigger: Option<View<'b>>,
    menu: PopupMenu<'b>,
    open: super::Binding<'b, bool>,
    disabled: Option<super::Prop<'b, bool>>,
    presentation: DropdownPresentation,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

#[derive(Clone, Copy)]
enum DropdownPresentation { Popup, Isolated, Tray }

/// Styles the box around its trigger (the menu opens under it).
impl Styled for DropdownMenu<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> DropdownMenu<'b> {
    /// Present the menu at the bottom of the window, with focus contained
    /// and the surrounding page hidden from assistive technology.
    pub fn tray(mut self) -> Self { self.presentation = DropdownPresentation::Tray; self }

    /// Expose only the open menu to assistive technology while focus is inside it.
    pub fn isolate_accessibility(mut self) -> Self { self.presentation = DropdownPresentation::Isolated; self }

    /// A dropdown with no trigger and an empty menu.
    pub fn new() -> Self { DropdownMenu { trigger: None, menu: PopupMenu::new(), open: super::Binding::own(false), disabled: None, presentation: DropdownPresentation::Popup, id: None, style: StyleRefinement::default() } }
    /// Whether its menu is open, kept where the app says: the app reads
    /// it, and writes it to open or close the menu.
    pub fn open(self, open: impl super::IntoBinding<'b, bool>) -> Self { super::Changes::with_value(self, open) }
    /// The view that opens the menu when clicked, such as a button.
    pub fn trigger(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.trigger = Some(view.into_view()); self }
    /// Builds the menu's entries.
    pub fn menu(mut self, build: impl FnOnce(PopupMenu<'b>) -> PopupMenu<'b>) -> Self { self.menu = build(self.menu); self }
}

impl Default for DropdownMenu<'_> {
    fn default() -> Self { Self::new() }
}

accessible!(DropdownMenu, menu.metadata);

impl<'b> crate::rx::Component<'b> for DropdownMenu<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let mut d = self;
        let style = core::mem::take(&mut d.style);
        let disabled = d.disabled.take();
        let build = move |cx: &mut crate::rx::Ui<'b>| {
            let DropdownMenu { trigger, menu, open, presentation, id, .. } = d;
            let disabled = cx.disabled_flag(None);
            let open = cx.place(open);
            let dismissed_by = cx.input(None::<u64>);
            let opened_by = cx.input(None::<u64>);
            let anchor = cx.node_ref();
            let panel_ref = cx.node_ref();
            let menu = cx.alloc(menu);
            // The items' actions are this scope's: they run here, re-entered
            // from the panel's.
            let this = cx.this();
            let entrance = cx.input(Entrance::Pointer);
            cx.effect(move |cx| disabled.holds(cx), move |cx, off| if off && cx[open] { cx[open] = false; });
            // Its button opens a menu, and says whether it is open (React
            // Aria's `MenuTrigger`: `aria-haspopup`, `aria-expanded`).
            let mut root = div().node_ref(anchor).lend_to_control().aria_haspopup(crate::a11y::Popup::Menu).aria_controls(panel_ref).state(State::Expanded, move |cx| cx[open])
            .on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, event| {
                if event.touch || cx[open] || disabled.holds(cx) || !menu.can_open(cx) { return; }
                let Some(press) = crate::events::current_press() else { return; };
                if cx[dismissed_by] == Some(press) { return; }
                cx[opened_by] = Some(press);
                cx[entrance] = Entrance::Pointer;
                cx[open] = true;
            }).on(crate::rx::Click, move |cx, _| {
                if disabled.holds(cx) || !menu.can_open(cx) { return; }
                let press = crate::events::current_press();
                if press.is_some() && (cx[dismissed_by] == press || cx[opened_by] == press) { return; }
                let now = !cx[open];
                if now { cx[entrance] = if press.is_some() { Entrance::Pointer } else { Entrance::First }; }
                cx[open] = now;
            })
            // Down or Up on the trigger opens it, as a native menu button:
            // Down with its first item focused, Up with its last.
            .on(crate::rx::KeyDown, move |cx, event| {
                let action = event.kit_action();
                if matches!(action, Some(crate::keymap::KitAction::Down | crate::keymap::KitAction::Up)) && !cx[open] && !disabled.holds(cx) && menu.can_open(cx) {
                    cx[entrance] = if action == Some(crate::keymap::KitAction::Up) { Entrance::Last } else { Entrance::First };
                    cx[open] = true;
                    event.stop_propagation();
                }
            });
            if let Some(trigger) = trigger { root = root.child(trigger); }
            root = root.child(crate::rx::show(move |cx| cx[open] && !disabled.holds(cx) && menu.can_open(cx)).presence(crate::motion::Motion::Fast).then(move |crate::rx::Row { cx, presence: shown, .. }| {
                let close: crate::rx::Callback<'_, '_> = cx.alloc(crate::rx::callback(move |cx| cx[open] = false));
                let placement = match presentation {
                    DropdownPresentation::Popup => MenuAnchor::Element(anchor.within()),
                    DropdownPresentation::Isolated => MenuAnchor::Isolated(anchor.within()),
                    DropdownPresentation::Tray => MenuAnchor::Tray,
                };
                crate::rx::portal(menu_panel(cx, menu, this, placement, open, dismissed_by.within(), close, shown, None, None, Some(entrance.within()), Some(panel_ref.within())))
            }));
            root.id = id;
            root.take_app_style(&style);
            root
        };
        super::with_disabled(cx, disabled, build)
    }
}

/// A menu's panel: `menu`'s entries, whose actions run in `this` (the
/// scope that owns the menu, `'b`); everything the panel itself holds
/// lives as long as it does (`'c`), so a submenu's panel is built the same
/// way, one level down.
#[crate::view]
fn menu_panel<'c, 'b: 'c, 'o: 'c>(
    cx: &mut crate::rx::Sub<'c, '_>,
    menu: &'b PopupMenu<'b>,
    this: Option<crate::rx::Scope<'b>>,
    anchor: MenuAnchor<'c>,
    open: super::Bound<'o, bool>,
    dismissed_by: Input<'c, Option<u64>>,
    close: &'c dyn for<'x> Fn(&mut crate::rx::Sub<'x, 'o>),
    shown: crate::rx::Presence<'c>,
    parent: Option<Parent<'c>>,
    sideways: Option<&'c dyn for<'x> Fn(&mut crate::rx::Sub<'x, 'o>, isize)>,
    entrance: Option<Input<'c, Entrance>>,
    panel_ref: Option<Input<'c, Option<crate::view::ElementRef>>>,
) {
    use crate::looks::ListPart;
    let look = |part| kit::<crate::looks::List>(&part);
    let row_look: &crate::recipe::Look = cx.alloc(look(ListPart::MenuItem));
    let mut rows = Vec::new();
    menu.panel_rows(ItemPolicy { selection: Mode::None, close_on_select: None }, &mut rows);
    let rows: &'c [PanelRow<'_, '_>] = cx.alloc(rows);
    // The panel's items, kept in its scope: whether each takes focus, and
    // its element.
    let enabled: Vec<bool> = rows.iter().filter_map(PanelRow::item).filter_map(|(entry, _)| match entry {
        Entry::Item { disabled, .. } | Entry::Submenu { disabled, .. } => Some(!*disabled),
        _ => None,
    }).collect();
    let enabled: &'c [bool] = cx.alloc(enabled);
    // Each item's words, as typing finds it.
    let words: Vec<crate::rx::Text> = rows.iter().filter_map(PanelRow::item).filter_map(|(entry, _)| match entry {
        Entry::Item { label, .. } | Entry::Submenu { label, .. } => Some(label.clone()),
        _ => None,
    }).collect();
    let words: &'c [crate::rx::Text] = cx.alloc(words);
    let refs: Vec<_> = enabled.iter().map(|_| cx.node_ref()).collect();
    let refs: &'c [_] = cx.alloc(refs);
    let typeahead: &'c core::cell::RefCell<crate::rx::collection::Typeahead<usize>> = cx.alloc(core::cell::RefCell::new(crate::rx::collection::Typeahead::new()));
    let delegate = move || crate::rx::collection::LinearDelegate::new(enabled).along_only();
    let tray = matches!(anchor, MenuAnchor::Tray);
    let isolate = matches!(anchor, MenuAnchor::Isolated(_));
    let focus_panel_on_pointer = (isolate || tray) && !menu.focus_search
        && entrance.is_some_and(|kind| cx[kind] == Entrance::Pointer);
    let search = menu.search.as_ref().map(|_| MenuSearch::new(cx, enabled, words, panel_ref));
    if menu.focus_search && let Some(search) = search {
        cx.effect(move |cx| cx[search.field], move |_, field| if let Some(el) = field { el.focus(); });
    }
    type MenuWindows<'b> = core::cell::RefCell<Vec<(core::ops::Range<usize>, crate::rx::ListHandle<'b, usize>)>>;
    let virtualized = menu.virtualized.filter(|_| search.is_none()).map(|(estimate, height)| {
        let windows: &'c MenuWindows<'c> = cx.alloc(core::cell::RefCell::new(Vec::new()));
        (estimate, height, cx.bounds_cell(), windows)
    });
    let focus = move |cx: &mut Ui<'c>, i: usize| {
        if let Some(el) = cx[refs[i]] { el.focus(); }
        else if let Some((_, _, _, windows)) = virtualized
            && let Some((_, handle)) = windows.borrow().iter().find(|(range, _)| range.contains(&i)) {
            handle.focus(cx, &i);
        }
    };
    // Opened from the keyboard, focus goes to the search field or first item.
    let first = search.map(|search| search.field).or_else(|| crate::rx::collection::Delegate::first(&delegate()).map(|first| refs[first]));
    if let Some(Parent { by_key, .. }) = parent && let Some(r) = first {
        cx.effect(move |cx| cx[by_key] && cx[r].is_some(), move |cx, go| if go { if let Some(el) = cx[r] { el.focus(); } });
    }
    // Opened by Up on its trigger, its last item takes focus (React Aria's
    // `autoFocus: 'last'`).
    // The last item is then the menu's Tab stop, which an opening menu
    // focuses.
    let last = crate::rx::collection::Delegate::last(&delegate());
    let entry_at = cx.derive(move |cx| {
        let entrance = entrance.map_or(Entrance::Pointer, |kind| cx[kind]);
        if entrance == Entrance::Last { return last; }
        let checked = rows.iter().filter_map(PanelRow::item).enumerate().filter_map(|(index, (entry, policy))| {
            let Entry::Item { checked: Some(checked), .. } = entry else { return None; };
            (policy.selection != Mode::None && enabled[index] && checked(crate::rx::outer(cx))).then_some(index)
        });
        if matches!(anchor, MenuAnchor::Inline) { checked.into_iter().next().or_else(|| crate::rx::collection::Delegate::first(&delegate())) }
        else if entrance == Entrance::Pointer { checked.last() }
        else { checked.into_iter().next() }
    });
    if let Some((_, _, viewport, _)) = virtualized && !focus_panel_on_pointer {
        let entered = cx.input(false);
        cx.effect(move |cx| cx[viewport].height > 0.0 && parent.is_none_or(|parent| cx[parent.by_key]), move |cx, ready| {
            if ready && !cx[entered] {
                cx[entered] = true;
                if let Some(first) = cx[entry_at].or_else(|| crate::rx::collection::Delegate::first(&delegate())) { focus(cx, first); }
            }
        });
    }
    // The way into a submenu and back out of it: Right and Left, the other
    // way round right to left.
    let rtl = super::rtl_reader();
    let directions = move || if rtl() { (crate::keymap::KitAction::Right, crate::keymap::KitAction::Left) } else { (crate::keymap::KitAction::Left, crate::keymap::KitAction::Right) };
    // The submenus open here: hovering another item closes them.
    let subs: &'c core::cell::RefCell<Vec<Input<'c, bool>>> = cx.alloc(core::cell::RefCell::new(Vec::new()));
    let contain_focus = menu.contain_focus || tray || parent.is_some_and(|parent| parent.contain_focus);
    let mut overlay = div().part(crate::name::Part::Content)
        .min_w(crate::style::px(menu.min_width)).max_h(crate::style::relative(1.0))
        .on(crate::rx::KeyDown, move |cx, event| {
            if search.is_some_and(|search| cx[search.focus.field]) {
                if contain_focus && matches!(event.kit_action(), Some(crate::keymap::KitAction::FocusNext | crate::keymap::KitAction::FocusPrevious)) { event.stop_propagation(); }
                return;
            }
            let current = refs.iter().position(|r| cx[*r].is_some_and(|el| el.is_focused()));
            let (back, on) = directions();
            match event.kit_action() {
                Some(crate::keymap::KitAction::FocusNext | crate::keymap::KitAction::FocusPrevious) => {
                    if contain_focus { event.stop_propagation(); } else { close(cx.nested()); }
                    return;
                }
                // Left (Right, right to left) leaves a submenu for the item
                // that opened it.
                Some(a) if a == back && let Some(Parent { return_to, .. }) = parent => {
                    cx[open] = false;
                    if let Some(el) = cx[return_to] { el.focus(); }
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
            let text = |i: usize| words[i].words();
            let delegate = delegate().text(&text);
            let options = crate::rx::collection::KeyOptions::stops(true, true, super::rtl_here());
            let Some((key, modifiers)) = super::stop_key(event) else { return };
            let outcome = crate::rx::collection::on_stop_key(key, modifiers, &delegate, current, &mut typeahead.borrow_mut(), crate::tasks::now(), &options);
            if let Some(t) = outcome.focus { focus(cx, t); }
            if outcome.handled { event.stop_propagation(); }
        });
    if !matches!(anchor, MenuAnchor::Inline) {
        if parent.is_none() && menu.has_dialog_item() { overlay = overlay.role(Role::Dialog).named_by_anchor(); }
        overlay = overlay.on(crate::rx::Dismiss, move |cx, _| {
            let press = crate::events::current_press();
            cx[dismissed_by] = press;
            cx[open] = false;
            if press.is_none() && let Some(parent) = parent && let Some(el) = cx[parent.return_to] { el.focus(); }
        });
        overlay = if let Some(parent) = parent {
            overlay.keeps_focus_outside().restore_focus_to(parent.return_to)
        } else {
            let overlay = if tray { overlay.modal() } else { overlay.focus_scope() };
            if let Some(target) = menu.restore_focus { overlay.restore_focus_to(target.within()) } else { overlay }
        };
        if isolate { overlay = overlay.isolate_overlay_accessibility(crate::a11y::OverlayAccessibility::Panel); }
        overlay.semantics_part().declared.menu_dismissal = Some(if matches!(anchor, MenuAnchor::Point(_)) {
            crate::a11y::MenuDismissal::Context
        } else {
            crate::a11y::MenuDismissal::Menu
        });
    }
    overlay = match anchor {
        MenuAnchor::Inline => overlay,
        MenuAnchor::Tray => overlay.place(crate::rx::At::overlay(|at| at.left_0().right_0().bottom_0())),
        MenuAnchor::Element(to) | MenuAnchor::Isolated(to) => overlay.place(crate::rx::At::anchored(to, crate::graph::Placement::BottomStart).gap(crate::style::px(4.0))),
        MenuAnchor::Point(at) => overlay.place(crate::rx::At::at_point(at, crate::graph::Placement::BottomStart)),
        MenuAnchor::Beside(to) => overlay.place(crate::rx::At::anchored(to, crate::graph::Placement::RightStart).gap(crate::style::px(4.0))),
    };
    // A menu taller than the window fits it and scrolls: its last item
    // stays reachable.
    let surface = if tray { crate::looks::SurfaceKind::Sheet } else { crate::looks::SurfaceKind::Menu };
    let mut panel = div().role(Role::Menu).look(&kit::<crate::looks::Surface>(&surface))
        .p_1().min_h_0().flex_shrink_1().overflow_y_scroll()
        .aria_busy(move |cx| menu.is_loading(crate::rx::outer(cx)));
    if let Some(label) = &menu.accessibility_label { panel = panel.aria_label(label.clone()); }
    panel = menu.metadata.apply(panel);
    if focus_panel_on_pointer {
        panel = panel.focusable().tab_stop(|_| false).auto_focus();
    }
    if let Some(slot) = search.map(|search| search.panel).or(panel_ref) { panel = panel.node_ref(slot); }
    if let Some((_, height, viewport, _)) = virtualized { panel = panel.max_h(crate::style::px(height)).bounds(viewport); }
    let mut groups = alloc::vec![(panel, 0usize)];
    let mut index = 0;
    let mut next_line = 0;
    let item_context = ItemContext { this, close, look: row_look, submenus: subs };
    let set_size = virtualized.map(|_| enabled.len());
    for (line_number, line) in rows.iter().enumerate() {
        if line_number < next_line { continue; }
        let (entry, policy) = match line {
            PanelRow::Group(title, heading) => {
                let group = div().role(Role::Group);
                let group = if *heading {
                    let source = cx.node_ref();
                    group.aria_labelled_by_ref(source).child(div().role(Role::Text).node_ref(source)
                        .look(&look(ListPart::Label)).child(title.element()))
                } else {
                    group.aria_label((*title).clone())
                };
                groups.push((group, index));
                continue;
            }
            PanelRow::EndGroup => {
                let (mut group, start) = groups.pop().expect("a menu section is open");
                if let Some(search) = search { group = search.show_when_any_match(group, start..index); }
                groups.last_mut().unwrap().0.children.push(group.into());
                continue;
            }
            PanelRow::Entry(entry, policy) => (*entry, *policy),
        };
        let (group, group_start) = groups.last_mut().unwrap();
        let content = &mut group.children;
        match entry {
            // A separator in a menu, as WAI-ARIA's: read as one, not chosen.
            Entry::Separator | Entry::Label(_) => {
                let separator = matches!(entry, Entry::Separator);
                let mut row = match entry {
                    Entry::Label(text) => div().look(&look(ListPart::Label)).child(text.element()),
                    _ => div().role(Role::Separator).look(&look(ListPart::Separator)),
                };
                if let Some(search) = search {
                    let following = rows[line_number + 1..].iter()
                        .take_while(|line| !matches!(line, PanelRow::Entry(Entry::Separator | Entry::Label(_), _) | PanelRow::EndGroup))
                        .filter(|line| line.item().is_some()).count();
                    row = search.show_when_any_match(row, index..index + following);
                    if separator { row = search.show_when_any_match(row, *group_start..index); }
                }
                content.push(row.into());
            }
            Entry::Section { .. } => unreachable!("sections are opened and closed as groups"),
            Entry::Item { .. } => {
                let at = index;
                if let Some((estimate, _, viewport, windows)) = virtualized {
                    // Each run of items keeps its actual section parent while following the same viewport.
                    let count = rows[line_number..].iter().take_while(|row| matches!(row, PanelRow::Entry(Entry::Item { .. }, _))).count();
                    let range = at..at + count;
                    let keys = range.clone();
                    let window = crate::rx::virtual_list::windowed_in(cx, viewport,
                        crate::rx::virtual_list::Source::Keys(Box::new(move |_| keys.clone().collect())), estimate, Box::new(move |row| {
                            let at = *row.cx.untracked(row.item);
                            let (entry, policy) = rows[line_number + at - range.start].item().expect("an item in the window");
                            let slot = refs[at].within();
                            menu_item(row.cx, item_context, entry, policy, at, slot, entry_at.within(), None, set_size).into()
                        }));
                    windows.borrow_mut().push((at..at + count, window.handle()));
                    content.push(window.into());
                    index += count;
                    next_line = line_number + count;
                } else {
                    index += 1;
                    content.push(menu_item(cx, item_context, entry, policy, at, refs[at], entry_at, search, set_size).into());
                }
            }
            Entry::Submenu { label: text, child, disabled } => {
                let at = index;
                index += 1;
                let item = refs[at];
                let return_to = if search.is_some() { cx.input(None) } else { item };
                let is_content_dialog = matches!(child, Submenu::Dialog { .. });
                let mut row = crate::rx::row().items_center().role(Role::MenuItem).node_ref(item)
                    .part(crate::name::Part::Item(at as u32)).aria_haspopup(crate::a11y::Popup::Menu)
                    .child(div().text_no_wrap().child(text.element()).flex_1())
                    .child(div().size_4().child(crate::rx::dynamic(move |_| rtl(), |_, rtl| {
                        use crate::components::IconName;
                        crate::rx::icon(if rtl { IconName::ChevronLeft } else { IconName::ChevronRight }).into()
                    })).flex_shrink_0().ml_4());
                row.style.refine(&row_look.base);
                if let Some(size) = set_size { row = row.aria_set_position(at + 1, size); }
                if let Some(search) = search { row = search.row(row, at); }
                if *disabled {
                    row.style.refine(&row_look.disabled);
                    content.push(row.state(State::Disabled, |_| true).expanded(|_| false).into());
                    continue;
                }
                let sub_open = cx.input(false);
                let sub_ref = cx.node_ref();
                let sub_dismissed = cx.input(None::<u64>);
                let by_key = cx.input(false);
                if let Some(search) = search {
                    search.keys.borrow_mut()[at] = Some(cx.alloc(move |cx: &mut Ui<'c>, _| {
                        cx[return_to] = cx[search.field];
                        cx[by_key] = true;
                        cx[sub_open] = true;
                        true
                    }));
                    cx.effect(move |cx| cx[search.visible][at], move |cx, visible| if !visible { cx[sub_open] = false; });
                }
                subs.borrow_mut().push(sub_open);
                let others = subs;
                row = if search.is_some() { row.focusable().tab_stop(|_| false).keeps_focus_on_press() }
                    else { row.focusable().tab_stop(move |cx| cx[entry_at] == Some(at)) };
                let mut row = row.cursor_pointer().look(&row_look.interactions())
                    .when(State::FocusVisible, |s| s.outline(2.0, crate::theme::colors().ring))
                    .aria_controls(sub_ref)
                    .expanded(move |cx| cx[sub_open])
                    .on(crate::rx::Hover, move |cx, &over| if over {
                        if let Some(search) = search {
                            if !cx[sub_open] { cx[return_to] = cx[item].filter(|el| el.is_focused()).or(cx[search.field]); }
                            search.point(cx, at);
                        }
                        else if let Some(el) = cx[item] { crate::events::focus_with(Some(el.0), false); }
                        for open in others.borrow().iter() { if *open != sub_open && cx[*open] { cx[*open] = false; } }
                        cx[by_key] = false;
                        cx[sub_open] = true;
                    })
                    .on(crate::rx::Focus, move |cx, &focused| if focused {
                        for open in others.borrow().iter() { if *open != sub_open && cx[*open] { cx[*open] = false; } }
                    })
                    .on(crate::rx::Click, move |cx, event| {
                        if let Some(search) = search {
                            if !event.touch && crate::events::current_press().is_some() && let Some(el) = cx[search.field] {
                                crate::events::focus_with(Some(el.0), false);
                                search.point(cx, at);
                            }
                            cx[return_to] = cx[item].filter(|el| el.is_focused()).or(cx[search.field]);
                        }
                        cx[by_key] = !is_content_dialog || crate::events::current_press().is_none();
                        cx[sub_open] = true;
                    })
                    .on(crate::rx::KeyDown, move |cx, event| {
                        if event.kit_action() == Some(directions().1) {
                            if search.is_some() { cx[return_to] = cx[item]; }
                            cx[by_key] = true;
                            cx[sub_open] = true;
                            event.stop_propagation();
                        }
                    });
                row = row.child(crate::rx::show(move |cx| cx[sub_open]).presence(crate::motion::Motion::Fast).then(move |crate::rx::Row { cx, presence: shown, .. }| {
                    let sub_open: Input<'_, bool> = sub_open.within();
                    let return_to = return_to.within();
                    let by_key = by_key.within();
                    let sub_ref = sub_ref.within();
                    let item = item.within();
                    match child {
                        Submenu::Menu { menu, dialog } => {
                            // Choosing inside closes this submenu and every menu above.
                            let close_all: crate::rx::Callback<'_, '_> = cx.alloc(crate::rx::callback(move |cx| { cx[sub_open] = false; close(cx.nested()); }));
                            let sub_place: super::Bound<'_, bool> = cx.alloc(sub_open);
                            let parent = Parent { return_to, by_key, contain_focus, dialog: dialog.then_some(text) };
                            crate::rx::portal(menu_panel(cx, menu, this, MenuAnchor::Beside(item), sub_place, sub_dismissed.within(), close_all, shown, Some(parent), None, None, Some(sub_ref)))
                        }
                        Submenu::Dialog { title, content } => {
                            // Give the dialog focus on keyboard entry unless its content asked for it.
                            cx.effect(move |cx| cx[by_key] && cx[sub_ref].is_some(), move |cx, go| if go {
                                cx.on_settled(move |cx| {
                                    if cx[sub_open] && let Some(panel) = cx[sub_ref]
                                        && !panel.is_focused() && panel.focused_inside().is_none() { panel.focus(); }
                                });
                            });
                            let mut panel = div().part(crate::name::Part::Content).role(Role::Dialog).aria_label(title.clone())
                                .node_ref(sub_ref).focusable().tab_stop(|_| false).keeps_focus_on_press()
                                .containing_focus_scope().restore_focus_to(return_to)
                                .place(crate::rx::At::anchored(item, crate::graph::Placement::RightStart).gap(crate::style::px(4.0)))
                                .look(&kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Popover)).p_3()
                                .inert(move |cx| shown.leaving(cx)).style_with(move |cx, style| style.opacity(shown.progress(cx)));
                            panel.semantics_part().declared.menu_dismissal = Some(crate::a11y::MenuDismissal::Menu);
                            panel.overlay_part().dismiss = Some(Box::new(move |cx, cause| {
                                cx[sub_open] = false;
                                // If a pointer-opened dialog kept focus on its trigger, Escape belongs to that menu.
                                if matches!(cause, crate::events::DismissCause::Escape)
                                    && cx[return_to].is_some_and(|trigger| trigger.is_focused()) { close(cx.nested()); }
                            }));
                            let dismiss = || div().role(Role::Button).visually_hidden().pointer_events_none().aria_label(crate::strings::KitMessage::Dismiss)
                                .on(crate::rx::Click, move |cx, event| { cx[sub_open] = false; event.stop_propagation(); });
                            crate::rx::portal(panel.child(dismiss()).child(content(cx.nested())).child(dismiss()))
                        }
                    }
                }));
                content.push(row.into());
            }
        }
    }
    let (mut panel, _) = groups.pop().expect("the outer menu panel");
    if menu.loading.is_some() {
        panel = panel.child(crate::rx::show(move |cx| menu.is_loading(crate::rx::outer(cx))).then(move |_| {
            div().role(Role::MenuItem).disabled(|_| true).look(&look(ListPart::Label)).child(crate::rx::label(crate::strings::KitMessage::LoadingMore)).into()
        }));
    }
    if menu.is_empty() && let Some(text) = &menu.empty {
        panel = panel.child(div().role(Role::MenuItem).disabled(|_| true).look(&look(ListPart::Label)).child(text.element()));
    }
    if let (Some(search), Some(label)) = (search, &menu.search) {
        // Give the affixed editor room even when the menu sizes to its
        // contents. Its background can inherit a minimum from the menu's
        // width while the editable child, a flexible row item, stays empty.
        overlay = overlay.child(search.input(label.clone(), refs).w(crate::style::px(menu.min_width)));
    }
    if let Some(label) = parent.and_then(|parent| parent.dialog) { overlay = overlay.role(Role::Dialog).aria_label(label.clone()); }
    let dismiss = || div().role(Role::Button).visually_hidden().pointer_events_none().aria_label(crate::strings::KitMessage::Dismiss)
        .on(crate::rx::Click, move |cx, event| {
            cx[open] = false;
            if let Some(parent) = parent && let Some(el) = cx[parent.return_to] { el.focus(); }
            event.stop_propagation();
        });
    // In and out with a fade; inert while leaving.
    if !matches!(anchor, MenuAnchor::Inline) { overlay = overlay.child(dismiss().place(crate::rx::At::overlay(|at| at.top_0().left_0()))); }
    overlay = overlay.child(panel);
    if !matches!(anchor, MenuAnchor::Inline) { overlay = overlay.child(dismiss().place(crate::rx::At::overlay(|at| at.bottom_0().left_0()))); }
    overlay.inert(move |cx| shown.leaving(cx)).style_with(move |cx, st| st.opacity(shown.progress(cx)))
}

#[derive(Clone, Copy)]
struct ItemContext<'c, 'b, 'o> {
    this: Option<crate::rx::Scope<'b>>,
    close: &'c dyn for<'x> Fn(&mut Sub<'x, 'o>),
    look: &'c crate::recipe::Look,
    submenus: &'c core::cell::RefCell<Vec<Input<'c, bool>>>,
}

fn menu_item<'r, 'c: 'r, 'b: 'r, 'o: 'r>(
    cx: &mut Ui<'r>,
    context: ItemContext<'c, 'b, 'o>,
    entry: &'r Entry<'b>,
    policy: ItemPolicy,
    at: usize,
    slot: Input<'r, Option<crate::view::ElementRef>>,
    entry_at: crate::rx::Derived<'r, Option<usize>>,
    search: Option<MenuSearch<'r>>,
    set_size: Option<usize>,
) -> crate::rx::Element<'r> {
    let Entry::Item { label: text, on_click, disabled, checked, radio, action, extra } = entry else { unreachable!("a menu item") };
    let ItemContext { this, close, look: row_look, submenus } = context;
    // The pointer over a row moves the highlight (focus) onto
    // it, a disabled one's too, as WAI-ARIA's menu has it: Enter
    // there runs nothing, where the row the pointer left would
    // have run. The arrows still pass disabled rows over.
    // A checked item is a menu item checkbox, or one of a group
    // of radios (WAI-ARIA's `menuitemcheckbox`, `menuitemradio`).
    let role = if extra.href.is_some() {
        match policy.selection {
            Mode::None => Role::MenuItem,
            Mode::Multiple => Role::MenuItemCheckbox,
            Mode::Single => Role::MenuItemRadio,
        }
    } else {
        match (checked.is_some(), *radio) {
            (false, _) => Role::MenuItem,
            (true, false) => Role::MenuItemCheckbox,
            (true, true) => Role::MenuItemRadio,
        }
    };
    let mut row = crate::rx::row().items_center().role(role).node_ref(slot)
        .on(crate::rx::Hover, move |cx, &over| if over {
            if let Some(search) = search { search.point(cx, at); }
            else if let Some(el) = cx[slot] { crate::events::focus_with(Some(el.0), false); }
            for open in submenus.borrow().iter() {
                let open: Input<'r, bool> = open.within();
                if cx[open] { cx[open] = false; }
            }
        })
        .on(crate::rx::Focus, move |cx, &focused| if focused {
            for open in submenus.borrow().iter() {
                let open: Input<'r, bool> = open.within();
                if cx[open] { cx[open] = false; }
            }
        });
    row.style.refine(&row_look.base);
    if let Some(size) = set_size { row = row.aria_set_position(at + 1, size); }
    if let Some(search) = search { row = search.row(row, at); }
    if let Some(href) = &extra.href {
        row = row.href(&href.text());
        if role != Role::MenuItem { row = row.state(State::Checked, |_| false); }
    }
    if let Some(checked) = checked {
        row = row.state(State::Checked, move |cx| checked(crate::rx::outer(cx)))
            .child(div().size_4().child(crate::rx::show(move |cx| checked(crate::rx::outer(cx))).then(|_| crate::rx::icon(crate::components::IconName::Check).into())).flex_shrink_0());
    }
    if *disabled {
        row = row.state(State::Disabled, |_| true);
        row.style.refine(&row_look.disabled);
    } else {
        let activate = move |cx: &mut Ui<'r>, default_close| {
            if let Some((name, _)) = action && !crate::rx::enabled(cx, *name) { return; }
            if extra.close_on_select.or(policy.close_on_select).unwrap_or(default_close) { close(cx.nested()); }
            if let Some(href) = &extra.href { crate::platform::platform().open_url(href); }
            if let Some(f) = on_click { crate::rx::enter(cx, this, |cx| f(cx)); }
            if let Some((name, _)) = action { crate::rx::queue_action(*name); }
        };
        let selectable = checked.is_some() && policy.selection != Mode::None;
        if let Some(search) = search {
            search.keys.borrow_mut()[at] = Some(cx.alloc(move |cx: &mut Ui<'r>, submenu| {
                if submenu { return false; }
                activate(cx, true);
                true
            }));
        }
        row.semantics_part().declared.menu_release_item = true;
        row = if search.is_some() { row.focusable().tab_stop(|_| false).keeps_focus_on_press() }
            else { row.focusable().tab_stop(move |cx| cx[entry_at] == Some(at)) };
        row = row.cursor_pointer().look(&row_look.interactions())
            .when(State::FocusVisible, |s| s.outline(2.0, crate::theme::colors().ring))
            .on(crate::rx::Click, move |cx, event| {
                if !event.touch && let Some(search) = search && let Some(el) = cx[search.field] { crate::events::focus_with(Some(el.0), false); }
                activate(cx, !selectable || policy.selection != Mode::Multiple);
            })
            .on(crate::rx::KeyDown, move |cx, e| {
                let space = e.is(crate::events::Key::Space) || e.is(crate::events::Key::Char(' '));
                if e.is(crate::events::Key::Enter) || space {
                    if !e.repeat { activate(cx, !selectable || !space); }
                    e.stop_propagation();
                }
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
    let tint = move |el: crate::rx::Element<'r>| if danger { el.text_color(crate::theme::colors().danger) } else { el };
    if let Some(icon) = extra.icon {
        row = row.child(tint(div().size_4().child(crate::rx::icon(icon)).flex_shrink_0().mr_2()));
    }
    row = row.child(tint(div().text_no_wrap().child(text.element()).flex_1()));
    let keys = action.as_ref().and_then(|(_, keys)| *keys).or(extra.shortcut);
    if let Some(keys) = keys {
        row = row.aria_label(text.clone()).child(div().child(Kbd::new(crate::rx::Text::data(keys.symbols()))).ml_4());
    }
    if let Some(name) = &extra.name { row = row.aria_label(name.clone()); }
    row
}

type SearchAction<'b> = &'b dyn Fn(&mut Ui<'b>, bool) -> bool;

#[derive(Clone, Copy)]
struct MenuSearch<'b> {
    focus: crate::rx::text_input::MenuFocus<'b>,
    query: Input<'b, String>,
    field: Input<'b, Option<crate::view::ElementRef>>,
    panel: Input<'b, Option<crate::view::ElementRef>>,
    visible: crate::rx::Derived<'b, Vec<bool>>,
    enabled: crate::rx::Derived<'b, Vec<bool>>,
    pending: Input<'b, bool>,
    pasted: Input<'b, usize>,
    parked: Input<'b, Option<usize>>,
    keys: &'b core::cell::RefCell<Vec<Option<SearchAction<'b>>>>,
}

impl<'b> MenuSearch<'b> {
    fn new(cx: &mut crate::rx::Sub<'b, '_>, enabled: &'b [bool], words: &'b [crate::rx::Text], panel: Option<Input<'b, Option<crate::view::ElementRef>>>) -> Self {
        let focus = crate::rx::text_input::MenuFocus { active: cx.input(None), keyboard: cx.input(true), field: cx.input(false) };
        let query = cx.input(String::new());
        let visible = cx.derive(move |cx| {
            let needle = crate::intl::fold(cx[query].trim());
            words.iter().map(|words| needle.is_empty() || crate::intl::fold(&words.words()).contains(&needle)).collect::<Vec<_>>()
        });
        let matching = cx.derive(move |cx| cx[visible].iter().zip(enabled).map(|(visible, enabled)| *visible && *enabled).collect::<Vec<_>>());
        let pending = cx.input(false);
        let pasted = cx.input(0usize);
        let parked = cx.input(None);
        let previous = &*cx.alloc(core::cell::RefCell::new((String::new(), 0usize)));
        let timer = &*cx.alloc(core::cell::Cell::new(0usize));
        cx.effect(move |cx| (cx[query].clone(), cx[pasted]), move |cx, (value, revision)| {
            let forward = {
                let mut previous = previous.borrow_mut();
                let forward = previous.1 == revision && value.len() > previous.0.len() && value.starts_with(&previous.0);
                *previous = (value.clone(), revision);
                forward
            };
            let first = forward.then(|| cx[matching].iter().position(|yes| *yes)).flatten();
            cx[parked] = None;
            cx[focus.active] = first;
            cx[focus.keyboard] = true;
            cx[pending] = first.is_some();
            if let Some(first) = first {
                let scheduled = timer.get().wrapping_add(1);
                timer.set(scheduled);
                cx.task(crate::tasks::sleep(500.0), move |cx, ()| {
                    if timer.get() == scheduled && cx[query] == value && cx[pasted] == revision && cx[focus.active] == Some(first) { cx[pending] = false; }
                });
            }
        });
        Self { focus, query, field: cx.node_ref(), panel: panel.unwrap_or_else(|| cx.node_ref()), visible, enabled: matching, pending, pasted, parked, keys: cx.alloc(core::cell::RefCell::new(alloc::vec![None; words.len()])) }
    }

    fn point(self, cx: &mut Ui<'b>, at: usize) {
        if !cx[self.focus.field] { return; }
        cx[self.focus.keyboard] = false;
        cx[self.focus.active] = Some(at);
        cx[self.pending] = false;
        cx[self.parked] = None;
    }

    fn row(self, row: crate::rx::Element<'b>, at: usize) -> crate::rx::Element<'b> {
        row.style_with(move |cx, style| if cx[self.visible][at] { style } else { style.hidden() })
            .aria_active_descendant(move |cx| cx[self.focus.active] == Some(at) && !cx[self.pending])
            .state(State::Focus, move |cx| cx[self.focus.field] && cx[self.focus.active] == Some(at))
            .state(State::FocusVisible, move |cx| cx[self.focus.field] && cx[self.focus.keyboard] && cx[self.focus.active] == Some(at))
    }

    fn show_when_any_match(self, row: crate::rx::Element<'b>, matches: core::ops::Range<usize>) -> crate::rx::Element<'b> {
        row.style_with(move |cx, style| if cx[self.visible][matches.clone()].contains(&true) { style } else { style.hidden() })
    }

    fn input(self, label: crate::rx::Text, refs: &'b [Input<'b, Option<crate::view::ElementRef>>]) -> crate::rx::text_input::TextInput<'b> {
        crate::rx::text_input::TextInput::new(self.query).node_ref(self.field).placeholder(label)
            .input_kind(crate::editing::InputKind::Search)
            .searching_list(self.panel, move |cx| cx[self.pasted] = cx[self.pasted].wrapping_add(1))
            .menu_focus(self.focus, move |cx, event| {
                use crate::events::Key;
                use crate::rx::collection::{Delegate, LinearDelegate};
                let modifiers = event.modifiers;
                if modifiers.alt || modifiers.control || modifiers.platform || modifiers.shift { return false; }
                match event.key {
                    Key::Up | Key::Down | Key::Home | Key::End => {
                        let delegate = LinearDelegate::new(&cx[self.enabled]);
                        let from = cx[self.focus.active].or(cx[self.parked]);
                        let next = match event.key {
                            Key::Up => from.and_then(|from| delegate.above(&from)).or_else(|| delegate.last()),
                            Key::Down => from.and_then(|from| delegate.below(&from)).or_else(|| delegate.first()),
                            Key::Home => delegate.first(),
                            _ => delegate.last(),
                        };
                        cx[self.focus.keyboard] = true;
                        cx[self.focus.active] = next;
                        cx[self.pending] = false;
                        cx[self.parked] = None;
                        if let Some(el) = next.and_then(|i| cx[refs[i]]) {
                            crate::graph::with(|graph| graph.after_layout(crate::graph::AfterLayout::Reveal(el.0)));
                        }
                        true
                    }
                    Key::Left | Key::Right | Key::Enter => {
                        if (event.key == Key::Enter || (event.key == Key::Left) == super::rtl_here())
                            && let Some(at) = cx[self.focus.active]
                            && let Some(action) = self.keys.borrow()[at]
                            && (if event.repeat { event.key == Key::Enter } else { action(cx, event.key != Key::Enter) }) { return true; }
                        if event.key != Key::Enter {
                            if let Some(at) = cx[self.focus.active] { cx[self.parked] = Some(at); }
                            cx[self.focus.active] = None;
                            cx[self.focus.keyboard] = true;
                            cx[self.pending] = false;
                        }
                        false
                    }
                    _ => false,
                }
            })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entrance { Pointer, First, Last }

/// Where a menu opens: below an element, or at a point.
#[derive(Clone, Copy)]
enum MenuAnchor<'b> {
    Inline,
    Element(Input<'b, Option<crate::view::ElementRef>>),
    Isolated(Input<'b, Option<crate::view::ElementRef>>),
    Tray,
    Point(Input<'b, (f32, f32)>),
    /// Beside a menu's item: a submenu.
    Beside(Input<'b, Option<crate::view::ElementRef>>),
}

/// A submenu's way back to its parent: the item that opened it (Left
/// returns focus there), and whether the keyboard opened it (then its first
/// item takes focus).
#[derive(Clone, Copy)]
struct Parent<'b> {
    return_to: Input<'b, Option<crate::view::ElementRef>>,
    by_key: Input<'b, bool>,
    contain_focus: bool,
    dialog: Option<&'b crate::rx::Text>,
}

/// An area whose menu opens where it is right-clicked, or from the
/// keyboard's context-menu key at its corner, after the kit's
/// `ContextMenu`.
pub struct ContextMenu<'b> { children: Vec<View<'b>>, menu: PopupMenu<'b>, open: super::Binding<'b, bool>, id: Option<crate::name::NameId>, style: StyleRefinement }

impl Styled for ContextMenu<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> ContextMenu<'b> {
    /// An empty area with an empty menu.
    pub fn new() -> Self { ContextMenu { children: Vec::new(), menu: PopupMenu::new(), open: super::Binding::own(false), id: None, style: StyleRefinement::default() } }
    /// Whether its menu is open, kept where the app says (written `true`
    /// from outside, it opens at the area's corner).
    pub fn open(self, open: impl super::IntoBinding<'b, bool>) -> Self { super::Changes::with_value(self, open) }
    /// Adds a child to the area.
    pub fn child(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.children.push(view.into_view()); self }
    /// Builds the menu's entries.
    pub fn menu(mut self, build: impl FnOnce(PopupMenu<'b>) -> PopupMenu<'b>) -> Self { self.menu = build(self.menu); self }
}

impl Default for ContextMenu<'_> {
    fn default() -> Self { Self::new() }
}

accessible!(ContextMenu, menu.metadata);

impl<'b> crate::rx::Component<'b> for ContextMenu<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let ContextMenu { children, menu, open, id, style } = self;
        let open = cx.place(open);
        let point = cx.input((0.0f32, 0.0f32));
        let dismissed_by = cx.input(None::<u64>);
        let area = cx.node_ref();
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
                if !menu.can_open(cx) { return; }
                placed.set(true);
                cx[point] = event.position;
                cx[open] = true;
                event.stop_propagation();
            })
            // A finger resting on it past the long-press threshold opens
            // the menu where it rests (iOS has no right click); lifted
            // sooner, it is an ordinary tap.
            .on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, event| {
                if !menu.can_open(cx) || !crate::events::pressed_by_touch() { return; }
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
                if event.kit_action() == Some(crate::keymap::KitAction::ContextMenu) && menu.can_open(cx) {
                    let b = cx[area].map(|el| el.bounds()).unwrap_or_default();
                    placed.set(true);
                    cx[point] = (b.x + 8.0, b.y + 8.0);
                    cx[open] = true;
                    event.stop_propagation();
                }
            });
        for child in children { root = root.child(child); }
        root = root.child(crate::rx::show(move |cx| cx[open] && menu.can_open(cx)).presence(crate::motion::Motion::Fast).then(move |crate::rx::Row { cx, presence: shown, .. }| {
            let close: crate::rx::Callback<'_, '_> = cx.alloc(crate::rx::callback(move |cx| cx[open] = false));
            crate::rx::portal(menu_panel(cx, menu, this, MenuAnchor::Point(point.within()), open, dismissed_by.within(), close, shown, None, None, None, None))
        }));
        root.take_app_style(&style);
        root.id = id;
        root
    }
}

/// An application's menu bar: a row of titles, each opening its menu. As
/// desktop menu bars do: a click opens a menu; while one is open, the
/// pointer moving onto another title opens that one; in an open menu,
/// Left and Right open the next menu; Down or Enter on a title opens it.
pub struct MenuBar<'b> {
    caps: crate::rx::Capabilities<'b>, menus: Vec<(crate::rx::Text, PopupMenu<'b>)>, open: super::Binding<'b, Option<usize>>, id: Option<crate::name::NameId>, style: StyleRefinement }

impl Styled for MenuBar<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> MenuBar<'b> {
    /// An empty menu bar.
    pub fn new() -> Self { MenuBar { caps: Default::default(), menus: Vec::new(), open: super::Binding::own(None), id: None, style: StyleRefinement::default() } }
    /// Which menu is open (by its place in the bar), kept where the app
    /// says.
    pub fn open(self, open: impl super::IntoBinding<'b, Option<usize>>) -> Self { super::Changes::with_value(self, open) }
    /// A menu titled `title`.
    pub fn menu(mut self, title: impl Into<crate::rx::Text>, build: impl FnOnce(PopupMenu<'b>) -> PopupMenu<'b>) -> Self { self.menus.push((title.into(), build(PopupMenu::new()))); self }
}

impl Default for MenuBar<'_> {
    fn default() -> Self { Self::new() }
}

capabilities!(MenuBar, caps => );

impl<'b> crate::rx::Component<'b> for MenuBar<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let MenuBar { caps, menus, open, id, style } = self;
        let root = {
            let count = menus.len();
            let menus: &'b Vec<(crate::rx::Text, PopupMenu<'b>)> = cx.alloc(menus);
            let open = cx.place(open);
            let this = cx.this();
            let look = kit::<crate::looks::Button>(&crate::looks::ButtonOptions { variant: crate::components::ButtonVariant::Ghost, outline: false, size: crate::components::Size::Small, compact: false, icon_only: false });
            let mut root = crate::rx::row().role(Role::MenuBar).gap_1();
            for (i, (title, menu)) in menus.iter().enumerate() {
                let anchor = cx.node_ref();
                let panel_ref = cx.node_ref();
                let shown = cx.input(false);
                let dismissed_by = cx.input(None::<u64>);
                // This menu's open cell follows the bar's, both ways.
                cx.effect(move |cx| cx[open] == Some(i), move |cx, on| { let cx = cx; if cx[shown] != on { cx[shown] = on; } });
                cx.effect(move |cx| cx[shown], move |cx, on| { let cx = cx; if !on && cx[open] == Some(i) { cx[open] = None; } });
                // A title owns its portal. Two panels can coexist while
                // the previous one fades out during keyboard or hover navigation.
                let trigger = div().part(crate::name::Part::Item(i as u32))
                    .role(Role::MenuItem).focusable().node_ref(anchor).look(&look).aria_haspopup(crate::a11y::Popup::Menu).aria_controls(panel_ref).expanded(move |cx| cx[open] == Some(i))
                    .on(crate::rx::Click, move |cx, _| {
                        if !menu.can_open(cx) { return; }
                        let press = crate::events::current_press();
                        if press.is_some() && cx[dismissed_by] == press { return; }
                        cx[open] = if cx[open] == Some(i) { None } else { Some(i) };
                    })
                    .on(crate::rx::Hover, move |cx, &over| if over && cx[open].is_some() && cx[open] != Some(i) && menu.can_open(cx) {
                        cx[open] = Some(i);
                        if let Some(el) = cx[anchor] { el.focus(); }
                    })
                    .on(crate::rx::KeyDown, move |cx, event| {
                        if matches!(event.kit_action(), Some(crate::keymap::KitAction::Down)) && cx[open] != Some(i) && menu.can_open(cx) {
                            cx[open] = Some(i);
                            event.stop_propagation();
                        }
                    })
                    .child(title.element())
                    .child(crate::rx::show(move |cx| cx[shown] && menu.can_open(cx)).presence(crate::motion::Motion::Fast).then(move |crate::rx::Row { cx, presence, .. }| {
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
            root = caps.apply(root);
            root.id = id;
            root
        };
        super::restyle(root.into(), style)
    }
}

controls! {
    { DropdownMenu => value(bool): open; id: id; disabled: disabled }
    { ContextMenu => value(bool): open; id: id }
    { MenuBar => value(Option<usize>): open; id: id }
}
