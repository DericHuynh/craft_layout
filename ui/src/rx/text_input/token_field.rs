//! A token field, after React Aria's `TokenField`: a text field whose
//! value is runs of text and tokens (mentions, tags, chips in a sentence).
//! A token edits as one unit: the arrows and a word's moves cross it whole
//! (backward in a right-to-left line), Backspace or Delete beside it
//! removes it whole, a selection grows over it whole, a press on it
//! selects it, and typing never goes into it. Text typed or pasted that the
//! tokenizer finds a token in becomes one, and tokens copied and pasted
//! stay tokens.
//!
//! It is a [`TextInput`] over the value's text, the tokens' ranges kept
//! beside it ([`TextInput`]'s atoms): its caret, selection, history,
//! clipboard and input methods are a text field's.

use super::TextInput;
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::rx::components::{Binding, IntoBinding};
use crate::rx::{Ctx, Text, Ui, View};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

/// A run of a token field's value.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Segment {
    /// Text, edited a character at a time.
    Text(String),
    /// A token: its text, edited whole.
    Token(String),
}

impl Segment {
    /// A text segment.
    pub fn text(text: impl Into<String>) -> Segment { Segment::Text(text.into()) }
    /// A token.
    pub fn token(text: impl Into<String>) -> Segment { Segment::Token(text.into()) }
    /// Its text.
    pub fn as_str(&self) -> &str { match self { Segment::Text(t) | Segment::Token(t) => t } }
}

/// Segments as one text and the tokens' byte ranges in it.
fn flatten(segments: &[Segment]) -> (String, Vec<(usize, usize)>) {
    let (mut text, mut tokens) = (String::new(), Vec::new());
    for s in segments {
        let at = text.len();
        text.push_str(s.as_str());
        if let Segment::Token(t) = s && !t.is_empty() { tokens.push((at, text.len())); }
    }
    (text, tokens)
}

/// The segments of `text` with tokens at `tokens`: text between them in
/// one run each, no empty runs.
fn segments(text: &str, tokens: &[(usize, usize)]) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut at = 0;
    for &(a, b) in tokens {
        if a > at { out.push(Segment::Text(text[at..a].to_string())); }
        out.push(Segment::Token(text[a..b].to_string()));
        at = b;
    }
    if at < text.len() { out.push(Segment::Text(text[at..].to_string())); }
    out
}

/// A text field of text and tokens.
///
/// ```ignore
/// let message = cx.input(vec![Segment::text("Ask "), Segment::token("@ada")]);
/// TokenField::new(message).label("Message")
///     .tokenize(|text| mentions(text))
/// ```
pub struct TokenField<'b> {
    value: Binding<'b, Vec<Segment>>,
    input: Box<dyn FnOnce(TextInput<'b>) -> TextInput<'b> + 'b>,
    tokenize: Option<Box<dyn Fn(&str) -> Vec<(usize, usize)> + 'b>>,
    options: super::Options<'b>,
}

