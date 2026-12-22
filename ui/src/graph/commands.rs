//! Mutations sent from view code: commands (`send`) and attribute writes
//! (`set`).
//!
//! Invariants:
//! - Commands and pending attributes apply in the order they were sent,
//!   before anything reads the graph next (`with`).
//! - A mutation made while the graph is busy (from a destructor, or a flush
//!   inside a borrow) is queued, never dropped or applied re-entrantly.

use super::*;
use crate::held::TextContent;

/// A mutation of the element graph from view code: bindings, cleanups and
/// reconciliation queue these instead of borrowing the graph, so a mutation
/// made while the graph is borrowed (from a destructor, or a reentrant
/// flush) waits for the borrow to end instead of failing.
pub(crate) enum Command {
    Style(El, Box<Style>),
    /// A style interned already (`Graph::intern_style`).
    SharedStyle(El, Arc<Style>),
    /// Layers interned already (`Graph::intern_layers`).
    SharedLayers(El, Layers),
    Canvas(El, Option<Rc<Vec<CanvasOp>>>),
    Anchor(El, Option<AnchorSpec>),
    Remove(El),
    /// The style layers that resolve an element's style and what each
    /// sets, in resolution order, for the inspector.
    Layers(El, Vec<(String, Vec<&'static str>)>),
    /// An overlay that is a focus scope of this kind: a press inside
    /// keeps focus in or before it, and it gives focus back when it goes.
    FocusScope(El, FocusScope, Option<crate::name::NameId>),
    RestoreTarget(El, Option<El>),
    RestoreCallback(El, crate::focus::RestoreCallback),
}

/// What kind of focus scope an overlay is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FocusScope {
    /// Focus enters it, Tab stays inside, and focus goes back when it goes.
    Modal,
    /// Focus enters it and goes back when it goes; Tab may leave (a menu).
    Enter,
    /// It restores focus on removal but leaves its initial focus to its children.
    Restore,
    /// After focus enters, Tab wraps and focus stays here until the scope goes.
    Contain,
    /// Focus stays where it was (a combobox's field) and a press inside
    /// does not move it: a list that answers a field it belongs to.
    Stay,
}

/// An element's property a binding sets (`reactive/FAMILIES.md` §3.10, U1):
/// one of its input attributes, written by its binding family's delivery
/// straight into the element, not through the command queue.
pub(crate) enum Attr {
    Text(TextContent),
    TextSpans(Vec<crate::text::TextSpan>),
    TextViewport(Option<crate::text::TextViewport>),
    /// The accessible name, and the message it came from.
    Label(ElementText, Option<crate::name::NameId>),
    /// The value as text, for assistive technology.
    ValueText(TextContent),
    /// The node operated by this control.
    Controls(Option<crate::view::ElementRef>),
    LabelSource([Option<crate::view::ElementRef>; 2]),
    DescriptionSource([Option<crate::view::ElementRef>; 2]),
    DetailsSource(Option<crate::view::ElementRef>),
    /// Its description (`aria-description`); empty: none.
    Description(ElementText),
    /// Its localized role name (`aria-roledescription`).
    RoleDescription(ElementText),
    /// A range's value, minimum and maximum, for assistive technology.
    Value(Option<[f32; 3]>),
    /// Its place in its set and the set's size, for assistive technology.
    SetPosition(Option<(usize, usize)>),
    /// Whether a row's branch is expanded, when the row has children.
    Expanded(Option<bool>),
    /// Where it stands in a tree or a grid (`Element::aria_structure_with`).
    Structure(crate::a11y::Structure),
    /// Whether Tab stops at a focusable element.
    TabStop(bool),
    /// Whether an element is inert (leaving): see `Node::inert`.
    Inert(bool),
    /// A state assistive technology reads.
    State(crate::a11y::State, bool),
    /// An app's state (`Names<kind::State>`), as its bit.
    StateBit(u32, bool),
    /// An offset the app asked for, applied after the next layout.
    ScrollTo((f32, f32)),
}

crate::local::window_local! {
    /// Attributes set while the graph was busy (from a destructor, or a
    /// flush inside a graph borrow): set when it is next free, in order.
    pub(super) static PENDING: RefCell<Vec<(El, Attr)>> = RefCell::new(Vec::new());
}

/// Sets attribute `attr` of `el` now, or as soon as the graph is free.
pub(crate) fn set(el: El, attr: Attr) {
    let mut attr = Some(attr);
    let set = lend(|graph| {
        graph.apply_commands();
        graph.set_attr(el, attr.take().expect("not set yet"));
    }).is_some();
    if !set && let Some(attr) = attr { PENDING.with(|p| p.borrow_mut().push((el, attr))); }
}

/// Apply `command` to the graph now, after any queued before it, or queue it
/// while the graph is busy.
pub(crate) fn send(command: Command) {
    // The window ending: its elements go with the graph, whole.
    if matches!(command, Command::Remove(_)) && ENDING.with(|e| e.get()) { return; }
    COMMANDS.with(|commands| commands.borrow_mut().push_back(command));
    let _ = with(|_| ());
}

impl Graph<'_> {
    pub(super) fn apply_commands(&mut self) {
        // Attributes set while the graph was busy, first: they were set
        // before anything queued now.
        let pending = PENDING.with(|p| core::mem::take(&mut *p.borrow_mut()));
        for (el, attr) in pending { self.set_attr(el, attr); }
        // First in, first out; commands sent while one applies join the
        // back.
        while let Some(command) = COMMANDS.with(|commands| commands.borrow_mut().pop_front()) {
            match command {
                Command::Style(el, style) => self.set_style(el, *style),
                Command::SharedStyle(el, style) => self.set_style_shared(el, style),
                Command::SharedLayers(el, layers) => if let Some(data) = self.data_mut(el) { data.extra_mut().layers = Some(layers); },
                Command::Canvas(el, canvas) => self.set_canvas(el, canvas),
                Command::Anchor(el, anchor) => self.set_anchor(el, anchor),
                Command::Remove(el) => self.remove(el),
                Command::RestoreTarget(el, target) => {
                    if self.data(el).is_some() { self.focus.scope_setup.entry(el).or_default().restore_to = target; }
                }
                Command::RestoreCallback(el, callback) => {
                    if self.data(el).is_some() { self.focus.scope_setup.entry(el).or_default().restore_with = Some(callback); }
                }
                Command::FocusScope(el, kind, initial_focus) => {
                    if let Some(data) = self.data(el) {
                        let inert = data.inert;
                        let setup = self.focus.scope_setup.entry(el).or_default();
                        setup.kind = Some(kind);
                        setup.initial_focus = initial_focus;
                        if !inert { self.enter_focus_scope(el, kind); }
                    }
                }
                Command::Layers(el, layers) => {
                    if self.data(el).is_some() {
                        let layers = self.layer_lists.intern(layers);
                        if let Some(data) = self.data_mut(el) { data.extra_mut().layers = Some(layers); }
                    }
                }
            }
        }
    }

