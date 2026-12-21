//! Rich document operations over the same UTF-8 offsets as TextInput.
//! Import formatted clipboard text through the existing Markdown parser.
use super::TextInput;
use crate::{
    markdown::{self, Block, Inline},
    prelude::*,
    rx,
    url::Url,
};
use alloc::{format, rc::Rc, string::String, vec::Vec};
use core::{cell::RefCell, ops::Range};

#[derive(Clone, Debug, PartialEq, Eq)]
/// A single formatting attribute. A range can carry several marks.
pub enum RichMark {
    /// Bold weight.
    Bold,
    /// Italic style.
    Italic,
    /// An underline.
    Underline,
    /// A line through the text.
    Strike,
    /// Inline monospace text.
    Code,
    /// A checked destination. Expose it with a Link in the surrounding UI.
    Link(Url<'static>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// A mark and its half-open byte range in a document.
pub struct MarkRange {
    /// UTF-8 boundaries in the current text.
    pub bytes: Range<usize>,
    /// Formatting applied over these bytes.
    pub mark: RichMark,
}

/// Independent formatting ranges can overlap. Links are checked URLs.
/// All edits take UTF-8 byte ranges and reject invalid boundaries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RichDocument {
    text: String,
    marks: Vec<MarkRange>,
}

impl RichDocument {
    /// Start with unformatted text.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            marks: Vec::new(),
        }
    }
    /// Get the plain text, including any visible list markers.
    pub fn text(&self) -> &str {
        &self.text
    }
    /// Formatting ranges for serialization, inspection or rendering.
    pub fn marks(&self) -> &[MarkRange] {
        &self.marks
    }

    /// Import Markdown as editable text and marks. Images become alternate text,
    /// lists become prefixed lines and unsafe link destinations are discarded.
    pub fn markdown(text: &str) -> Self {
        let mut doc = Self::default();
        doc.blocks(&markdown::parse_with(
            text,
            markdown::Options {
                soft_break_as_hard_break: true,
                ..Default::default()
            },
        ));
        doc
    }

    fn blocks(&mut self, blocks: &[Block]) {
        for (i, b) in blocks.iter().enumerate() {
            if i > 0 {
                self.text.push('\n');
            }
            match b {
                Block::Heading { inlines, .. } => self.inlines(inlines, Some(RichMark::Bold)),
                Block::Paragraph(lines) => self.inlines(lines, None),
                Block::Quote { blocks, .. } | Block::Footnote { blocks, .. } => self.blocks(blocks),
                Block::Code { text, .. } => self.inlines(&[Inline::Code(text.clone())], None),
                Block::Rule => self.text.push_str("—"),
                Block::List { start, items } => {
                    for (j, item) in items.iter().enumerate() {
                        if j > 0 {
                            self.text.push('\n');
                        }
                        if let Some(first) = start {
                            self.text.push_str(&format!("{}. ", *first as usize + j));
                        } else {
                            self.text.push_str("• ");
                        }
                        self.blocks(&item.blocks);
                    }
                }
                Block::Table { head, rows, .. } => {
                    for (j, row) in core::iter::once(head).chain(rows).enumerate() {
                        if j > 0 {
                            self.text.push('\n');
                        }
                        for (k, cell) in row.iter().enumerate() {
                            if k > 0 {
                                self.text.push('\t');
                            }
                            self.inlines(cell, (j == 0).then_some(RichMark::Bold));
                        }
                    }
                }
            }
        }
    }

    fn inlines(&mut self, lines: &[Inline], mark: Option<RichMark>) {
        let start = self.text.len();
        for line in lines {
            match line {
                Inline::Break => self.text.push('\n'),
                Inline::Text(s) | Inline::Image { alt: s, .. } | Inline::FootnoteRef(s) => {
                    self.text.push_str(s)
                }
                Inline::Code(s) => {
                    let at = self.text.len();
                    self.text.push_str(s);
                    self.add(at, Some(RichMark::Code));
                }
                Inline::Emphasis(rest) => self.inlines(rest, Some(RichMark::Italic)),
                Inline::Strike(rest) => self.inlines(rest, Some(RichMark::Strike)),
                Inline::Strong(rest) => self.inlines(rest, Some(RichMark::Bold)),
                Inline::Link { url, children } => {
                    self.inlines(children, Url::parse(url.clone()).ok().map(RichMark::Link))
                }
            }
        }
        self.add(start, mark);
    }
    fn add(&mut self, start: usize, mark: Option<RichMark>) {
        if start < self.text.len()
            && let Some(mark) = mark
        {
            self.marks.push(MarkRange {
                bytes: start..self.text.len(),
                mark,
            });
        }
    }

    fn normalize(&mut self) {
        self.marks.sort_by_key(|r| r.bytes.start);
        let mut runs: Vec<MarkRange> = Vec::new();
        for run in self.marks.drain(..) {
            if let Some(prior) = runs
                .iter_mut()
                .rev()
                .find(|r| r.mark == run.mark && r.bytes.end >= run.bytes.start)
            {
                prior.bytes.end = prior.bytes.end.max(run.bytes.end);
            } else {
                runs.push(run);
            }
        }
        self.marks = runs;
    }

    /// Whether a single run carries this mark throughout the range.
    pub fn contains(&self, range: Range<usize>, mark: &RichMark) -> bool {
        self.marks
            .iter()
            .any(|r| &r.mark == mark && r.bytes.start <= range.start && r.bytes.end >= range.end)
    }

    /// Split a mark at the selection edges. Never remove unrelated marks.
    pub fn toggle(&mut self, range: Range<usize>, mark: RichMark) -> bool {
        if range.is_empty() || self.text.get(range.clone()).is_none() {
            return false;
        }
        let remove = self.contains(range.clone(), &mark);
        let mut out = Vec::new();
        for run in self.marks.drain(..) {
            let same = run.mark == mark
                || matches!((&run.mark, &mark), (RichMark::Link(_), RichMark::Link(_)));
            if !same || run.bytes.end <= range.start || run.bytes.start >= range.end {
                out.push(run);
                continue;
            }
            if run.bytes.start < range.start {
                out.push(MarkRange {
                    bytes: run.bytes.start..range.start,
                    mark: run.mark.clone(),
                });
            }
            if run.bytes.end > range.end {
                out.push(MarkRange {
                    bytes: range.end..run.bytes.end,
                    mark: run.mark,
                });
            }
        }
        if !remove {
            out.push(MarkRange { bytes: range, mark });
        }
        self.marks = out;
        self.normalize();
        true
    }

    /// Replace a selection. Plain typing inside a run inherits its marks.
    pub fn replace(&mut self, range: Range<usize>, insert: &Self) -> bool {
        if self.text.get(range.clone()).is_none() {
            return false;
        }
        let next = range.start + insert.text.len();
        let mut runs = Vec::new();
        for r in self.marks.drain(..) {
            let (a, b) = (r.bytes.start, r.bytes.end);
            if a < range.start {
                runs.push(MarkRange {
                    bytes: a..b.min(range.start),
                    mark: r.mark.clone(),
                });
            }
            if a <= range.start
                && b >= range.end
                && (!range.is_empty() || a < range.start)
                && !insert.text.is_empty()
                && insert.marks.is_empty()
            {
                runs.push(MarkRange {
                    bytes: range.start..next,
                    mark: r.mark.clone(),
                });
            }
            if b > range.end {
                runs.push(MarkRange {
                    bytes: next + a.saturating_sub(range.end)..next + (b - range.end),
                    mark: r.mark,
                });
            }
        }
        for r in &insert.marks {
            runs.push(MarkRange {
                bytes: range.start + r.bytes.start..range.start + r.bytes.end,
                mark: r.mark.clone(),
            });
        }
        self.text.replace_range(range, &insert.text);
        self.marks = runs;
        self.normalize();
        true
    }

    /// Render the visible text as a sequence of styled spans.
    pub fn styled(&self) -> Text {
        let mut edges = alloc::vec![0, self.text.len()];
        for r in &self.marks {
            edges.extend([r.bytes.start, r.bytes.end]);
        }
        edges.sort_unstable();
        edges.dedup();
        Text::spans(edges.windows(2).map(|p| {
            let mut span = rx::span(Text::data(&self.text[p[0]..p[1]]));
            for r in &self.marks {
                if r.bytes.contains(&p[0]) {
                    span = match r.mark {
                        RichMark::Bold => span.font_bold(),
                        RichMark::Italic => span.italic(),
                        RichMark::Underline => span.underline(),
                        RichMark::Strike => span.line_through(),
                        RichMark::Code => span.font_mono(),
                        RichMark::Link(_) => span.underline().text_color(colors().primary),
                    };
                }
            }
            span
        }))
    }
}

