//! A diff of two texts, on craft_diff (feature `diff`): unified or side by
//! side, line numbers, the changed words of each changed line, moved lines
//! marked, unchanged regions folded, windowed, and kept through edits.
//!
//! The diff lives in the view's own context ([`LiveDiff`]; with the
//! `syntax` feature and a Rust or JSON language, the structural diff,
//! [`LiveSyntax`](craft_diff::syntax::LiveSyntax)): each side's lines are a
//! keyed collection, and which lines changed or moved are `Members` sets.
//! A row is keyed by its line and reads its own line's text and its own
//! line's membership, so an edit of the "after" text (typed in the live
//! editor, or written to the binding) diffs again around the edit and runs
//! again only the rows whose line, answer or place changed: an edit of
//! one line in a long file runs a few rows, not the file.
//!
//! The layout (which lines show, which fold, how they pair) is craft_diff's
//! `rows` ([`layout_with`](craft_diff::layout_with), [`side_by_side`](craft_diff::side_by_side)); it is laid out again after an
//! edit and only the rows whose number, spans or fold changed are written.
//!
//! For assistive technology it is a table: a row per line, the line
//! numbers its row headers, and the changed code an insertion or a
//! deletion with its description ("added", "deleted", "moved"). `n` and
//! F7 go to the next change, `p` and Shift+F7 to the one before; the
//! status line says which.

use super::{Binding, Bound, IntoBinding, Labeled, div};
use crate::a11y::Role;
use crate::highlight::{Language, SyntaxColors, Token};
use crate::rx::{Ctx, Text, outer, span};
use crate::strings::KitMessage;
use crate::style::{StyleRefinement, Styled, px};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::collections::BTreeSet;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::ops::Range;
use craft_diff::{LineSet, LiveDiff, RowKind, Side};
use craft_planes::{Keyed, Members};

type B<'b> = crate::rx::Brand<'b>;

/// How a [`DiffView`] lays its rows out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DiffMode {
    /// One column: each deleted line, then the line it became.
    #[default]
    Unified,
    /// Two columns: the before text on the left, the after on the right,
    /// a changed line across from what it became.
    SideBySide,
}

/// A row's height, the windowed body's estimate.
const ROW: f32 = 22.0;
/// Unchanged lines shown around a change.
const CONTEXT: usize = 3;

/// A row: a before line (deleted), an after line (unchanged or added; a
/// side-by-side row is keyed by its right line when it has one), or a fold
/// of unchanged lines (by its first after line). `epoch` counts diffs made
/// from scratch, so a row never outlives the collections it reads; `wide`
/// is the side-by-side layout's, so a row is built again for the other
/// layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct RowKey { epoch: u32, wide: bool, line: LineKey }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum LineKey { Before(u64), After(u64), Fold(u64) }

/// One side of a row: its line's key, its number (from 1), the bytes of
/// its text that changed (`None`: all, or nothing on an unchanged line),
/// and whether the layout says it moved.
#[derive(Clone, Debug, PartialEq)]
struct Line { key: u64, number: u32, spans: Option<Vec<Range<usize>>>, moved: bool }

/// What the layout says of a row.
#[derive(Clone, Debug, PartialEq, Default)]
struct RowInfo {
    left: Option<Line>,
    right: Option<Line>,
    /// A fold: the place of its first after line, and how many it hides.
    fold: Option<(usize, usize)>,
}

