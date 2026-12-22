//! A single-line text field on the new API, after the kit's `TextInput`:
//! typing, caret moves by character and word, selection (a double click a
//! word, a triple one a line), grapheme-aware deletion (and by word or to
//! the line's ends, as the keymap binds), undo and redo, input-method
//! composition, and the host's copy, cut and paste. Its state is cells in its own scope; it edits any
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
use crate::editing::{line_end, line_start, next_boundary, prev_boundary, word_after, word_before, word_range_at};
use crate::events::{Key, MouseButton};
use crate::keymap::KitAction;
use crate::paint::Bounds;
use crate::style::px;
use alloc::boxed::Box;
use core::cell::{Cell, RefCell};
use core::ops::Range;
use crate::rx::{Input};
use super::editor_viewport::{ByteEdit, EditorViewport, IndexedDocument};

type ViewportHighlight<'b> = dyn Fn(&Ctx<'b>, &IndexedDocument, Range<usize>) -> Text + 'b;

mod token_field;
pub use token_field::{Segment, TokenField};

/// A text field with an initial string or a binding to editable text.
/// Use `app.text_input(name)` for a regular field and `app.searchbox(name)`
/// after enabling [`search`](Self::search). Both accept `.type_text(...)`.
#[doc(alias = "TextField")]
pub struct TextInput<'b> {
    value: super::components::Binding<'b, String>,
    options: Options<'b>,
}