impl<'b> TokenField<'b> {
    /// A token field over `value`.
    pub fn new(value: impl IntoBinding<'b, Vec<Segment>>) -> Self {
        TokenField { value: value.into_binding(), input: Box::new(|i| i), tokenize: None, options: super::Options::default() }
    }
    /// Shown while the field is empty.
    pub fn placeholder(mut self, text: impl Into<Text>) -> Self { self.options.placeholder = text.into(); self }
    /// Text typed or pasted becomes tokens where `f` finds them: `f` gets
    /// what was inserted (from the start of the word it began in) and
    /// gives the byte ranges in it to make tokens of.
    pub fn tokenize(mut self, f: impl Fn(&str) -> Vec<(usize, usize)> + 'b) -> Self { self.tokenize = Some(Box::new(f)); self }
    /// Open a list by the caret for the active trigger. Up and Down move
    /// through it, Enter accepts one atomic token, Escape dismisses it.
    /// Input-method composition and nonempty selections hide the list.
    pub fn mentions(mut self, source: crate::rx::components::Mentions<'b>) -> Self {
        self.options.mentions = Some(source);
        self
    }
    /// Several lines, this many tall: Enter starts a line.
    pub fn multiline(mut self, rows: u32) -> Self { self.options.rows = Some(rows.max(1)); self }
    /// Its text can be selected and copied, not edited, while `f` holds.
    pub fn read_only_with(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.options.read_only = Some(crate::rx::components::Prop::Rule(Box::new(f))); self }
    /// macOS's keys (`true`: Command to a line's ends, Option by word,
    /// Control's Emacs keys) or the others', whatever the platform.
    pub fn mac_keys(mut self, on: bool) -> Self { self.options.mac = Some(on); self }
    /// Anything else a text field takes, applied to its field.
    pub fn with_input(mut self, f: impl FnOnce(TextInput<'b>) -> TextInput<'b> + 'b) -> Self { self.input = Box::new(f); self }
}

impl<'b> From<TokenField<'b>> for View<'b> {
    fn from(f: TokenField<'b>) -> View<'b> {
        let TokenField { value, input, tokenize, options } = f;
        crate::rx::view(move |cx: &mut Ui<'b>| {
            let value = cx.place(value);
            let (start, marked) = flatten(&cx[value]);
            let text = cx.input(start);
            let tokens = cx.input(marked);
            // The field's edits make the value; the app's writes the field.
            cx.effect(move |cx| segments(&cx[text], &cx[tokens]), move |cx, now| if cx[value] != now { cx[value] = now; });
            cx.effect(move |cx| cx[value].clone(), move |cx, now| if segments(&cx[text], &cx[tokens]) != now {
                let (t, m) = flatten(&now);
                cx[tokens] = m;
                cx[text] = t;
            });
            // Tokens in the accent color, a little heavier.
            let shown = move |cx: &Ctx<'b>, shown: &str| -> Text {
                if shown.len() != cx[text].len() { return Text::data(String::from(shown)); }
                let accent = crate::theme::colors().primary;
                let spans = segments(shown, &cx[tokens]).into_iter().map(|s| match s {
                    Segment::Text(t) => crate::rx::span(Text::data(t)),
                    Segment::Token(t) => crate::rx::span(Text::data(t)).font_semibold().text_color(accent),
                });
                Text::spans(spans)
            };
            let mut field = TextInput { build: TextInput::new(text).build, options };
            field = field.atoms(tokens).highlight_with(shown);
            if let Some(f) = tokenize { field = field.tokenize(f); }
            input(field)
        })
    }
}


controls! {
    { ['b] TokenField<'b> => id: options.id; disabled: options.disabled; label: options.label; description: options.description }
}

/// Suggestions share the editor's actual selection, composition and text
/// layout. In particular accepting one is an edit, never an external reset
/// of the field's binding (which would discard its undo history).
pub(super) fn suggestions<'b>(
    cx: &mut Ui<'b>,
    options: &mut super::Options<'b>,
    source: crate::rx::components::Mentions<'b>,
    ed: &'b super::Editor<'b>,
    focused: crate::rx::Input<'b, bool>,
    caret: impl Fn(&Ctx<'b>) -> Option<crate::paint::Bounds> + 'b,
) -> View<'b> {
    use crate::events::Key;
    use crate::rx::components::{MentionQuery, Mentions};
    let Mentions { label, triggers, options: find } = source;
    let tokens = ed.atoms.expect("token field");
    let query = cx.derive(move |cx| {
        let (a, b) = ed.latest(cx);
        if !cx[focused] || !ed.editable(cx) || !cx[ed.preedit].is_empty() || a != b {
            return None;
        }
        MentionQuery::at(&cx[ed.value], b, &cx[tokens], &triggers)
    });
    let choices = cx.derive(move |cx| {
        let Some(q) = &cx[query] else { return Vec::new() };
        let mut items = find(cx, q);
        items.retain(|item| !item.token.is_empty() && !item.token.contains(['\r', '\n']));
        items
    });
    let point = cx.input((0., 0.));
    cx.effect(move |cx| if cx[query].is_some() { caret(cx) } else { None }, move |cx, bounds| {
        if let Some(b) = bounds { cx[point] = (b.x, b.y + b.height); }
    });
    let dismissed = cx.input(false);
    let active = cx.input(None::<usize>);
    cx.effect(move |cx| cx[query].clone(), move |cx, _| {
        cx[dismissed] = false;
        cx[active] = Some(0);
    });
    cx.effect(move |cx| cx[choices].len(), move |cx, n| {
        if n > 0 && cx[active].is_none_or(|i| i >= n) { cx[active] = Some(0); }
    });
    let showing = cx.derive(move |cx| !cx[dismissed] && !cx[choices].is_empty());
    let list = cx.node_ref();
    options.combobox = Some((showing, list));
    let choose = move |cx: &mut Ui<'b>, i: usize| {
        if !cx[showing] || !ed.editable(cx) || !cx[ed.preedit].is_empty() { return; }
        let Some(q) = &cx[query] else { return; };
        let Some(item) = cx[choices].get(i) else { return; };
        let range = q.range.clone();
        let token = item.token.clone();
        if let Some(accept) = ed.accept {
            let mut proposed = cx[ed.value].clone();
            proposed.replace_range(range.clone(), &token);
            if !accept(&proposed) { return; }
        }
        let end = range.start + token.len();
        ed.record(cx, super::Run::None);
        ed.write(cx, range.clone(), &token, (end, end));
        ed.shift_atoms(cx, range.start, range.end, token.len());
        let at = cx[tokens].partition_point(|&(a, _)| a < range.start);
        cx[tokens].insert(at, (range.start, end));
        ed.history.borrow_mut().run = super::Run::None;
    };
    let dismiss = move |cx: &mut Ui<'b>| cx[dismissed] = true;
    options.menu_keys = Some(Box::new(move |cx, event| {
        if !cx[showing] || event.modifiers.shift || event.modifiers.control ||
            event.modifiers.alt || event.modifiers.platform { return false; }
        let i = cx[active].unwrap_or(0);
        let n = cx[choices].len();
        match event.key {
            Key::Down => cx[active] = Some((i+1) % n),
            Key::Up => cx[active] = Some((i+n-1) % n),
            Key::Enter => choose(cx, i),
            Key::Escape => dismiss(cx),
            _ => return false,
        }
        true
    }));
    Mentions::popup(cx, label, list, point, choices, active, showing, choose, dismiss)
}