/// The diff, by line or by syntax.
enum Diffing<'b> {
    Lines(LiveDiff<B<'b>>),
    #[cfg(feature = "syntax")]
    Syntax(craft_diff::syntax::LiveSyntax<B<'b>>),
}

impl<'b> Diffing<'b> {
    fn new(cx: &mut Ctx<'b>, before: &str, after: &str, language: Option<Language>) -> Self {
        #[cfg(feature = "syntax")]
        if let Some(lang) = language.and_then(|l| match l { Language::Rust => Some("x.rs"), Language::Json => Some("x.json"), _ => None }).and_then(craft_diff::syntax::language_for) {
            return Diffing::Syntax(craft_diff::syntax::LiveSyntax::new(cx, lang, before, after));
        }
        let _ = language;
        Diffing::Lines(LiveDiff::new(cx, before.as_bytes(), after.as_bytes()))
    }

    fn lines(&self) -> &LiveDiff<B<'b>> {
        match self {
            Diffing::Lines(d) => d,
            #[cfg(feature = "syntax")]
            Diffing::Syntax(s) => &s.lines,
        }
    }

    /// Replaces bytes `range` of the after text (`old`) by `with`.
    fn edit(&mut self, cx: &mut Ctx<'b>, old: &str, range: Range<usize>, with: &str) {
        match self {
            Diffing::Lines(d) => {
                // The whole lines the edit touches, as the structural
                // diff's edit takes them.
                let starts = line_starts(old.as_bytes());
                let n = starts.len();
                let line_of = |b: usize| starts.partition_point(|&x| x <= b).saturating_sub(1);
                let (l0, l1) = if n == 0 { (0, 0) } else { (line_of(range.start), (line_of(range.end) + 1).min(n)) };
                let lo = starts.get(l0).copied().unwrap_or(old.len());
                let hi = starts.get(l1).copied().unwrap_or(old.len());
                let mut region = String::from(&old[lo..range.start]);
                region.push_str(with);
                region.push_str(&old[range.end..hi]);
                let inserted = craft_diff::split_lines(region.as_bytes());
                d.splice(cx, Side::After, l0, l1 - l0, &inserted);
            }
            #[cfg(feature = "syntax")]
            Diffing::Syntax(s) => s.edit(cx, Side::After, range, with),
        }
    }
}

/// Where each line of `text` starts (as craft_diff cuts lines).
fn line_starts(text: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    if !text.is_empty() { out.push(0); }
    for (i, &b) in text.iter().enumerate() {
        if b == b'\n' && i + 1 < text.len() { out.push(i + 1); }
    }
    out
}

/// The handles a row reads.
#[derive(Clone, Copy)]
struct Handles<'b> {
    docs: [Keyed<u64, String, B<'b>>; 2],
    changed: [Members<u64, LineSet, B<'b>>; 2],
    moved: Members<u64, LineSet, B<'b>>,
}

/// The view's diff and what it last laid out.
struct Model<'b> {
    diff: Diffing<'b>,
    epoch: u32,
    texts: [String; 2],
    language: Option<Language>,
    /// After lines (keys) unfolded.
    expanded: BTreeSet<u64>,
    /// The rows written, and the first row of each change.
    shown: Vec<RowKey>,
    hunks: Vec<RowKey>,
}

