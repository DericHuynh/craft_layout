//! Markdown shown as text: headings, paragraphs, lists, quotes, code,
//! tables and links, after the kit's `Markdown`.

use super::{Binding, Bound, Ctx, IntoBinding, Ui, div};
use crate::a11y::Role;
use crate::markdown::{Alert, Align, Block, Inline, Item, Point, Selection};
use crate::rx::{span, Span, Text};
use crate::style::{StyleRefinement, Styled};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;
use crate::events::MouseButton;
use crate::rx::text_input::{TouchOp, touch_overlays, touch_points, touch_range_at};

/// A Markdown document, shown as it is parsed ([`crate::markdown`]):
/// CommonMark with GitHub's tables, task lists, strikethrough, footnotes
/// and alerts.
///
/// Headings are headings to assistive technology, and links open their
/// address when clicked (or run [`Markdown::on_link`]). An image shows
/// as a picture when [`Markdown::images`] has it, else as its words. Bound to a cell, it
/// follows it: a document streaming in rebuilds only the blocks that
/// changed, the marked text it ends in shows marked already
/// ([`Markdown::close_partial`]), and a code fence still open shows as
/// plain code until it closes, then in its language's colors
/// ([`CodeHighlighting`](crate::highlight::CodeHighlighting) picks them,
/// or turns them off).
///
/// Its text is selectable: a drag from its words selects across its
/// blocks, a double click or touch hold selects a word, and a triple click
/// selects a block's text ([`Markdown::selection`]). On touch, the handles
/// adjust the range and the toolbar copies it. Text arriving at its end keeps the
/// selection; a source that changes otherwise clears it.
pub struct Markdown<'b> {
    caps: crate::rx::Capabilities<'b>,
    source: Binding<'b, String>,
    on_link: Option<Box<dyn Fn(&mut Ui<'b>, &str) + 'b>>,
    images: Option<Box<dyn Fn(&str) -> Option<crate::image::ImageId> + 'b>>,
    options: crate::markdown::Options,
    selection: Binding<'b, Selection>,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl Styled for Markdown<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> Markdown<'b> {
    /// The document `source` holds (a cell, or its own text:
    /// `Markdown::new(Binding::Own(text))`).
    pub fn new(source: impl IntoBinding<'b, String>) -> Self {
        let options = crate::markdown::Options { close_partial: true, ..Default::default() };
        Markdown { caps: Default::default(), source: source.into_binding(), on_link: None, images: None, options, selection: Binding::Own(Selection::new()), name: None, id: None, style: StyleRefinement::default() }
    }
    /// Runs `f` with a clicked link's address, in place of opening it.
    pub fn on_link(mut self, f: impl Fn(&mut Ui<'b>, &str) + 'b) -> Self { self.on_link = Some(Box::new(f)); self }
    /// The picture (`crate::image`) for an image's address, if the app has
    /// it: shown at its own size, no wider than the document, and named by
    /// its words. An image it has not is shown as its words.
    pub fn images(mut self, f: impl Fn(&str) -> Option<crate::image::ImageId> + 'b) -> Self { self.images = Some(Box::new(f)); self }
    /// Whether a line break inside a paragraph breaks the line there (as
    /// chat apps show what was typed); off by default, it is a space, as
    /// CommonMark has it.
    pub fn soft_break_as_hard_break(mut self, on: bool) -> Self { self.options.soft_break_as_hard_break = on; self }
    /// Whether the marked text a document ends in shows as it will once
    /// the rest arrives: `A **bold` bold already, `[the docs](htt` its
    /// words (not yet a link). On by default, for documents streaming in;
    /// off, the document shows as CommonMark reads it now
    /// ([`Options::close_partial`](crate::markdown::Options::close_partial)).
    pub fn close_partial(mut self, on: bool) -> Self { self.options.close_partial = on; self }
    /// Where the selection of its text is kept: the app reads it (its
    /// [`text`](Selection::text) is what a copy takes), clears it, or
    /// sets it.
    pub fn selection(self, selection: impl IntoBinding<'b, Selection>) -> Self { super::Changes::with_value(self, selection) }
}

/// The marks on a run of a paragraph's text.
#[derive(Clone, Copy, Default)]
struct Marks { strong: bool, emphasis: bool, strike: bool, code: bool, note: bool }

/// `inlines` as runs of text, each with its marks and the link it is in.
fn runs(inlines: &[Inline], marks: Marks, link: Option<&Rc<str>>, out: &mut Vec<(String, Marks, Option<Rc<str>>)>) {
    for inline in inlines {
        match inline {
            Inline::Text(t) => out.push((t.clone(), marks, link.cloned())),
            Inline::Code(t) => out.push((t.clone(), Marks { code: true, ..marks }, link.cloned())),
            Inline::Strong(c) => runs(c, Marks { strong: true, ..marks }, link, out),
            Inline::Emphasis(c) => runs(c, Marks { emphasis: true, ..marks }, link, out),
            Inline::Strike(c) => runs(c, Marks { strike: true, ..marks }, link, out),
            Inline::Link { url, children } => runs(children, marks, Some(&Rc::from(url.as_str())), out),
            // A picture is its words, set apart.
            Inline::Image { alt, .. } => out.push((alt.clone(), Marks { emphasis: true, ..marks }, link.cloned())),
            Inline::FootnoteRef(label) => out.push((alloc::format!("[{label}]"), Marks { note: true, ..marks }, link.cloned())),
            Inline::Break => out.push((String::from("\n"), marks, link.cloned())),
        }
    }
}

/// Each link's bytes in its paragraph's text, and its address.
type Links = Vec<(core::ops::Range<usize>, Rc<str>)>;

/// The text of `inlines`, styled, and where its links are.
fn text_of(inlines: &[Inline]) -> (Text, Links) {
    let mut list = Vec::new();
    runs(inlines, Marks::default(), None, &mut list);
    let colors = crate::theme::colors();
    let (mut spans, mut links, mut at): (Vec<Span>, Links, usize) = (Vec::new(), Vec::new(), 0);
    for (text, marks, link) in list {
        let len = text.len();
        let mut s = span(Text::data(text));
        if marks.strong { s = s.font_bold(); }
        if marks.emphasis { s = s.italic(); }
        if marks.strike { s = s.line_through(); }
        if marks.code { s = s.text_color(colors.magenta).font_mono(); }
        if marks.note { s = s.text_color(colors.link); }
        if let Some(url) = link {
            s = s.text_color(colors.link).underline();
            match links.last_mut() {
                Some((range, u)) if range.end == at && *u == url => range.end = at + len,
                _ => links.push((at..at + len, url)),
            }
        }
        spans.push(s);
        at += len;
    }
    (Text::spans(spans), links)
}

/// What a click on a link does: runs the app's handler, else opens it.
type Open<'c> = &'c dyn Fn(&mut Ctx<'c>, &str);

/// The app's picture for an image's address.
type Images<'c> = Option<&'c dyn Fn(&str) -> Option<crate::image::ImageId>>;

/// What the blocks of a document share: how links open, the pictures,
/// and its selection.
#[derive(Clone, Copy)]
struct Env<'c> { open: Open<'c>, images: Images<'c>, select: Option<Select<'c>> }

/// The document's selection, as its runs of text take part in it: the
/// selection, the run the pointer is over (where a drag reaches), the
/// presses so far, and the number of the next run built.
#[derive(Clone, Copy)]
struct Select<'c> {
    selection: Bound<'c, Selection>,
    over: &'c Cell<Option<(usize, crate::view::ElementRef)>>,
    presses: &'c Presses,
    next: &'c Cell<usize>,
    runs: Bound<'c, Runs>,
    touch: Bound<'c, DocumentTouch>,
}

type Runs = BTreeMap<usize, crate::view::ElementRef>;

#[derive(Clone, Copy, Default, PartialEq)]
struct DocumentTouch {
    menu: bool,
    held: Option<(u64, (f32, f32))>,
    long: Option<u64>,
    drag: Option<(Point, (f32, f32), f32)>,
}

/// The presses so far, counted as a text field counts them.
type Presses = crate::rx::text_input::Clicks;

/// The place in run `run` (its text the first text of `el`) under the
/// pointer at `(x, y)`.
fn point_at(run: usize, el: crate::view::ElementRef, (x, y): (f32, f32)) -> Option<Point> {
    let offset = crate::graph::with(|graph| graph.first_text_child(el.0).and_then(|text| graph.text_byte_at(text, x, y))).flatten()?;
    Some(Point::new(run, offset))
}

/// Find the run closest to a handle dragged across lines or the gaps
/// between blocks.
fn point_near(runs: &Runs, at: (f32, f32)) -> Option<Point> {
    let distance = |element: crate::view::ElementRef| {
        let b = element.bounds();
        let dx = (b.x - at.0).max(at.0 - b.right()).max(0.0);
        let dy = (b.y - at.1).max(at.1 - b.bottom()).max(0.0);
        dx * dx + dy * dy
    };
    let (&run, &el) = runs.iter().min_by(|(_, a), (_, b)| distance(**a).total_cmp(&distance(**b)))?;
    point_at(run, el, at)
}

/// A run of the document's text: `content`, its words `words`, in a box
/// as wide as they are (and no wider than the column), the next run in
/// document order. A drag from it selects, to wherever in the document
/// the pointer goes; what is selected of it is marked behind its words.
/// Returns the box (filled with the run's element), its handle and its
/// bounds, for what else is placed over its words.
fn run<'c>(cx: &mut Ui<'c>, words: &str, content: crate::rx::Element<'c>, select: Option<Select<'c>>) -> (crate::rx::Element<'c>, crate::rx::Input<'c, Option<crate::view::ElementRef>>, crate::rx::Derived<'c, crate::paint::Bounds>) {
    let (at, bounds) = (cx.node_ref(), cx.bounds_cell());
    let el = div().node_ref(at).bounds(bounds);
    let Some(select) = select else { return (el.child(content), at, bounds) };
    let n = select.next.get();
    select.next.set(n + 1);
    let len = words.len();
    let words: Rc<str> = Rc::from(words);
    let sel = select.selection;
    let runs = select.runs;
    let touch = select.touch;
    let registered = cx.alloc(Cell::new(None));
    cx.effect(move |cx| cx[at], move |cx, el| {
        if let Some(el) = el {
            registered.set(Some(el));
            cx[runs].insert(n, el);
        }
    });
    cx.on_cleanup(move |cx| {
        if cx[runs].get(&n).copied() == registered.get() { cx[runs].remove(&n); }
    });
    // What is selected of it, marked behind its words, each line's from
    // its own runs.
    let look = crate::recipe::Look { base: StyleRefinement::default().bg(crate::theme::colors().selection), ..Default::default() };
    let marked = crate::rx::text_input::selection_highlight(cx, at, move |cx| cx[sel].range_in_run(n, len).map(|r| (r.start, r.end)), look);
    let (over, presses) = (select.over, select.presses);
    let touch_words = words.clone();
    let el = el.cursor_text().child(marked).child(content).allows_touch_pan()
        .on(crate::rx::MouseDown(MouseButton::Left), move |cx, event| {
            cx[touch] = DocumentTouch::default();
            if !event.touch { return; }
            let Some(press) = crate::events::current_press() else { return };
            cx[sel].clear();
            cx[touch].held = Some((press, event.position));
            let words = touch_words.clone();
            cx.task(crate::tasks::sleep(crate::events::LONG_PRESS_MS), move |cx, ()| {
                let Some((held, at_point)) = cx[touch].held else { return };
                if held != press || crate::events::current_press() != Some(press) { return; }
                let Some(point) = cx[at].and_then(|el| point_at(n, el, at_point)) else { return };
                let range = touch_range_at(&words, point.offset);
                if range.is_empty() || !crate::events::keep_touch() { return; }
                cx[sel].select_in_run(n, range);
                cx[touch] = DocumentTouch { menu: true, long: Some(press), ..Default::default() };
                crate::events::press_dragged();
                crate::platform::long_press_feedback();
            });
        })
        .on(crate::rx::MouseMove, move |cx, event| {
            if !event.touch || !event.pressed { return; }
            if let Some((_, at)) = cx[touch].held
                && libm::hypotf(event.position.0 - at.0, event.position.1 - at.1) > crate::events::TOUCH_SLOP
            { cx[touch].held = None; }
            if let Some(held) = cx[touch].long && crate::events::current_press() == Some(held)
                && let Some(point) = point_near(&cx[runs], event.position)
            { cx[sel].extend(point); }
        })
        .on(crate::rx::Hover, move |cx, &on| if on && let Some(el) = cx[at] { over.set(Some((n, el))) })
        .on(crate::rx::Drag, move |cx, event| {
            use crate::events::DragPhase;
            if crate::events::pressed_by_touch() { return; }
            match event.phase {
                // A press starts a selection there; two in a row select the
                // word there, three the whole run.
                DragPhase::Start => {
                    if let Some(el) = cx[at] { over.set(Some((n, el))); }
                    let count = presses.press(event.position);
                    match (cx[at].and_then(|el| point_at(n, el, event.position)), count) {
                        (Some(p), 2) => cx[sel].select_in_run(n, crate::editing::word_range_at(&words, p.offset)),
                        (Some(_), 3) => cx[sel].select_in_run(n, 0..len),
                        (Some(p), _) => cx[sel].begin(p),
                        (None, _) => cx[sel].clear(),
                    }
                }
                // After a double or triple press, the word or run stays.
                DragPhase::Move if presses.count() > 1 => {}
                DragPhase::Move => {
                    let reached = over.get().and_then(|(run, el)| point_at(run, el, event.position));
                    if let Some(p) = reached { cx[sel].extend(p); }
                }
                DragPhase::End => {}
            }
        });
    (el, at, bounds)
}

/// A paragraph's or heading's text. Each link is also an element of its
/// own over its words: in the tab order, a link to assistive technology,
/// opened by a click or Enter. A click on a link's words past a line break
/// finds the link by the byte under the pointer.
///
/// Its direction is its words' (their first strong character's, as
/// HTML's `dir=auto` takes it: the document is `Dir::Auto`). A paragraph
/// read right to left spans the column, so its lines stand at the right;
/// any other is as wide as its words.
///
/// `dress` styles the text's own box (its type, its role).
fn prose<'c>(cx: &mut Ui<'c>, inlines: &[Inline], env: Env<'c>, dress: impl FnOnce(crate::rx::Element<'c>) -> crate::rx::Element<'c>) -> crate::rx::Element<'c> {
    let (text, links) = text_of(inlines);
    let words = text.words();
    let rtl = crate::intl::direction(&words) == Some(crate::style::Dir::Rtl);
    let text = prose_box(cx, text, links, words, env);
    dress(if rtl { text.w_full() } else { text.self_start() })
}

/// [`prose`]'s box: as wide as its words, with its links over them.
fn prose_box<'c>(cx: &mut Ui<'c>, text: Text, links: Links, words: String, env: Env<'c>) -> crate::rx::Element<'c> {
    let open = env.open;
    let (mut body, at, bounds) = run(cx, &words, text.element(), env.select);
    // No wider than the column; as wide as its words unless it reads
    // right to left ([`prose`]), so what is under a click is a word of it.
    let el = div().max_w_full();
    if links.is_empty() { return el.child(body); }
    let ends: Vec<usize> = links.iter().flat_map(|(range, _)| [range.start, range.end]).collect();
    let asked = cx.derive(move |_| ends.clone());
    let places = cx.caret_places_cell(at, asked);
    for (range, url) in links.iter().cloned() {
        let name = Text::data(String::from(&words[range.clone()]));
        let (start, end) = (range.start, range.end);
        let target = url.clone();
        body = body.child(div().role(Role::Link).aria_label(name).focusable().look(&super::kit::<crate::looks::Link>(&()))
            .style_with(move |cx, s| {
                let Some(places) = cx[places].as_ref() else { return s.invisible() };
                match (places.at(start), places.at(end)) {
                    // On one line: over its words; across a break: to the line's end.
                    (Some((x, y, h)), Some((x2, y2, _))) => {
                        let right = if (y2 - y).abs() < 1.0 { x2 } else { cx[bounds].width };
                        crate::rx::text_input::at(s.w(crate::style::px((right - x).max(1.0))).h(crate::style::px(h)), x, y)
                    }
                    _ => s.invisible(),
                }
            })
            .on(crate::rx::Click, move |cx, event| { open(cx, &target); event.stop_propagation(); })
            .on(crate::rx::KeyDown, move |cx, event| if matches!(event.key, crate::events::Key::Enter) { open(cx, &url); event.stop_propagation(); })
            .place(crate::rx::At::overlay(|at| at)));
    }
    el.child(body).on(crate::rx::Click, move |cx, event| {
        let Some(el) = cx[at] else { return };
        let byte = crate::graph::with(|graph| graph.first_text_child(el.0).and_then(|text| graph.text_byte_at(text, event.position.0, event.position.1))).flatten();
        if let Some((_, url)) = byte.and_then(|byte| links.iter().find(|(range, _)| range.contains(&byte))) { open(cx, url); }
    })
}

fn typography(kind: crate::components::TextKind) -> crate::recipe::Look {
    super::kit::<crate::looks::Typography>(&crate::looks::TypographyOptions { kind, tone: crate::components::TextTone::Default })
}

/// `block` as a view.
fn block<'c>(cx: &mut Ui<'c>, node: &Block, env: Env<'c>) -> crate::rx::Element<'c> {
    use crate::components::TextKind;
    let colors = crate::theme::colors();
    match node {
        Block::Heading { level, inlines } => {
            let level = *level;
            prose(cx, inlines, env, move |text| {
                let text = text.role(Role::Heading(level));
                match level {
                    1 => text.look(&typography(TextKind::H1)),
                    2 => text.look(&typography(TextKind::H2)),
                    3 => text.look(&typography(TextKind::H3)),
                    4 => text.look(&typography(TextKind::H4)),
                    // The smallest are the body's size, set apart by weight.
                    _ => text.look(&typography(TextKind::Paragraph)).font_semibold(),
                }
            })
        }
        Block::Paragraph(inlines) => paragraph(cx, inlines, env),
        Block::Code { language, text, closed } => {
            // On the page's own background, so every syntax color reads (WCAG AA).
            let mut code = crate::rx::column().gap_1().rounded_md().p_3().border_1().border_color(crate::style::Sides::ALL, colors.border).role(Role::Group);
            if let Some(language) = language {
                code = code.aria_label(Text::data(language.clone()))
                    .child(div().text_xs().text_color(colors.muted_foreground).child(Text::data(language.clone()).element()));
            }
            // A fence still open is plain until it closes: coloring it again
            // for each piece that streams in would cost a pass over all of
            // it each time, and recolor what it showed.
            let language = match closed { true => crate::highlight::Language::from_name(language.as_deref().unwrap_or("")), false => crate::highlight::Language::Plain };
            let words = text.clone();
            let content = crate::rx::text(move |cx| match crate::env::get(cx, crate::highlight::CodeHighlighting).colors() {
                Some(colors) => crate::highlight::styled(language, &words, &colors),
                None => Text::data(words.clone()),
            });
            let (body, _, _) = run(cx, text, content, env.select);
            code.child(div().font_mono().text_sm().child(body))
        }
        Block::Quote { alert: None, blocks } => {
            let mut quote = barred(crate::rx::column().gap_2(), blocks).border_color(crate::style::Sides::ALL, colors.border).text_color(colors.muted_foreground).role(Role::Group);
            for b in blocks { quote = quote.child(block(cx, b, env)); }
            quote
        }
        // An alert: a quote in its kind's color, titled with its kind, and
        // named by it to assistive technology.
        Block::Quote { alert: Some(alert), blocks } => {
            use crate::strings::KitMessage;
            let (color, title) = match alert {
                Alert::Note => (colors.blue, KitMessage::MarkdownNote),
                Alert::Tip => (colors.green, KitMessage::MarkdownTip),
                Alert::Important => (colors.magenta, KitMessage::MarkdownImportant),
                Alert::Warning => (colors.warning, KitMessage::MarkdownWarning),
                Alert::Caution => (colors.red, KitMessage::MarkdownCaution),
            };
            // Yellow is too light for text on a light page: a warning's
            // title takes it halfway to the text color (WCAG AA either way).
            let title_color = if matches!(alert, Alert::Warning) { color.mix(colors.foreground, 0.5) } else { color };
            let title = Text::from(title);
            let mut quote = barred(crate::rx::column().gap_2(), blocks).border_color(crate::style::Sides::ALL, color).role(Role::Group).aria_label(title.clone())
                .child(div().font_semibold().text_color(title_color).role(Role::Presentation).child(title.element()));
            for b in blocks { quote = quote.child(block(cx, b, env)); }
            quote
        }
        // A footnote: its label, then what it says, as a list item lays
        // out its marker and blocks.
        Block::Footnote { label, blocks } => {
            let mut body = crate::rx::column().gap_1().flex_1().min_w(crate::style::px(0.0));
            for b in blocks { body = body.child(block(cx, b, env)); }
            crate::rx::row().gap_2().items_start().text_sm()
                .child(words(alloc::format!("[{label}]")).flex_none().role(Role::Presentation))
                .child(body)
        }
        Block::List { start, items } => {
            let mut list = crate::rx::column().gap_1().role(Role::List);
            for (n, item) in items.iter().enumerate() {
                let marker = match (item.task, start) {
                    (Some(done), _) => task_box(done),
                    (None, Some(start)) => words(alloc::format!("{}.", *start as usize + n)),
                    (None, None) => words(String::from("•")),
                };
                list = list.child(list_item(cx, item, marker, env));
            }
            list
        }
        Block::Rule => div().h_px().w_full().bg(colors.border).role(Role::Separator),
        Block::Table { head, align, rows } => {
            let row = |cx: &mut Ui<'c>, cells: &[Vec<Inline>], role: Role, strong: bool| {
                let mut r = crate::rx::row().role(Role::Row).border_b_1().border_color(crate::style::Sides::ALL, colors.border);
                for (c, cell) in cells.iter().enumerate() {
                    let mut el = prose(cx, cell, env, |t| t).flex_1().min_w(crate::style::px(0.0)).px_2().py_1p5().role(role);
                    el = match align.get(c) { Some(Align::Center) => el.text_center(), Some(Align::Right) => el.text_right(), _ => el };
                    if strong { el = el.font_semibold(); }
                    r = r.child(el);
                }
                r
            };
            let mut table = crate::rx::column().text_sm().role(Role::Table).child(row(cx, head, Role::ColumnHeader, true));
            for cells in rows { table = table.child(row(cx, cells, Role::Cell, false)); }
            table
        }
    }
}

