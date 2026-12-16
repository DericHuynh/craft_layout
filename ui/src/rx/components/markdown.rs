//! Markdown shown as text: headings, paragraphs, lists, quotes, code,
//! tables and links, after the kit's `Markdown`.

use super::{Binding, Bound, Ctx, IntoBinding, IntoView, Ui, View, div};
use crate::a11y::Role;
use crate::markdown::{Align, Block, Inline, Item};
use crate::rx::{span, Span, Text};
use crate::style::{StyleRefinement, Styled};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// A Markdown document, shown as it is parsed ([`crate::markdown`]):
/// CommonMark with GitHub's tables, task lists and strikethrough.
///
/// Headings are headings to assistive technology, and links open their
/// address when clicked (or run [`Markdown::on_link`]). An image shows
/// as a picture when [`Markdown::images`] has it, else as its words. Bound to a cell, it
/// follows it: a document streaming in rebuilds only the blocks that
/// changed, and a code fence still open shows as code.
pub struct Markdown<'b> {
    source: Binding<'b, String>,
    on_link: Option<Box<dyn Fn(&mut Ui<'b>, &str) + 'b>>,
    images: Option<Box<dyn Fn(&str) -> Option<crate::image::ImageId> + 'b>>,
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
        Markdown { source: source.into_binding(), on_link: None, images: None, name: None, id: None, style: StyleRefinement::default() }
    }
    /// Runs `f` with a clicked link's address, in place of opening it.
    pub fn on_link(mut self, f: impl Fn(&mut Ui<'b>, &str) + 'b) -> Self { self.on_link = Some(Box::new(f)); self }
    /// The picture (`crate::image`) for an image's address, if the app has
    /// it: shown at its own size, no wider than the document, and named by
    /// its words. An image it has not is shown as its words.
    pub fn images(mut self, f: impl Fn(&str) -> Option<crate::image::ImageId> + 'b) -> Self { self.images = Some(Box::new(f)); self }
}

/// The marks on a run of a paragraph's text.
#[derive(Clone, Copy, Default)]
struct Marks { strong: bool, emphasis: bool, strike: bool, code: bool }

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

/// What the blocks of a document share: how links open, and the
/// pictures.
#[derive(Clone, Copy)]
struct Env<'c> { open: Open<'c>, images: Images<'c> }

/// A paragraph's or heading's text. Each link is also an element of its
/// own over its words: in the tab order, a link to assistive technology,
/// opened by a click or Enter. A click on a link's words past a line break
/// finds the link by the byte under the pointer.
fn prose<'c>(cx: &mut Ui<'c>, inlines: &[Inline], env: Env<'c>) -> crate::rx::Element<'c> {
    let open = env.open;
    let (text, links) = text_of(inlines);
    if links.is_empty() { return div().self_start().max_w_full().child(text.element()); }
    let words = text.words();
    let at = cx.node_ref();
    let bounds = cx.bounds_cell();
    let ends: Vec<usize> = links.iter().flat_map(|(range, _)| [range.start, range.end]).collect();
    let asked = cx.derive(move |_| ends.clone());
    let places = cx.caret_places_cell(at, asked);
    // As wide as its words (and no wider than the column), so what is
    // under a click is a word of it.
    let mut el = div().self_start().max_w_full().child(div().node_ref(at).bounds(bounds).child(text.element()));
    for (range, url) in links.iter().cloned() {
        let name = Text::data(String::from(&words[range.clone()]));
        let (start, end) = (range.start, range.end);
        let target = url.clone();
        el = el.child(div().role(Role::Link).aria_label(name).focusable().look(&super::kit::<crate::looks::Link>(&()))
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
    el.on(crate::rx::Click, move |cx, event| {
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
            let kind = match level { 1 => TextKind::H1, 2 => TextKind::H2, 3 => TextKind::H3, _ => TextKind::H4 };
            prose(cx, inlines, env).look(&typography(kind)).role(Role::Heading(*level))
        }
        Block::Paragraph(inlines) => paragraph(cx, inlines, env),
        Block::Code { language, text } => {
            // On the page's own background, so every syntax color reads (WCAG AA).
            let mut code = crate::rx::column().gap_1().rounded_md().p_3().border_1().border_color(crate::style::Sides::ALL, colors.border).role(Role::Group);
            if let Some(language) = language {
                code = code.aria_label(Text::data(language.clone()))
                    .child(div().text_xs().text_color(colors.muted_foreground).child(Text::data(language.clone()).element()));
            }
            let colored = super::highlighted(crate::highlight::Language::from_name(language.as_deref().unwrap_or("")), text);
            code.child(div().font_mono().text_sm().child(colored.element()))
        }
        Block::Quote(blocks) => {
            let mut quote = crate::rx::column().gap_2().border_l_2().border_color(crate::style::Sides::ALL, colors.border).pl_4().text_color(colors.muted_foreground).role(Role::Group);
            for b in blocks { quote = quote.child(block(cx, b, env)); }
            quote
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
                    let mut el = prose(cx, cell, env).flex_1().min_w(crate::style::px(0.0)).px_2().py_1p5().role(role);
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
    let words = |cx: &mut Ui<'c>, part: &[Inline]| prose(cx, part, env).look(&typography(TextKind::Paragraph));
    let picture = |inline: &Inline| match inline {
        Inline::Image { url, alt } => env.images.and_then(|f| f(url)).filter(|&id| crate::image::size(id).is_some()).map(|id| (id, alt.clone())),
        _ => None,
    };
    if !inlines.iter().any(|i| picture(i).is_some()) { return words(cx, inlines); }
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

impl<'b> From<Markdown<'b>> for View<'b> {
    fn from(mut markdown: Markdown<'b>) -> View<'b> {
        let style = core::mem::take(&mut markdown.style);
        super::restyle(crate::rx::view(move |cx| {
            let Markdown { source, on_link, images, name, id, style: _ } = markdown;
            let source: Bound<'b, String> = cx.place(source);
            let on_link: Option<&'b dyn Fn(&mut Ui<'b>, &str)> = match on_link { Some(f) => Some(&**cx.alloc(f)), None => None };
            let images: Images<'b> = match images { Some(f) => Some(&**cx.alloc(f)), None => None };
            let this = cx.this();
            // One row per block, keyed by where it is and what it says: an
            // edit rebuilds the blocks it changed.
            let blocks = crate::rx::for_each(move |cx| crate::markdown::parse(&cx[source]).into_iter().enumerate().collect::<Vec<_>>())
                .key(|b: &(usize, Block)| b.clone())
                .row(move |row| {
                    let env = Env { open: opener(row.cx, on_link, this), images };
                    let b = row.cx[row.item].1.clone();
                    block(row.cx, &b, env).into()
                });
            let mut root = crate::rx::column().gap_3().w_full().child(blocks);
            if let Some(name) = name { root = root.role(Role::Region).aria_label(name); }
            root.id = id;
            root
        }), style)
    }
}

impl<'b> IntoView<'b> for Markdown<'b> { fn into_view(self) -> View<'b> { self.into() } }

controls! {
    { ['b] Markdown<'b> => id: id; label: name }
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