#[derive(Clone)]
struct Snapshot {
    doc: Rc<RichDocument>,
    anchor: usize,
    caret: usize,
}
#[derive(Default)]
struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

/// A single document, selection and undo stack for typing, marks and paste.
/// Commands can be bound to translated toolbar buttons or invoked directly.
#[derive(Clone, Copy)]
pub struct RichEditor<'b> {
    doc: Input<'b, Rc<RichDocument>>,
    source: Option<Bound<'b, RichDocument>>,
    text: Input<'b, String>,
    anchor: Input<'b, usize>,
    caret: Input<'b, usize>,
    history: &'b RefCell<History>,
}

impl<'b> RichEditor<'b> {
    /// Start a local document or bind one owned by the caller. External
    /// replacements start a fresh undo history with the caret at the end.
    /// Pass `document.observed(handler)` to observe edits including marks.
    pub fn new(cx: &mut Ui<'b>, value: impl IntoBinding<'b, RichDocument>) -> Self {
        let (initial, source) = match value.into_binding() {
            Binding::Own(initial) => (initial, None),
            binding => {
                let source = cx.place(binding);
                (cx[source].clone(), Some(source))
            }
        };
        let end = initial.text.len();
        let editor = Self {
            history: cx.alloc(RefCell::new(History::default())),
            text: cx.input(initial.text.clone()),
            doc: cx.input(Rc::new(initial)),
            source,
            anchor: cx.input(end),
            caret: cx.input(end),
        };
        if let Some(source) = source {
            // The local Rc holds a cheap snapshot for undo. Publish local
            // edits synchronously so this rule only imports external writes.
            cx.effect(
                move |cx| (cx[source] != *cx[editor.doc]).then(|| cx[source].clone()),
                move |cx, replacement| {
                    let Some(next) = replacement else { return };
                    let end = next.text.len();
                    *editor.history.borrow_mut() = History::default();
                    cx[editor.text] = next.text.clone();
                    cx[editor.doc] = Rc::new(next);
                    cx[editor.anchor] = end;
                    cx[editor.caret] = end;
                },
            );
        }
        editor
    }