impl<'b> Model<'b> {
    fn handles(&self) -> Handles<'b> {
        let d = self.diff.lines();
        Handles { docs: [d.before, d.after], changed: [d.changed_before, d.changed_after], moved: d.moved }
    }

    /// Brings the diff to `before` and `after`: from scratch for a new
    /// before text, else by the edit that makes the after text.
    fn update(&mut self, cx: &mut Ctx<'b>, before: &str, after: &str) {
        if before != self.texts[0] {
            self.diff = Diffing::new(cx, before, after, self.language);
            self.epoch += 1;
            self.expanded.clear();
        } else if after != self.texts[1] {
            let old = self.texts[1].as_str();
            let (range, with) = changed_range(old, after);
            self.diff.edit(cx, old, range, with);
        } else {
            return;
        }
        self.texts = [String::from(before), String::from(after)];
    }

    /// The rows in `mode`, with what each shows, and the first row of
    /// each change.
    fn layout(&self, mode: DiffMode) -> (Vec<(RowKey, RowInfo)>, Vec<RowKey>) {
        let d = self.diff.lines();
        let e = d.engine();
        let diff = e.line_diff();
        let mut keys: [Vec<u64>; 2] = Default::default();
        let mut bytes: [Vec<&[u8]>; 2] = Default::default();
        for (s, side) in [Side::Before, Side::After].into_iter().enumerate() {
            for (k, l) in e.order(side).iter() {
                keys[s].push(k);
                bytes[s].push(e.interner().bytes(l.id));
            }
        }
        let forced: Vec<usize> = self.expanded.iter().filter_map(|k| e.order(Side::After).place(*k)).collect();
        let lines = [&bytes[0][..], &bytes[1][..]];
        let regions = match &self.diff {
            Diffing::Lines(_) => craft_diff::layout(&diff, lines, CONTEXT, [&[], &forced], &craft_diff::Words),
            #[cfg(feature = "syntax")]
            Diffing::Syntax(s) => {
                let texts = [s.doc(Side::Before).text().as_bytes(), s.doc(Side::After).text().as_bytes()];
                let finer = s.structure().lines(texts, [s.starts(Side::Before), s.starts(Side::After)]);
                craft_diff::layout_with(&diff, lines, CONTEXT, [&[], &forced], &craft_diff::Words, Some(&finer))
            }
        };
        let epoch = self.epoch;
        let wide = mode == DiffMode::SideBySide;
        let key = |line| RowKey { epoch, wide, line };
        let mut rows: Vec<(RowKey, RowInfo)> = Vec::new();
        let mut hunks = Vec::new();
        let mut in_change = false;
        let fold = |rows: &mut Vec<(RowKey, RowInfo)>, from: usize, count: usize| {
            if count == 0 { return; }
            rows.push((key(LineKey::Fold(keys[1][from])), RowInfo { fold: Some((from, count)), ..RowInfo::default() }));
        };
        let line = |s: usize, at: u32, row: &craft_diff::Row| Line {
            key: keys[s][at as usize],
            number: at + 1,
            spans: if row.kind == RowKind::Same { None } else { row.spans.clone() },
            moved: row.moved,
        };
        let mut end = 0;
        for region in &regions {
            fold(&mut rows, region.before[1] - region.skipped, region.skipped);
            let mut push = |rows: &mut Vec<(RowKey, RowInfo)>, k: RowKey, info: RowInfo, changed: bool| {
                if changed && !in_change { hunks.push(k); }
                in_change = changed;
                rows.push((k, info));
            };
            match mode {
                DiffMode::Unified => for row in &region.rows {
                    let left = row.old.map(|o| line(0, o, row));
                    let right = row.new.map(|n| line(1, n, row));
                    let k = match row.kind { RowKind::Deleted => key(LineKey::Before(left.as_ref().unwrap().key)), _ => key(LineKey::After(right.as_ref().unwrap().key)) };
                    push(&mut rows, k, RowInfo { left, right, fold: None }, row.kind != RowKind::Same);
                },
                DiffMode::SideBySide => for pair in craft_diff::side_by_side(&region.rows) {
                    let l = pair.left.map(|i| &region.rows[i]);
                    let r = pair.right.map(|i| &region.rows[i]);
                    let left = l.map(|row| line(0, row.old.unwrap(), row));
                    let right = r.map(|row| line(1, row.new.unwrap(), row));
                    let k = match (&left, &right) { (_, Some(r)) => key(LineKey::After(r.key)), (Some(l), None) => key(LineKey::Before(l.key)), _ => continue };
                    let changed = l.is_some_and(|x| x.kind != RowKind::Same) || r.is_some_and(|x| x.kind != RowKind::Same);
                    push(&mut rows, k, RowInfo { left, right, fold: None }, changed);
                },
            }
            in_change = false;
            end = region.ranges()[1].end;
        }
        fold(&mut rows, end, keys[1].len() - end);
        (rows, hunks)
    }
}

/// The bytes of `old` that `new` replaces, and what replaces them: past
/// the common start and end, on character boundaries.
fn changed_range<'a>(old: &str, new: &'a str) -> (Range<usize>, &'a str) {
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let mut pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(pre) || !new.is_char_boundary(pre) { pre -= 1; }
    let most = a.len().min(b.len()) - pre;
    let mut suf = a.iter().rev().zip(b.iter().rev()).take(most).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(a.len() - suf) || !new.is_char_boundary(b.len() - suf) { suf -= 1; }
    (pre..a.len() - suf, &new[pre..b.len() - suf])
}

/// How a line's code is marked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark { Same, Added, Deleted }

