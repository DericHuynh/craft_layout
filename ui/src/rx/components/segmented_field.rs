use super::{Ctx, Flag, Ui, div, kit};
use crate::a11y::{Role, State};
use crate::alloc_prelude::*;
use crate::events::{Key, MouseButton};
use crate::rx::{Element, Input, Text};
use crate::style::Styled;
use crate::view::ElementRef;

pub(super) type SegmentTyper<'b> = &'b dyn Fn(&mut Ctx<'b>, char) -> bool;

/// Focus, editability and digit entry shared by date and time segments.
#[derive(Clone, Copy)]
pub(super) struct SegmentedField<'b> {
    nodes: &'b [Input<'b, Option<ElementRef>>],
    disabled: Flag<'b>,
    read_only: Flag<'b>,
    required: bool,
}

impl<'b> SegmentedField<'b> {
    pub fn new(cx: &mut Ui<'b>, count: usize, disabled: Flag<'b>, read_only: Flag<'b>, required: bool) -> Self {
        let nodes: Vec<_> = (0..count).map(|_| cx.node_ref()).collect();
        Self { nodes: cx.alloc(nodes), disabled, read_only, required }
    }

    pub fn disabled(self, cx: &Ctx<'b>) -> bool { self.disabled.holds(cx) }

    pub fn can_edit(self, cx: &Ctx<'b>) -> bool { !self.disabled(cx) && !self.read_only.holds(cx) }

    pub fn node(self, index: usize) -> Input<'b, Option<ElementRef>> { self.nodes[index] }

    pub fn focus(self, cx: &Ctx<'b>, index: usize) {
        if let Some(element) = self.nodes.get(index).and_then(|node| cx[*node]) { element.focus(); }
    }

    pub fn move_horizontal(self, cx: &Ctx<'b>, index: usize, key: Key, rtl: bool) {
        if (key == Key::Right) != rtl { self.focus(cx, index + 1); }
        else if let Some(previous) = index.checked_sub(1) { self.focus(cx, previous); }
    }

    pub fn finish_digit<T: 'static>(self, cx: &mut Ctx<'b>, index: usize, buffer: Input<'b, Option<T>>, pending: Option<T>) {
        let advance = pending.is_none();
        cx[buffer] = pending;
        if advance { self.focus(cx, index + 1); }
    }

    fn states(self, element: Element<'b>) -> Element<'b> {
        element.state(State::Disabled, move |cx| self.disabled(cx))
            .state(State::ReadOnly, move |cx| self.read_only.holds(cx))
            .state(State::Required, move |_| self.required)
    }

    pub fn group(self) -> Element<'b> {
        let look = kit::<crate::looks::TextInput>(&crate::looks::TextInputPart::Field);
        self.states(crate::rx::row().items_center().gap_0p5().look(&look).role(Role::Group))
            .style_with(move |cx, s| if self.disabled(cx) { s.opacity(0.5) } else { s })
            .on(crate::rx::MouseDown(MouseButton::Left), move |cx, _| {
                if !self.disabled(cx) { self.focus(cx, 0); }
            })
    }

    pub fn segment<T: 'static>(self, index: usize, name: impl Into<Text>, buffer: Input<'b, Option<T>>) -> Element<'b> {
        let accent = crate::theme::colors().accent;
        self.states(div().px_1().rounded_sm().role(Role::SpinButton).aria_label(name).node_ref(self.node(index))
            .focusable().tab_stop(move |cx| !self.disabled(cx)))
            .when(State::Focus, move |s| s.bg(accent))
            .on(crate::rx::Focus, move |cx, _| cx[buffer] = None)
            .on(crate::rx::MouseDown(MouseButton::Left), move |cx, event| {
                if !self.disabled(cx) { self.focus(cx, index); }
                event.stop_propagation();
            })
    }

    /// Rechecks focus after each character because a full segment advances it.
    pub fn typed(self, element: Element<'b>, typers: &'b [SegmentTyper<'b>]) -> Element<'b> {
        element.on(crate::rx::Typed, move |cx, text| {
            if !self.can_edit(cx) { return; }
            for c in text.chars() {
                let Some(index) = self.nodes.iter().position(|node| cx[*node].is_some_and(|element| element.is_focused())) else { break; };
                typers[index](cx, c);
            }
        })
    }
}