/// A paragraph. Each image the app has a picture for is shown as that
/// picture, between the paragraph's words before and after it.
fn paragraph<'c>(cx: &mut Ui<'c>, inlines: &[Inline], env: Env<'c>) -> crate::rx::Element<'c> {
    use crate::components::TextKind;
    let words = |cx: &mut Ui<'c>, part: &[Inline]| prose(cx, part, env, |t| t.look(&typography(TextKind::Paragraph)));
    let picture = |inline: &Inline| match inline {
        Inline::Image { url, alt } => env.images.and_then(|f| f(url)).filter(|&id| crate::image::size(id).is_some()).map(|id| (id, alt.clone())),
        _ => None,
    };
    if !inlines.iter().any(|i| picture(i).is_some()) { return words(cx, inlines); }
    // Its words around the pictures are shown, not selectable: the
    // paragraph is one run of the document's text all the same (it takes
    // one number).
    if let Some(select) = env.select { select.next.set(select.next.get() + 1); }
    let env = Env { select: None, ..env };
    let words = |cx: &mut Ui<'c>, part: &[Inline]| prose(cx, part, env, |t| t.look(&typography(TextKind::Paragraph)));
    let mut column = crate::rx::column().gap_3().w_full();
    let mut from = 0;
    for (at, inline) in inlines.iter().enumerate() {
        let Some((id, alt)) = picture(inline) else { continue };
        if let Some(part) = trimmed(&inlines[from..at]) { column = column.child(words(cx, &part)); }
        column = column.child(image(id, alt));
        from = at + 1;
    }
    if let Some(part) = trimmed(&inlines[from..]) { column = column.child(words(cx, &part)); }
    column
}

