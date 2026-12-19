//! A target for text and files dropped or pasted from the clipboard.

use super::*;
use crate::rx::collection::dnd::{DropOperation, Flat};
use crate::rx::drag::{DragAndDrop, DragItem, DropItems, RootDrop, Wiring};
use crate::rx::{At, Clipboard, Text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Peer { DropControl }
impl crate::name::Names<crate::name::kind::Peer> for Peer {}

/// A named drop target with a keyboard-accessible control and visible content.
pub struct DropZone<'b> {
    label: Text,
    name: Option<Text>,
    children: Vec<View<'b>>,
    disabled: Option<super::Prop<'b, bool>>,
    on_drop: Option<Box<dyn Fn(&mut Ui<'b>, &RootDrop<()>) + 'b>>,
    drop_operation: Option<crate::rx::drag::DropOperationRule<'b>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> DropZone<'b> {
    /// A drop zone named by its visible label.
    pub fn new(label: impl Into<Text>) -> Self {
        Self { label: label.into(), name: None, children: Vec::new(), disabled: None, on_drop: None, drop_operation: None, id: None, style: StyleRefinement::default() }
    }
    /// Overrides the name announced by assistive technology.
    pub fn accessibility_label(mut self, name: impl Into<Text>) -> Self { self.name = Some(name.into()); self }
    /// A view inside the zone, such as a button that selects files.
    pub fn child(mut self, view: impl IntoView<'b>) -> Self { self.children.push(view.into_view()); self }
    /// Receives text or files. Pasting text supplies a copy operation.
    pub fn on_drop(mut self, f: impl Fn(&mut Ui<'b>, &RootDrop<()>) + 'b) -> Self {
        self.on_drop = Some(Box::new(f));
        self
    }
    /// Chooses which operation the drop target accepts from a drag offer.
    pub fn drop_operation(mut self, f: impl Fn(&Ctx<'b>, crate::rx::drag::DropOffer<'_>) -> DropOperation + 'b) -> Self {
        self.drop_operation = Some(Box::new(f));
        self
    }
}

impl Styled for DropZone<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> From<DropZone<'b>> for View<'b> {
    fn from(zone: DropZone<'b>) -> View<'b> {
        crate::rx::view(move |cx| {
            let DropZone { label, name, children, disabled, on_drop, drop_operation, id, style } = zone;
            let disabled = cx.disabled_flag(disabled);
            let label_ref = cx.node_ref();
            let control = cx.node_ref();
            let focused = cx.input(false);
            let handler = on_drop.map(|f| &**cx.alloc(f));
            let mut config = DragAndDrop::new().refuse_items().accept_text().accept_files();
            config.root_droppable = Some(Box::new(move |cx| !disabled.holds(cx)));
            config.root_name = Some(name.clone().unwrap_or_else(|| label.clone()));
            config.drop_operation = drop_operation;
            if let Some(f) = handler { config = config.on_root_drop(move |cx, drop| f(cx, drop)); }
            let rtl = cx.flag(None);
            let zone = crate::rx::drag::zone(cx, config, Wiring {
                flow: &|_, visit| visit(&Flat(&[])),
                text: &|_, _| String::new(),
                focused: &|_| None,
                selected: &|_| Vec::new(),
                disabled: &|_, _| false,
                focus: &|_, _, _| {},
                select: &|_, _| {},
                reveal: &|_, _| {},
                acts: &|_, _| false,
                folder: None,
                expand: None,
                scroll_by: None,
                orientation: crate::a11y::Orientation::Vertical,
                line_len: None,
                rtl,
                mac: crate::platform::platform().primary_is_command(),
                focus_root: false,
                role: Role::Button,
            });
            let button = div().role(Role::Button).focusable().node_ref(control).peer(Peer::DropControl)
                .visually_hidden().pointer_events_none().place(At::overlay(|at| at.left_0().top_0()))
                .disabled(move |cx| disabled.holds(cx))
                .inert(move |cx| zone.keyboard_drop_refused(cx))
                .aria_description_with(move |cx| zone.root_drop_hint(cx))
                .on(crate::rx::Click, move |cx, event| {
                    if !disabled.holds(cx) { zone.activate_root(cx); }
                    event.stop_propagation();
                });
            let mut button = match name {
                Some(name) => button.aria_label(name),
                None => button.aria_labelled_by_ref(label_ref),
            };
            if let Some(f) = handler {
                button = button.clipboard(Clipboard::new().on_paste(move |cx, text| {
                    if text.is_empty() || disabled.holds(cx) { return; }
                    let items = DropItems {
                        texts: alloc::vec![String::from(text)],
                        data: alloc::vec![DragItem::text("text/plain", text)],
                        ..DropItems::default()
                    };
                    f(cx, &RootDrop { items, internal: false, operation: DropOperation::Copy });
                }));
            }
            let mut panel = div().gap_2().p_4().border_1().border_dashed().rounded_md()
                .when(State::peer(Peer::DropControl, State::FocusVisible), |style| style.outline(2.0, crate::theme::colors().ring))
                .child(div().role(Role::Text).node_ref(label_ref).child(label.element()));
            for child in children { panel = panel.child(child); }
            let mut root = div().rounded_md()
                .when(crate::condition::rule(move |cx| zone.root_targeted(cx)), |style| style.outline(2.0, crate::theme::colors().ring))
                .on(crate::rx::FocusWithin, move |cx, &within| cx[focused] = within)
                .on(crate::rx::Click, move |cx, _| {
                    if !cx[focused] && !disabled.holds(cx) && let Some(button) = cx[control] {
                        crate::events::focus_with(Some(button.0), false);
                    }
                })
                .on(crate::rx::KeyDown, move |cx, event| if zone.keys(cx, event) { event.stop_propagation(); })
                .child(button).child(panel);
            root.id = id;
            root.take_app_style(&style);
            zone.wrap_focus(cx, root, control)
        })
    }
}

controls! {
    { ['b] DropZone<'b> => id: id; disabled: disabled }
}