    fn publish(self, cx: &mut Ctx<'b>, doc: Rc<RichDocument>) {
        if let Some(source) = self.source {
            cx[source] = (*doc).clone();
        }
        cx[self.doc] = doc;
    }

    /// Read the current document reactively.
    pub fn document<'a>(self, cx: &'a Ctx<'b>) -> &'a RichDocument
    where
        'b: 'a,
    {
        &cx[self.doc]
    }
    /// The current selection in ascending byte order, empty at a collapsed caret.
    pub fn selection(self, cx: &Ctx<'b>) -> Range<usize> {
        let (a, b) = (cx[self.anchor], cx[self.caret]);
        a.min(b)..a.max(b)
    }
    /// Select a valid UTF-8 byte range. An invalid range leaves the selection intact.
    pub fn select(self, cx: &mut Ctx<'b>, range: Range<usize>) -> bool {
        if cx[self.doc].text.get(range.clone()).is_none() {
            return false;
        }
        cx[self.anchor] = range.start;
        cx[self.caret] = range.end;
        true
    }
    fn snapshot(self, cx: &Ctx<'b>) -> Snapshot {
        Snapshot {
            doc: cx[self.doc].clone(),
            anchor: cx[self.anchor],
            caret: cx[self.caret],
        }
    }
    fn update(self, cx: &mut Ctx<'b>, doc: RichDocument) {
        let mut h = self.history.borrow_mut();
        if h.undo.len() == 100 {
            h.undo.remove(0);
        }
        h.undo.push(self.snapshot(cx));
        h.redo.clear();
        self.publish(cx, Rc::new(doc));
    }
    /// Apply or remove a mark on the selection as one undo step.
    pub fn toggle(self, cx: &mut Ctx<'b>, mark: RichMark) -> bool {
        let mut d = (*cx[self.doc]).clone();
        if !d.toggle(self.selection(cx), mark) {
            return false;
        }
        self.update(cx, d);
        true
    }
    pub(crate) fn typed(self, cx: &mut Ctx<'b>, range: Range<usize>, text: &str) {
        let mut d = (*cx[self.doc]).clone();
        if d.replace(range, &RichDocument::plain(text)) {
            self.update(cx, d);
        }
    }
    /// Replace the selection with a formatted fragment and collapse the caret at its end.
    pub fn paste(self, cx: &mut Ctx<'b>, fragment: &RichDocument) {
        let mut d = (*cx[self.doc]).clone();
        let range = self.selection(cx);
        let end = range.start + fragment.text.len();
        if d.replace(range, fragment) {
            cx[self.text] = d.text.clone();
            self.update(cx, d);
            self.select(cx, end..end);
        }
    }
    /// Toggle bullet prefixes across selected paragraphs as one undo step.
    pub fn bullets(self, cx: &mut Ctx<'b>) {
        let range = self.selection(cx);
        let mut d = (*cx[self.doc]).clone();
        let start = d.text[..range.start].rfind('\n').map_or(0, |i| i + 1);
        let mut starts = alloc::vec![start];
        starts.extend(
            d.text[start..range.end]
                .match_indices('\n')
                .map(|(i, _)| start + i + 1)
                .filter(|i| *i < range.end),
        );
        let remove = starts.iter().all(|&i| d.text[i..].starts_with("• "));
        let mut last = range.end;
        for i in starts.into_iter().rev() {
            if remove {
                d.replace(i..i + "• ".len(), &RichDocument::default());
                last = last.saturating_sub("• ".len()).max(i);
            } else {
                d.replace(i..i, &RichDocument::plain("• "));
                last += "• ".len();
            }
        }
        cx[self.text] = d.text.clone();
        self.update(cx, d);
        self.select(cx, start..last);
    }
    fn restore(self, cx: &mut Ctx<'b>, redo: bool) -> bool {
        let mut h = self.history.borrow_mut();
        let Some(step) = (if redo { h.redo.pop() } else { h.undo.pop() }) else {
            return false;
        };
        if redo {
            h.undo.push(self.snapshot(cx));
        } else {
            h.redo.push(self.snapshot(cx));
        }
        cx[self.text] = step.doc.text.clone();
        self.publish(cx, step.doc);
        cx[self.anchor] = step.anchor;
        cx[self.caret] = step.caret;
        true
    }
    /// Restore the document and selection before the last edit, if any.
    pub fn undo(self, cx: &mut Ctx<'b>) -> bool {
        self.restore(cx, false)
    }
    /// Repeat the last undone edit, if any.
    pub fn redo(self, cx: &mut Ctx<'b>) -> bool {
        self.restore(cx, true)
    }