/// A line's code: its sign, its words in `language`'s colors, and the
/// words that changed in bold, underlined.
fn code_text(line: &str, spans: Option<&[Range<usize>]>, mark: Mark, language: Language) -> Text {
    let colors = (language != Language::Plain).then(SyntaxColors::app);
    let tokens = if colors.is_some() { crate::highlight::tokens(language, line) } else { Vec::new() };
    let spans: &[Range<usize>] = if mark == Mark::Same { &[] } else { spans.unwrap_or(&[]) };
    let mut cuts: Vec<usize> = alloc::vec![0, line.len()];
    for r in tokens.iter().map(|t| &t.0).chain(spans.iter()) { cuts.push(r.start.min(line.len())); cuts.push(r.end.min(line.len())); }
    cuts.retain(|&c| line.is_char_boundary(c));
    cuts.sort_unstable();
    cuts.dedup();
    let sign = match mark { Mark::Same => "  ", Mark::Added => "+ ", Mark::Deleted => "- " };
    let mut out = alloc::vec![span(Text::data(sign))];
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let mut piece = span(Text::data(String::from(&line[a..b])));
        if let (Some(colors), Some((_, token))) = (&colors, tokens.iter().find(|(r, _)| r.start <= a && b <= r.end)) {
            piece = match token {
                Token::Keyword => piece.text_color(colors.keyword),
                Token::String => piece.text_color(colors.string),
                Token::Number => piece.text_color(colors.number),
                Token::Function => piece.text_color(colors.function),
                Token::Comment => piece.text_color(colors.comment).italic(),
                Token::Type => piece.font_semibold(),
            };
        }
        if spans.iter().any(|r| r.start <= a && b <= r.end) { piece = piece.font_bold().underline(); }
        out.push(piece);
    }
    Text::spans(out)
}

/// A diff of a before and an after text (see the module docs).
///
/// ```ignore
/// DiffView::new(before, after).language(Language::Rust).mode(mode).structural(true).live(true)
/// ```
pub struct DiffView<'b> {
    caps: crate::rx::Capabilities<'b>,
    before: Binding<'b, String>,
    after: Binding<'b, String>,
    mode: Binding<'b, DiffMode>,
    language: Language,
    structural: bool,
    live: bool,
    rows: u32,
    name: Option<Text>,
    runs: Option<Rc<Cell<usize>>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for DiffView<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> DiffView<'b> {
    /// The diff from `before` to `after`, unified, as plain text.
    pub fn new(before: impl IntoBinding<'b, String>, after: impl IntoBinding<'b, String>) -> Self {
        DiffView { caps: Default::default(), before: before.into_binding(), after: after.into_binding(), mode: Binding::own(DiffMode::Unified), language: Language::Plain, structural: false, live: false, rows: 16, name: None, runs: None, id: None, style: StyleRefinement::default() }
    }
    /// Unified or side by side, kept where the app says.
    pub fn mode(self, mode: impl IntoBinding<'b, DiffMode>) -> Self { super::Changes::with_value(self, mode) }
    /// Colors the code as `language`.
    pub fn language(mut self, language: Language) -> Self { self.language = language; self }
    /// Diffs Rust and JSON by their syntax (with the `syntax` feature):
    /// the words marked changed are the tokens that truly changed, and a
    /// line only reindented marks none.
    pub fn structural(mut self, on: bool) -> Self { self.structural = on; self }
    /// The after text in an editor above the diff, diffed again as it is
    /// typed.
    pub fn live(mut self, on: bool) -> Self { self.live = on; self }
    /// How many rows tall the diff is (16 unless set); more scroll.
    pub fn rows(mut self, rows: u32) -> Self { self.rows = rows.max(1); self }
    /// Counts the runs of the rows' code (for tests of what an edit runs).
    #[doc(hidden)]
    pub fn count_runs(mut self, runs: Rc<Cell<usize>>) -> Self { self.runs = Some(runs); self }
}

capabilities!(DiffView, caps => Focusable, Scrollable);

