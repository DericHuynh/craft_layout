//! A single-line text field on the new API, after the kit's `TextInput`:
//! typing, caret moves by character and word, selection, grapheme-aware
//! deletion, undo and redo, input-method composition, and the host's copy,
//! cut and paste. Its state is cells in its own scope; it edits any
//! writable cell of `String` (an input or a model field).
//!
//! The host reaches the focused field through [`host`]: the old runtime's
//! fields first (`crate::editing`), else this one's.

#[allow(unused_imports)]
#[allow(unused_imports)]
use crate::rx::components::Control;
use crate::alloc_prelude::*;
use super::{Ctx, Text, Ui, View, div, text};
use crate::a11y::Role;
use crate::editing::{next_boundary, prev_boundary, word_after, word_before};
use crate::events::{Key, MouseButton};
use crate::paint::Bounds;
use crate::style::px;
use alloc::boxed::Box;
use core::cell::RefCell;
use crate::rx::{Input};

/// A text field bound to a writable cell of `String`.
pub struct TextInput<'b> {
    build: Box<dyn FnOnce(&mut Ui<'b>, Options<'b>) -> View<'b> + 'b>,
    options: Options<'b>,
}

#[derive(Default)]
struct Options<'b> {
    /// Filled with a handle to the field (to focus it: `Field` does on a
    /// click on its label).
    node_ref: Option<Input<'b, Option<crate::view::ElementRef>>>,
    /// Enter in the field (a form's submit).
    submit: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    /// Its hint, read after its name (else the placeholder's, when it has
    /// a label of its own).
    description: Option<crate::rx::Text>,
    /// Its text can be selected and copied, not edited.
    read_only: bool,
    /// Bare text, without a field's frame (`selectable_text`).
    plain: bool,
    /// Its value is not accepted while this holds: a danger border, and
    /// read as invalid.
    invalid: Option<crate::rx::components::Prop<'b, bool>>,
    /// Shown inside the frame before and after the text (an icon, a unit).
    prefix: Option<View<'b>>,
    suffix: Option<View<'b>>,
    /// Several lines: grows with its text up to this many, then scrolls.
    max_rows: Option<u32>,
    /// A form needs its value: read as required.
    required: bool,
    /// Takes no input while this holds (or a scope around it disables).
    disabled: Option<crate::rx::components::Prop<'b, bool>>,
    /// Its size (one line only): else its subtree's.
    size: Option<crate::components::Size>,
    placeholder: crate::rx::Text,
    label: Option<crate::rx::Text>,
    id: Option<crate::name::NameId>,
    /// Where the caret is, and where the selection starts (byte offsets):
    /// the app's when bound.
    caret: Option<crate::rx::components::Binding<'b, usize>>,
    anchor: Option<crate::rx::components::Binding<'b, usize>>,
    /// Several lines (a textarea), this many tall: the text wraps, Enter
    /// starts a line, Up and Down move between lines.
    rows: Option<u32>,
    /// The app's styles over the field's own (`.flex_1()`, `.w(..)`).
    style: crate::style::StyleRefinement,
    /// What each edit the user makes also does, with the new text.
    on_change: Option<Box<dyn Fn(&mut Ui<'b>, &String) + 'b>>,
    /// Code: monospaced, lines unwrapped and numbered, the caret's marked.
    code: bool,
    /// Its text drawn in styled runs (syntax colors).
    highlight: Option<Box<dyn Fn(&str) -> crate::rx::Text + 'b>>,
}