/// The words between pictures without the spaces at their ends; `None`
/// when that leaves nothing.
fn trimmed(part: &[Inline]) -> Option<Vec<Inline>> {
    let mut part = part.to_vec();
    if let Some(Inline::Text(t)) = part.first_mut() { *t = String::from(t.trim_start()); }
    if let Some(Inline::Text(t)) = part.last_mut() { *t = String::from(t.trim_end()); }
    part.retain(|i| !matches!(i, Inline::Text(t) if t.is_empty()));
    (!crate::markdown::plain(&part).trim().is_empty()).then_some(part)
}

/// A picture at its own size, no wider than its column (keeping its
/// shape), named by its words.
fn image<'c>(id: crate::image::ImageId, alt: String) -> crate::rx::Element<'c> {
    let (w, h) = crate::image::size(id).unwrap_or((1, 1));
    div().self_start().w(crate::style::px(w as f32)).max_w_full().h_auto().aspect_ratio(w as f32 / (h.max(1) as f32)).rounded_md()
        .image(id).aria_label(Text::data(alt))
}

/// Whether blocks read right to left: their first words' direction.
fn reads_rtl(blocks: &[Block]) -> bool {
    blocks.iter().find_map(|b| match b {
        Block::Paragraph(inlines) | Block::Heading { inlines, .. } => crate::intl::direction(&crate::markdown::plain(inlines)),
        Block::List { items, .. } => items.first().and_then(|i| reads_rtl(&i.blocks).then_some(crate::style::Dir::Rtl)),
        Block::Quote { blocks, .. } => reads_rtl(blocks).then_some(crate::style::Dir::Rtl),
        _ => None,
    }) == Some(crate::style::Dir::Rtl)
}