    /// Create the underlying multiline field. Formatting shortcuts use the platform
    /// command modifier with B, I or U. Pasted Markdown retains inline marks.
    pub fn field(self, label: impl Into<Text>, rows: u32) -> TextInput<'b> {
        TextInput::new(self.text)
            .label(label)
            .multiline(rows)
            .anchor(self.anchor)
            .caret(self.caret)
            .preserve_bound_caret(true)
            .rich_editor(self)
            .highlight_with(move |cx, text| {
                if text == cx[self.doc].text {
                    cx[self.doc].styled()
                } else {
                    Text::data(text)
                }
            })
    }
}

impl<'b> RichEditor<'b> {
    /// Interpret a Markdown clipboard fragment when it contains explicit
    /// formatting. Preserve whitespace and punctuation for plain text.
    pub(crate) fn paste_text(self, cx: &mut Ctx<'b>, text: &str) {
        if text.is_empty() {
            return;
        }
        let fragment = RichDocument::markdown(text);
        let list = text
            .lines()
            .any(|s| s.starts_with("- ") || s.starts_with("* "));
        if !fragment.marks.is_empty() || list {
            self.paste(cx, &fragment);
        } else {
            self.paste(cx, &RichDocument::plain(text));
        }
    }
    pub(crate) fn command(self, cx: &mut Ctx<'b>, key: char, shift: bool) -> bool {
        match key.to_ascii_lowercase() {
            'z' => {
                self.restore(cx, shift);
            }
            'y' => {
                self.redo(cx);
            }
            'b' => {
                self.toggle(cx, RichMark::Bold);
            }
            'i' => {
                self.toggle(cx, RichMark::Italic);
            }
            'u' => {
                self.toggle(cx, RichMark::Underline);
            }
            _ => return false,
        }
        true
    }
}
