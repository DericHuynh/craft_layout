//! Menus, after GPUI-Kit's `PopupMenu`, `DropdownMenu` and `ContextMenu`.
//! An open menu has focus: Up and Down move through its items (past the
//! disabled ones), Home and End go to the ends, Enter or Space chooses,
//! Escape and Tab close it. Choosing closes it, and focus goes back to
//! what opened it.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::common::identified_component;
use crate::name::{IdSpec, Part};
use super::common::styled_component;
use super::icon::{Icon, IconName};
use super::kbd::Kbd;
use super::popover::OverlayState;
use crate::a11y::Role;
use crate::events::MouseButton;
use crate::graph::Placement;
use crate::reactive::{Signal, untrack};
use crate::style::{StyleRefinement, Styled, px};
use crate::view::{FluentBuilder, InteractiveElement, IntoProp, IntoView, NodeRef, ParentElement, Prop, Text, View, portal, scoped, presence};
use crate::motion::Motion;
use alloc::boxed::Box;
use crate::keymap::Shortcut;
use alloc::vec::Vec;

identified_component!(DropdownMenu<'_> => id, ContextMenu<'_> => id);

/// One choice in a menu.
pub struct MenuItem<'a> {
    label: Text<'a>,
    accessibility_label: Option<Text<'a>>,
    icon: Option<IconName>,
    shortcut: Option<Shortcut>,
    /// The action it runs, by name.
    action: Option<crate::name::NameId>,
    checked: Option<Prop<'a, bool>>,
    disabled: bool,
    on_click: Option<Box<dyn Fn(&crate::events::ClickEvent) + 'a>>,
}

impl<'a> MenuItem<'a> {
    pub fn new(label: impl Into<Text<'a>>) -> Self {
        Self { label: label.into(), accessibility_label: None, icon: None, shortcut: None, action: None, checked: None, disabled: false, on_click: None }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Keys shown on the right. Prefer [`MenuItem::action`], which shows
    /// what the keymap binds, so the menu can't disagree with the keys.
    pub fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    /// Run `action` when chosen, as its keys do: from the element focused
    /// after the menu closes (its trigger), up. Shows the shortcut the
    /// keymap binds to it.
    pub fn action(mut self, action: impl crate::keymap::Action) -> Self {
        if self.shortcut.is_none() {
            self.shortcut = crate::keymap::shortcut_for(action.clone());
        }
        self.action = Some(crate::name::intern(&action));
        self
    }

    /// A check mark while `checked`.
    pub fn checked(mut self, checked: impl IntoProp<'a, bool>) -> Self {
        self.checked = Some(checked.into_prop());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The name assistive technology reads; the label by default.
    pub fn accessibility_label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    pub fn on_click(mut self, on_click: impl Fn(&crate::events::ClickEvent) + 'a) -> Self {
        self.on_click = Some(Box::new(on_click));
        self
    }
}

enum Entry<'a> {
    Item(MenuItem<'a>),
    Separator,
    Label(Text<'a>),
}

/// A menu's entries, as GPUI-Kit's `PopupMenu`.
pub struct PopupMenu<'a> {
    entries: Vec<Entry<'a>>,
    min_width: f32,
}

impl<'a> PopupMenu<'a> {
    pub fn new() -> Self {
        Self { entries: Vec::new(), min_width: 180.0 }
    }

    pub fn item(mut self, item: MenuItem<'a>) -> Self {
        self.entries.push(Entry::Item(item));
        self
    }

    /// An item that calls `on_click`.
    pub fn menu(self, label: impl Into<Text<'a>>, on_click: impl Fn(&crate::events::ClickEvent) + 'a) -> Self {
        self.item(MenuItem::new(label).on_click(on_click))
    }

    /// An item with a check mark while `checked`.
    pub fn menu_with_check(self, label: impl Into<Text<'a>>, checked: impl IntoProp<'a, bool>, on_click: impl Fn(&crate::events::ClickEvent) + 'a) -> Self {
        self.item(MenuItem::new(label).checked(checked).on_click(on_click))
    }

    pub fn separator(mut self) -> Self {
        if !matches!(self.entries.last(), None | Some(Entry::Separator)) {
            self.entries.push(Entry::Separator);
        }
        self
    }

    /// A heading over the items after it.
    pub fn label(mut self, label: impl Into<Text<'a>>) -> Self {
        self.entries.push(Entry::Label(label.into()));
        self
    }

    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    /// The items' enabled flags, in order.
    fn enabled(&self) -> Vec<bool> {
        self.entries.iter().filter_map(|entry| if let Entry::Item(item) = entry { Some(!item.disabled) } else { None }).collect()
    }
}

impl Default for PopupMenu<'_> {
    fn default() -> Self {
        Self::new()
    }
}

/// An open menu's state, shared by its items.
struct MenuState<'a> {
    menu: PopupMenu<'a>,
    enabled: Vec<bool>,
    refs: Vec<&'a NodeRef>,
    close: &'a dyn Fn(),
}