/// A quote's box: its bar and indent at its words' start.
fn barred<'c>(quote: crate::rx::Element<'c>, blocks: &[Block]) -> crate::rx::Element<'c> {
    if reads_rtl(blocks) { quote.border_r_2().pr_4() } else { quote.border_l_2().pl_4() }
}

/// A list item's marker in words: its number or bullet.
fn words<'c>(marker: String) -> crate::rx::Element<'c> {
    div().text_color(crate::theme::colors().muted_foreground).child(Text::data(marker).element())
}

/// A task's box, as the kit's checkbox draws it (a picture: the item is
/// the checkbox to assistive technology).
fn task_box<'c>(done: bool) -> crate::rx::Element<'c> {
    let look = super::kit::<crate::looks::Choice>(&crate::looks::ChoicePart::Box);
    let checked = look.selected.clone();
    let mut b = div().mt(crate::style::px(3.0)).look(&look);
    if done {
        b = b.style_with(move |_, mut s| { s.refine(&checked); s })
            .child(crate::rx::icon(crate::components::IconName::Check).size(crate::style::Axes::BOTH, crate::style::px(12.0)));
    }
    b
}

/// A list's item: its marker, then its blocks.
fn list_item<'c>(cx: &mut Ui<'c>, item: &Item, marker: crate::rx::Element<'c>, env: Env<'c>) -> crate::rx::Element<'c> {
    let mut body = crate::rx::column().gap_1().flex_1().min_w(crate::style::px(0.0));
    for b in &item.blocks { body = body.child(block(cx, b, env)); }
    let mut row = crate::rx::row().gap_2().items_start().role(Role::ListItem)
        .child(marker.flex_none().role(Role::Presentation));
    // Its marker at its words' start: on the right when they read right
    // to left (the row is reversed, not mirrored, so what its paragraphs
    // place over their words stays where they put it).
    if reads_rtl(&item.blocks) { row = row.flex_row_reverse(); }
    // A task is a checkbox to assistive technology, named by its words.
    if let Some(done) = item.task {
        let name = item.blocks.first().map(|b| match b { Block::Paragraph(i) => crate::markdown::plain(i), _ => String::new() }).unwrap_or_default();
        row = row.checked(move |_| done).aria_label(Text::data(name));
    }
    row.child(body)
}