impl<'b> TextInput<'b> {
    /// A field over `value`: any writable place of `String` (an input, a
    /// model's field, an entry's) or a [`Binding`](crate::rx::components::Binding).
    /// Held erased, so one field's code serves every kind of place.
    pub fn new(value: impl crate::rx::components::IntoBinding<'b, String>) -> Self {
        let value = value.into_binding();
        TextInput { build: Box::new(move |cx, mut options| {
            let value = match options.on_change.take() { Some(heard) => value.on_change(heard), None => value };
            let value = cx.place(value);
            field(cx, value, options)
        }), options: Options::default() }
    }
    /// Shown while the field is empty.
    pub fn placeholder(mut self, text: impl Into<crate::rx::Text>) -> Self { self.options.placeholder = text.into(); self }
    /// `f` after each edit the user makes (typing, a paste, a cut), with
    /// the new text; the app's own writes to the place do not run it.
    pub fn on_change(mut self, f: impl Fn(&mut Ui<'b>, &String) + 'b) -> Self { self.options.on_change = Some(Box::new(f)); self }
    /// Fills `slot` with a handle to the field (to focus it).
    pub fn node_ref(mut self, slot: Input<'b, Option<crate::view::ElementRef>>) -> Self { self.options.node_ref = Some(slot); self }
    /// Where the caret is (a byte offset into the text), kept where the app
    /// says: the app reads it (a status bar's "Col 12"), or writes it to
    /// move the caret. Without [`anchor`](Self::anchor) bound too, a write
    /// leaves the selection's other end where it was.
    pub fn caret(mut self, at: impl crate::rx::components::IntoBinding<'b, usize>) -> Self { self.options.caret = Some(at.into_binding()); self }
    /// Where the selection starts (a byte offset; the caret is its other
    /// end; equal to it, nothing is selected), kept where the app says:
    /// write both to select a range.
    pub fn anchor(mut self, at: impl crate::rx::components::IntoBinding<'b, usize>) -> Self { self.options.anchor = Some(at.into_binding()); self }
    /// Several lines, `rows` tall, after the kit's `Textarea`: its text
    /// wraps, Enter starts a new line (a submit is Ctrl or Cmd with Enter),
    /// Up and Down move between the lines as they are shown, Home and End
    /// go to the ends of the line, and it scrolls down to follow the caret.
    pub fn multiline(mut self, rows: u32) -> Self { self.options.rows = Some(rows.max(1)); self }
    /// Several lines that grow with the text from [`multiline`](Self::multiline)'s
    /// rows up to `rows`, then scroll (the kit's `max_height`).
    pub fn grows_to(mut self, rows: u32) -> Self { self.options.max_rows = Some(rows); self.options.rows.get_or_insert(1); self }
    /// Code, after the kit's `Editor`: monospaced, its lines unwrapped
    /// (it scrolls sideways to follow the caret) and numbered in a gutter,
    /// and the caret's line marked. Several lines (12 unless
    /// [`multiline`](Self::multiline) says).
    pub fn code(mut self) -> Self { self.options.code = true; self.options.rows.get_or_insert(12); self }
    /// Draws its text as `f` styles it: runs of the same words in their own
    /// weights and colors (`crate::highlight` for syntax colors). `f` must
    /// keep every byte, in order.
    pub fn highlight(mut self, f: impl Fn(&str) -> crate::rx::Text + 'b) -> Self { self.options.highlight = Some(Box::new(f)); self }
    /// Its text can be selected and copied, not changed: a field still,
    /// read as read-only.
    pub fn read_only(mut self) -> Self { self.options.read_only = true; self }
    /// Shown as not accepted while `bad` holds: a danger border, and read
    /// as invalid (a [`Field`](crate::rx::components::Field)'s error sets it).
    pub fn invalid(mut self, bad: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.options.invalid = Some(crate::rx::components::Prop::Rule(Box::new(bad))); self }
    /// Shown inside the field's frame, before the text: an icon, a
    /// currency sign. It is not part of the value.
    pub fn prefix(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.options.prefix = Some(view.into_view()); self }
    /// Shown inside the field's frame, after the text: a unit, a button.
    pub fn suffix(mut self, view: impl crate::rx::IntoView<'b>) -> Self { self.options.suffix = Some(view.into_view()); self }
    /// A form needs its value: read as required (a
    /// [`Field`](crate::rx::components::Field)'s `required` sets it).
    pub fn required(mut self) -> Self { self.options.required = true; self }
    /// Whether it says yet when its value is not accepted.
    pub(crate) fn has_invalid(&self) -> bool { self.options.invalid.is_some() }
    /// Runs `f` on Enter in the field: a form's submit.
    pub fn on_submit(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.options.submit = Some(Box::new(f)); self }
    /// Whether it has an accessible name of its own (a [`label`](Self::label)).
    pub(crate) fn has_label(&self) -> bool { self.options.label.is_some() }
}

impl crate::style::Styled for TextInput<'_> {
    fn style_mut(&mut self) -> &mut crate::style::StyleRefinement { &mut self.options.style }
}

impl<'b> From<TextInput<'b>> for View<'b> {
    fn from(t: TextInput<'b>) -> View<'b> {
        let TextInput { build, options } = t;
        super::view(move |cx| build(cx, options))
    }
}

/// The text and selection before an edit; a run of typing or deleting is
/// one step.
struct Snapshot { text: String, anchor: usize, caret: usize }

#[derive(Clone, Copy, PartialEq, Default)]
enum Run { #[default] None, Typing(usize), Deleting(usize) }

#[derive(Default)]
struct History { undo: Vec<Snapshot>, redo: Vec<Snapshot>, run: Run }

const HISTORY: usize = 200;

/// The field's editing state and operations.
struct Editor<'b> {
    value: crate::rx::components::Bound<'b, String>,
    caret: crate::rx::components::Bound<'b, usize>,
    anchor: crate::rx::components::Bound<'b, usize>,
    preedit: Input<'b, String>,
    history: &'b RefCell<History>,
    read_only: bool,
}

impl<'b> Editor<'b> {
    fn within(text: &str, at: usize) -> usize {
        let mut at = at.min(text.len());
        while !text.is_char_boundary(at) { at -= 1; }
        at
    }
    fn latest(&self, cx: &Ctx<'b>) -> (usize, usize) {
        let text = &cx[self.value];
        (Self::within(text, cx[self.anchor]), Self::within(text, cx[self.caret]))
    }
    fn range(&self, cx: &Ctx<'b>) -> (usize, usize) {
        let (a, c) = self.latest(cx);
        (a.min(c), a.max(c))
    }
    fn selected(&self, cx: &Ctx<'b>) -> String {
        let (start, end) = self.range(cx);
        cx[self.value].get(start..end).unwrap_or("").to_string()
    }
    fn set_caret(&self, cx: &mut Ctx<'b>, at: usize, extend: bool) {
        let at = at.min(cx[self.value].len());
        cx[self.caret] = at;
        if !extend { cx[self.anchor] = at; }
    }
    fn record(&self, cx: &Ctx<'b>, run: Run) {
        let (anchor, caret) = self.latest(cx);
        let mut history = self.history.borrow_mut();
        let continues = anchor == caret && run != Run::None && history.run == run;
        if !continues {
            if history.undo.len() == HISTORY { history.undo.remove(0); }
            history.undo.push(Snapshot { text: cx[self.value].clone(), anchor, caret });
        }
        history.redo.clear();
    }
    fn insert(&self, cx: &mut Ctx<'b>, typed: &str) {
        if self.read_only { return; }
        let one = typed.chars().count() == 1;
        let (anchor, caret) = self.latest(cx);
        self.record(cx, if one && anchor == caret { Run::Typing(caret) } else { Run::None });
        let (start, end) = self.range(cx);
        cx[self.value].replace_range(start..end, typed);
        let at = start + typed.len();
        cx[self.caret] = at;
        cx[self.anchor] = at;
        cx[self.preedit] = String::new();
        self.history.borrow_mut().run = if one { Run::Typing(at) } else { Run::None };
    }
    /// Text an input method was still composing becomes part of the
    /// value, at the caret.
    fn commit_preedit(&self, cx: &mut Ctx<'b>) {
        if cx[self.preedit].is_empty() { return; }
        let pending = core::mem::take(&mut cx[self.preedit]);
        self.insert(cx, &pending);
    }
    fn delete(&self, cx: &mut Ctx<'b>, forward: bool) {
        if self.read_only { return; }
        let (start, end) = self.range(cx);
        if start != end { self.insert(cx, ""); return; }
        let (from, to) = if forward { (start, next_boundary(&cx[self.value], start)) } else { (prev_boundary(&cx[self.value], start), start) };
        if from == to { return; }
        self.record(cx, Run::Deleting(start));
        cx[self.value].replace_range(from..to, "");
        cx[self.caret] = from;
        cx[self.anchor] = from;
        self.history.borrow_mut().run = Run::Deleting(from);
    }
    fn select_all(&self, cx: &mut Ctx<'b>) {
        let len = cx[self.value].len();
        cx[self.anchor] = 0;
        cx[self.caret] = len;
    }
    fn undo(&self, cx: &mut Ctx<'b>, redo: bool) {
        if self.read_only { return; }
        let mut history = self.history.borrow_mut();
        let step = if redo { history.redo.pop() } else { history.undo.pop() };
        let Some(step) = step else { return };
        let (anchor, caret) = self.latest(cx);
        let now = Snapshot { text: cx[self.value].clone(), anchor, caret };
        if redo { history.undo.push(now) } else { history.redo.push(now) }
        history.run = Run::None;
        drop(history);
        cx[self.value] = step.text;
        cx[self.anchor] = step.anchor;
        cx[self.caret] = step.caret;
        cx[self.preedit] = String::new();
    }
}

/// What the host asks of the focused field.
pub(crate) enum HostOp<'a> { Copy, Cut, Paste(&'a str), Compose(&'a str), Caret }

/// What the field answers: selected text for copy and cut, the caret for
/// the input method's window.
pub(crate) enum HostOut { Text(Option<String>), Caret(Option<Bounds>), Done }

/// A host request as the field's handler gets it: the operation, and a
/// slot for its answer.
pub(crate) struct HostReq {
    op: OwnedOp,
    out: core::cell::RefCell<Option<HostOut>>,
}

enum OwnedOp { Copy, Cut, Paste(String), Compose(String), Caret }

// The focused field's host handler, an engine node of its scope: set while
// it has focus, cleared when it loses it; stale (does nothing) once the
// field has gone.
crate::local::window_local! {
    static ACTIVE: core::cell::Cell<Option<crate::rx::HandlerId<HostReq>>> = core::cell::Cell::new(None);
}

/// Asks the focused field on the new API; `None` when there is none.
pub(crate) fn host(op: HostOp<'_>) -> Option<HostOut> {
    let id = ACTIVE.with(|a| a.get())?;
    let op = match op {
        HostOp::Copy => OwnedOp::Copy,
        HostOp::Cut => OwnedOp::Cut,
        HostOp::Paste(t) => OwnedOp::Paste(String::from(t)),
        HostOp::Compose(t) => OwnedOp::Compose(String::from(t)),
        HostOp::Caret => OwnedOp::Caret,
    };
    let req = HostReq { op, out: core::cell::RefCell::new(None) };
    super::with_root(|cx| cx.call(id, &req))?;
    crate::app::settle();
    req.out.into_inner()
}

fn field<'b>(cx: &mut Ui<'b>, value: crate::rx::components::Bound<'b, String>, mut options: Options<'b>) -> View<'b> {
    let submit = options.submit.take();
    let len = cx[value].len();
    let (caret, anchor) = (cx.bound_or(options.caret.take(), len), cx.bound_or(options.anchor.take(), len));
    let (preedit, focused) = (cx.input(String::new()), cx.input(false));
    let history = cx.alloc(RefCell::new(History::default()));
    let (read_only, plain) = (options.read_only || options.plain, options.plain);
    let off = cx.disabled_flag(options.disabled.take());
    let bad = cx.flag(options.invalid.take());
    let affixed = options.prefix.is_some() || options.suffix.is_some();
    let rows = options.rows;
    let code = options.code && rows.is_some();
    let highlight: Option<&'b dyn Fn(&str) -> Text> = match options.highlight.take() { Some(f) => Some(&**cx.alloc(f)), None => None };
    // One line takes a size; several lines have no one height.
    let size = if rows.is_none() { crate::env::control_size(cx, options.size) } else { None };
    let ed: &'b Editor<'b> = cx.alloc(Editor { value, caret, anchor, preedit, history, read_only });
    let text_ref = cx.node_ref();
    let text_bounds = cx.bounds_cell();
    let field_bounds = cx.bounds_cell();
    let asked = cx.derive(move |cx| {
        let (anchor, caret) = ed.latest(cx);
        let at = caret + cx[ed.preedit].len();
        let mut bytes = alloc::vec![at, anchor.min(caret), anchor.max(caret)];
        bytes.sort_unstable();
        bytes.dedup();
        bytes
    });
    // Where the caret and the selection's ends are, as the last layout put
    // them: a rule of this field's scope.
    let places = cx.caret_places_cell(text_ref, asked);
    // The host's way in while this field has focus.
    let erased = cx.handler(move |cx, req: &HostReq| {
        let cx = cx;
        let out = match &req.op {
            OwnedOp::Copy => HostOut::Text(Some(ed.selected(cx)).filter(|t| !t.is_empty())),
            OwnedOp::Cut => { let t = ed.selected(cx); if !t.is_empty() { ed.insert(cx, "") } HostOut::Text(Some(t).filter(|t| !t.is_empty())) }
            OwnedOp::Paste(t) => { ed.insert(cx, t); HostOut::Done }
            OwnedOp::Compose(_) if ed.read_only => HostOut::Done,
            OwnedOp::Compose(t) => { cx[ed.preedit] = t.clone(); HostOut::Done }
            OwnedOp::Caret => HostOut::Caret(caret_at(cx, places, text_bounds, ed.latest(cx).1 + cx[ed.preedit].len())),
        };
        *req.out.borrow_mut() = Some(out);
    });
    cx.on_cleanup(move |_| ACTIVE.with(|a| if a.get() == Some(erased) { a.set(None) }));
    // The value with the composition at the caret.
    let shown = move |cx: &Ctx<'b>| {
        let mut shown = cx[value].clone();
        if !cx[preedit].is_empty() {
            let at = ed.latest(cx).1;
            shown.insert_str(at, &cx[preedit]);
        }
        shown
    };
    // Where a byte of the shown text is, relative to the field's content
    // box: a layout output (`places`), written after the layout that put
    // the text there, for the bytes `asked` names.
    let place = move |cx: &Ctx<'b>, byte: usize| -> Option<(f32, f32, f32)> { cx[places].as_ref()?.at(byte) };
    let caret_place = move |cx: &Ctx<'b>| place(cx, ed.latest(cx).1 + cx[preedit].len());
    // The selection's boxes: one on a line; across lines, the first
    // line's rest, the lines between, and the last line's start.
    let selection = move |cx: &Ctx<'b>, part: u8| {
        let (a, c) = ed.latest(cx);
        if a == c || !cx[focused] { return None; }
        let (start, end) = (place(cx, a.min(c))?, place(cx, a.max(c))?);
        if (end.1 - start.1).abs() < 1.0 { return (part == 0).then_some((start.0, start.1, end.0 - start.0, start.2)); }
        let right = cx[text_bounds].width.max(cx[field_bounds].width);
        match part {
            0 => Some((start.0, start.1, (right - start.0).max(4.0), start.2)),
            1 => (end.1 > start.1 + start.2 + 0.5).then(|| (0.0, start.1 + start.2, right, end.1 - start.1 - start.2)),
            _ => Some((0.0, end.1, end.0.max(4.0), end.2)),
        }
    };
    let empty = move |cx: &Ctx<'b>| cx[value].is_empty() && cx[preedit].is_empty();
    // The field scrolls sideways to follow its caret, but only after an
    // edit or a caret move: a restyle (hover, a theme switch) that moves
    // nothing leaves a field the user scrolled where it is (sheet row 43).
    let scroll = cx.input((0.0f32, 0.0f32));
    let follow = cx.input(false);
    // Also once the edited text is laid out (its places): the caret's
    // place is known only then.
    cx.effect(move |cx| (ed.latest(cx), cx[value].len(), cx[preedit].clone(), cx[places].clone()), move |cx, _| { let cx = cx; if !cx[follow] { cx[follow] = true; } });
    cx.effect(move |cx| {
        if !cx[follow] { return None; }
        let (x, y, h) = caret_place(cx)?;
        let (field, text_at) = (cx[field_bounds], cx[text_bounds]);
        // The text's inset from the field's edge, as laid out.
        let (pad_x, pad_y) = ((text_at.x - field.x + cx[scroll].0).max(0.0), (text_at.y - field.y + cx[scroll].1).max(0.0));
        // Several lines scroll down and up to keep the caret's line; one
        // line (or unwrapped code) sideways to keep the caret.
        let down = rows.is_some().then(|| (y, h, cx[scroll].1, (field.height - 2.0 * pad_y).max(1.0)));
        let across = (rows.is_none() || code).then(|| (x, 1.0, cx[scroll].0, (field.width - pad_x - 12.0).max(1.0)));
        Some((across, down))
    }, move |cx, at| {
        let cx = cx;
        let Some((across, down)) = at else { return };
        let next = |(at, extent, offset, visible): (f32, f32, f32, f32)| (if at < offset { at } else if at + extent > offset + visible { at + extent - visible } else { offset }).max(0.0);
        let mut moved = false;
        if let Some(a) = across { let n = next(a); if n != cx[scroll].0 { cx[scroll].0 = n; moved = true; } }
        if let Some(d) = down { let n = next(d); if n != cx[scroll].1 { cx[scroll].1 = n; moved = true; } }
        if !moved { cx[follow] = false; }
    });
    let look = |part| super::components::kit_look::<crate::looks::TextInput>(&part);
    use crate::looks::TextInputPart;
    let name = options.label.clone().or_else(|| Some(options.placeholder.clone()).filter(|p| !p.is_empty()));
    let mut root = div()
        .focusable()
        .role(if plain { Role::Text } else { Role::TextInput })
        .overflow_hidden()
        // Disabled: out of the tab order and unfocusable, so no key or
        // host edit reaches it.
        .state(crate::a11y::State::Disabled, move |cx| off.holds(cx))
        .state(crate::a11y::State::Invalid, move |cx| bad.holds(cx))
        .tab_stop(move |cx| !off.holds(cx));
    // Its value, as screen readers read a field's (and `Harness::value`).
    if !plain { root = root.aria_value_text(move |cx| Text::data(cx[value].clone())); }
    if read_only && !plain { root = root.state(crate::a11y::State::ReadOnly, |_| true); }
    if options.required { root = root.state(crate::a11y::State::Required, |_| true); }
    // Bare text has no field look; with a prefix or a suffix the frame
    // goes around them, and the text takes the room between.
    let framed = |el: super::Element<'b>| crate::rx::components::sized::maybe(el.look(&look(TextInputPart::Field)), size, crate::rx::components::sized::field)
        .style_with(move |cx, s| if bad.holds(cx) { s.border_color(crate::style::Sides::ALL, crate::theme::colors().danger) } else { s })
        .style_with(move |cx, s| if read_only && !plain && !off.holds(cx) { s.bg(crate::theme::colors().muted) } else { s });
    if affixed { root = root.flex_1().min_w(px(0.0)); } else if !plain { root = framed(root); }
    root = root
        .on(crate::rx::KeyDown, move |cx, event| {
            // As a native field: a key that reaches the field (the input
            // method has finished with it) first commits text still being
            // composed, so Enter submits, Tab leaves and an arrow moves past
            // what the field shows.
            ed.commit_preedit(cx);
            let m = event.modifiers;
            let command = m.control || m.platform;
            let word = m.control || m.alt;
            let at = ed.latest(cx).1;
            let handled = match &event.key {
                Key::Char(c) if command => {
                    if c.eq_ignore_ascii_case(&'a') { ed.select_all(cx); true }
                    else if c.eq_ignore_ascii_case(&'z') { ed.undo(cx, m.shift); true }
                    else if c.eq_ignore_ascii_case(&'y') && !m.platform { ed.undo(cx, true); true }
                    else { false }
                }
                Key::Char(c) if !c.is_control() => { ed.insert(cx, c.encode_utf8(&mut [0; 4])); true }
                Key::Space => { ed.insert(cx, " "); true }
                Key::Backspace => { ed.delete(cx, false); true }
                Key::Delete => { ed.delete(cx, true); true }
                Key::Left => {
                    let (start, end) = ed.range(cx);
                    let to = if start != end && !m.shift { start } else if word { word_before(&cx[value], at) } else { prev_boundary(&cx[value], at) };
                    ed.set_caret(cx, to, m.shift);
                    true
                }
                Key::Right => {
                    let (start, end) = ed.range(cx);
                    let to = if start != end && !m.shift { end } else if word { word_after(&cx[value], at) } else { next_boundary(&cx[value], at) };
                    ed.set_caret(cx, to, m.shift);
                    true
                }
                Key::Enter if rows.is_some() && !command => { ed.insert(cx, "\n"); true }
                Key::Enter if submit.is_some() => { if let Some(f) = &submit { f(cx) } true }
                // Several lines: Up and Down go to the line shown above or
                // below, at the caret's distance across.
                Key::Up | Key::Down if rows.is_some() => {
                    // A handler reads the window: the caret where it is now.
                    let Some(rect) = cx[text_ref].and_then(|el| crate::graph::with(|graph| graph.first_text_child(el.0).and_then(|text| graph.text_caret(text, at))).flatten()) else { return };
                    let y = if event.key == Key::Up { rect.y - rect.height / 2.0 } else { rect.y + rect.height * 1.5 };
                    let to = byte_at(cx, text_ref, (rect.x, y)).unwrap_or(if event.key == Key::Up { 0 } else { cx[value].len() });
                    ed.set_caret(cx, to, m.shift);
                    true
                }
                // Ctrl+Home and Ctrl+End go to the text's ends; alone, to the line's.
                Key::Home if rows.is_some() && !command => { let start = cx[value][..at].rfind('\n').map_or(0, |i| i + 1); ed.set_caret(cx, start, m.shift); true }
                Key::End if rows.is_some() && !command => { let end = cx[value][at..].find('\n').map_or(cx[value].len(), |i| at + i); ed.set_caret(cx, end, m.shift); true }
                Key::Home => { ed.set_caret(cx, 0, m.shift); true }
                Key::End => { let len = cx[value].len(); ed.set_caret(cx, len, m.shift); true }
                _ => false,
            };
            if handled { event.stop_propagation(); }
        })
        .on(crate::rx::Typed, move |cx, typed| ed.insert(cx, typed))
        .on(crate::rx::MouseDown(MouseButton::Left), move |cx, event| {
            if let Some(byte) = byte_at(cx, text_ref, event.position) { ed.set_caret(cx, byte, event.modifiers.shift); }
        })
        .on(crate::rx::MouseMove, move |cx, event| {
            if !event.pressed { return; }
            if let Some(byte) = byte_at(cx, text_ref, event.position) { ed.set_caret(cx, byte, true); }
        })
        .on(crate::rx::Focus, move |cx, &on| {
            cx[focused] = on;
            if on { ACTIVE.with(|a| a.set(Some(erased))); }
            else {
                // Leaving the field keeps what was being composed, as a
                // native field does (a number field reads its draft now).
                ed.commit_preedit(cx);
                ACTIVE.with(|a| if a.get() == Some(erased) { a.set(None) });
            }
        })
        .children((0..3u8).map(|part| div().look(&look(TextInputPart::Selection)).style_with(move |cx, s| match selection(cx, part) {
            Some((x, y, w, h)) => at(s.w(px(w)).h(px(h)), x, y),
            None => s.invisible().w(px(0.0)).h(px(0.0)),
        }).place(crate::rx::At::overlay(|at| at))).collect::<alloc::vec::Vec<_>>())
        // One line tall even while empty, or `rows` lines for several; the
        // placeholder overlays it.
        .child(match rows {
            // Code runs on past the edge, the field scrolling sideways.
            Some(rows) if code => div().text_no_wrap().w_fit().min_w_full().min_h(px(20.0 * rows as f32)),
            // Growing, it starts this many lines tall and then follows its text.
            Some(rows) => div().w_full().min_h(px(20.0 * rows as f32)),
            None => div().text_no_wrap().min_h(px(20.0)),
        }.node_ref(text_ref).bounds(text_bounds).child(text(move |cx| match highlight { Some(f) => f(&shown(cx)), None => Text::data(shown(cx)) })))
        .child(div().text_no_wrap().look(&look(TextInputPart::Placeholder))
            .style_with(move |cx, s| if empty(cx) { s } else { s.hidden() })
            .child(options.placeholder.element()).place(crate::rx::At::overlay(|at| at.left(px(0.0)).top(px(0.0)))))
        .child(div().look(&look(TextInputPart::Caret)).style_with(move |cx, s| match (cx[focused] && !read_only, caret_place(cx)) {
            (true, Some((x, y, h))) => at(s.h(px(h)), x, y),
            _ => s.invisible().h(px(0.0)),
        }).place(crate::rx::At::overlay(|at| at)));
    if code {
        // The gutter, left of the text: each line's number, at the lines'
        // own height; and a band behind the caret's line.
        let lines = move |cx: &Ctx<'b>| cx[value].bytes().filter(|b| *b == b'\n').count() + 1;
        let gutter = move |cx: &Ctx<'b>| 8.0 * (lines(cx).ilog10() as f32 + 1.0).max(2.0) + 8.0;
        let colors = crate::theme::colors();
        root = root.font_mono().style_with(move |cx, s| s.pl(px(gutter(cx) + 20.0)))
            .child(div().role(Role::Presentation).text_right().text_color(colors.muted_foreground)
                .style_with(move |cx, s| at(s.w(px(gutter(cx))), -gutter(cx) - 12.0, 0.0))
                .child(text(move |cx| Text::data((1..=lines(cx)).map(|n| n.to_string()).collect::<alloc::vec::Vec<_>>().join("\n"))))
                .place(crate::rx::At::overlay(|at| at)))
            .child(div().bg(colors.muted).opacity(0.6).style_with(move |cx, s| match caret_place(cx) {
                Some((_, y, h)) => at(s.w(px(cx[text_bounds].width.max(cx[field_bounds].width) + gutter(cx) + 12.0)).h(px(h)), -gutter(cx) - 12.0, y),
                None => s.invisible().h(px(0.0)),
            }).place(crate::rx::At::overlay(|at| at)));
    }
    if let Some(name) = name { root = root.aria_label(name.clone()); }
    // The hint goes on the editable control, not a wrapper around it: a
    // labelled field's placeholder is its hint.
    let hint = options.description.clone().or_else(|| options.label.as_ref().and(Some(options.placeholder.clone())).filter(|p| !p.is_empty()));
    if let Some(hint) = hint { root = root.aria_description(hint.clone()); }
    if let Some(slot) = options.node_ref { root = root.node_ref(slot); }
    root = root.scroll_offset(scroll).bounds(field_bounds);
    root.scrolling_part().scroll = Some(if code { (true, true) } else if rows.is_some() { (false, true) } else { (true, false) });
    let pad = if affixed { 0.0 } else { 16.0 };
    if let Some(rows) = options.max_rows.or(rows) { root = root.max_h(px(20.0 * rows as f32 + pad)); }
    root.id = options.id;
    if !affixed {
        root.style.refine(&options.style);
        return root.into();
    }
    // The frame: what goes before the text, the text, what goes after.
    let mut frame = framed(crate::rx::row().items_center().gap_2())
        .state(crate::a11y::State::Disabled, move |cx| off.holds(cx))
        .cursor_text();
    if let Some(prefix) = options.prefix { frame = frame.child(div().flex_none().text_color(crate::theme::colors().muted_foreground).child(prefix)); }
    frame = frame.child(root);
    if let Some(suffix) = options.suffix { frame = frame.child(div().flex_none().text_color(crate::theme::colors().muted_foreground).child(suffix)); }
    frame.style.refine(&options.style);
    frame.into()
}

/// `style` placed at `x`, `y` in its overlay (insets follow cells here,
/// so they are refined into the style rather than set on the item).
pub(crate) fn at(mut style: crate::style::StyleRefinement, x: f32, y: f32) -> crate::style::StyleRefinement {
    use crate::view::arrange::{ItemBuilder, OverlayItem};
    style.refine(&OverlayItem::out_of_flow().left(px(x)).top(px(y)).into_spec().base);
    style
}

/// Where the caret before `byte` of the text in `text_ref` is drawn.
/// The byte of the text under a point (`text_ref` is the box holding it).
fn byte_at<'b: 'c, 'c>(cx: &Ctx<'c>, text_ref: Input<'b, Option<crate::view::ElementRef>>, (x, y): (f32, f32)) -> Option<usize> {
    let el = cx[text_ref]?;
    crate::graph::with(|graph| {
        let text = graph.first_text_child(el.0)?;
        graph.text_byte_at(text, x, y)
    }).flatten()
}

fn caret_at<'b: 'c, 'c>(cx: &Ctx<'c>, places: crate::rx::Derived<'b, Option<alloc::rc::Rc<super::CaretPlaces>>>, text_bounds: crate::rx::Derived<'b, Bounds>, byte: usize) -> Option<Bounds> {
    let (x, y, height) = cx[places].as_ref()?.at(byte)?;
    let origin = cx[text_bounds];
    Some(Bounds::new(origin.x + x, origin.y + y, 1.0, height))
}

/// Text to select with the pointer and copy, not to edit, after the kit's
/// `selectable_text`.
pub fn selectable_text<'b>(content: impl Into<crate::rx::Text>) -> View<'b> {
    let content = content.into();
    super::view(move |cx| {
        let value = cx.input(content.to_string());
        let value = cx.alloc(value);
        field(cx, value, Options { plain: true, ..Options::default() })
    })
}

use super::IntoView;
impl<'b> IntoView<'b> for TextInput<'b> { fn into_view(self) -> View<'b> { self.into() } }

controls! {
    { ['b] TextInput<'b> => id: options.id; disabled: options.disabled; label: options.label; description: options.description; size: options.size }
}