impl MenuState<'_> {
    /// The enabled item `step` from `from` (wrapping), or the first or
    /// last enabled one from no item.
    fn next(&self, from: Option<usize>, step: isize) -> Option<usize> {
        let count = self.enabled.len() as isize;
        if count == 0 {
            return None;
        }
        let start = from.map_or(if step > 0 { -1 } else { count }, |at| at as isize);
        (1..=count).map(|i| (start + step * i).rem_euclid(count) as usize).find(|&i| self.enabled[i])
    }

    fn focus(&self, index: usize) {
        if let Some(el) = untrack(|| self.refs[index].get()) {
            el.focus();
        }
    }

    fn focused(&self) -> Option<usize> {
        self.refs.iter().position(|node_ref| untrack(|| node_ref.get()).is_some_and(|el| untrack(|| el.is_focused())))
    }
}

/// The open menu: its items in a column, in the overlay layer.
fn menu_panel<'b>(state: &'b MenuState<'b>, anchor: Anchor<'b>, shown: &'b crate::view::Presence<'b>) -> View<'b> {
    let mut index = 0;
    let look = |part| crate::recipe::ambient_look::<crate::looks::List>(&part);
    let row_look = look(crate::looks::ListPart::MenuItem);
    let icon_look = look(crate::looks::ListPart::ItemIcon);
    let rows = state.menu.entries.iter().map(|entry| match entry {
        Entry::Separator => (true, column().look(&look(crate::looks::ListPart::Separator)).into_view()),
        Entry::Label(label) => (false, column().look(&look(crate::looks::ListPart::Label)).child(&**label).into_view()),
        Entry::Item(item) => {
            let at = index;
            index += 1;
            let disabled = item.disabled;
            let row = row().items_center()
                .role(Role::MenuItem)
                .node_ref(state.refs[at])
                // Named by its label; the shortcut is a description, not
                // part of the name.
                .when(item.shortcut.is_some() || item.accessibility_label.is_some(), |row| row.aria_label(item.accessibility_label.as_deref().unwrap_or(&item.label)))
                .when_some(item.shortcut, |row, keys| row.aria_description(keys.symbols()))
                .when_some(item.checked.as_ref(), |row, checked| row.checked(move || checked.get()))
                .when(disabled, |row| row.aria_disabled(true).refine_style(&row_look.disabled))
                .when(!disabled, |row| {
                    row.focusable()
                        .tab_stop(false)
                        .cursor_pointer()
                        .look(&row_look.interactions())
                        .on_hover(move |over| {
                            if over {
                                state.focus(at);
                            }
                        })
                        .on_click(move |event| {
                            (state.close)();
                            if let Some(on_click) = &item.on_click {
                                on_click(event);
                            }
                            if let Some(action) = item.action {
                                crate::events::run_action(action);
                            }
                        })
                })
                .refine_style(&row_look.base)
                .map(|row| match &item.checked {
                    Some(checked) => row.item(column().size_4().child(crate::view::dynamic(move || checked.get().then(|| Icon::new(IconName::Check)))), |it| it.flex_shrink_0()),
                    None => row,
                })
                .when_some(item.icon, |row, icon| row.child(column().look(&icon_look).child(Icon::new(icon))))
                .item(column().whitespace_no_wrap().child(&*item.label), |it| it.flex_1())
                .when_some(item.shortcut, |row, keys| row.item(Kbd::new(keys), |it| it.ml_4()))
                .into_view();
            (false, row)
        }
    });
    let panel = column()
        .part(Part::Content)
        // In and out with a fade; inert while leaving.
        .inert(move || shown.leaving())
        .reactive(move |s| s.opacity(shown.progress()))
        .role(Role::Menu)
        .focus_scope()
        .look(&crate::recipe::ambient_look::<crate::looks::Surface>(&crate::looks::SurfaceKind::Menu))
        .p_1()
        .min_w(px(state.menu.min_width))
        .on_dismiss(move || (state.close)())
        .on_key_down(move |event| {
            let current = state.focused();
            let target = match event.kit_action() {
                Some(crate::keymap::KitAction::Down) => state.next(current, 1),
                Some(crate::keymap::KitAction::Up) => state.next(current, -1),
                Some(crate::keymap::KitAction::First) => state.next(None, 1),
                Some(crate::keymap::KitAction::Last) => state.next(None, -1),
                Some(crate::keymap::KitAction::FocusNext | crate::keymap::KitAction::FocusPrevious) => {
                    (state.close)();
                    event.stop_propagation();
                    return;
                }
                _ => return,
            };
            if let Some(target) = target {
                state.focus(target);
            }
            event.stop_propagation();
        })
        // A separator spans the panel's padding, with room above and below.
        .map(|panel| rows.fold(panel, |panel, (separator, row)| panel.item(row, |it| it.when(separator, |it| it.my_1().mx_neg_1()))));
    match anchor {
        Anchor::Element(to) => panel.anchored(to, Placement::BottomStart, 4.0),
        Anchor::Point(point) => panel.anchored_at(move || point.get(), Placement::BottomStart),
    }
    .into_view()
}