#[derive(Default)]
struct Options<'b> {
    caps: super::Capabilities<'b>,
    rich: Option<super::components::RichEditor<'b>>,
    auto_focus: bool,
    /// Filled with a handle to the field (to focus it: `Field` does on a
    /// click on its label).
    node_ref: Option<Input<'b, Option<crate::view::ElementRef>>>,
    focus_state: Option<Input<'b, bool>>,
    /// Enter in the field (a form's submit).
    submit: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    mentions: Option<crate::rx::components::Mentions<'b>>,
    menu_focus: Option<MenuFocus<'b>>,
    menu_keys: Option<Box<dyn Fn(&mut Ui<'b>, &crate::events::KeyEvent) -> bool + 'b>>,
    /// Its hint, read after its name (else the placeholder's, when it has
    /// a label of its own).
    description: Option<crate::rx::Text>,
    /// The visible element whose words describe the editable control.
    description_source: Option<Input<'b, Option<crate::view::ElementRef>>>,
    /// The element whose words come before its name (`aria-labelledby`).
    labelled_by: Option<crate::name::NameId>,
    /// An exposed label whose words name the editable control.
    label_source: Option<Input<'b, Option<crate::view::ElementRef>>>,
    label_includes_own: bool,
    caret_boundary: Option<Box<dyn Fn(&mut Ui<'b>, bool) -> bool + 'b>>,
    /// What is wrong with its value now, read after its hint
    /// (`aria-describedby` naming the field's error).
    error: Option<Box<dyn Fn(&Ctx<'b>) -> Option<crate::rx::Text> + 'b>>,
    /// Its text can be selected and copied, not edited, while this holds.
    read_only: Option<crate::rx::components::Prop<'b, bool>>,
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
    /// While invalid, it holds its form's submit back (a native form's).
    blocks_submit: bool,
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
    preserve_bound_caret: bool,
    /// Several lines (a textarea), this many tall: the text wraps, Enter
    /// starts a line, Up and Down move between lines.
    rows: Option<u32>,
    fill_code_pane: bool,
    indent: Option<u8>,
    replacements: Option<super::components::Bound<'b, Option<String>>>,
    /// The app's styles over the field's own (`.flex_1()`, `.w(..)`).
    style: crate::style::StyleRefinement,
    /// Code: monospaced, lines unwrapped and numbered, the caret's marked.
    code: bool,
    /// Tab types a tab (code, or `tab_types`).
    tab_types: bool,
    /// Selects all of the value when Tab brings keyboard focus to the field.
    select_on_tab: bool,
    /// Its text drawn in styled runs (syntax colors).
    highlight: Option<Box<dyn Fn(&Ctx<'b>, &str) -> crate::rx::Text + 'b>>,
    viewport_highlight: Option<Box<ViewportHighlight<'b>>>,
    /// The first row shown (several lines), the app's to read and write.
    scroll_row: Option<crate::rx::components::Binding<'b, usize>>,
    /// One line: Up and Down are left to what is around the field (a
    /// combobox's list), the caret staying where it is.
    leave_up_down: bool,
    /// One line: Home and End leave the caret too (an autocomplete's
    /// field, whose keys move through its list).
    leave_home_end: bool,
    /// What it takes, what Enter does, and how the keyboard helps, for the
    /// platform's keyboard (`crate::editing::TextInputState`); unset, from
    /// the kind of field.
    input_kind: crate::editing::InputKind,
    password: Option<crate::editing::PasswordKind>,
    revealed: Option<crate::rx::components::Prop<'b, bool>>,
    enter_action: Option<crate::editing::EnterAction>,
    autocapitalize: Option<Option<crate::editing::Autocapitalize>>,
    autocorrect: Option<bool>,
    spellcheck: Option<bool>,
    /// Made by [`TextInput::search`]: read as a search box, cleared by
    /// Escape and its clear button (not every field of the search kind,
    /// such as a listbox's or palette's, whose Escape closes what holds it).
    search_field: bool,
    /// An editable combobox: this field is the actual focused ARIA combobox.
    combobox: Option<(super::Derived<'b, bool>, Input<'b, Option<crate::view::ElementRef>>)>,
    /// A searchbox linked to a separate collection of suggestions.
    search_list: Option<Input<'b, Option<crate::view::ElementRef>>>,
    on_paste: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    spin: Option<(f32, Box<dyn Fn(&Ctx<'b>) -> Option<[f32; 3]> + 'b>, Box<dyn Fn(&Ctx<'b>) -> Option<String> + 'b>)>,
    normalize_paste: Option<Box<dyn Fn(&str) -> String + 'b>>,
    accept: Option<Box<dyn Fn(&str) -> bool + 'b>>,
    /// A search field's clear (Escape, or its clear button), besides
    /// emptying it.
    on_clear: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    /// Byte ranges of the text that edit as one unit (a token field's
    /// tokens): the caret crosses each whole, a deletion takes it whole,
    /// text is never typed into it.
    atoms: Option<Input<'b, Vec<(usize, usize)>>>,
    /// Which bytes of text just typed or pasted become atoms.
    tokenize: Option<Box<dyn Fn(&str) -> Vec<(usize, usize)> + 'b>>,
    /// macOS's keys or the others', whatever the platform.
    mac: Option<bool>,
}

/// A search field can keep keyboard focus while its menu draws the focus ring.
#[derive(Clone, Copy)]
pub(crate) struct MenuFocus<'b> {
    pub(crate) active: Input<'b, Option<usize>>,
    pub(crate) keyboard: Input<'b, bool>,
    pub(crate) field: Input<'b, bool>,
}

impl<'b> MenuFocus<'b> {
    /// The graph updates physical focus bits before delivering focus and
    /// keyboard events. Apply the virtual style even when its inputs have
    /// not changed, so a retained menu highlight does not light both rings.
    fn sync_style(self, cx: &Ctx<'b>, field: Input<'b, Option<crate::view::ElementRef>>) {
        let Some(field) = cx[field] else { return };
        let styled_focus = cx[self.field] && cx[self.active].is_none();
        let visible = styled_focus && cx[self.keyboard];
        crate::graph::with(|g| {
            g.set_state_bit(field.0, crate::graph::FOCUS, styled_focus);
            g.set_state_bit(field.0, crate::graph::FOCUS_VISIBLE, visible);
        });
    }
}

impl<'b> TextInput<'b> {
    /// A field over `value`: any writable place of `String` (an input, a
    /// model's field, an entry's) or a [`Binding`](crate::rx::components::Binding).
    /// Held erased, so one field's code serves every kind of place.
    pub fn new(value: impl crate::rx::components::IntoBinding<'b, String>) -> Self {
        TextInput { value: value.into_binding(), options: Options::default() }
    }
    pub(crate) fn editable_combobox(mut self, showing: super::Derived<'b, bool>, list: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.options.combobox = Some((showing, list));
        self
    }
    /// Reject proposed edits before changing the text, caret or undo history.
    pub fn accept(mut self, f: impl Fn(&str) -> bool + 'b) -> Self { self.options.accept = Some(Box::new(f)); self }
    pub(crate) fn focus_state(mut self, focused: Input<'b, bool>) -> Self { self.options.focus_state = Some(focused); self }
    pub(crate) fn spin_button(mut self, step: f32, value: impl Fn(&Ctx<'b>) -> Option<[f32; 3]> + 'b, text: impl Fn(&Ctx<'b>) -> Option<String> + 'b) -> Self {
        self.options.spin = Some((step, Box::new(value), Box::new(text)));
        self
    }
    pub(crate) fn rich_editor(mut self, editor: super::components::RichEditor<'b>) -> Self {
        self.options.rich = Some(editor);
        self
    }
    pub(crate) fn normalize_paste(mut self, f: impl Fn(&str) -> String + 'b) -> Self {
        self.options.normalize_paste = Some(Box::new(f));
        self
    }
    pub(crate) fn on_paste(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self {
        self.options.on_paste = Some(Box::new(f));
        self
    }
    /// Protect an existing password. Shows one bullet per grapheme and
    /// disables clipboard reads, undo, spelling, and keyboard corrections.
    /// The bound String remains application data. Do not log or persist it.
    pub fn password(mut self) -> Self { self.options.password = Some(crate::editing::PasswordKind::Current); self }
    /// Protect a new password, with the platform's new-password autofill hint.
    pub fn new_password(mut self) -> Self { self.options.password = Some(crate::editing::PasswordKind::New); self }
    /// Visually reveal a password while this rule holds. Pair with a
    /// named toggle button using the same rule for its pressed state.
    /// Accessibility, clipboard and platform text mirrors stay protected.
    pub fn revealed(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.options.revealed = Some(crate::rx::components::Prop::Rule(Box::new(f)));
        self
    }
    /// Expose the field as [`Role::Searchbox`](crate::a11y::Role::Searchbox).
    /// Escape clears the text. If the field is already empty, Escape
    /// passes to the surrounding view. The clear button appears while
    /// there is text, skips Tab navigation and returns focus to the field.
    #[doc(alias = "SearchField")]
    pub fn search(mut self) -> Self { self.options.input_kind = crate::editing::InputKind::Search; self.options.search_field = true; self }
    pub(crate) fn searching_list(mut self, list: Input<'b, Option<crate::view::ElementRef>>, on_paste: impl Fn(&mut Ui<'b>) + 'b) -> Self {
        self.options.search_list = Some(list);
        self.on_paste(on_paste).search().autocorrect(false).spellcheck(false).enter_action(crate::editing::EnterAction::Go)
    }
    pub(crate) fn menu_focus(mut self, focus: MenuFocus<'b>, keys: impl Fn(&mut Ui<'b>, &crate::events::KeyEvent) -> bool + 'b) -> Self {
        self.options.menu_focus = Some(focus);
        self.options.menu_keys = Some(Box::new(keys));
        self.focus_state(focus.field)
    }
    /// What a search field's clear also does (Escape, or its clear
    /// button), after emptying it.
    pub fn on_clear(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.options.on_clear = Some(Box::new(f)); self }
    /// Ranges of its text that edit as one unit, kept in `atoms` (a token
    /// field's tokens): moved with the text as it is edited.
    pub(crate) fn atoms(mut self, atoms: Input<'b, Vec<(usize, usize)>>) -> Self { self.options.atoms = Some(atoms); self }
    /// Text typed or pasted that `f` finds ranges in becomes atoms there
    /// (`f` gets the inserted text, from the start of the word it began
    /// in, and gives byte ranges of it).
    pub(crate) fn tokenize(mut self, f: impl Fn(&str) -> Vec<(usize, usize)> + 'b) -> Self { self.options.tokenize = Some(Box::new(f)); self }
    /// Shown while the field is empty.
    pub fn placeholder(mut self, text: impl Into<crate::rx::Text>) -> Self { self.options.placeholder = text.into(); self }
    /// `f` after each edit the user makes (typing, a paste, a cut), with
    /// the new text; the app's own writes to the place do not run it.
    pub fn on_change(self, f: impl Fn(&mut Ui<'b>, &String) + 'b) -> Self { super::components::Changes::on_change(self, f) }
    /// Fills `slot` with a handle to the field (to focus it).
    pub fn node_ref(mut self, slot: Input<'b, Option<crate::view::ElementRef>>) -> Self { self.options.node_ref = Some(slot); self }
    /// Focus the field when it mounts.
    pub fn auto_focus(mut self) -> Self { self.options.auto_focus = true; self }
    /// Where the caret is (a byte offset into the text), kept where the app
    /// says: the app reads it (a status bar's "Col 12"), or writes it to
    /// move the caret. Without [`anchor`](Self::anchor) bound too, a write
    /// leaves the selection's other end where it was.
    pub fn caret(mut self, at: impl crate::rx::components::IntoBinding<'b, usize>) -> Self { self.options.caret = Some(at.into_binding()); self }

    pub(crate) fn indent(mut self, width: u8) -> Self { self.options.indent = Some(width); self }
    pub(crate) fn replacements(mut self, slot: super::components::Bound<'b, Option<String>>) -> Self {
        self.options.replacements = Some(slot);
        self
    }
    pub(crate) fn fill_code_pane(mut self) -> Self { self.options.fill_code_pane = true; self }
    pub(crate) fn preserve_bound_caret(mut self, preserve: bool) -> Self {
        self.options.preserve_bound_caret = preserve;
        self
    }
    /// Where the selection starts (a byte offset; the caret is its other
    /// end; equal to it, nothing is selected), kept where the app says:
    /// write both to select a range.
    pub fn anchor(mut self, at: impl crate::rx::components::IntoBinding<'b, usize>) -> Self { self.options.anchor = Some(at.into_binding()); self }
    /// Several lines, `rows` tall, after the kit's `Textarea`: its text
    /// wraps, Enter starts a new line (a submit is Ctrl or Cmd with Enter),
    /// Tab moves focus on as in a native text area (see
    /// [`tab_types`](Self::tab_types)), Up and Down
    /// move between the lines as they are shown keeping their place across,
    /// Page Up and Page Down by a field's height, Home and End go to the
    /// ends of the line, a cut with nothing selected takes the caret's line,
    /// and it scrolls down to follow the caret.
    pub fn multiline(mut self, rows: u32) -> Self { self.options.rows = Some(rows.max(1)); self }
    /// Several lines: Tab types a tab instead of moving focus, as in a code
    /// editor ([`code`](Self::code) fields do this already). Shift+Tab and
    /// Ctrl+Tab still move focus, so the keyboard can always leave.
    pub fn tab_types(mut self) -> Self { self.options.tab_types = true; self }
    /// Selects the value when Tab or Shift+Tab moves focus into the field.
    pub fn select_all_on_tab(mut self) -> Self { self.options.select_on_tab = true; self }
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
    pub fn highlight(self, f: impl Fn(&str) -> crate::rx::Text + 'b) -> Self { self.highlight_with(move |_, text| f(text)) }
    /// [`highlight`](Self::highlight) by a rule: the text is styled again
    /// when what `f` reads changes (a theme, `CodeHighlighting`), not only
    /// when the text does.
    pub fn highlight_with(mut self, f: impl Fn(&Ctx<'b>, &str) -> crate::rx::Text + 'b) -> Self { self.options.highlight = Some(Box::new(f)); self }
    pub(crate) fn viewport_highlight(mut self, f: impl Fn(&Ctx<'b>, &IndexedDocument, Range<usize>) -> Text + 'b) -> Self {
        self.options.viewport_highlight = Some(Box::new(f));
        self
    }
    /// Several lines: the first row shown, kept where the app says. The
    /// field's scrolling writes it; a write scrolls the field there (code
    /// as far as its last line at the top).
    pub(crate) fn scroll_row(mut self, row: impl crate::rx::components::IntoBinding<'b, usize>) -> Self { self.options.scroll_row = Some(row.into_binding()); self }
    /// A plain arrow at the logical start or end can hand focus to another field.
    pub(crate) fn on_caret_boundary(mut self, f: impl Fn(&mut Ui<'b>, bool) -> bool + 'b) -> Self {
        self.options.caret_boundary = Some(Box::new(f));
        self
    }
    /// One line: Up and Down do nothing in the field (the caret stays) and
    /// go on to what is around it, as a combobox's field leaves them to
    /// its list.
    pub fn leave_up_down(mut self) -> Self { self.options.leave_up_down = true; self }
    /// One line: Home and End (without Shift) do nothing in the field
    /// either, and go on to what is around it.
    pub(crate) fn leave_home_end(mut self) -> Self { self.options.leave_home_end = true; self }
    /// Its text can be selected and copied, not changed: a field still,
    /// read as read-only.
    pub fn read_only(mut self) -> Self { self.options.read_only = Some(crate::rx::components::Prop::Const(true)); self }
    /// Read-only while `f` holds (`.read_only_with(move |cx| cx[locked])`):
    /// when it stops holding, the same field takes edits again, and is
    /// read as editable.
    pub fn read_only_with(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.options.read_only = Some(crate::rx::components::Prop::Rule(Box::new(f))); self }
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
    /// While invalid, it holds back the submit of the native form it is
    /// in, which focuses it instead.
    pub(crate) fn blocking_submit(mut self) -> Self { self.options.blocks_submit = true; self }
    /// What it takes, so a phone shows the keyboard for it (digits for a
    /// number, `@` for an email address).
    pub fn input_kind(mut self, kind: crate::editing::InputKind) -> Self { self.options.input_kind = kind; self }
    /// What Enter does, for the label of a phone keyboard's Enter key.
    pub fn enter_action(mut self, action: crate::editing::EnterAction) -> Self { self.options.enter_action = Some(action); self }
    /// Which letters a phone keyboard capitalizes (`None`: none); by
    /// default the platform's choice for text, none for other kinds and code.
    pub fn autocapitalize(mut self, capitalize: Option<crate::editing::Autocapitalize>) -> Self { self.options.autocapitalize = Some(capitalize); self }
    /// Whether the keyboard corrects words as they are typed; by default
    /// for text and search, not for other kinds or code.
    pub fn autocorrect(mut self, on: bool) -> Self { self.options.autocorrect = Some(on); self }
    /// Whether the platform marks misspelled words; by default for text,
    /// not for other kinds or code.
    pub fn spellcheck(mut self, on: bool) -> Self { self.options.spellcheck = Some(on); self }
    /// Whether it says yet when its value is not accepted.
    pub(crate) fn has_invalid(&self) -> bool { self.options.invalid.is_some() }
    /// Named first by the words of the element with id `key` (a section's
    /// heading), then by its own label (`aria-labelledby`).
    pub fn labelled_by(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.options.labelled_by = Some(crate::name::intern(&key)); self }
    pub(crate) fn labelled_by_ref(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.options.label_source = Some(target);
        self
    }
    pub(crate) fn labelled_by_ref_with_own(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.options.label_includes_own = true;
        self.labelled_by_ref(target)
    }
    /// Use the referenced element as the field's accessible description while it is present.
    pub fn described_by_ref(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self {
        self.options.description_source = Some(target);
        self
    }
    /// What is wrong with its value while `f` says something, read after
    /// its hint: a [`Field`](crate::rx::components::Field)'s error.
    pub(crate) fn error_text(mut self, f: impl Fn(&Ctx<'b>) -> Option<crate::rx::Text> + 'b) -> Self { self.options.error = Some(Box::new(f)); self }
    /// Runs `f` on Enter in the field: a form's submit.
    pub fn on_submit(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.options.submit = Some(Box::new(f)); self }
    /// Whether it has an accessible name of its own (a [`label`](Self::label)).
    pub(crate) fn has_label(&self) -> bool { self.options.label.is_some() }
}

impl crate::style::Styled for TextInput<'_> {
    fn style_mut(&mut self) -> &mut crate::style::StyleRefinement { &mut self.options.style }
}

capabilities!(TextInput, options.caps => Focusable, Scrollable);

impl<'b> crate::rx::Component<'b> for TextInput<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let value = cx.place(self.value);
        field(cx, value, self.options)
    }
}

/// The text and selection before an edit; a run of typing or deleting is
/// one step.
struct Snapshot { text: SnapshotText, anchor: usize, caret: usize, atoms: Vec<(usize, usize)> }

enum SnapshotText {
    Flat(String),
    Document(IndexedDocument),
}

impl SnapshotText {
    fn matches(&self, text: &str) -> bool {
        match self {
            Self::Flat(previous) => previous == text,
            Self::Document(previous) => previous.matches(text),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Run {
    #[default]
    None,
    Typing(usize),
    Deleting(usize),
    /// The platform's replacements from one start: an input method's
    /// composition, rewritten in place as it grows, is one step.
    Replacing(usize),
}

#[derive(Default)]
struct History { undo: Vec<Snapshot>, redo: Vec<Snapshot>, run: Run }

const HISTORY: usize = 200;

/// The field's editing state and operations.
struct Editor<'b> {
    rich: Option<super::components::RichEditor<'b>>,
    secure: bool,
    // Source byte boundaries of painted graphemes, including the final
    // caret stop. Absent when painting the original text.
    mask: Option<super::Derived<'b, Option<Vec<usize>>>>,
    value: crate::rx::components::Bound<'b, String>,
    caret: crate::rx::components::Bound<'b, usize>,
    anchor: crate::rx::components::Bound<'b, usize>,
    preedit: Input<'b, String>,
    /// How an input method underlines what it composes (bytes of the
    /// shown text), until the next edit.
    marks: Input<'b, Vec<(usize, usize, crate::editing::UnderlineStyle, bool)>>,
    history: &'b RefCell<History>,
    /// Its text can be selected and copied, not changed, while this holds.
    read_only: crate::rx::components::Flag<'b>,
    /// It takes no input at all while this holds, even with focus.
    off: crate::rx::components::Flag<'b>,
    /// Several lines: a line break is text, and a cut with
    /// nothing selected takes the caret's line.
    multiline: bool,
    preserve_bound_caret: bool,
    /// The text as the field last wrote or saw it, and the text and the
    /// selection before its last edit: a value that is neither is the
    /// app's write, one that is the second is the app refusing the edit.
    known: &'b RefCell<SnapshotText>,
    prior: RefCell<Option<Snapshot>>,
    document: Option<super::Derived<'b, IndexedDocument>>,
    /// Where Up and Down aim across: the x the first of a run of them
    /// started from, while the caret is still on the byte they left it on
    /// (a shorter line between does not lose the column).
    goal: Cell<Option<(usize, f32)>>,
    /// A word a double click selected on macOS: directionless, the first
    /// Shift+arrow grows it the way it goes.
    loose: Cell<bool>,
    /// The presses so far (two in a row select a word, three a line).
    presses: Clicks,
    /// Ranges that edit as one unit, and what makes new ones.
    atoms: Option<Input<'b, Vec<(usize, usize)>>>,
    tokenize: Option<&'b dyn Fn(&str) -> Vec<(usize, usize)>>,
    /// The wrapping text container whose new tokens can leave its viewport.
    reveal_tokens: Option<Input<'b, Option<crate::view::ElementRef>>>,
    accept: Option<&'b dyn Fn(&str) -> bool>,
}

impl<'b> Editor<'b> {
    fn mask<'a>(&self, cx: &'a Ctx<'b>) -> Option<&'a [usize]> {
        cx[self.mask?].as_deref()
    }
    fn painted(&self, cx: &Ctx<'b>, byte: usize) -> usize {
        self.mask(cx).map_or(byte, |stops| stops.partition_point(|&at| at < byte).min(stops.len() - 1) * '•'.len_utf8())
    }
    fn source(&self, cx: &Ctx<'b>, byte: usize) -> usize {
        self.mask(cx).map_or(byte, |stops| stops[(byte / '•'.len_utf8()).min(stops.len() - 1)])
    }
    fn display<'a>(&self, cx: &'a Ctx<'b>) -> alloc::borrow::Cow<'a, str> {
        let value = &cx[self.value];
        let pending = &cx[self.preedit];
        if pending.is_empty() { return alloc::borrow::Cow::Borrowed(value); }
        let mut composed = value.clone();
        composed.insert_str(self.latest(cx).1, pending);
        alloc::borrow::Cow::Owned(composed)
    }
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
        if self.secure { return String::new(); }
        let (start, end) = self.range(cx);
        cx[self.value].get(start..end).unwrap_or("").to_string()
    }
    fn atoms(&self, cx: &Ctx<'b>) -> Vec<(usize, usize)> { self.atoms.map(|a| cx[a].clone()).unwrap_or_default() }
    /// `(start, end)` widened so it cuts no atom; collapsed inside one, at
    /// its end (text goes before or after an atom, never into it).
    fn whole(&self, cx: &Ctx<'b>, (mut start, mut end): (usize, usize)) -> (usize, usize) {
        for (a, b) in self.atoms(cx) {
            if start == end && a < start && start < b { return (b, b); }
            if a < start && start < b { start = a; }
            if a < end && end < b { end = b; }
        }
        (start, end)
    }
    /// Bytes `from..to` became `inserted` bytes: atoms after move with the
    /// text, atoms the edit touched inside are gone.
    fn shift_atoms(&self, cx: &mut Ctx<'b>, from: usize, to: usize, inserted: usize) {
        let Some(atoms) = self.atoms else { return };
        let now: Vec<(usize, usize)> = cx[atoms].iter().filter_map(|&(a, b)| {
            if b <= from { Some((a, b)) } else if a >= to { Some((a + inserted - (to - from), b + inserted - (to - from))) } else { None }
        }).collect();
        if cx[atoms] != now { cx[atoms] = now; }
    }
    /// Text inserted at `from..at`: what the tokenizer finds in it (from
    /// the start of the word it began in) becomes atoms.
    fn find_atoms(&self, cx: &mut Ctx<'b>, from: usize, at: usize) {
        let (Some(atoms), Some(tokenize)) = (self.atoms, self.tokenize) else { return };
        if from >= at { return; }
        let text = cx[self.value].clone();
        // Back to the start of the word, not into an atom.
        let floor = cx[atoms].iter().map(|&(_, b)| b).filter(|&b| b <= from).max().unwrap_or(0);
        let start = text[..from].rfind(char::is_whitespace).map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8)).max(floor);
        let found: Vec<(usize, usize)> = tokenize(&text[start..at]).into_iter().map(|(a, b)| (a + start, b + start))
            .filter(|&(a, b)| a < b && b <= at && text.is_char_boundary(a) && text.is_char_boundary(b)).collect();
        let Some(&(last_start, last_end)) = found.iter().max_by_key(|&&(_, end)| end) else { return; };
        let mut all = cx[atoms].clone();
        all.retain(|&(a, b)| !found.iter().any(|&(x, y)| a < y && x < b));
        all.extend(found);
        all.sort_unstable();
        cx[atoms] = all;
        if let Some(container) = self.reveal_tokens.and_then(|node| cx[node]) {
            crate::graph::with(|graph| graph.after_layout(crate::graph::AfterLayout::RevealText(container.0, last_start, last_end)));
        }
    }
    /// Where the caret goes a step from `at`: a grapheme (or with `word`,
    /// a word) forward or back, an atom crossed whole and its edges
    /// stops for a word.
    fn step(&self, cx: &Ctx<'b>, at: usize, forward: bool, word: bool) -> usize {
        let text = &cx[self.value];
        let atoms = self.atoms(cx);
        if forward {
            if let Some(&(_, b)) = atoms.iter().find(|&&(a, _)| a == at) { return b; }
            let mut to = if word { word_after(text, at) } else { next_boundary(text, at) };
            for &(a, b) in &atoms {
                if a > at && a < to { to = a; }
                if a < to && to < b { to = b; }
            }
            to
        } else {
            if let Some(&(a, _)) = atoms.iter().find(|&&(_, b)| b == at) { return a; }
            let mut to = if word { word_before(text, at) } else { prev_boundary(text, at) };
            for &(a, b) in &atoms {
                if b < at && b > to { to = b; }
                if a < to && to < b { to = a; }
            }
            to
        }
    }
    /// Whether the caret's line reads right to left: there the arrows run
    /// backward through the text (visual order, as a native field's).
    fn rtl_at(&self, cx: &Ctx<'b>, at: usize) -> bool {
        let text = &cx[self.value];
        let (from, to) = (line_start(text, at), line_end(text, at));
        crate::intl::direction(&text[from..to]) == Some(crate::style::Dir::Rtl)
    }
    /// Whether the user's edits change the text now.
    fn editable(&self, cx: &Ctx<'b>) -> bool { !self.read_only.holds(cx) && !self.off.holds(cx) }
    fn set_caret(&self, cx: &mut Ctx<'b>, at: usize, extend: bool) {
        let at = at.min(cx[self.value].len());
        cx[self.caret] = at;
        if !extend { cx[self.anchor] = at; }
    }
    fn select(&self, cx: &mut Ctx<'b>, (from, to): (usize, usize)) {
        cx[self.anchor] = from;
        cx[self.caret] = to;
    }
    fn document<'a>(&self, cx: &'a Ctx<'b>) -> Option<&'a IndexedDocument> {
        self.document.map(|doc| &cx[doc])
    }
    fn snapshot(&self, cx: &Ctx<'b>) -> Snapshot {
        let (anchor, caret) = self.latest(cx);
        let text = match self.document(cx) {
            Some(doc) => SnapshotText::Document(doc.clone()),
            None => SnapshotText::Flat(cx[self.value].clone()),
        };
        Snapshot { text, anchor, caret, atoms: self.atoms(cx) }
    }
    fn record(&self, cx: &Ctx<'b>, run: Run) {
        if self.secure || self.rich.is_some() { return; }
        let (anchor, caret) = self.latest(cx);
        let mut history = self.history.borrow_mut();
        let continues = anchor == caret && run != Run::None && history.run == run;
        if !continues {
            if history.undo.len() == HISTORY { history.undo.remove(0); }
            history.undo.push(self.snapshot(cx));
        }
        history.redo.clear();
    }
    /// Apply a UTF-8 replacement and publish the selection in the new text.
    fn write(&self, cx: &mut Ctx<'b>, range: Range<usize>, replacement: &str, (anchor, caret): (usize, usize)) {
        let before = self.snapshot(cx);
        let next = match &before.text {
            SnapshotText::Document(doc) => Some(doc.replace(range.clone(), replacement)),
            SnapshotText::Flat(_) => None,
        };
        *self.prior.borrow_mut() = Some(before);
        if let Some(rich) = self.rich { rich.typed(cx, range.clone(), replacement); }
        cx[self.value].replace_range(range, replacement);
        if let Some(doc) = next {
            *self.known.borrow_mut() = SnapshotText::Document(doc);
        } else if let SnapshotText::Flat(text) = &mut *self.known.borrow_mut() {
            text.clone_from(&cx[self.value]);
        }
        self.publish_selection(cx, (anchor, caret));
    }
    fn publish_selection(&self, cx: &mut Ctx<'b>, (anchor, caret): (usize, usize)) {
        let text = &cx[self.value];
        let (anchor, caret) = (Self::within(text, anchor), Self::within(text, caret));
        cx[self.anchor] = anchor;
        cx[self.caret] = caret;
        cx[self.preedit] = String::new();
        if !cx[self.marks].is_empty() { cx[self.marks] = Vec::new(); }
    }
    fn insert(&self, cx: &mut Ctx<'b>, typed: &str) -> bool {
        if !self.editable(cx) { return false; }
        // One line takes no line breaks: pasted lines run on with a space.
        let typed = if self.multiline { alloc::borrow::Cow::Borrowed(typed) } else { one_line(typed) };
        let one = typed.chars().count() == 1;
        let (anchor, caret) = self.latest(cx);
        let (start, end) = self.whole(cx, self.range(cx));
        if let Some(accept) = self.accept {
            let mut proposed = cx[self.value].clone();
            proposed.replace_range(start..end, &typed);
            if !accept(&proposed) { return false; }
        }
        self.record(cx, if one && anchor == caret { Run::Typing(caret) } else { Run::None });
        let at = start + typed.len();
        self.write(cx, start..end, &typed, (at, at));
        self.shift_atoms(cx, start, end, typed.len());
        self.find_atoms(cx, start, at);
        self.history.borrow_mut().run = if one { Run::Typing(at) } else { Run::None };
        true
    }
    /// Pasted text that was copied from a field with atoms takes them back.
    fn paste(&self, cx: &mut Ctx<'b>, pasted: &str) -> bool {
        let copied = COPIED.with(|c| c.borrow().clone()).filter(|(text, _)| text == pasted && self.atoms.is_some());
        if !self.insert(cx, pasted) { return false; }
        let (Some((_, ranges)), Some(atoms)) = (copied, self.atoms) else { return true };
        if !self.editable(cx) || ranges.is_empty() { return true; }
        let Some(at) = self.latest(cx).1.checked_sub(pasted.len()) else { return true; };
        let mut all = cx[atoms].clone();
        all.retain(|&(a, b)| !ranges.iter().any(|&(x, y)| a < y + at && x + at < b));
        all.extend(ranges.iter().map(|&(a, b)| (a + at, b + at)));
        all.sort_unstable();
        cx[atoms] = all;
        true
    }
    /// A copy or cut of `from..to`: its atoms, kept for a paste.
    fn remember(&self, cx: &Ctx<'b>, (from, to): (usize, usize)) {
        if self.atoms.is_none() { return; }
        let text = cx[self.value].get(from..to).unwrap_or("").to_string();
        let ranges: Vec<(usize, usize)> = self.atoms(cx).into_iter().filter(|&(a, b)| a >= from && b <= to).map(|(a, b)| (a - from, b - from)).collect();
        COPIED.with(|c| *c.borrow_mut() = Some((text, ranges)));
    }
    /// Text an input method was still composing becomes part of the
    /// value, at the caret.
    fn commit_preedit(&self, cx: &mut Ctx<'b>) {
        if cx[self.preedit].is_empty() { return; }
        let pending = core::mem::take(&mut cx[self.preedit]);
        self.insert(cx, &pending);
    }
    /// Deletes the selection; with nothing selected, from the caret to
    /// where `to` says (the grapheme's other end, the word's, the line's).
    /// A run of single graphemes is one step to undo; a word or a line is
    /// a step of its own.
    fn erase(&self, cx: &mut Ctx<'b>, to: fn(&str, usize) -> usize, grapheme: bool) {
        if !self.editable(cx) { return; }
        let (start, end) = self.range(cx);
        if start != end { self.insert(cx, ""); return; }
        let target = to(&cx[self.value], start);
        if target == start { return; }
        // Next to an atom, a grapheme's deletion takes the atom.
        let atoms = self.atoms(cx);
        let target = match atoms.iter().find(|&&(a, b)| if target < start { b == start } else { a == start }) {
            Some(&(a, b)) if grapheme => if target < start { a } else { b },
            _ => target,
        };
        let (from, to) = self.whole(cx, (start.min(target), start.max(target)));
        if from == to { return; }
        let run = if grapheme { Run::Deleting(start) } else { Run::None };
        self.record(cx, run);
        self.write(cx, from..to, "", (from, from));
        self.shift_atoms(cx, from, to, 0);
        self.history.borrow_mut().run = if grapheme { Run::Deleting(from) } else { Run::None };
    }
    /// What a cut takes: the selection; with nothing selected in several
    /// lines, the caret's line and its line break (the one after it, or
    /// for the last line the one before), as code editors cut.
    fn cut_range(&self, cx: &Ctx<'b>) -> (usize, usize) {
        let (start, end) = self.whole(cx, self.range(cx));
        if start != end || !self.multiline { return (start, end); }
        let text = &cx[self.value];
        let (from, to) = (line_start(text, start), line_end(text, start));
        if to < text.len() { (from, to + 1) } else { (from.saturating_sub(1), to) }
    }
    /// The host's cut: the text it takes, removed when the field is
    /// editable (a read-only field still gives it).
    fn cut(&self, cx: &mut Ctx<'b>) -> String {
        if self.secure { return String::new(); }
        let (from, to) = self.cut_range(cx);
        let taken = cx[self.value][from..to].to_string();
        self.remember(cx, (from, to));
        if from != to && self.editable(cx) {
            self.record(cx, Run::None);
            self.write(cx, from..to, "", (from, from));
            self.shift_atoms(cx, from, to, 0);
            self.history.borrow_mut().run = Run::None;
        }
        taken
    }
    /// The text as the field shows it (with the composition at the caret)
    /// and the selection's anchor and caret in it.
    fn shown(&self, cx: &Ctx<'b>) -> (String, usize, usize) {
        let (anchor, caret) = self.latest(cx);
        let mut text = cx[self.value].clone();
        let pending = &cx[self.preedit];
        if pending.is_empty() { return (text, anchor, caret); }
        text.insert_str(caret, pending);
        let anchor = if anchor >= caret { anchor + pending.len() } else { anchor };
        (text, anchor, caret + pending.len())
    }
    /// The platform's edit: bytes `from..to` become `typed`, then the
    /// selection goes to `selection` (bytes of the new text) or after
    /// `typed`. A composition still shown becomes text first, so the
    /// positions the platform saw (`shown`) are the value's. One line
    /// takes line breaks as spaces (and the caret after them). Whether
    /// the field took it.
    fn replace(&self, cx: &mut Ctx<'b>, from: usize, to: usize, typed: &str, selection: Option<(usize, usize)>) -> bool {
        if !self.editable(cx) { return false; }
        self.commit_preedit(cx);
        let text = &cx[self.value];
        let (from, to) = (Self::within(text, from.min(to)), Self::within(text, from.max(to)));
        let (from, to) = self.whole(cx, (from, to));
        let flat = if self.multiline { alloc::borrow::Cow::Borrowed(typed) } else { one_line(typed) };
        let at = from + flat.len();
        let selection = match selection {
            Some(selection) if flat.len() == typed.len() => selection,
            _ => (at, at),
        };
        if text[from..to] == *flat {
            // Nothing to change but where the selection is.
            self.select(cx, selection);
            return true;
        }
        let (anchor, caret) = self.latest(cx);
        // A single character typed at the caret runs on with typing; the
        // rest are replacements, one step while they keep their start.
        let typing = from == to && anchor == caret && caret == from && flat.chars().count() == 1;
        let run = if typing { Run::Typing(from) } else { Run::Replacing(from) };
        let continues = matches!(run, Run::Replacing(_)) && self.history.borrow().run == run;
        if !continues { self.record(cx, run); }
        self.write(cx, from..to, &flat, selection);
        self.shift_atoms(cx, from, to, flat.len());
        self.find_atoms(cx, from, at);
        self.history.borrow_mut().run = if typing { Run::Typing(at) } else { run };
        true
    }
    fn select_all(&self, cx: &mut Ctx<'b>) {
        let len = cx[self.value].len();
        self.select(cx, (0, len));
    }
    fn undo(&self, cx: &mut Ctx<'b>, redo: bool) {
        if !self.editable(cx) { return; }
        let mut history = self.history.borrow_mut();
        let step = if redo { history.redo.pop() } else { history.undo.pop() };
        let Some(step) = step else { return };
        let now = self.snapshot(cx);
        if redo { history.undo.push(now) } else { history.redo.push(now) }
        history.run = Run::None;
        drop(history);
        match step.text {
            SnapshotText::Document(doc) => {
                *self.prior.borrow_mut() = Some(self.snapshot(cx));
                cx[self.value] = doc.to_text();
                *self.known.borrow_mut() = SnapshotText::Document(doc);
                self.publish_selection(cx, (step.anchor, step.caret));
            }
            SnapshotText::Flat(text) => {
                let edit = ByteEdit::between(&cx[self.value], &text);
                self.write(cx, edit.old_range(), &text[edit.new_range()], (step.anchor, step.caret));
            }
        }
        if let Some(atoms) = self.atoms && cx[atoms] != step.atoms { cx[atoms] = step.atoms; }
    }
    /// The value changed. By the field's own edit, nothing more; by the
    /// app refusing that edit (it put back the text from before), the
    /// selection goes back too; by the app writing it, the field starts
    /// over: the caret at the bound position or, for an uncontrolled
    /// caret, the end of the new text. Nothing selected or being composed,
    /// nothing to undo. One line takes its line breaks out.
    fn heard(&self, cx: &mut Ctx<'b>, now: SnapshotText) {
        let bound = &cx[self.value];
        let own = match (&*self.known.borrow(), &now) {
            (SnapshotText::Document(a), SnapshotText::Document(b)) => a == b,
            (SnapshotText::Flat(a), SnapshotText::Flat(b)) => a == b,
            _ => false,
        };
        if own { return; }
        let refused = self.prior.borrow_mut().take_if(|prior| prior.text.matches(bound));
        if let Some(prior) = refused {
            *self.known.borrow_mut() = now;
            self.select(cx, (prior.anchor, prior.caret));
            return;
        }
        *self.prior.borrow_mut() = None;
        *self.history.borrow_mut() = History::default();
        let now = match now {
            SnapshotText::Flat(text) if !self.multiline => {
                let flat = one_line(&text).into_owned();
                if cx[self.value] != flat { cx[self.value] = flat.clone(); }
                SnapshotText::Flat(flat)
            }
            now => now,
        };
        let text = &cx[self.value];
        let at = if self.preserve_bound_caret { Self::within(text, cx[self.caret]) } else { text.len() };
        let anchor = if self.rich.is_some() { Self::within(text, cx[self.anchor]) } else { at };
        *self.known.borrow_mut() = now;
        cx[self.preedit] = String::new();
        self.select(cx, (anchor, at));
    }
}

/// Counts presses in a row, as text counts them for its double and triple
/// clicks: a press within [`Clicks::WITHIN_MS`] of the last and less than
/// [`Clicks::SLOP`] pixels from it makes one more, up to three. Text fields
/// and Markdown's selectable text share it.
pub(crate) struct Clicks(Cell<(f64, (f32, f32), u8)>);

impl Clicks {
    /// How soon after the last press the next counts as one more.
    pub(crate) const WITHIN_MS: f64 = 500.0;
    /// How far from the last press (on each axis) the next may be.
    pub(crate) const SLOP: f32 = 4.0;
    /// No presses yet.
    pub(crate) const fn new() -> Self { Clicks(Cell::new((f64::NEG_INFINITY, (0.0, 0.0), 0))) }
    /// A press at `at`: how many in a row it makes, at most three.
    pub(crate) fn press(&self, at: (f32, f32)) -> u8 {
        let now = crate::tasks::now();
        let (then, was, count) = self.0.get();
        let again = count < 3 && now - then <= Self::WITHIN_MS && (at.0 - was.0).abs() < Self::SLOP && (at.1 - was.1).abs() < Self::SLOP;
        let count = if again { count + 1 } else { 1 };
        self.0.set((now, at, count));
        count
    }
    /// How many in a row the last press made (0 before any).
    pub(crate) fn count(&self) -> u8 { self.0.get().2 }
}

/// `text` on one line: a line break becomes a space (`\r\n` one space).
fn one_line(text: &str) -> alloc::borrow::Cow<'_, str> {
    if text.contains(['\n', '\r']) { alloc::borrow::Cow::Owned(text.replace('\n', " ").replace('\r', "")) } else { alloc::borrow::Cow::Borrowed(text) }
}

/// What the host asks of the focused field. Positions are UTF-16 code
/// units, as the platform counts them; the field works in bytes.
pub(crate) enum HostOp<'a> {
    Copy,
    Cut,
    Paste(&'a str),
    Compose(&'a str),
    Caret,
    /// What the platform's text input sees (`crate::editing::text_input_state`).
    State,
    /// Lay out caret places for positions `start..=end` (the first half of
    /// `crate::editing::char_rects`).
    Ask(usize, usize),
    /// The boxes of the characters from `start` to `end`, from the places
    /// asked for before.
    Rects(usize, usize),
    /// Replace `start..end` with the text, the selection then at the
    /// given anchor and caret (or after the text).
    Replace(usize, usize, &'a str, Option<(usize, usize)>),
    /// Select from an anchor to a caret.
    Select(usize, usize),
    /// Underline parts of what an input method composes.
    Mark(&'a [crate::editing::CompositionMark]),
}

/// What the field answers: selected text for copy and cut, the caret for
/// the input method's window, the text around it and its characters'
/// boxes for the platform's text input, whether it took an edit.
pub(crate) enum HostOut {
    Text(Option<String>),
    Caret(Option<Bounds>),
    State(crate::editing::TextInputState),
    Rects(Vec<Bounds>),
    Applied(bool),
    Done,
}

/// A host request as the field's handler gets it: the operation, and a
/// slot for its answer.
pub(crate) struct HostReq {
    op: OwnedOp,
    out: core::cell::RefCell<Option<HostOut>>,
}

enum OwnedOp { Copy, Cut, Paste(String), Compose(String), Caret, State, Ask(usize, usize), Rects(usize, usize), Replace(usize, usize, String, Option<(usize, usize)>), Select(usize, usize), Mark(Vec<crate::editing::CompositionMark>) }

// The focused field's host handler, an engine node of its scope: set while
// it has focus, cleared when it loses it; stale (does nothing) once the
// field has gone.
crate::local::window_local! {
    static ACTIVE: core::cell::Cell<Option<crate::rx::HandlerId<HostReq>>> = core::cell::Cell::new(None);
    // What the host's copy asks: whichever selection was made last, a
    // focused field's or selectable text's (a Markdown view), else the
    // focused field.
    static COPY: core::cell::Cell<Option<crate::rx::HandlerId<HostReq>>> = core::cell::Cell::new(None);
    // The text a field with atoms last copied or cut, and its atoms in it:
    // pasted back as that text, it takes them again (tokens stay tokens).
    static COPIED: RefCell<Option<(String, Vec<(usize, usize)>)>> = RefCell::new(None);
}

/// `id` answers the host's copy from now on (its selection is the latest).
fn claim_copy(id: crate::rx::HandlerId<HostReq>) { COPY.with(|c| c.set(Some(id))); }

/// `id` no longer answers the host's copy, if it did.
fn release_copy(id: crate::rx::HandlerId<HostReq>) { COPY.with(|c| if c.get() == Some(id) { c.set(None) }); }

/// Makes what `selected` gives a copy target in this scope: while
/// `selected` gives text (and it gave it last of all the window's
/// selections), the host's copy takes it. A Markdown view's selection is
/// copied this way though the view never has focus.
pub(crate) fn copy_target<'b>(cx: &mut Ui<'b>, selected: impl Fn(&Ctx<'b>) -> Option<String> + 'b) {
    let selected: &'b dyn Fn(&Ctx<'b>) -> Option<String> = cx.alloc(selected);
    let id = cx.handler(move |cx, req: &HostReq| {
        let out = match req.op { OwnedOp::Copy => HostOut::Text(selected(cx).filter(|t| !t.is_empty())), _ => HostOut::Done };
        *req.out.borrow_mut() = Some(out);
    });
    cx.effect(move |cx| selected(cx).is_some_and(|t| !t.is_empty()), move |_, some| if some { claim_copy(id) } else { release_copy(id) });
    cx.on_cleanup(move |_| release_copy(id));
}

pub(crate) fn segment_keyboard<'b>(
    cx: &mut Ui<'b>,
    element: super::Element<'b>,
    target: impl Fn(&Ctx<'b>) -> Option<(Bounds, crate::editing::InputKind, String)> + 'b,
    typed: impl Fn(&mut Ctx<'b>, &str) -> bool + 'b,
    backspace: impl Fn(&mut Ctx<'b>) -> bool + 'b,
) -> super::Element<'b> {
    use crate::editing::{Autocapitalize, TextInputState};
    let id = cx.handler(move |cx, req: &HostReq| {
        let Some((bounds, input_kind, text)) = target(cx) else { return; };
        let caret = Bounds::new(bounds.x + bounds.width / 2.0, bounds.y, 1.0, bounds.height.max(1.0));
        let selection = (0, text.len());
        let out = match &req.op {
            OwnedOp::Caret => HostOut::Caret(Some(caret)),
            OwnedOp::State => HostOut::State(TextInputState {
                version: text_input_version(&text, selection, None, [bounds, caret, bounds], true, false,
                    [input_kind as usize, 99, Autocapitalize::None as usize, 0, 0]),
                text, selection, composition: None, control_rect: bounds, selection_rect: bounds,
                editable: true, multiline: false, input_kind, password: None, enter_action: None,
                autocapitalize: Some(Autocapitalize::None), autocorrect: false, spellcheck: false,
            }),
            OwnedOp::Replace(start, end, text, _) if start != end && text.is_empty() => HostOut::Applied(backspace(cx)),
            OwnedOp::Replace(_, _, text, _) => HostOut::Applied(typed(cx, text)),
            OwnedOp::Paste(text) => { typed(cx, text); HostOut::Done }
            OwnedOp::Select(a, b) => HostOut::Applied((*a, *b) == selection),
            _ => HostOut::Done,
        };
        *req.out.borrow_mut() = Some(out);
    });
    let clear = move || ACTIVE.with(|active| if active.get() == Some(id) { active.set(None); });
    cx.on_cleanup(move |_| clear());
    element.on(crate::rx::FocusWithin, move |_, &inside| {
        if inside { ACTIVE.with(|active| active.set(Some(id))); }
        else { clear(); }
    })
}

/// Asks the focused field on the new API (a copy, the latest selection);
/// `None` when there is none.
pub(crate) fn host(op: HostOp<'_>) -> Option<HostOut> {
    let copy = matches!(op, HostOp::Copy).then(|| COPY.with(|c| c.get())).flatten();
    let id = match copy { Some(id) => id, None => ACTIVE.with(|a| a.get())? };
    let op = match op {
        HostOp::Copy => OwnedOp::Copy,
        HostOp::Cut => OwnedOp::Cut,
        HostOp::Paste(t) => OwnedOp::Paste(String::from(t)),
        HostOp::Compose(t) => OwnedOp::Compose(String::from(t)),
        HostOp::Caret => OwnedOp::Caret,
        HostOp::State => OwnedOp::State,
        HostOp::Ask(start, end) => OwnedOp::Ask(start, end),
        HostOp::Rects(start, end) => OwnedOp::Rects(start, end),
        HostOp::Replace(start, end, t, selection) => OwnedOp::Replace(start, end, String::from(t), selection),
        HostOp::Select(anchor, caret) => OwnedOp::Select(anchor, caret),
        HostOp::Mark(marks) => OwnedOp::Mark(marks.to_vec()),
    };
    let req = HostReq { op, out: core::cell::RefCell::new(None) };
    super::with_root(|cx| cx.call(id, &req))?;
    crate::app::settle();
    req.out.into_inner()
}

#[crate::view]
fn field<'b>(cx: &mut Ui<'b>, value: crate::rx::components::Bound<'b, String>, mut options: Options<'b>) {
    let password = options.password;
    let secure = password.is_some();
    if secure {
        options.rows = None;
        options.max_rows = None;
        options.code = false;
        options.viewport_highlight = None;
        options.highlight = None;
        options.search_field = false;
        options.autocorrect = Some(false);
        options.spellcheck = Some(false);
        options.autocapitalize = Some(Some(crate::editing::Autocapitalize::None));
    }
    let submit = options.submit.take();
    let rows = options.rows;
    // One line holds no line breaks, from its first value on.
    if rows.is_none() && cx[value].contains(['\n', '\r']) { let flat = one_line(&cx[value]).into_owned(); cx[value] = flat; }
    let len = cx[value].len();
    let (caret, anchor) = (cx.bound_or(options.caret.take(), len), cx.bound_or(options.anchor.take(), len));
    let preedit = cx.input(String::new());
    let focused = options.focus_state.unwrap_or_else(|| cx.input(false));
    let menu_focus = options.menu_focus;
    let history = cx.alloc(RefCell::new(History::default()));
    let plain = options.plain;
    let read_only = cx.flag(if plain { Some(crate::rx::components::Prop::Const(true)) } else { options.read_only.take() });
    let off = cx.disabled_flag(options.disabled.take());
    let affixed = options.prefix.is_some() || options.suffix.is_some() || (options.input_kind == crate::editing::InputKind::Search && !options.plain);
    let code = options.code && rows.is_some();
    let indent = options.indent.map(usize::from);
    let tab_types = rows.is_some() && (options.tab_types || options.code);
    let select_on_tab = options.select_on_tab;
    let leave_up_down = options.leave_up_down;
    let leave_home_end = options.leave_home_end;
    let caret_boundary = options.caret_boundary.take();
    let search = !plain && options.search_field;
    let search_error = if search && options.required && options.invalid.is_none() {
        let form = crate::rx::components::form_here();
        let native = form.is_some() && crate::env::validation_here() == crate::env::ValidationBehavior::Native;
        let shows_error = crate::rx::components::shows_now(form, native);
        let invalid = move |cx: &Ctx<'b>| !off.holds(cx) && !read_only.holds(cx) && shows_error(cx) && cx[value].is_empty();
        options.invalid = Some(crate::rx::components::Prop::Rule(Box::new(invalid)));
        options.blocks_submit |= native;
        if options.description_source.is_none() && options.error.is_none() {
            let retained = native.then(|| (cx.input(false), cx.input(false)));
            if let Some((retained, layout)) = retained {
                let press_end = cx.handler(move |cx, _: &()| cx[layout] = false);
                cx.effect(move |cx| (cx[focused], invalid(cx)), move |cx, (focused, invalid)| {
                    let visible = focused && (invalid || cx[retained]);
                    if cx[retained] && !visible && !invalid && crate::events::after_pointer_press(press_end) {
                        cx[layout] = true;
                    }
                    if cx[retained] != visible { cx[retained] = visible; }
                });
            }
            let error_ref = cx.node_ref();
            options.description_source = Some(error_ref);
            let reported = cx.derive(move |cx| invalid(cx) || retained.is_some_and(|(value, _)| cx[value]));
            Some(crate::rx::show(move |cx| cx[reported] || retained.is_some_and(|(_, layout)| cx[layout]))
                .then_element(move |_| {
                    let reported = reported.within();
                    div().role(Role::Text).live().text_sm().node_ref(error_ref.within())
                        .text_color(crate::theme::colors().danger)
                        .inert(move |cx| !cx[reported]).style_with(move |cx, s| if cx[reported] { s } else { s.invisible() })
                        .child(Text::from(crate::strings::KitMessage::SearchRequired).element())
                }))
        } else {
            None
        }
    } else {
        None
    };
    let field_error = options.caps.field_error();
    let bad = cx.flag(options.invalid.take());
    let on_clear: Option<&'b dyn Fn(&mut Ui<'b>)> = match options.on_clear.take() { Some(f) => Some(&**cx.alloc(f)), None => None };
    let on_paste: Option<&'b dyn Fn(&mut Ui<'b>)> = match options.on_paste.take() { Some(f) => Some(&**cx.alloc(f)), None => None };
    let normalize_paste = options.normalize_paste.take();
    // What the platform's keyboard is told: text gets the platform's help
    // (corrections, capitals, spelling), code and other kinds none.
    let keyboard = {
        use crate::editing::InputKind;
        let kind = options.input_kind;
        let prose = !options.code && kind == InputKind::Text;
        let autocorrect = options.autocorrect.unwrap_or(!options.code && matches!(kind, InputKind::Text | InputKind::Search));
        let autocapitalize = options.autocapitalize.unwrap_or(if prose { None } else { Some(crate::editing::Autocapitalize::None) });
        let enter = options.enter_action.or((kind == InputKind::Search).then_some(crate::editing::EnterAction::Search));
        (kind, enter, autocapitalize, autocorrect, options.spellcheck.unwrap_or(prose))
    };
    let highlight: Option<&'b dyn Fn(&Ctx<'b>, &str) -> Text> = match options.highlight.take() { Some(f) => Some(&**cx.alloc(f)), None => None };
    let viewport_highlight: Option<&'b ViewportHighlight<'b>> = options.viewport_highlight.take().map(|f| &**cx.alloc(f));
    // One line takes a size; several lines have no one height.
    let size = if rows.is_none() { crate::env::control_size(cx, options.size) } else { None };
    let initial = match viewport_highlight {
        Some(_) => SnapshotText::Document(IndexedDocument::open(&cx[value])),
        None => SnapshotText::Flat(cx[value].clone()),
    };
    let known = &*cx.alloc(RefCell::new(initial));
    let document = viewport_highlight.map(|_| cx.derive(move |cx| {
        let text = &cx[value];
        match &*known.borrow() {
            SnapshotText::Document(previous) if previous.matches(text) => previous.clone(),
            _ => IndexedDocument::open(text),
        }
    }));
    let mac_keys = options.mac;
    let atoms = options.atoms.take();
    let tokenize: Option<&'b dyn Fn(&str) -> Vec<(usize, usize)>> = match options.tokenize.take() { Some(f) => Some(&**cx.alloc(f)), None => None };
    let accept: Option<&'b dyn Fn(&str) -> bool> = options.accept.take().map(|f| &**cx.alloc(f) as &'b dyn Fn(&str) -> bool);
    let marks = cx.input(Vec::new());
    let text_ref = cx.node_ref();
    let reveal_tokens = (rows.is_some() && tokenize.is_some()).then_some(text_ref);
    let mask = password.map(|_| {
        let revealed = cx.flag(options.revealed.take());
        cx.derive(move |cx| {
            use unicode_segmentation::UnicodeSegmentation;
            if revealed.holds(cx) { return None; }
            let mut text = cx[value].clone();
            if !cx[preedit].is_empty() {
                text.insert_str(Editor::within(&text, cx[caret]), &cx[preedit]);
            }
            Some(text.grapheme_indices(true).map(|(i, _)| i).chain(core::iter::once(text.len())).collect::<Vec<_>>())
        })
    });
    let ed: &'b Editor<'b> = cx.alloc(Editor {
        rich: options.rich.filter(|_| !secure), mask, secure,
        value, caret, anchor, preedit, marks, history, read_only, off, multiline: rows.is_some(),
        preserve_bound_caret: options.preserve_bound_caret, known, document,
        prior: RefCell::new(None), goal: Cell::new(None), loose: Cell::new(false), presses: Clicks::new(), atoms, tokenize, reveal_tokens, accept,
    });
    if let Some(slot) = options.replacements {
        cx.effect(move |cx| cx[slot].is_some(), move |cx, pending| {
            if !pending { return; }
            let Some(next) = cx[slot].take() else { return };
            if !ed.editable(cx) || next == cx[value] { return; }
            let edit = ByteEdit::between(&cx[value], &next);
            let old = edit.old_range();
            let new = edit.new_range();
            let adjust = |at: usize| {
                if at < old.start { at } else if at <= old.end { new.end }
                else { new.end + (at - old.end) }
            };
            let selection = (adjust(cx[anchor]), adjust(cx[caret]));
            ed.record(cx, Run::None);
            ed.write(cx, old, &next[new], selection);
            ed.history.borrow_mut().run = Run::None;
        });
    }
    // The app's writes to the value (and its refusals of the field's).
    if let Some(document) = document {
        cx.effect(move |cx| cx[document].clone(), move |cx, now| ed.heard(cx, SnapshotText::Document(now)));
    } else {
        cx.effect(move |cx| cx[value].clone(), move |cx, now| ed.heard(cx, SnapshotText::Flat(now)));
    }
    // A search field's clear: emptied as one step to undo.
    let clear = move |cx: &mut Ui<'b>| {
        if cx[value].is_empty() || !ed.editable(cx) { return false; }
        ed.record(cx, Run::None);
        let len = cx[value].len();
        ed.write(cx, 0..len, "", (0, 0));
        ed.history.borrow_mut().run = Run::None;
        if let Some(f) = on_clear { f(cx); }
        true
    };
    let field_ref = options.node_ref.or_else(|| options.caps.take_focus_ref()).unwrap_or_else(|| cx.node_ref());
    let this = cx.this();
    let text_bounds = cx.bounds_cell();
    let field_bounds = cx.bounds_cell();
    // Bytes of the shown text the host asked where they are (for the
    // platform's character boxes), beside the caret and selection's ends.
    let extra = cx.input(Vec::<usize>::new());
    let navigation_row = cx.input(None::<usize>);
    let asked = cx.derive(move |cx| {
        let (anchor, caret) = ed.latest(cx);
        let at = caret + cx[ed.preedit].len();
        let mut bytes = alloc::vec![at, anchor.min(caret), anchor.max(caret)];
        // And those the host asked about (`HostOp::Ask`).
        bytes.extend_from_slice(&cx[extra]);
        bytes.extend(cx[navigation_row]);
        if secure { for byte in &mut bytes { *byte = ed.painted(cx, *byte); } }
        bytes.sort_unstable();
        bytes.dedup();
        bytes
    });
    // Where the caret and the selection's ends are, as the last layout put
    // them: a rule of this field's scope.
    let places = cx.caret_places_cell(text_ref, asked);
    let suggestions = options.mentions.take().map(|source| token_field::suggestions(
        cx, &mut options, source, ed, focused,
        move |cx| caret_at(cx, places, text_bounds, ed.latest(cx).1),
    ));
    let menu_keys = options.menu_keys.take();
    // Where a byte of the shown text is, relative to the field's content
    // box: a layout output (`places`), written after the layout that put
    // the text there, for the bytes `asked` names.
    let place = move |cx: &Ctx<'b>, byte: usize| -> Option<(f32, f32, f32)> { cx[places].as_ref()?.at(ed.painted(cx, byte)) };
    // The host's way in while this field has focus.
    let erased = cx.handler(move |cx, req: &HostReq| {
        let cx = cx;
        let out = match &req.op {
            // A disabled field gives nothing and takes nothing.
            OwnedOp::Copy | OwnedOp::Cut if secure || off.holds(cx) => HostOut::Text(None),
            OwnedOp::Copy => { ed.remember(cx, ed.range(cx)); HostOut::Text(Some(ed.selected(cx)).filter(|t| !t.is_empty())) }
            OwnedOp::Cut => HostOut::Text(Some(ed.cut(cx)).filter(|t| !t.is_empty())),
            OwnedOp::Paste(t) if ed.rich.is_some() && ed.editable(cx) => {
                if let Some(rich) = ed.rich { rich.paste_text(cx, t); }
                HostOut::Done
            }
            OwnedOp::Paste(t) => {
                let normalized = normalize_paste.as_ref().map(|normalize| normalize(t));
                if ed.paste(cx, normalized.as_deref().unwrap_or(t)) && let Some(f) = on_paste { f(cx); }
                HostOut::Done
            }
            OwnedOp::Compose(_) if !ed.editable(cx) => HostOut::Done,
            OwnedOp::Compose(t) => { cx[ed.preedit] = t.clone(); HostOut::Done }
            OwnedOp::Caret if !ed.editable(cx) => HostOut::Caret(None),
            OwnedOp::Caret => HostOut::Caret(caret_at(cx, places, text_bounds, ed.painted(cx, ed.latest(cx).1 + cx[ed.preedit].len()))),
            OwnedOp::State => {
                let (text, anchor, caret) = ed.shown(cx);
                let pending = cx[ed.preedit].len();
                let doc = ed.document(cx).filter(|_| pending == 0);
                let units = |byte: usize| match doc {
                    Some(doc) if doc.is_char_boundary(byte) => doc.utf16_offset(byte),
                    _ => crate::editing::utf16_of(&text, byte),
                };
                let selection = (units(anchor), units(caret));
                let composition = (pending > 0).then(|| (units(caret - pending), units(caret)));
                let origin = cx[text_bounds];
                // The caret's box, or the selection's boxes together (as
                // the layout draws them: right-to-left runs and wrapped
                // lines included).
                let selection_rect = if anchor == caret {
                    place(cx, caret).map(|(x, y, h)| Bounds::new(origin.x + x, origin.y + y, 1.0, h))
                } else {
                    // A handler reads the window: the text as laid out now.
                    cx[text_ref].and_then(|el| crate::graph::with(|g| {
                        let text = g.first_text_child(el.0)?;
                        g.text_selection(text, ed.painted(cx, anchor.min(caret)), ed.painted(cx, anchor.max(caret))).into_iter().reduce(|a, b| a.union(&b))
                    }).flatten())
                }.unwrap_or(cx[field_bounds]);
                let (control_rect, editable, multiline) = (cx[field_bounds], ed.editable(cx), ed.multiline);
                // Where the text is in the field too: a scroll moves its
                // characters' boxes.
                // What an input method marks is what it composes in place.
                let marked = cx[ed.marks].iter().fold(None, |range: Option<(usize, usize)>, m| Some(range.map_or((m.0, m.1), |(a, b)| (a.min(m.0), b.max(m.1)))));
                let composition = composition.or_else(|| marked.map(|(a, b)| (units(a), units(b))));
                let (input_kind, enter_action, autocapitalize, autocorrect, spellcheck) = keyboard;
                // Never hash or send a password, even during visual reveal.
                let text = if secure { "•".repeat(text.encode_utf16().count()) } else { text };
                let keys = [input_kind as usize | (password.map_or(0, |p| p as usize) << 8), enter_action.map_or(99, |a| a as usize), autocapitalize.map_or(99, |a| a as usize), usize::from(autocorrect), usize::from(spellcheck)];
                let version = text_input_version(&text, selection, composition, [control_rect, selection_rect, origin], editable, multiline, keys);
                HostOut::State(crate::editing::TextInputState { text, selection, composition, control_rect, selection_rect, editable, multiline, input_kind, password, enter_action, autocapitalize, autocorrect, spellcheck, version })
            }
            OwnedOp::Ask(start, end) => {
                // Each character's start and end.
                let text = ed.shown(cx).0;
                let mut wanted = alloc::vec![crate::editing::byte_of_utf16(&text, *start)];
                wanted.extend(char_bytes(&text, *start, *end).map(|(byte, c)| byte + c.len_utf8()));
                if cx[extra] != wanted { cx[extra] = wanted; }
                HostOut::Done
            }
            OwnedOp::Rects(start, end) => {
                let text = ed.shown(cx).0;
                let origin = cx[text_bounds];
                let mut rects = Vec::new();
                let mut last = Bounds::new(origin.x, origin.y, 0.0, 0.0);
                for (byte, c) in char_bytes(&text, *start, *end) {
                    let rect = match (place(cx, byte), place(cx, byte + c.len_utf8())) {
                        // On one line: from the place before it to the place
                        // after it (leftward for right-to-left text).
                        (Some((x0, y0, h)), Some((x1, y1, _))) if c != '\n' && (y0 - y1).abs() < 0.5 && x0 != x1 =>
                            Bounds::new(origin.x + x0.min(x1), origin.y + y0, (x1 - x0).abs(), h),
                        // At a line's end or where it wraps: a narrow box.
                        (Some((x, y, h)), _) => Bounds::new(origin.x + x, origin.y + y, NARROW, h),
                        _ => last,
                    };
                    last = rect;
                    // A box per code unit: a character beyond the basic
                    // plane takes two.
                    for _ in 0..c.len_utf16() { rects.push(rect); }
                }
                HostOut::Rects(rects)
            }
            OwnedOp::Replace(start, end, t, selection) => {
                let (from, to, after) = if let Some(doc) = ed.document(cx).filter(|_| cx[preedit].is_empty()) {
                    let (from, to) = (doc.byte_of_utf16(*start), doc.byte_of_utf16(*end));
                    let after = selection.map(|(anchor, caret)| {
                        let next = doc.replace(from.min(to)..from.max(to), t);
                        (next.byte_of_utf16(anchor), next.byte_of_utf16(caret))
                    });
                    (from, to, after)
                } else {
                    let text = ed.shown(cx).0;
                    let (from, to) = (crate::editing::byte_of_utf16(&text, *start), crate::editing::byte_of_utf16(&text, *end));
                    let after = selection.map(|(anchor, caret)| {
                        let mut next = text;
                        next.replace_range(from.min(to)..from.max(to), t);
                        (crate::editing::byte_of_utf16(&next, anchor), crate::editing::byte_of_utf16(&next, caret))
                    });
                    (from, to, after)
                };
                HostOut::Applied(ed.replace(cx, from, to, t, after))
            }
            // Selecting is for any field that takes input, read-only too.
            OwnedOp::Select(..) if off.holds(cx) => HostOut::Applied(false),
            OwnedOp::Mark(_) if !ed.editable(cx) => HostOut::Applied(false),
            OwnedOp::Mark(marks) => {
                let text = ed.shown(cx).0;
                let byte = |at: usize| crate::editing::byte_of_utf16(&text, at);
                let now: Vec<_> = marks.iter().filter(|m| m.start < m.end).map(|m| (byte(m.start), byte(m.end), m.style, m.thick)).collect();
                if cx[ed.marks] != now { cx[ed.marks] = now; }
                HostOut::Applied(true)
            }
            OwnedOp::Select(anchor, caret) => {
                // A composition still shown becomes text, as a native
                // field's does when its caret moves.
                if ed.editable(cx) { ed.commit_preedit(cx); }
                let byte_of = |at| match ed.document(cx) {
                    Some(doc) => doc.byte_of_utf16(at),
                    None => crate::editing::byte_of_utf16(&cx[value], at),
                };
                let (anchor, caret) = (byte_of(*anchor), byte_of(*caret));
                if ed.latest(cx) != (anchor, caret) { ed.select(cx, (anchor, caret)); }
                HostOut::Applied(true)
            }
        };
        *req.out.borrow_mut() = Some(out);
    });
    cx.on_cleanup(move |_| { ACTIVE.with(|a| if a.get() == Some(erased) { a.set(None) }); release_copy(erased); });
    // A selection made in the focused field is the one a copy takes.
    cx.effect(move |cx| cx[focused] && { let (a, c) = ed.range(cx); a != c }, move |_, now| if now { claim_copy(erased) });
    let code_index = document.map(|document| cx.derive(move |cx| {
        let doc = &cx[document];
        let preedit = &cx[preedit];
        if preedit.is_empty() { return doc.clone(); }
        let at = ed.latest(cx).1;
        doc.replace(at..at, preedit)
    }));
    let caret_place = move |cx: &Ctx<'b>| place(cx, ed.latest(cx).1 + cx[preedit].len());
    // The selection's boxes, each line's from its own runs, while the
    // field has focus.
    let selection = selection_highlight(cx, text_ref, move |cx| {
        let (a, c) = ed.latest(cx);
        (a != c && cx[focused]).then(|| (ed.painted(cx, a.min(c)), ed.painted(cx, a.max(c))))
    }, super::components::kit_look::<crate::looks::TextInput>(&crate::looks::TextInputPart::Selection));
    // Under what an input method composes: its marks, or a composition
    // shown apart from the text (`Compose`) underlined plainly.
    let underlines = composition_underlines(cx, text_ref, move |cx| {
        if !cx[ed.marks].is_empty() {
            return cx[ed.marks].iter().map(|&(a, b, style, thick)| (ed.painted(cx, a), ed.painted(cx, b), style, thick)).collect();
        }
        let pending = cx[preedit].len();
        if pending == 0 { return Vec::new(); }
        let at = ed.latest(cx).1;
        alloc::vec![(ed.painted(cx, at), ed.painted(cx, at + pending), crate::editing::UnderlineStyle::Solid, false)]
    });
    // A finger's selection: handles at its ends and a bar of actions
    // above it (`touch_selection`).
    let (touched, menu, dragging) = (cx.input(false), cx.input(false), cx.input(false));
    let touch: &'b Touch<'b> = cx.alloc(Touch {
        shown: touched, menu, dragging,
        held: Cell::new(None), long: Cell::new(false), fixed: Cell::new(0), grab: Cell::new((0.0, 0.0)),
    });
    let touch_ui = touch_selection(cx, ed, touch, focused, text_ref, text_bounds, field_bounds, places);
    let empty = move |cx: &Ctx<'b>| cx[value].is_empty() && cx[preedit].is_empty();
    // The field scrolls sideways to follow its caret, but only after an
    // edit or a caret move: a restyle (hover, a theme switch) that moves
    // nothing leaves a field the user scrolled where it is (sheet row 43).
    let scroll = cx.input((0.0f32, 0.0f32));
    let line_count = move |cx: &Ctx<'b>| code_index.map_or_else(|| cx[value].matches('\n').count() + 1, |index| cx[index].lines());
    let gutter_width = move |cx: &Ctx<'b>| 8.0 * (line_count(cx).ilog10() as f32 + 1.0).max(2.0) + 8.0;
    let fill_pane = options.fill_code_pane;
    // A bounded pane gets its height from its parent. Wait for that
    // measurement before highlighting and shaping a band of source rows.
    let measured = fill_pane.then(|| cx.derive(move |cx| cx[field_bounds].height > 0.0));
    let awaiting_pane = move |cx: &Ctx<'b>| measured.is_some_and(|ready| !cx[ready]);
    let visible_rows = move |cx: &Ctx<'b>, fallback: u32| {
        if fill_pane && cx[field_bounds].height > 0.0 {
            libm::ceilf(cx[field_bounds].height / LINE) as usize
        } else { fallback as usize }
    };
    let viewport = code_index.zip(rows).map(|(index, rows)| cx.derive(move |cx| {
        EditorViewport::new((cx[scroll].1 / LINE) as usize, visible_rows(cx, rows), cx[index].lines())
    }));
    let follow = cx.input(false);
    // The scroll the last layout put the text at: what its bounds say
    // until the next layout, whatever the scroll has become since.
    let laid: &'b Cell<(f32, f32)> = cx.alloc(Cell::new((0.0, 0.0)));
    cx.effect(move |cx| cx[text_bounds], move |cx, _| laid.set(cx[scroll]));
    // The text's inset from the field's edge, as laid out; the height of
    // the room it shows in, and how far down it scrolls.
    let inset = move |cx: &Ctx<'b>| {
        let (field, text_at, laid) = (cx[field_bounds], cx[text_bounds], laid.get());
        ((text_at.x - field.x + laid.0).max(0.0), (text_at.y - field.y + laid.1).max(0.0))
    };
    let shown_height = move |cx: &Ctx<'b>| (cx[field_bounds].height - 2.0 * inset(cx).1).max(1.0);
    let max_scroll = move |cx: &Ctx<'b>| (cx[text_bounds].height - shown_height(cx)).max(0.0);
    if let (Some(top), Some(_)) = (options.scroll_row.take(), rows) {
        // The app's first row shown: its writes scroll the field there (no
        // further than the last line, nor than the field scrolls once laid
        // out), and the field's scrolling writes it.
        let top = cx.place(top);
        // Once laid out (it scrolls nowhere before its text is).
        cx.effect(move |cx| (cx[top], cx[field_bounds].height > 0.0), move |cx, (row, laid_out)| {
            if !laid_out { return; }
            let y = (row.min(line_count(cx) - 1) as f32 * LINE).min(max_scroll(cx));
            if cx[scroll].1 != y { cx[scroll].1 = y; }
        });
        // (Not at first: the field starts where the app says.)
        let started = Cell::new(false);
        cx.effect(move |cx| libm::roundf(cx[scroll].1 / LINE) as usize, move |cx, row| if started.replace(true) && cx[top] != row { cx[top] = row; });
    }
    // Also once the edited text is laid out (its places): the caret's
    // place is known only then.
    cx.effect(move |cx| (ed.latest(cx), cx[value].len(), cx[preedit].clone(), caret_place(cx)), move |cx, _| { let cx = cx; if !cx[follow] { cx[follow] = true; } });
    // The rule reads layout's outputs alone, and the scroll only as it
    // acts: a scroll it writes waits for the layout that puts the text
    // there, so where the text is and the scroll always agree.
    cx.effect(move |cx| {
        if !cx[follow] { return None; }
        let (x, y, h) = caret_place(cx)?;
        // Not before the field is laid out: it has no room to keep the
        // caret in yet.
        let field = Some(cx[field_bounds]).filter(|field| field.height > 0.0)?;
        Some((x, y, h, field, cx[text_bounds]))
    }, move |cx, at| {
        let cx = cx;
        let Some((x, y, h, field, _)) = at else { return };
        // Several lines scroll down and up to keep the caret's line; one
        // line (or unwrapped code) sideways to keep the caret.
        let down = rows.is_some().then(|| (y, h, cx[scroll].1, shown_height(cx)));
        let across = (rows.is_none() || code).then(|| (x, 1.0, cx[scroll].0, (field.width - inset(cx).0 - 12.0).max(1.0)));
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
        .role(if plain { Role::Text } else if options.combobox.is_some() { Role::Combobox } else if options.spin.is_some() { Role::SpinButton } else if search { Role::Searchbox } else { Role::TextInput })
        .overflow_hidden()
        // Disabled: out of the tab order and unfocusable, so no key or
        // host edit reaches it.
        .state(crate::a11y::State::Disabled, move |cx| off.holds(cx))
        .state(crate::a11y::State::Invalid, move |cx| bad.holds(cx))
        .tab_stop(move |cx| !off.holds(cx));
    if let Some((showing, list)) = options.combobox {
        root = root.aria_haspopup(crate::a11y::Popup::Listbox)
            .aria_autocomplete(crate::a11y::Autocomplete::List)
            .aria_controls(list).expanded(move |cx| cx[showing]);
    }
    if let Some(list) = options.search_list {
        root = root.aria_autocomplete(crate::a11y::Autocomplete::List).aria_controls(list);
    }
    if let Some(focus) = menu_focus {
        use crate::a11y::State;
        root = root.state(State::Focus, move |cx| cx[focused] && cx[focus.active].is_none())
            .state(State::FocusVisible, move |cx| cx[focused] && cx[focus.keyboard] && cx[focus.active].is_none())
            .when(State::FocusVisible, |style| style.outline(2.0, crate::theme::colors().ring));
    }
    let spin_text = options.spin.take().map(|(step, range, text)| {
        root.semantics_part().declared.editable_text = true;
        (step, range, text)
    });
    // Its value, as screen readers read a field's (and `Harness::value`).
    if secure {
        root.semantics_part().declared.password = password;
        root = root.aria_value_text(move |cx| {
            use unicode_segmentation::UnicodeSegmentation;
            Text::data("•".repeat(cx[value].graphemes(true).count()))
        });
    } else if let Some((step, range, text)) = spin_text {
        root = root.aria_role_description(crate::strings::KitMessage::NumberField).aria_value_step(step).aria_value(range)
            .aria_value_text(move |cx| Text::data(text(cx).unwrap_or_else(|| cx[value].clone()).replace('-', "−")));
    } else if let Some(document) = document {
        root = root.aria_value_text(move |cx| Text::styled_document(cx[document].clone(), Vec::new()));
    } else if !plain {
        root = root.aria_value_text(move |cx| Text::data(cx[value].clone()));
    }
    if !plain { root = root.state(crate::a11y::State::ReadOnly, move |cx| read_only.holds(cx)); }
    if options.required { root = root.state(crate::a11y::State::Required, |_| true); }
    if options.blocks_submit { root = root.blocks_submit(); }
    if rows.is_some() { root = root.state(crate::a11y::State::Multiline, |_| true); }
    // Bare text has no field look; with a prefix or a suffix the frame
    // goes around them, and the text takes the room between.
    let framed = |el: super::Element<'b>| crate::rx::components::sized::maybe(el.look(&look(TextInputPart::Field)), size, crate::rx::components::sized::field)
        .style_with(move |cx, s| if bad.holds(cx) || field_error.is_some_and(|error| cx[error].is_some()) { s.border_color(crate::style::Sides::ALL, crate::theme::colors().danger) } else { s })
        .style_with(move |cx, s| if !plain && read_only.holds(cx) && !off.holds(cx) { s.bg(crate::theme::colors().muted) } else { s });
    if affixed { root = root.flex_1().min_w(px(0.0)); } else if !plain { root = framed(root); }
    if code {
        // Paint the active row before the selection, text, and gutter.
        root = root.child(div().bg(crate::theme::colors().muted).opacity(0.6)
            .style_with(move |cx, s| match caret_place(cx) {
                Some((_, y, h)) => {
                    let inset = gutter_width(cx) + 12.0;
                    at(s.w(px(cx[text_bounds].width.max(cx[field_bounds].width) + inset)).h(px(h)), -inset, y)
                }
                None => s.invisible().h(px(0.0)),
            }).place(crate::rx::At::overlay(|at| at)));
    }
    // Mouse clicks place the caret immediately for selection drags. A
    // finger places it only after the press resolves to a tap or hold.
    let place_press = move |cx: &mut Ctx<'b>, event: &crate::events::PointerEvent| {
        let Some(byte) = byte_at(cx, text_ref, event.position) else { return };
        let byte = ed.source(cx, byte);
        let on_atom = ed.atoms(cx).into_iter().find(|&(a, b)| a < byte && byte < b);
        let clicks = ed.presses.press(event.position);
        ed.loose.set(clicks == 2 && on_atom.is_none() && mac_keys.unwrap_or_else(crate::platform::primary_is_command));
        match clicks {
            1 | 2 if on_atom.is_some() && !event.modifiers.shift => { let (a, b) = on_atom.unwrap_or_default(); ed.select(cx, (a, b)) }
            2 => { let word = word_range_at(&cx[value], byte); ed.select(cx, (word.start, word.end)); cx[touch.menu] = event.touch; }
            3 => {
                let text = &cx[value];
                let (start, end) = (line_start(text, byte), line_end(text, byte));
                let end = if end < text.len() { end + 1 } else { end };
                ed.select(cx, (start, end));
                cx[touch.menu] = event.touch;
            }
            _ => {
                // Shift extends over whole atoms.
                let anchor = ed.latest(cx).0;
                let byte = if event.modifiers.shift { let (from, to) = ed.whole(cx, (anchor.min(byte), anchor.max(byte))); if byte >= anchor { to } else { from } } else { byte };
                ed.set_caret(cx, byte, event.modifiers.shift)
            }
        }
    };
    root = root
        .on(crate::rx::KeyDown, move |cx, event| {
            // Disabled, it takes no key, even with focus (focused by the
            // app, or before it was disabled).
            if off.holds(cx) { return; }
            // As a native field: a key that reaches the field (the input
            // method has finished with it) first commits text still being
            // composed, so Enter submits, Tab leaves and an arrow moves past
            // what the field shows.
            ed.commit_preedit(cx);
            let menu_handled = menu_keys.as_ref().is_some_and(|keys| keys(cx, event));
            if let Some(focus) = menu_focus { focus.sync_style(cx, field_ref); }
            if menu_handled { event.stop_propagation(); return; }
            // A key puts the touch bar away (typing goes on from the
            // selection).
            if cx[touch.menu] { cx[touch.menu] = false; }
            let m = event.modifiers;
            let mac = mac_keys.unwrap_or_else(crate::platform::primary_is_command);
            let command = m.control || m.platform;
            if command && !m.alt && let Key::Char(c) = event.key
                && let Some(rich) = ed.rich && ed.editable(cx)
                && rich.command(cx, c, m.shift) {
                event.stop_propagation();
                return;
            }
            // A word: Option on macOS (where Command goes to the line's
            // ends), Control elsewhere (and Alt, as the keymap has it).
            let word = if mac { m.alt } else { m.control || m.alt };
            let at = ed.latest(cx).1;
            let loose = ed.loose.take();
            let handled = match &event.key {
                // macOS's Control keys from Emacs: to the line's start and
                // end, a character forward and back.
                Key::Char(c) if mac && m.control && !m.platform && matches!(c.to_ascii_lowercase(), 'a' | 'e' | 'f' | 'b') => {
                    let text = &cx[value];
                    let to = match c.to_ascii_lowercase() { 'a' => line_start(text, at), 'e' => line_end(text, at), 'f' => ed.step(cx, at, true, false), _ => ed.step(cx, at, false, false) };
                    ed.set_caret(cx, to, m.shift);
                    true
                }
                // And Control+K: delete to the line's end.
                Key::Char(c) if mac && m.control && !m.platform && !m.shift && c.eq_ignore_ascii_case(&'k') => { ed.erase(cx, line_end, false); true }
                Key::Char(c) if command => {
                    if c.eq_ignore_ascii_case(&'a') { ed.select_all(cx); true }
                    else if c.eq_ignore_ascii_case(&'z') { ed.undo(cx, m.shift); true }
                    else if c.eq_ignore_ascii_case(&'y') && !m.platform { ed.undo(cx, true); true }
                    // Copy and cut are the host's clipboard events; the
                    // field keeps their key from what is around it when it
                    // has something to give them.
                    else if !m.shift && c.eq_ignore_ascii_case(&'c') { let (from, to) = ed.range(cx); from != to }
                    else if !m.shift && c.eq_ignore_ascii_case(&'x') { let (from, to) = ed.cut_range(cx); from != to }
                    else { false }
                }
                Key::Char(c) if !c.is_control() => { ed.insert(cx, c.encode_utf8(&mut [0; 4])); true }
                Key::Space if !command => { ed.insert(cx, " "); true }
                // A grapheme, or as the keymap binds them, a word or the
                // rest of the line.
                Key::Backspace if event.runs(KitAction::DeleteWordBackward) => { ed.erase(cx, word_before, false); true }
                Key::Backspace if event.runs(KitAction::DeleteToLineStart) => { ed.erase(cx, line_start, false); true }
                Key::Backspace => { ed.erase(cx, prev_boundary, true); true }
                Key::Delete if event.runs(KitAction::DeleteWordForward) => { ed.erase(cx, word_after, false); true }
                Key::Delete if event.runs(KitAction::DeleteToLineEnd) => { ed.erase(cx, line_end, false); true }
                Key::Delete => { ed.erase(cx, next_boundary, true); true }
                // Left and Right go the way the line reads: backward and
                // forward left to right, the other way right to left. On
                // macOS, Command takes them to the line's ends.
                Key::Left | Key::Right => {
                    let (start, end) = ed.range(cx);
                    let forward = (event.key == Key::Right) != ed.rtl_at(cx, at);
                    let at_boundary = start == end && if forward { at >= cx[value].len() } else { at == 0 };
                    if rows.is_none() && at_boundary && !(m.shift || m.alt || m.platform || m.control)
                        && caret_boundary.as_ref().is_some_and(|move_focus| move_focus(cx, forward))
                    {
                        event.stop_propagation();
                        return;
                    }
                    // A directionless word grows from its far side.
                    let at = if loose && m.shift && start != end {
                        let (anchor, caret) = if forward { (start, end) } else { (end, start) };
                        ed.select(cx, (anchor, caret));
                        caret
                    } else { at };
                    let to = if start != end && !m.shift { if forward { end } else { start } }
                        else if mac && m.platform { if forward { line_end(&cx[value], at) } else { line_start(&cx[value], at) } }
                        else { ed.step(cx, at, forward, word) };
                    ed.set_caret(cx, to, m.shift);
                    true
                }
                Key::Enter if rows.is_some() && !command => {
                    if let Some(width) = indent {
                        let start = ed.range(cx).0;
                        let line = &cx[value][line_start(&cx[value], start)..start];
                        let mut insert = String::from(if cx[value].split_once('\n').is_some_and(|(first, _)| first.ends_with('\r')) { "\r\n" } else { "\n" });
                        insert.extend(line.chars().take_while(|c| matches!(c, ' ' | '\t')));
                        if line.trim_end().ends_with(['{', '(', '[', ':']) {
                            insert.extend(core::iter::repeat_n(' ', width));
                        }
                        ed.insert(cx, &insert);
                    } else { ed.insert(cx, "\n"); }
                    true
                }
                Key::Enter if submit.is_some() => { if let Some(f) = &submit { f(cx) } true }
                // Several lines: Tab types a tab where the field takes
                // edits. Shift+Tab and Ctrl+Tab still move focus, so the
                // keyboard is never kept in.
                Key::Tab if rows.is_some() && tab_types && !(m.shift || m.control || m.alt || m.platform) && ed.editable(cx) => {
                    if let Some(width) = indent {
                        let start = ed.range(cx).0;
                        let col = cx[value][line_start(&cx[value], start)..start].chars().count();
                        ed.insert(cx, &" ".repeat(width - col % width));
                    } else { ed.insert(cx, "\t"); }
                    true
                }
                // One line: Up goes to its start and Down to its end, as on
                // macOS, and the key goes on to what is around the field (a
                // combobox's list).
                Key::Up | Key::Down if rows.is_none() && leave_up_down => false,
                Key::Home | Key::End if rows.is_none() && leave_home_end && !m.shift => false,
                Key::Up | Key::Down if rows.is_none() => {
                    let to = if event.key == Key::Up { 0 } else { cx[value].len() };
                    ed.set_caret(cx, to, m.shift);
                    false
                }
                // Several lines: Up and Down go to the line shown above or
                // below, Page Up and Page Down a field's height less a line
                // (and scroll as far), at the distance across the first of
                // them started from.
                Key::Up | Key::Down | Key::PageUp | Key::PageDown if rows.is_some() => {
                    // A handler reads the window: the caret where it is now.
                    let Some(rect) = cx[text_ref].and_then(|el| crate::graph::with(|graph| graph.first_text_child(el.0).and_then(|text| graph.text_caret(text, at))).flatten()) else { return };
                    let up = matches!(event.key, Key::Up | Key::PageUp);
                    let lines = if matches!(event.key, Key::PageUp | Key::PageDown) { crate::math::floor(shown_height(cx) / rect.height.max(1.0)).max(2.0) - 1.0 } else { 1.0 };
                    let x = ed.goal.get().filter(|&(byte, _)| byte == at).map_or(rect.x, |(_, x)| x);
                    let y = if up { rect.y - rect.height * (lines - 0.5) } else { rect.y + rect.height * (lines + 0.5) };
                    if let Some(index) = code_index {
                        let doc = &cx[index];
                        let row = doc.row_at(at);
                        let target = if up { row.saturating_sub(lines as usize) } else { (row + lines as usize).min(doc.lines() - 1) };
                        cx[navigation_row] = Some(doc.line_start(target));
                        let _ = cx[places].as_ref();
                    }
                    let to = byte_at(cx, text_ref, (x, y)).unwrap_or(if up { 0 } else { cx[value].len() });
                    if cx[navigation_row].is_some() { cx[navigation_row] = None; }
                    ed.set_caret(cx, to, m.shift);
                    ed.goal.set(Some((to, x)));
                    if lines > 1.0 {
                        let by = if up { -lines * rect.height } else { lines * rect.height };
                        let y = (cx[scroll].1 + by).clamp(0.0, max_scroll(cx));
                        cx[scroll].1 = y;
                    }
                    true
                }
                // Ctrl+Home and Ctrl+End go to the text's ends; alone, to the line's.
                Key::Home if rows.is_some() && !command => { let start = line_start(&cx[value], at); ed.set_caret(cx, start, m.shift); true }
                Key::End if rows.is_some() && !command => { let end = line_end(&cx[value], at); ed.set_caret(cx, end, m.shift); true }
                // A search field: Escape empties it; empty, the key goes on.
                Key::Escape if search => clear(cx),
                Key::Home => { ed.set_caret(cx, 0, m.shift); true }
                Key::End => { let len = cx[value].len(); ed.set_caret(cx, len, m.shift); true }
                _ => false,
            };
            if handled { event.stop_propagation(); }
        })
        .on(crate::rx::Typed, move |cx, typed| { ed.insert(cx, typed); })
        // A press puts the caret; two in a row select the word there,
        // three its line (one line: all of it).
        .on(crate::rx::MouseDown(MouseButton::Left), move |cx, event| {
            if off.holds(cx) { return; }
            if let Some(focus) = menu_focus {
                cx[focus.active] = None;
                cx[focus.keyboard] = false;
            }
            // A finger's press shows the touch handles for what it
            // selects; a mouse's hides them.
            if cx[touch.shown] != event.touch { cx[touch.shown] = event.touch; }
            if cx[touch.menu] { cx[touch.menu] = false; }
            if cx[touch.dragging] { cx[touch.dragging] = false; }
            touch.long.set(false);
            // A finger resting without moving selects the word under it,
            // and its bar of actions shows (as a phone's long press does).
            if event.touch {
                let press = crate::events::current_press();
                touch.held.set(Some(event.position));
                cx.task(crate::tasks::sleep(crate::events::LONG_PRESS_MS), move |cx, ()| {
                    let Some(at) = touch.held.get() else { return };
                    if press.is_none() || crate::events::current_press() != press || off.holds(cx) { return; }
                    let Some(byte) = byte_at(cx, text_ref, at) else { return };
                    if !crate::events::keep_touch() { return; }
                    let range = touch_range_at(&cx[value], ed.source(cx, byte));
                    ed.select(cx, (range.start, range.end));
                    touch.long.set(true);
                    crate::events::press_dragged();
                    crate::platform::long_press_feedback();
                    cx[touch.menu] = true;
                });
            } else { place_press(cx, event); }
        })
        .on(crate::rx::MouseUp(MouseButton::Left), move |cx, event| {
            if !event.touch || off.holds(cx) { return; }
            let Some(at) = touch.held.take() else { return; };
            if !touch.long.get() && libm::hypotf(event.position.0 - at.0, event.position.1 - at.1) <= crate::events::TOUCH_SLOP {
                place_press(cx, event);
            }
        })
        .allows_touch_pan().touch_focus()
        .on(crate::rx::MouseMove, move |cx, event| {
            if !event.pressed || off.holds(cx) { return; }
            // A finger selects only after a long press, from the word it
            // selected; moving first cancels the long press.
            if event.touch {
                if let Some(at) = touch.held.get() && libm::hypotf(event.position.0 - at.0, event.position.1 - at.1) > crate::events::TOUCH_SLOP { touch.held.set(None); }
                if !touch.long.get() { return; }
            } else if ed.presses.count() > 1 {
                // A drag from a single press selects; after a double or
                // triple one the word or line stays.
                return;
            }
            if let Some(byte) = byte_at(cx, text_ref, event.position) { let byte = ed.source(cx, byte); ed.set_caret(cx, byte, true); }
        })
        .on(crate::rx::Focus, move |cx, &on| {
            cx[focused] = on;
            if let Some(focus) = menu_focus {
                if on { cx[focus.keyboard] = crate::events::focus_is_visible(); }
                focus.sync_style(cx, field_ref);
            }
            if !on && cx[touch.menu] { cx[touch.menu] = false; }
            if on {
                if select_on_tab && crate::events::tabbing() { ed.select_all(cx); }
                ACTIVE.with(|a| a.set(Some(erased)));
                claim_copy(erased);
            }
            else {
                // Leaving the field keeps what was being composed, as a
                // native field does (a number field reads its draft now).
                ed.commit_preedit(cx);
                if !cx[extra].is_empty() { cx[extra] = Vec::new(); }
                ACTIVE.with(|a| if a.get() == Some(erased) { a.set(None) });
                release_copy(erased);
            }
        })
        .child(selection)
        .child(underlines)
        .child(touch_ui)
        // One line tall even while empty, or `rows` lines for several; the
        // placeholder overlays it.
        .child(match rows {
            // Code runs on past the edge, the field scrolling sideways.
            // Code scrolls on until its last line is at the top, as code
            // editors do: room for a field's height less a line below it.
            Some(rows) if code => div().text_no_wrap().w_fit().min_w_full()
                .style_with(move |cx, s| s.min_h(px(LINE * (line_count(cx) + visible_rows(cx, rows) - 1) as f32))),
            // Growing, it starts this many lines tall and then follows its text.
            Some(rows) => div().w_full().min_h(px(20.0 * rows as f32)),
            None => div().text_no_wrap().min_h(px(20.0)),
        // Each paragraph runs the way its first strong character says (a
        // field typed in Hebrew or Arabic starts at the right), the
        // field's own direction for one with none (`Dir::Auto`).
        }.dir(crate::style::Dir::Auto).node_ref(text_ref).bounds(text_bounds).child(text(move |cx| {
            if let (Some(index), Some(color)) = (code_index, viewport_highlight) {
                let document = &cx[index];
                if awaiting_pane(cx) {
                    return Text::styled_document(document.clone(), Vec::new()).in_viewport(document.unmeasured());
                }
                return match viewport.and_then(|view| cx[view].as_ref()) {
                    Some(view) => color(cx, document, view.bytes(document)).in_viewport(view.layout(document, &cx[asked])),
                    None => color(cx, document, 0..document.len()),
                };
            }
            if let Some(stops) = ed.mask(cx) { return Text::data("•".repeat(stops.len() - 1)); }
            let shown = ed.display(cx);
            if secure { return Text::protected(shown.into_owned()); }
            match highlight { Some(f) => f(cx, &shown), None => Text::data(shown.into_owned()) }
        })))
        .child(div().text_no_wrap().look(&look(TextInputPart::Placeholder))
            .style_with(move |cx, s| if empty(cx) { s } else { s.hidden() })
            .child(options.placeholder.element()).place(crate::rx::At::overlay(|at| at.left(px(0.0)).top(px(0.0)))))
        .child(div().look(&look(TextInputPart::Caret)).style_with(move |cx, s| match (cx[focused] && ed.editable(cx), caret_place(cx)) {
            (true, Some((x, y, h))) => at(s.h(px(h)), x, y),
            _ => s.invisible().h(px(0.0)),
        }).place(crate::rx::At::overlay(|at| at)));
    if code {
        // The gutter aligns each number with its source row.
        let gutter_count = cx.derive(line_count);
        let gutter_document = cx.derive(move |cx| IndexedDocument::numbered(cx[gutter_count]));
        let colors = crate::theme::colors();
        root = root.font_mono().style_with(move |cx, s| s.pl(px(gutter_width(cx) + 20.0)))
            .child(div().role(Role::Presentation).text_right().text_no_wrap().text_color(colors.muted_foreground)
                .style_with(move |cx, s| {
                    let width = gutter_width(cx);
                    at(s.w(px(width)), -width - 12.0, 0.0)
                })
                .child(text(move |cx| {
                    let document = &cx[gutter_document];
                    let gutter_text = Text::styled_document(document.clone(), Vec::new());
                    if awaiting_pane(cx) { return gutter_text.in_viewport(document.unmeasured()); }
                    match viewport.and_then(|view| cx[view].as_ref()) {
                        Some(view) => gutter_text.in_viewport(view.layout(document, &[])),
                        None => gutter_text,
                    }
                }))
                .place(crate::rx::At::overlay(|at| at)));
    }
    if let Some(name) = name { root = root.aria_label(name.clone()); }
    if let Some(by) = options.labelled_by { root.semantics_part().declared.labelled_by = Some(by); }
    if let Some(source) = options.label_source {
        root = if options.label_includes_own { root.aria_labelled_by_ref_with_own(source) }
            else { root.aria_labelled_by_ref(source) };
    }
    if let Some(source) = options.description_source { root = root.aria_described_by_ref(source); }
    // The hint goes on the editable control, not a wrapper around it: a
    // labelled field's placeholder is its hint.
    let mut caps = core::mem::take(&mut options.caps);
    if let Some(description) = caps.take_description() { options.description = Some(description); }
    let hint = options.description.clone().or_else(|| options.label.as_ref().and(Some(options.placeholder.clone())).filter(|p| !p.is_empty()));
    match options.error.take() {
        // The hint, then what is wrong while something is.
        Some(error) => root = root.aria_description_with(move |cx| joined(hint.as_ref(), error(cx).as_ref())),
        None => if let Some(hint) = hint { root = root.aria_description(hint.clone()); },
    }
    if let Some(menu) = suggestions { root = root.child(menu); }
    root = root.node_ref(field_ref);
    if options.auto_focus { root = root.auto_focus(); }
    root = root.scroll_offset(scroll).bounds(field_bounds);
    root.scrolling_part().scroll = Some(if code { (true, true) } else if rows.is_some() { (false, true) } else { (true, false) });
    let pad = if affixed { 0.0 } else { 16.0 };
    if !fill_pane && let Some(rows) = options.max_rows.or(rows) { root = root.max_h(px(20.0 * rows as f32 + pad)); }
    root = caps.apply(root);
    root.id = options.id;
    if !affixed {
        root.style.refine(&options.style);
        return root;
    }
    // The frame: what goes before the text, the text, what goes after.
    let mut frame = framed(crate::rx::row().items_center().gap_2())
        .state(crate::a11y::State::Disabled, move |cx| off.holds(cx))
        .cursor_text();
    if let Some(prefix) = options.prefix { frame = frame.child(div().flex_none().text_color(crate::theme::colors().muted_foreground).child(prefix)); }
    frame = frame.child(root);
    if let Some(suffix) = options.suffix { frame = frame.child(div().flex_none().text_color(crate::theme::colors().muted_foreground).child(suffix)); }
    if search {
        // Its clear button, while there is text to clear: a pointer's
        // way (the keyboard's is Escape), so Tab passes over it.
        frame = frame.child(crate::rx::show(move |cx| !cx[value].is_empty() && ed.editable(cx)).then(move |_| div().flex_none()
            .role(Role::Button).aria_label(crate::strings::KitMessage::ClearSearch).cursor_pointer()
            .text_color(crate::theme::colors().muted_foreground)
            .not_focusable("Escape in the field clears it")
            .on(crate::rx::Click, move |cx, event| {
                crate::rx::enter(cx, this, move |cx| { clear(cx); if let Some(el) = cx[field_ref] { el.focus(); } });
                event.stop_propagation();
            })
            .child(crate::rx::icon(crate::components::IconName::Close)).into()));
    }
    frame.style.refine(&options.style);
    if let Some(search_error) = search_error {
        super::column().child(frame).child(search_error)
    } else {
        frame
    }
}

/// A line's height, as the field sizes its rows.
const LINE: f32 = 20.0;

/// The boxes behind the selected bytes (`range`, start before end) of the
/// text in `node`, each in `look`: on each line, its selected runs where
/// they are drawn, so a right-to-left line's selection covers its right
/// part and a line of mixed directions may take several boxes (a selected
/// line break is a narrow box at its line's end). An overlay over the box
/// `node` is at the origin of. Text fields and Markdown's selectable text
/// share it.
pub(crate) fn selection_highlight<'b>(cx: &mut Ui<'b>, node: Input<'b, Option<crate::view::ElementRef>>, range: impl Fn(&Ctx<'b>) -> Option<(usize, usize)> + 'b, look: crate::recipe::Look) -> super::Element<'b> {
    let range = cx.derive(move |cx| range(cx).filter(|(from, to)| from < to));
    let boxes = super::layout::selection_cell(cx, node, range);
    let look: &'b crate::recipe::Look = cx.alloc(look);
    let rows = super::for_each(move |cx| cx[boxes].to_vec()).row(move |row| {
        let item = row.item;
        div().look(look).style_with(move |cx, s| { let (x, y, w, h) = cx[item]; at(s.w(px(w)).h(px(h)), x, y) })
            .place(crate::rx::At::overlay(|at| at)).into()
    });
    div().role(Role::Presentation).child(rows).place(crate::rx::At::overlay(|at| at))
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

/// The width of a character's box at a line's end or where its line
/// wraps (`HostOp::Rects`), where there is no place after it on its line.
const NARROW: f32 = 2.0;

/// The characters of `text` from UTF-16 position `start` to `end`, at most
/// [`crate::editing::MAX_CHAR_RECTS`] code units, with their bytes.
fn char_bytes(text: &str, start: usize, end: usize) -> impl Iterator<Item = (usize, char)> + '_ {
    let end = end.min(start.saturating_add(crate::editing::MAX_CHAR_RECTS));
    let mut units = 0;
    text.char_indices().filter_map(move |(byte, c)| {
        let at = units;
        units += c.len_utf16();
        (at >= start && at < end).then_some((byte, c))
    })
}

/// A hash of what [`crate::editing::TextInputState`] tells the host and
/// where the field's text is (FNV-1a): equal while none of it changed.
fn text_input_version(text: &str, selection: (usize, usize), composition: Option<(usize, usize)>, boxes: [Bounds; 3], editable: bool, multiline: bool, keyboard: [usize; 5]) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    let mut feed = |bytes: &[u8]| for &b in bytes { hash = (hash ^ u32::from(b)).wrapping_mul(0x0100_0193); };
    feed(text.as_bytes());
    let (from, to) = composition.unwrap_or((usize::MAX, usize::MAX));
    for n in [selection.0, selection.1, from, to] { feed(&(n as u64).to_le_bytes()); }
    for b in boxes { for v in [b.x, b.y, b.width, b.height] { feed(&v.to_bits().to_le_bytes()); } }
    feed(&[u8::from(editable), u8::from(multiline)]);
    for n in keyboard { feed(&(n as u64).to_le_bytes()); }
    hash
}

fn caret_at<'b: 'c, 'c>(cx: &Ctx<'c>, places: crate::rx::Derived<'b, Option<alloc::rc::Rc<super::CaretPlaces>>>, text_bounds: crate::rx::Derived<'b, Bounds>, byte: usize) -> Option<Bounds> {
    let (x, y, height) = cx[places].as_ref()?.at(byte)?;
    let origin = cx[text_bounds];
    Some(Bounds::new(origin.x + x, origin.y + y, 1.0, height))
}

/// Text to select with the pointer and copy, not to edit, after the kit's
/// `selectable_text`.
#[crate::view]
pub fn selectable_text<'b>(content: impl Into<crate::rx::Text>) {
    let content = content.into();
    super::view(move |cx| {
        let value = cx.input(content.to_string());
        let value = cx.alloc(value);
        field(cx, value, Options { plain: true, ..Options::default() })
    })
}


controls! {
    { TextInput => value(String): value; id: options.id; disabled: options.disabled; label: options.label; description: options.description; size: options.size }
}

/// Lines under what an input method composes, as `marks` says (bytes of
/// the text in `node`, a style, thick or thin), each line's from its own
/// runs.
fn composition_underlines<'b>(cx: &mut Ui<'b>, node: Input<'b, Option<crate::view::ElementRef>>, marks: impl Fn(&Ctx<'b>) -> Vec<(usize, usize, crate::editing::UnderlineStyle, bool)> + 'b) -> super::Element<'b> {
    use crate::editing::UnderlineStyle;
    let marks = cx.derive(move |cx| marks(cx).into_iter().filter(|m| m.0 < m.1 && m.2 != UnderlineStyle::None).collect::<Vec<_>>());
    let boxes = super::layout::marks_cell(cx, node, marks);
    let rows = super::for_each(move |cx| cx[boxes].to_vec()).row(move |row| {
        let item = row.item;
        div().role(Role::Presentation).style_with(move |cx, s| {
            let ((x, y, w, h), style, thick) = cx[item];
            let line = if thick { 2.0 } else { 1.0 };
            let color = crate::theme::colors().foreground;
            // A little short of each end, so marks side by side read apart.
            let s = at(s.w(px((w - 2.0).max(1.0))), x + 1.0, y + h - line);
            match style {
                UnderlineStyle::Dotted | UnderlineStyle::Dashed => s.h(px(0.0)).border_b(px(line)).border_dashed().border_color(crate::style::Sides::BOTTOM, color),
                _ => s.h(px(line)).bg(color),
            }
        }).place(crate::rx::At::overlay(|at| at)).into()
    });
    div().role(Role::Presentation).child(rows).place(crate::rx::At::overlay(|at| at))
}

pub(crate) fn touch_range_at(text: &str, at: usize) -> Range<usize> {
    let word = word_range_at(text, at);
    if !word.is_empty() { return word; }
    let end = next_boundary(text, at);
    let start = prev_boundary(text, end);
    if text.get(start..end).is_some_and(|part| part.chars().any(|c| !c.is_whitespace())) {
        start..end
    } else {
        at..at
    }
}

/// A finger's selection in a field: whether its touch handles show (the
/// last press was a finger's), whether its bar of actions shows, and a
/// handle's drag.
struct Touch<'b> {
    shown: Input<'b, bool>,
    menu: Input<'b, bool>,
    dragging: Input<'b, bool>,
    /// Where a finger rests that may become a long press; `None` once it
    /// moved.
    held: Cell<Option<(f32, f32)>>,
    /// A long press selected a word: the finger's moves extend it.
    long: Cell<bool>,
    /// The selection's end that stays while a handle is dragged, and where
    /// the finger took the handle, from its point.
    fixed: Cell<usize>,
    grab: Cell<(f32, f32)>,
}

/// What a touch handle or the touch bar asks of its field.
#[derive(Clone, Copy)]
pub(crate) enum TouchOp {
    /// A finger took the start's handle (or the end's) at a point.
    Grab(bool, (f32, f32)),
    /// It moved there.
    Drag(bool, (f32, f32)),
    /// It let go.
    Let,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// The size of a touch handle, logical pixels.
const HANDLE: f32 = 22.0;
/// The height of the touch bar of actions, logical pixels.
const BAR: f32 = 40.0;

/// The touch handles at a field's selection ends and its bar of actions
/// (Cut, Copy, Paste, Select all) above the selection, below it near the
/// window's top: drawn while a finger made the selection and the platform
/// draws none of its own (`env::SystemTextHandles`). A handle dragged
/// moves its end; pressing them leaves focus in the field.
#[allow(clippy::too_many_arguments)]
fn touch_selection<'b>(cx: &mut Ui<'b>, ed: &'b Editor<'b>, touch: &'b Touch<'b>, focused: Input<'b, bool>, text_ref: Input<'b, Option<crate::view::ElementRef>>, text_bounds: crate::rx::Derived<'b, Bounds>, field_bounds: crate::rx::Derived<'b, Bounds>, places: crate::rx::Derived<'b, Option<alloc::rc::Rc<super::CaretPlaces>>>) -> super::Element<'b> {
    let on = move |cx: &Ctx<'b>| cx[touch.shown] && cx[focused]
        && !(ed.editable(cx) && crate::env::get(cx, crate::env::SystemTextHandles));
    // The selection's ends in the window, the start's first: where the
    // caret goes at each, `(x, y, line height)`.
    let ends = cx.derive(move |cx| {
        let (a, c) = ed.latest(cx);
        let origin = cx[text_bounds];
        let at = |byte: usize| cx[places].as_ref()?.at(ed.painted(cx, byte)).map(|(x, y, h)| (origin.x + x, origin.y + y, h));
        Some((at(a.min(c))?, at(a.max(c))?))
    });
    let points = touch_points(cx, ends, field_bounds);
    let [start_at, end_at] = points.ends;
    let selected = move |cx: &Ctx<'b>| { let (a, c) = ed.range(cx); a != c };
    // What the handles and the bar do, in this scope (they are built in
    // scopes of their own, shown and gone).
    let act = cx.alloc(move |cx: &mut Ui<'b>, op: TouchOp| match op {
        TouchOp::Grab(start, at) => {
            let (a, c) = ed.range(cx);
            touch.fixed.set(if start { c.max(a) } else { a.min(c) });
            let (x, y) = cx[if start { start_at } else { end_at }];
            touch.grab.set((at.0 - x, at.1 - y));
            cx[touch.dragging] = true;
            if cx[touch.menu] { cx[touch.menu] = false; }
        }
        TouchOp::Drag(start, at) => {
            if !cx[touch.dragging] { return; }
            // The finger is below the handle's point: aim at the middle of
            // the line above it.
            let (gx, gy) = touch.grab.get();
            let line = cx[ends].map_or(20.0, |(a, b)| if start { a.2 } else { b.2 });
            let Some(byte) = byte_at(cx, text_ref, (at.0 - gx, at.1 - gy - line / 2.0)) else { return };
            let byte = ed.source(cx, byte);
            let fixed = touch.fixed.get();
            if byte != fixed && ed.latest(cx) != (fixed, byte) { ed.select(cx, (fixed, byte)); }
        }
        TouchOp::Let => if cx[touch.dragging] { cx[touch.dragging] = false; cx[touch.menu] = true; },
        TouchOp::Cut => {
            let taken = ed.cut(cx);
            if !taken.is_empty() { crate::platform::copy(&taken); }
            cx[touch.menu] = false;
        }
        TouchOp::Copy => {
            let text = ed.selected(cx);
            if !text.is_empty() { crate::platform::copy(&text); }
            cx[touch.menu] = false;
        }
        // The host reads the clipboard and pastes (`Input::Paste`).
        TouchOp::Paste => { crate::platform::request_paste(); cx[touch.menu] = false; }
        TouchOp::SelectAll => ed.select_all(cx),
    });
    // Whether a handle's end shows in the field (not scrolled away).
    let inside = move |cx: &Ctx<'b>, start: bool| {
        let (x, y) = cx[if start { start_at } else { end_at }];
        let field = cx[field_bounds];
        x >= field.x - 1.0 && x <= field.x + field.width + 1.0 && y > field.y && y <= field.y + field.height + 1.0
    };
    // Which actions the bar offers now.
    let offers = move |cx: &Ctx<'b>, op: TouchOp| match op {
        TouchOp::Cut => !ed.secure && ed.editable(cx) && selected(cx),
        TouchOp::Copy => !ed.secure && selected(cx),
        TouchOp::Paste => ed.editable(cx),
        _ => ed.range(cx) != (0, cx[ed.value].len()),
    };
    touch_overlays(cx, points,
        move |cx| on(cx) && selected(cx) && cx[ends].is_some(),
        move |cx| on(cx) && cx[touch.menu] && !cx[touch.dragging],
        inside, offers, act)
}

/// The positions shared by editable fields and read-only document selections.
#[derive(Clone, Copy)]
pub(crate) struct TouchPoints<'b> {
    pub ends: [Input<'b, (f32, f32)>; 2],
    bar: Input<'b, (f32, f32)>,
}

type Endpoints = Option<((f32, f32, f32), (f32, f32, f32))>;

pub(crate) fn touch_points<'b>(
    cx: &mut Ui<'b>, ends: crate::rx::Derived<'b, Endpoints>, field_bounds: crate::rx::Derived<'b, Bounds>,
) -> TouchPoints<'b> {
    // Each handle hangs from the bottom of its end's caret.
    let (start_at, end_at) = (cx.input((0.0f32, 0.0f32)), cx.input((0.0f32, 0.0f32)));
    cx.effect(move |cx| cx[ends], move |cx, ends| if let Some(((x0, y0, h0), (x1, y1, h1))) = ends {
        if cx[start_at] != (x0, y0 + h0) { cx[start_at] = (x0, y0 + h0); }
        if cx[end_at] != (x1, y1 + h1) { cx[end_at] = (x1, y1 + h1); }
    });
    // The bar: centered over the selection, below it when there is no room
    // above.
    let bar_at = cx.input((0.0f32, 0.0f32));
    cx.effect(move |cx| (cx[ends], cx[field_bounds]), move |cx, (ends, field)| if let Some(((x0, y0, h0), (x1, y1, h1))) = ends {
        let (top, bottom) = (y0.min(y1), (y0 + h0).max(y1 + h1));
        let x = if (y0 - y1).abs() < 0.5 { (x0 + x1) / 2.0 } else { field.x + field.width / 2.0 };
        let above = top - BAR - 8.0;
        let at = (x, if above >= 0.0 { above } else { bottom + HANDLE + 8.0 });
        if cx[bar_at] != at { cx[bar_at] = at; }
    });
    TouchPoints { ends: [start_at, end_at], bar: bar_at }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn touch_overlays<'b>(
    cx: &mut Ui<'b>, points: TouchPoints<'b>,
    show_handles: impl Fn(&Ctx<'b>) -> bool + 'b,
    show_bar: impl Fn(&Ctx<'b>) -> bool + 'b,
    inside: impl Fn(&Ctx<'b>, bool) -> bool + 'b,
    offers: impl Fn(&Ctx<'b>, TouchOp) -> bool + 'b,
    act: &'b dyn Fn(&mut Ui<'b>, TouchOp),
) -> super::Element<'b> {
    use crate::graph::Placement;
    use crate::strings::KitMessage;
    let [start_at, end_at] = points.ends;
    let bar_at = points.bar;
    let this = cx.this();
    let inside = cx.alloc(inside);
    let offers = cx.alloc(offers);
    div().role(Role::Presentation)
        .child(super::show(move |cx| show_handles(cx)).then(move |_| {
            let handle = |start: bool| {
                let point = if start { start_at } else { end_at };
                let el = div().role(Role::Image).aria_label(if start { KitMessage::SelectionStart } else { KitMessage::SelectionEnd })
                    .w(px(HANDLE)).h(px(HANDLE)).rounded_full().bg(crate::theme::colors().primary).keeps_focus_outside()
                    .place(crate::rx::At::at_point(point, if start { Placement::BottomEnd } else { Placement::BottomStart }));
                // A teardrop: the corner toward the text is square.
                let el = if start { el.rounded_tr_none() } else { el.rounded_tl_none() };
                el.style_with(move |cx, s| if inside(super::outer(cx), start) { s } else { s.invisible() })
                    .on(crate::rx::MouseDown(MouseButton::Left), move |cx, event| {
                        let at = event.position;
                        super::enter(cx, this, |cx| act(cx, TouchOp::Grab(start, at)));
                        event.stop_propagation();
                    })
                    .on(crate::rx::MouseMove, move |cx, event| if event.pressed {
                        let at = event.position;
                        super::enter(cx, this, |cx| act(cx, TouchOp::Drag(start, at)));
                    })
                    .on(crate::rx::MouseUp(MouseButton::Left), move |cx, _| { super::enter(cx, this, |cx| act(cx, TouchOp::Let)); })
            };
            super::portal(div().role(Role::Presentation).child(handle(true)).child(handle(false)))
        }))
        .child(super::show(move |cx| show_bar(cx)).then(move |_| {
            let action = |label: KitMessage, op: TouchOp| {
                div().role(Role::Button).aria_label(label.clone()).px_3().py_2().text_sm().text_no_wrap().cursor_pointer()
                    .style_with(move |cx, s| if offers(super::outer(cx), op) { s } else { s.hidden() })
                    .child(crate::rx::label(label))
                    .on(crate::rx::Click, move |cx, _| { super::enter(cx, this, |cx| act(cx, op)); })
            };
            super::portal(super::row().role(Role::Group).aria_label(KitMessage::TextActions).keeps_focus_outside()
                .look(&super::components::kit_look::<crate::looks::Surface>(&crate::looks::SurfaceKind::Menu))
                .items_center().h(px(BAR)).px_1()
                .place(crate::rx::At::at_point(bar_at, Placement::Bottom))
                .child(action(KitMessage::Cut, TouchOp::Cut))
                .child(action(KitMessage::Copy, TouchOp::Copy))
                .child(action(KitMessage::Paste, TouchOp::Paste))
                .child(action(KitMessage::SelectAll, TouchOp::SelectAll)))
        }))
}

/// A description and an error read one after the other (either may be
/// missing; neither: none).
pub(crate) fn joined(first: Option<&crate::rx::Text>, then: Option<&crate::rx::Text>) -> crate::rx::Text {
    match (first, then) {
        (Some(a), Some(b)) => a.followed_by(b),
        (Some(a), None) => a.clone(),
        (None, Some(b)) => b.clone(),
        (None, None) => crate::rx::Text::default(),
    }
}