    /// Sets an element's attribute (`set`).
    pub(super) fn set_attr(&mut self, el: El, attr: Attr) {
        match attr {
            Attr::Text(text) => self.set_text(el, text),
            Attr::TextSpans(spans) => self.set_spans(el, spans),
            Attr::TextViewport(viewport) => self.set_text_viewport(el, viewport),
            // Applied after the next layout, against the content it lays
            // out: an offset written with the content that needs it (rows
            // inserted above, then the offset that keeps the reader's
            // place) is not clamped to the old content.
            Attr::ScrollTo(offset) => self.after_layout(AfterLayout::ScrollTo(el, offset)),
            Attr::Value(value) => {
                if let Some(data) = self.data_mut(el) {
                    data.extra_mut().semantics.get_or_insert_with(Default::default).value = value;
                }
            }
            Attr::Structure(s) => {
                if let Some(data) = self.data_mut(el) {
                    data.extra_mut().semantics.get_or_insert_with(Default::default).declared.structure = s;
                }
            }
            Attr::SetPosition(at) => {
                if let Some(data) = self.data_mut(el) {
                    data.extra_mut().semantics.get_or_insert_with(Default::default).declared.set_position = at;
                }
            }
            Attr::Expanded(expanded) => {
                if let Some(data) = self.data_mut(el) {
                    data.extra_mut().semantics.get_or_insert_with(Default::default).expanded = expanded;
                }
            }
            Attr::Label(text, key) => {
                if let Some(data) = self.data_mut(el) {
                    let semantics = data.extra_mut().semantics.get_or_insert_with(Default::default);
                    semantics.label = Some(text);
                    semantics.label_message = key;
                }
            }
            Attr::Controls(target) => {
                if let Some(data) = self.data_mut(el) { data.extra_mut().semantics.get_or_insert_with(Default::default).controls = target; }
            }
            Attr::LabelSource(target) => {
                if let Some(data) = self.data_mut(el) { data.extra_mut().semantics.get_or_insert_with(Default::default).label_source = target; }
            }
            Attr::DescriptionSource(target) => {
                if let Some(data) = self.data_mut(el) { data.extra_mut().semantics.get_or_insert_with(Default::default).description_source = target; }
            }
            Attr::DetailsSource(target) => {
                if let Some(data) = self.data_mut(el) { data.extra_mut().semantics.get_or_insert_with(Default::default).details_source = target; }
            }
            Attr::ValueText(text) => {
                if let Some(data) = self.data_mut(el) {
                    data.extra_mut().semantics.get_or_insert_with(Default::default).value_text = Some(text.resolve().0);
                }
            }
            Attr::Description(text) => {
                if let Some(data) = self.data_mut(el) {
                    data.extra_mut().semantics.get_or_insert_with(Default::default).description = (!text.as_str().is_empty()).then_some(text);
                }
            }
            Attr::RoleDescription(text) => {
                if let Some(data) = self.data_mut(el) {
                    data.extra_mut().semantics.get_or_insert_with(Default::default).role_description = Some(text);
                }
            }
            Attr::Inert(inert) => {
                let Some(data) = self.data_mut(el) else { return };
                if data.inert == inert { return; }
                data.inert = inert;
                if inert {
                    self.release_focus(el);
                } else if let Some(kind) = self.focus.scope_setup.get(&el).and_then(|scope| scope.kind) {
                    // A retained scope can reopen before its exit has landed.
                    self.enter_focus_scope(el, kind);
                }
            }
            Attr::TabStop(stop) => {
                if let Some(data) = self.data_mut(el) {
                    data.skip_tab = !stop;
                }
            }
            Attr::State(state, on) => {
                if state.is_semantic()
                    && let Some(data) = self.data_mut(el)
                {
                    data.extra_mut().semantics.get_or_insert_with(Default::default).set(state, on);
                }
                self.set_state_bit(el, state.bit(), on);
                // A control disabled while pressed is no longer pressed (as
                // `:active` ends on a disabled button): the press does not
                // show, and it does not come back when the control is
                // enabled again before the release.
                if state == crate::a11y::State::Disabled && on {
                    if self.pointer.pressed.contains(&el) {
                        self.cancel_pointer_interaction();
                    } else {
                        self.set_state_bit(el, ACTIVE, false);
                    }
                }
            }
            Attr::StateBit(bit, on) => self.set_state_bit(el, bit, on),
        }
    }
}