#[derive(Clone, Copy)]
enum Anchor<'a> {
    Element(&'a NodeRef),
    Point(&'a Signal<(f32, f32)>),
}

/// A trigger that opens a menu under it, as GPUI-Kit's `DropdownMenu`.
pub struct DropdownMenu<'a> {
    id: Option<IdSpec>,
    trigger: Option<View<'a>>,
    menu: PopupMenu<'a>,
    style: StyleRefinement,
}

styled_component!(DropdownMenu<'_>);

impl<'a> DropdownMenu<'a> {
    pub fn new() -> Self {
        Self { id: None, trigger: None, menu: PopupMenu::new(), style: StyleRefinement::default() }
    }

    pub fn trigger(mut self, trigger: impl IntoView<'a>) -> Self {
        self.trigger = Some(trigger.into_view());
        self
    }

    pub fn menu(mut self, build: impl FnOnce(PopupMenu<'a>) -> PopupMenu<'a>) -> Self {
        self.menu = build(self.menu);
        self
    }
}

impl<'a> IntoView<'a> for DropdownMenu<'a> {
    fn into_view(self) -> View<'a> {
        let DropdownMenu { id, trigger, menu, style } = self;
        scoped(move |cx| {
            let overlay: &OverlayState<'_> = cx.overlay_state();
            let anchor = cx.node_ref();
            let close: &dyn Fn() = cx.alloc(move || overlay.dismiss());
            let enabled = menu.enabled();
            let refs = enabled.iter().map(|_| cx.node_ref()).collect();
            let state = cx.alloc(MenuState { menu, enabled, refs, close });
            column()
                .id_spec(id)
                .node_ref(anchor)
                .expanded(move || overlay.is_open())
                .on_click(move |_| overlay.toggle())
                // Down on the trigger opens the menu too.
                .on_key_down(move |event| {
                    if event.kit_action() == Some(crate::keymap::KitAction::Down) && !untrack(|| overlay.is_open()) {
                        overlay.open.set(true);
                        event.stop_propagation();
                    }
                })
                .when_some(trigger, |root, trigger| root.child(trigger))
                .child(presence(move || overlay.is_open(), Motion::Fast, move |_, shown| portal(menu_panel(state, Anchor::Element(anchor), shown)).into_view()))
                .refine_style(&style)
                .into_view()
        })
    }
}

/// An area whose right-click (or the Menu key's Shift+F10) opens a menu at
/// the pointer, as GPUI-Kit's `ContextMenu`.
pub struct ContextMenu<'a> {
    id: Option<IdSpec>,
    children: Vec<crate::view::Child<'a>>,
    menu: PopupMenu<'a>,
    style: StyleRefinement,
}

styled_component!(ContextMenu<'_>);

impl<'a> ContextMenu<'a> {
    pub fn new() -> Self {
        Self { id: None, children: Vec::new(), menu: PopupMenu::new(), style: StyleRefinement::default() }
    }

    pub fn menu(mut self, build: impl FnOnce(PopupMenu<'a>) -> PopupMenu<'a>) -> Self {
        self.menu = build(self.menu);
        self
    }
}

impl<'a> ParentElement<'a> for ContextMenu<'a> {
    type Layout = crate::view::Sequence;

    fn children_mut(&mut self) -> &mut Vec<crate::view::Child<'a>> {
        &mut self.children
    }
}

impl<'a> IntoView<'a> for ContextMenu<'a> {
    fn into_view(self) -> View<'a> {
        let ContextMenu { id, children, menu, style } = self;
        scoped(move |cx| {
            let open = cx.signal(false);
            let point = cx.signal((0.0f32, 0.0f32));
            let close: &dyn Fn() = cx.alloc(move || open.set(false));
            let enabled = menu.enabled();
            let refs = enabled.iter().map(|_| cx.node_ref()).collect();
            let state = cx.alloc(MenuState { menu, enabled, refs, close });
            let area = cx.node_ref();
            column()
                .id_spec(id)
                .node_ref(area)
                .on_mouse_down(MouseButton::Right, move |event| {
                    point.set(event.position);
                    open.set(true);
                    event.stop_propagation();
                })
                .on_key_down(move |event| {
                    if event.kit_action() == Some(crate::keymap::KitAction::ContextMenu) {
                        let bounds = untrack(|| area.get()).map(|el| el.bounds()).unwrap_or_default();
                        point.set((bounds.x + 8.0, bounds.y + 8.0));
                        open.set(true);
                        event.stop_propagation();
                    }
                })
                .child_items(children)
                .child(presence(move || open.get(), Motion::Fast, move |_, shown| portal(menu_panel(state, Anchor::Point(point), shown)).into_view()))
                .refine_style(&style)
                .into_view()
        })
    }
}