/// What a click on a link does in a row of scope `'c`: runs the app's
/// handler in its own scope, else opens the address.
fn opener<'b: 'c, 'c>(cx: &mut Ui<'c>, on_link: Option<&'b dyn Fn(&mut Ui<'b>, &str)>, this: Option<crate::rx::Scope<'b>>) -> Open<'c> {
    cx.alloc(move |cx: &mut Ctx<'c>, url: &str| match on_link {
        Some(f) => { let url = String::from(url); crate::rx::enter(cx, this, move |cx| f(cx, &url)); }
        None => if let Ok(url) = crate::url::Url::parse(url) { crate::platform::platform().open_url(&url) },
    })
}

capabilities!(Markdown, caps => );

impl<'b> crate::rx::Component<'b> for Markdown<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let Markdown { caps, source, on_link, images, options, selection, name, id, style } = self;
        let root = {
            let source: Bound<'b, String> = cx.place(source);
            let selection: Bound<'b, Selection> = cx.place(selection);
            let on_link: Option<&'b dyn Fn(&mut Ui<'b>, &str)> = match on_link { Some(f) => Some(&**cx.alloc(f)), None => None };
            let images: Images<'b> = match images { Some(f) => Some(&**cx.alloc(f)), None => None };
            let this = cx.this();
            let parsed = cx.derive(move |cx| crate::markdown::parse_with(&cx[source], options));
            // A source that is not the last one with more at its end
            // clears the selection: its places no longer point where they did.
            let last: &'b core::cell::RefCell<String> = cx.alloc(core::cell::RefCell::new(String::new()));
            cx.effect(move |cx| cx[source].clone(), move |cx, now| {
                if !now.starts_with(last.borrow().as_str()) && !cx[selection].is_empty() { cx[selection].clear(); }
                *last.borrow_mut() = now;
            });
            // The selected text, for a copy: read again as the selection or
            // the document changes.
            cx.effect(move |cx| {
                let runs = crate::markdown::runs(&cx[parsed]);
                cx[selection].selected_text(runs.iter().map(String::as_str).enumerate())
            }, move |cx, text| if cx[selection].text() != text.as_deref() { cx[selection].remember(text) });
            // The host's copy takes the selected text while it is the
            // window's latest selection.
            crate::rx::text_input::copy_target(cx, move |cx| cx[selection].text().map(String::from));
            let over: &'b Cell<Option<(usize, crate::view::ElementRef)>> = cx.alloc(Cell::new(None));
            let presses: &'b Presses = cx.alloc(Presses::new());
            let runs = cx.input(Runs::new());
            let touch = cx.input(DocumentTouch::default());
            let runs: Bound<'b, Runs> = cx.alloc(runs);
            let touch: Bound<'b, DocumentTouch> = cx.alloc(touch);
            let bounds = cx.bounds_cell();
            let caret = crate::rx::layout::document_caret(cx);
            let ends = cx.derive(move |cx| {
                if !cx[touch].menu && cx[touch].drag.is_none() { return None; }
                let (a, b) = cx[selection].range()?;
                let at = |point: Point| caret(cx, *cx[runs].get(&point.run)?, point.offset);
                Some((at(a)?, at(b)?))
            });
            let points = touch_points(cx, ends, bounds);
            let act = cx.alloc(move |cx: &mut Ui<'b>, op| match op {
                    TouchOp::Grab(start, at) => if let Some((a, b)) = cx[selection].range() && let Some(geometry) = cx[ends] {
                        let (x, y) = cx[points.ends[usize::from(!start)]];
                        let height = if start { geometry.0.2 } else { geometry.1.2 };
                        cx[touch].drag = Some((if start { b } else { a }, (at.0 - x, at.1 - y), height));
                        cx[touch].menu = false;
                    }
                    TouchOp::Drag(_, at) => if let Some((fixed, (x, y), height)) = cx[touch].drag
                        && let Some(point) = point_near(&cx[runs], (at.0 - x, at.1 - y - height / 2.0)) && point != fixed
                    { cx[selection].select(fixed, point); }
                    TouchOp::Let => { cx[touch].drag = None; cx[touch].menu = true; }
                    TouchOp::Copy => {
                        if let Some(text) = cx[selection].text() { crate::platform::copy(text); }
                        cx[touch].menu = false;
                    }
                    TouchOp::SelectAll => {
                        let words = crate::markdown::runs(&cx[parsed]);
                        if let Some(end) = words.last() {
                            cx[selection].select(Point::new(0, 0), Point::new(words.len() - 1, end.len()));
                        }
                    }
                    _ => {}
            });
            let controls = touch_overlays(
                cx, points,
                move |cx| cx[ends].is_some(),
                move |cx| cx[touch].menu && cx[touch].drag.is_none() && cx[ends].is_some(),
                move |cx, start| {
                    let (x, y) = cx[points.ends[usize::from(!start)]];
                    let b = cx[bounds];
                    x >= b.x - 1.0 && x <= b.right() + 1.0 && y >= b.y && y <= b.bottom() + 1.0
                },
                move |cx, op| match op {
                    TouchOp::Copy => !cx[selection].is_empty(),
                    TouchOp::SelectAll => {
                        let words = crate::markdown::runs(&cx[parsed]);
                        words.last().is_some_and(|last| cx[selection].range()
                            != Some((Point::new(0, 0), Point::new(words.len() - 1, last.len()))))
                    }
                    _ => false,
                },
                act,
            );
            // One row per block, keyed by where it is, its first run's number
            // and what it says: an edit rebuilds the blocks it changed.
            let blocks = crate::rx::for_each(move |cx| {
                let mut first = 0;
                cx[parsed].iter().cloned().enumerate().map(|(i, b)| {
                    let at = first;
                    first += crate::markdown::runs(core::slice::from_ref(&b)).len();
                    (i, at, b)
                }).collect::<Vec<_>>()
            })
                .key(|b: &(usize, usize, Block)| b.clone())
                .row(move |row| {
                    let (_, first, b) = row.cx[row.item].clone();
                    let select = Select {
                        selection: row.cx.alloc(crate::rx::Outer(selection)), over, presses, next: row.cx.alloc(Cell::new(first)),
                        runs: row.cx.alloc(crate::rx::Outer(runs)), touch: row.cx.alloc(crate::rx::Outer(touch)),
                    };
                    let env = Env { open: opener(row.cx, on_link, this), images, select: Some(select) };
                    block(row.cx, &b, env).into()
                });
            let mut root = crate::rx::column().gap_3().w_full().dir(crate::style::Dir::Auto).bounds(bounds)
                .child(blocks).child(controls.place(crate::rx::At::overlay(|at| at)));
            if let Some(name) = name { root = root.role(Role::Region).aria_label(name); }
            root = caps.apply(root);
            root.id = id;
            root
        };
        super::restyle(root.into(), style)
    }
}


controls! {
    { Markdown => value(Selection): selection; id: id; label: name }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Inline code is a run in the theme's monospaced font, and only the
    /// code: the words around it keep the paragraph's font. (The test
    /// fonts have no monospaced face, so this is not seen in widths.)
    #[test]
    fn inline_code_is_a_monospaced_run() {
        let blocks = crate::markdown::parse("Run `cargo test` now");
        let crate::markdown::Block::Paragraph(inlines) = &blocks[0] else { panic!("{blocks:?}") };
        let (text, _) = text_of(inlines);
        let mono = Some(crate::style::FontChoice::Token(crate::theme::FontToken::Mono));
        let runs: Vec<_> = text.runs().iter().filter(|r| r.font == mono).map(|r| (r.start, r.end)).collect();
        assert_eq!(runs, [(4, 14)], "{:?}", text.runs());
    }
}