impl<'b> crate::rx::Component<'b> for DiffView<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let DiffView { mut caps, before, after, mode, language, structural, live, rows: height, name, runs, id, style } = self;
        let root = {
            let before: Bound<'b, String> = cx.place(before);
            let after: Bound<'b, String> = cx.place(after);
            let mode: Bound<'b, DiffMode> = cx.place(mode);
            let colors = crate::theme::colors();
            let runs = runs.unwrap_or_default();
            let texts = [cx[before].clone(), cx[after].clone()];
            let structure = structural.then_some(language);
            let diff = Diffing::new(cx, &texts[0], &texts[1], structure);
            let model = Rc::new(RefCell::new(Model { diff, epoch: 0, texts, language: structure, expanded: BTreeSet::new(), shown: Vec::new(), hunks: Vec::new() }));
            let keys = cx.input(Vec::<RowKey>::new());
            let info: Keyed<RowKey, RowInfo, B<'b>> = cx.keyed();
            let expand = cx.input(0u32);
            let count = cx.input(0usize);
            let current = cx.input(None::<usize>);
            // The diff follows the texts; the rows follow the diff.
            {
                let model = model.clone();
                cx.effect(move |cx| (cx[before].clone(), cx[after].clone(), cx[mode], cx[expand]), move |cx, (b, a, mode, _)| {
                    let mut m = model.borrow_mut();
                    m.update(cx, &b, &a);
                    let (rows, hunks) = m.layout(mode);
                    let now: BTreeSet<RowKey> = rows.iter().map(|r| r.0).collect();
                    for k in &m.shown { if !now.contains(k) { cx.remove(info, k); } }
                    for (k, i) in &rows { if cx.get(info, k) != Some(i) { cx.insert(info, *k, i.clone()); } }
                    let order: Vec<RowKey> = rows.into_iter().map(|r| r.0).collect();
                    if cx[keys] != order { cx[keys] = order.clone(); }
                    if cx[count] != hunks.len() { cx[count] = hunks.len(); }
                    if cx[current].is_some_and(|c| c >= hunks.len()) { cx[current] = None; }
                    m.shown = order;
                    m.hunks = hunks;
                });
            }
            let side_by_side = move |cx: &Ctx<'b>| cx[mode] == DiffMode::SideBySide;
            let model_rows = model.clone();
            let body = crate::rx::for_each(move |cx| cx[keys].clone()).key(|k: &RowKey| *k).virtualized(cx, ROW, move |row| {
                let key = row.cx[row.item];
                let h = model_rows.borrow().handles();
                let runs = runs.clone();
                if let LineKey::Fold(_) = key.line {
                    let hidden = move |cx: &Ctx<'b>| cx.get(info, &key).and_then(|i| i.fold).map_or(0, |f| f.1);
                    let model = model_rows.clone();
                    let button = super::Button::new(Text::default()).ghost().compact()
                        .label_with(move |cx| Text::from(KitMessage::ShowUnchanged(hidden(outer(cx)))))
                        .on_click(move |cx| {
                            let Some((from, n)) = outer(cx).get(info, &key).and_then(|i| i.fold) else { return };
                            {
                                let mut m = model.borrow_mut();
                                let hidden: Vec<u64> = m.diff.lines().engine().order(Side::After).iter_from(from).take(n).map(|(k, _)| k).collect();
                                m.expanded.extend(hidden);
                            }
                            cx[expand] += 1;
                        });
                    return crate::rx::row().role(Role::Row).w_full().h(px(ROW + 6.0)).items_center().bg(colors.muted)
                        .child(div().role(Role::Cell).flex_1().px_2().child(button)).into();
                }
                // One side's cells: its number, a row header, and its code.
                let cell = move |s: usize| {
                    let runs = runs.clone();
                    let line = move |cx: &Ctx<'b>| cx.get(info, &key).and_then(|i| if s == 0 { i.left.clone() } else { i.right.clone() });
                    // Whether this side's line changed (its own membership).
                    let changed = move |cx: &Ctx<'b>| cx.get(info, &key).and_then(|i| if s == 0 { i.left.as_ref().map(|l| l.key) } else { i.right.as_ref().map(|l| l.key) }).is_some_and(|k| h.changed[s].is(cx, &k));
                    let moved = move |cx: &Ctx<'b>| cx.get(info, &key).and_then(|i| if s == 0 { i.left.as_ref().map(|l| (l.key, l.moved)) } else { i.right.as_ref().map(|l| (l.key, l.moved)) }).is_some_and(|(k, m)| m || h.moved.is(cx, &k));
                    let number = div().role(Role::RowHeader).w_12().flex_none().px_2().text_right().text_color(colors.muted_foreground.mix(colors.foreground, 0.3))
                        .child(crate::rx::text(move |cx| line(outer(cx)).map_or_else(Text::default, |l| Text::data(alloc::format!("{}", l.number)))));
                    let code: Rc<dyn Fn(&Ctx<'b>) -> Text + 'b> = Rc::new(move |cx: &Ctx<'b>| {
                        runs.set(runs.get() + 1);
                        let Some(l) = line(cx) else { return Text::default() };
                        let mark = if !changed(cx) { Mark::Same } else if s == 0 { Mark::Deleted } else { Mark::Added };
                        let words = cx.get(h.docs[s], &l.key).map_or("", |t| t.as_str());
                        code_text(words, l.spans.as_deref(), mark, language)
                    });
                    let plain = code.clone();
                    let shown = crate::rx::show(move |cx| changed(outer(cx)).then(|| moved(outer(cx)))).then(move |row| {
                        let code = code.clone();
                        let moved = row.cx[row.item];
                        let what = match (s, moved) { (_, true) => KitMessage::MovedLine, (0, _) => KitMessage::DeletedLine, _ => KitMessage::AddedLine };
                        div().role(if s == 0 { Role::Deletion } else { Role::Insertion }).aria_description(what).text_no_wrap()
                            .child(crate::rx::text(move |cx| code(outer(cx)))).into()
                    }).otherwise(move |_| {
                        let plain = plain.clone();
                        div().text_no_wrap().child(crate::rx::text(move |cx| plain(outer(cx)))).into()
                    });
                    let present = move |cx: &Ctx<'b>| line(cx).is_some();
                    let code = div().role(Role::Cell).flex_1().min_w_0().overflow_hidden().px_1()
                        .style_with(move |cx, s| if moved(outer(cx)) { s.italic() } else { s })
                        .child(shown);
                    (number, code, move |cx: &Ctx<'b>| (present(cx), changed(cx), moved(cx)))
                };
                let tint = move |(present, changed, moved): (bool, bool, bool), s: usize| -> Option<crate::style::Color> {
                    // A faint tint of the color over the background, so every
                    // text keeps its contrast in light and dark themes.
                    if !present || !changed { None } else if moved { Some(colors.magenta.opacity(0.12)) } else if s == 0 { Some(colors.red.opacity(0.12)) } else { Some(colors.green.opacity(0.12)) }
                };
                let (n0, c0, st0) = cell(0);
                let (n1, c1, st1) = cell(1);
                let line_row = crate::rx::row().role(Role::Row).w_full().h(px(ROW)).items_center().text_xs().font_mono();
                if key.wide {
                    let left = crate::rx::row().flex_1().min_w_0().h_full().items_center().child(n0).child(c0)
                        .style_with(move |cx, s| match tint(st0(outer(cx)), 0) { Some(c) => s.bg(c), None => s });
                    let right = crate::rx::row().flex_1().min_w_0().h_full().items_center().border_l_1().border_color(crate::style::Sides::ALL, colors.border).child(n1).child(c1)
                        .style_with(move |cx, s| match tint(st1(outer(cx)), 1) { Some(c) => s.bg(c), None => s });
                    line_row.child(left).child(right).into()
                } else {
                    // The code shown is the after line's, else the before's.
                    if matches!(key.line, LineKey::After(_)) {
                        line_row.style_with(move |cx, st| match tint(st1(outer(cx)), 1) { Some(c) => st.bg(c), None => st }).child(n0).child(n1).child(c1).into()
                    } else {
                        line_row.style_with(move |cx, st| match tint(st0(outer(cx)), 0) { Some(c) => st.bg(c), None => st }).child(n0).child(n1).child(c0).into()
                    }
                }
            });
            let body = caps.viewport(body);
            let list = body.handle();
            let model_keys = model.clone();
            let header = {
                fn heading<'c>(text: KitMessage) -> crate::rx::Element<'c> {
                    div().role(Role::ColumnHeader).px_2().text_xs().font_medium().text_color(crate::theme::colors().muted_foreground).child(Text::from(text).element())
                }
                crate::rx::row().role(Role::Row).w_full().items_center().py_1().border_b_1().border_color(crate::style::Sides::ALL, colors.border)
                    .child(crate::rx::show(move |cx| side_by_side(outer(cx))).then(move |_| {
                        crate::rx::row().w_full()
                            .child(heading(KitMessage::OldLine).w_12().flex_none()).child(heading(KitMessage::BeforeText).flex_1())
                            .child(heading(KitMessage::NewLine).w_12().flex_none()).child(heading(KitMessage::AfterText).flex_1()).into()
                    }).otherwise(move |_| {
                        crate::rx::row().w_full()
                            .child(heading(KitMessage::OldLine).w_12().flex_none()).child(heading(KitMessage::NewLine).w_12().flex_none())
                            .child(heading(KitMessage::DiffCode).flex_1()).into()
                    }))
            };
            let mut table = crate::rx::column().role(Role::Table).focusable().w_full().overflow_hidden()
                .border_1().rounded_md().border_color(crate::style::Sides::ALL, colors.border)
                .aria_label(name.unwrap_or_else(|| Text::from(KitMessage::Changes)))
                .on(crate::rx::KeyDown, move |cx, event| {
                    use crate::events::Key;
                    let forward = match event.key {
                        Key::Char('n') | Key::Char('N') => true,
                        Key::Char('p') | Key::Char('P') => false,
                        Key::F(7) => !event.modifiers.shift,
                        _ => return,
                    };
                    let hunks = model_keys.borrow().hunks.clone();
                    event.stop_propagation();
                    if hunks.is_empty() { return; }
                    let last = hunks.len() - 1;
                    let to = match (cx[current], forward) {
                        (None, true) => 0,
                        (None, false) => last,
                        (Some(at), true) => (at + 1).min(last),
                        (Some(at), false) => at.saturating_sub(1),
                    };
                    cx[current] = Some(to);
                    list.scroll_to(cx, &hunks[to], crate::rx::Align::Start);
                })
                .child(header)
                .child(div().w_full().h(px(height as f32 * ROW)).child(body.size_full()));
            table = caps.apply(table);
            table.id = id;
            let status = crate::rx::row().role(Role::Status).gap_3().px_3().py_1().text_xs().text_color(colors.muted_foreground)
                .child(crate::rx::text(move |cx| match (cx[current], cx[count]) {
                    (_, 0) => Text::from(KitMessage::NoChanges),
                    (Some(at), n) => Text::from(KitMessage::ChangeOf(at + 1, n)),
                    (None, n) => Text::from(KitMessage::ChangeCount(n)),
                }));
            let mut root = crate::rx::column().w_full().gap_2();
            if live {
                root = root.child(super::CodeEditor::new(after).language(language).rows(8).label(KitMessage::AfterText));
            }
            root.child(table).child(status)
        };
        super::restyle(root.into(), style)
    }
}


controls! {
    { DiffView => value(DiffMode): mode; id: id; label: name }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_changed_range_is_past_the_common_ends() {
        assert_eq!(changed_range("abc", "abXc"), (2..2, "X"));
        assert_eq!(changed_range("aaa", "aa"), (2..3, ""));
        assert_eq!(changed_range("é", "è"), (0..2, "è"), "on character boundaries");
        assert_eq!(changed_range("same", "same"), (4..4, ""));
    }

    #[test]
    fn code_keeps_every_byte_after_its_sign() {
        let t = code_text("let x = 1; // one", Some(&[4..5]), Mark::Added, Language::Rust);
        assert_eq!(t.words(), "+ let x = 1; // one");
        assert_eq!(code_text("", None, Mark::Same, Language::Plain).words(), "  ");
    }
}
