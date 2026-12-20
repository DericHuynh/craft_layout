//! Markdown parsed into blocks and inlines, for the kit's
//! [`Markdown`](crate::rx::components::Markdown).
//!
//! The CommonMark most documents use, with GitHub's five extensions
//! (tables, task lists, strikethrough with one tilde or two, footnotes and
//! alerts): ATX and setext headings, paragraphs with hard and soft
//! breaks, fenced and indented code, block quotes, ordered and bullet
//! lists (nested, loose or tight), thematic breaks; and inline code,
//! emphasis, strong emphasis, strikethrough, links, images, autolinks,
//! footnote references and backslash escapes. HTML is kept as text; math,
//! sub- and superscripts, wikilinks, heading attributes, metadata blocks
//! and smart punctuation are not parsed (their marks stay text).
//!
//! A fence left open runs to the end and says so ([`Block::Code`]'s
//! `closed`), so a document still streaming in reads as it will once
//! complete; with [`Options::close_partial`], so does the marked text it
//! ends in (`A **bold` is bold already, `[a link](htt` its words).
//!
//! The parser is a pure function of the text ([`parse`], [`parse_with`]),
//! so a view keyed on its blocks rebuilds only the blocks that changed.
//!
//! [`Selection`] is a selection of a document's text, across its blocks.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::ops::Range;

/// A block of a document.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Block {
    /// A heading, level 1 to 6.
    Heading {
        /// 1 (the largest) to 6.
        level: u8,
        /// Its text.
        inlines: Vec<Inline>,
    },
    /// A paragraph.
    Paragraph(Vec<Inline>),
    /// Code, with its fence's language if it named one.
    Code {
        /// The language its fence named: the first word of its info
        /// string (`rust` in ```` ```rust,ignore ````), `None` for a fence
        /// that names none (or says `text`) and for indented code.
        language: Option<String>,
        /// Its lines.
        text: String,
        /// Whether its fence closed (indented code always has): a fence
        /// still open is a block still streaming in.
        closed: bool,
    },
    /// A block quote; an alert when its first line is GitHub's marker
    /// (`> [!NOTE]`).
    Quote {
        /// The alert it is, if it is one.
        alert: Option<Alert>,
        /// What it holds (without the alert's marker).
        blocks: Vec<Block>,
    },
    /// A footnote's definition (`[^label]: text`).
    Footnote {
        /// Its label, as references name it.
        label: String,
        /// What it says.
        blocks: Vec<Block>,
    },
    /// A list: numbered from `start`, or bulleted when `None`.
    List {
        /// The first item's number, or `None` for bullets.
        start: Option<u32>,
        /// Its items.
        items: Vec<Item>,
    },
    /// A thematic break.
    Rule,
    /// A table: its head's cells, each column's alignment, its rows.
    Table {
        /// The head's cells.
        head: Vec<Vec<Inline>>,
        /// Each column's alignment.
        align: Vec<Align>,
        /// The body's rows of cells.
        rows: Vec<Vec<Vec<Inline>>>,
    },
}

/// A GitHub alert: a block quote that is a callout of its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Alert {
    /// `[!NOTE]`: worth knowing, even when skimming.
    Note,
    /// `[!TIP]`: advice for doing better.
    Tip,
    /// `[!IMPORTANT]`: needed to succeed.
    Important,
    /// `[!WARNING]`: urgent, needs attention.
    Warning,
    /// `[!CAUTION]`: the risks of an action.
    Caution,
}

impl Alert {
    const ALL: [Alert; 5] = [Alert::Note, Alert::Tip, Alert::Important, Alert::Warning, Alert::Caution];

    /// Its marker's word, as a title (`Note`).
    pub fn title(self) -> &'static str {
        match self { Alert::Note => "Note", Alert::Tip => "Tip", Alert::Important => "Important", Alert::Warning => "Warning", Alert::Caution => "Caution" }
    }

    /// The alert a quote's first line marks (`[!NOTE]`, any case).
    fn marked(line: &str) -> Option<Alert> {
        let word = line.trim().strip_prefix("[!")?.strip_suffix(']')?;
        Alert::ALL.into_iter().find(|a| a.title().eq_ignore_ascii_case(word))
    }
}

/// A list's item: a task's box (checked or not) when it has one, and its
/// blocks.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Item {
    /// `Some(done)` for a task (`- [ ]`, `- [x]`).
    pub task: Option<bool>,
    /// What it holds.
    pub blocks: Vec<Block>,
}

/// A table column's alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Align {
    /// As the text runs.
    None,
    /// To the left (`:--`).
    Left,
    /// Centered (`:-:`).
    Center,
    /// To the right (`--:`).
    Right,
}

/// A run of a paragraph or heading.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Inline {
    /// Plain text.
    Text(String),
    /// Code (`` `x` ``).
    Code(String),
    /// Emphasis (`*x*`).
    Emphasis(Vec<Inline>),
    /// Strong emphasis (`**x**`).
    Strong(Vec<Inline>),
    /// Struck through (`~x~` or `~~x~~`).
    Strike(Vec<Inline>),
    /// A link to `url`.
    Link {
        /// Where it goes.
        url: String,
        /// What it shows.
        children: Vec<Inline>,
    },
    /// An image at `url`, described by `alt`.
    Image {
        /// Where the picture is.
        url: String,
        /// What it shows, in words.
        alt: String,
    },
    /// A reference to the footnote of this label (`[^1]`), where one is
    /// defined.
    FootnoteRef(String),
    /// A hard line break.
    Break,
}

/// How a document is parsed, beyond CommonMark and GitHub's extensions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Options {
    /// A line break inside a paragraph breaks the line there, as chat
    /// apps show what was typed; off (CommonMark's way), it is a space.
    pub soft_break_as_hard_break: bool,
    /// Marked text the document ends in is closed, as a document still
    /// streaming in will close it: an unclosed `**`, `*`, `_`, `~` or
    /// `` ` `` marks the text after it, and a link whose address has not
    /// all arrived (`[the docs](htt`) is its words, not yet a link. Only
    /// the last block is touched; code is never.
    pub close_partial: bool,
}

/// The blocks of `source`, as CommonMark and GitHub read it.
pub fn parse(source: &str) -> Vec<Block> { parse_with(source, Options::default()) }

/// The blocks of `source`, parsed with `options`.
pub fn parse_with(source: &str, options: Options) -> Vec<Block> {
    let lines: Vec<&str> = source.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let footnotes: Vec<String> = lines.iter().filter_map(|l| footnote_def(l).map(|(label, _)| label.to_string())).collect();
    blocks(&lines, Cx { options, footnotes: &footnotes, tail: true })
}

/// What parsing a run of lines needs: the options, the footnotes defined
/// (references to others stay text), and whether the lines run to the
/// document's end (its last block is the one [`Options::close_partial`]
/// closes).
#[derive(Clone, Copy)]
struct Cx<'a> { options: Options, footnotes: &'a [String], tail: bool }

impl Cx<'_> {
    /// The inlines of a paragraph's or heading's `text`; `last`: it ends
    /// the lines this parses.
    fn inlines(&self, text: &str, last: bool) -> Vec<Inline> {
        let partial = last && self.tail && self.options.close_partial;
        let mut out = Vec::new();
        Inlines { text, at: 0, cx: *self, partial }.run(&mut out, None);
        merge(out)
    }
}

/// The text of `inlines`, without their marks: what a reader hears, and
/// what a search matches.
pub fn plain(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(t) | Inline::Code(t) => out.push_str(t),
            Inline::Emphasis(c) | Inline::Strong(c) | Inline::Strike(c) | Inline::Link { children: c, .. } => out.push_str(&plain(c)),
            Inline::Image { alt, .. } => out.push_str(alt),
            Inline::FootnoteRef(label) => { out.push('['); out.push_str(label); out.push(']'); }
            Inline::Break => out.push('\n'),
        }
    }
    out
}

fn is_blank(line: &str) -> bool { line.trim().is_empty() }

/// Its indent in columns (a tab to the next multiple of 4) and the rest.
fn indent(line: &str) -> (usize, &str) {
    let mut cols = 0;
    for (i, c) in line.char_indices() {
        match c {
            ' ' => cols += 1,
            '\t' => cols += 4 - cols % 4,
            _ => return (cols, &line[i..]),
        }
    }
    (cols, "")
}

/// `line` less `n` columns of indent (as much as it has).
fn dedent(line: &str, n: usize) -> &str {
    let mut cols = 0;
    for (i, c) in line.char_indices() {
        if cols >= n { return &line[i..]; }
        match c { ' ' => cols += 1, '\t' => cols += 4 - cols % 4, _ => return &line[i..] }
    }
    ""
}

fn fence(line: &str) -> Option<(char, usize, &str)> {
    let (ind, rest) = indent(line);
    if ind > 3 { return None; }
    let c = rest.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = rest.chars().take_while(|x| *x == c).count();
    if n < 3 { return None; }
    let info = rest[n..].trim();
    if c == '`' && info.contains('`') { return None; }
    Some((c, n, info))
}

/// The language a fence's info string names: its first word (to a space
/// or a comma), unless that says the code is in none.
fn fence_language(info: &str) -> Option<String> {
    let word = info.split([' ', '\t', ',']).next().unwrap_or("");
    (!word.is_empty() && !crate::highlight::Language::names_none(word)).then(|| unescape(word))
}

/// A footnote's definition: its label and the rest of its first line.
fn footnote_def(line: &str) -> Option<(&str, &str)> {
    let (ind, rest) = indent(line);
    if ind > 3 { return None; }
    let rest = rest.strip_prefix("[^")?;
    let end = rest.find(']')?;
    let label = &rest[..end];
    if label.is_empty() || label.contains(char::is_whitespace) { return None; }
    let after = rest[end + 1..].strip_prefix(':')?;
    Some((label, after.trim_start()))
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let (ind, rest) = indent(line);
    if ind > 3 { return None; }
    let n = rest.chars().take_while(|c| *c == '#').count();
    if n == 0 || n > 6 { return None; }
    let after = &rest[n..];
    if !after.is_empty() && !after.starts_with(' ') && !after.starts_with('\t') { return None; }
    let mut text = after.trim();
    // A closing run of `#`s goes (when spaced off, or all there is).
    let stripped = text.trim_end_matches('#');
    if stripped.is_empty() || stripped.ends_with(' ') { text = stripped.trim_end(); }
    Some((n as u8, text))
}

fn rule(line: &str) -> bool {
    let (ind, rest) = indent(line);
    if ind > 3 { return false; }
    let mut chars = rest.chars().filter(|c| !c.is_whitespace());
    let Some(first) = chars.next() else { return false };
    if !matches!(first, '-' | '*' | '_') { return false; }
    let mut n = 1;
    for c in chars { if c != first { return false; } n += 1; }
    n >= 3
}

/// A list marker: its number (`None` for a bullet), its bullet or
/// delimiter, the columns from the line's start to the item's content, and
/// that content.
fn marker(line: &str) -> Option<(Option<u32>, char, usize, &str)> {
    let (ind, rest) = indent(line);
    if ind > 3 { return None; }
    let (number, mark, len) = if let Some(c) = rest.chars().next().filter(|c| matches!(c, '-' | '*' | '+')) {
        (None, c, 1)
    } else {
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 || digits > 9 { return None; }
        let d = rest[digits..].chars().next().filter(|c| *c == '.' || *c == ')')?;
        (Some(rest[..digits].parse().ok()?), d, digits + 1)
    };
    let after = &rest[len..];
    if is_blank(after) { return Some((number, mark, ind + len + 1, "")); }
    let spaces = after.chars().take_while(|c| *c == ' ').count();
    if spaces == 0 { return None; }
    // Five or more spaces: the content is indented code, one space in.
    let gap = if spaces > 4 { 1 } else { spaces };
    Some((number, mark, ind + len + gap, &after[gap..]))
}

fn table_row(line: &str) -> Vec<&str> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    let mut cells = Vec::new();
    let (mut start, mut escaped, mut code) = (0, false, false);
    for (i, c) in t.char_indices() {
        match c {
            '\\' if !escaped => { escaped = true; continue; }
            '`' if !escaped => code = !code,
            '|' if !escaped && !code => { cells.push(t[start..i].trim()); start = i + 1; }
            _ => {}
        }
        escaped = false;
    }
    cells.push(t[start..].trim());
    cells
}

fn delimiter_row(line: &str) -> Option<Vec<Align>> {
    if !line.contains('-') { return None; }
    let cells = table_row(line);
    cells.iter().map(|c| {
        let left = c.starts_with(':');
        let right = c.ends_with(':');
        let dashes = c.trim_matches(':');
        if dashes.is_empty() || !dashes.chars().all(|x| x == '-') { return None; }
        Some(match (left, right) { (true, true) => Align::Center, (true, false) => Align::Left, (false, true) => Align::Right, _ => Align::None })
    }).collect()
}

/// Whether `line` starts a block other than a paragraph (so it ends one).
fn interrupts(line: &str) -> bool {
    let (ind, rest) = indent(line);
    if ind > 3 { return false; }
    fence(line).is_some() || heading(line).is_some() || rule(line) || rest.starts_with('>')
        // A list interrupts a paragraph when it is a bullet, or numbered from 1, with content.
        || marker(line).is_some_and(|(n, _, _, content)| n.is_none_or(|n| n == 1) && !content.is_empty())
}

fn blocks(lines: &[&str], cx: Cx<'_>) -> Vec<Block> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if is_blank(line) { i += 1; continue; }
        let (ind, rest) = indent(line);
        // Fenced code: to its closing fence, or the end.
        if let Some((c, n, info)) = fence(line) {
            let language = fence_language(info);
            let (mut text, mut closed) = (String::new(), false);
            i += 1;
            while i < lines.len() {
                if let Some((c2, n2, info2)) = fence(lines[i]) { if c2 == c && n2 >= n && info2.is_empty() { closed = true; i += 1; break; } }
                text.push_str(dedent(lines[i], ind));
                text.push('\n');
                i += 1;
            }
            text.pop();
            out.push(Block::Code { language, text, closed });
            continue;
        }
        // Indented code.
        if ind >= 4 {
            let mut code: Vec<&str> = Vec::new();
            while i < lines.len() && (indent(lines[i]).0 >= 4 || is_blank(lines[i])) { code.push(dedent(lines[i], 4)); i += 1; }
            while code.last().is_some_and(|l| is_blank(l)) { code.pop(); }
            out.push(Block::Code { language: None, text: code.join("\n"), closed: true });
            continue;
        }
        if let Some((level, text)) = heading(line) {
            i += 1;
            out.push(Block::Heading { level, inlines: cx.inlines(text, i == lines.len()) });
            continue;
        }
        if rule(line) { out.push(Block::Rule); i += 1; continue; }
        if rest.starts_with('>') {
            let mut inner: Vec<&str> = Vec::new();
            while i < lines.len() && !is_blank(lines[i]) {
                let (ind, rest) = indent(lines[i]);
                if ind <= 3 && rest.starts_with('>') {
                    let r = &rest[1..];
                    inner.push(r.strip_prefix(' ').unwrap_or(r));
                } else if inner.last().is_some_and(|l| !is_blank(l)) && !interrupts(lines[i]) {
                    inner.push(lines[i]); // a lazy continuation
                } else { break; }
                i += 1;
            }
            let alert = inner.first().and_then(|l| Alert::marked(l));
            let body = if alert.is_some() { &inner[1..] } else { &inner[..] };
            out.push(Block::Quote { alert, blocks: blocks(body, Cx { tail: cx.tail && i == lines.len(), ..cx }) });
            continue;
        }
        // A footnote's definition: its first line, then the lines indented
        // under it (blank lines between) and lazy continuations.
        if let Some((label, first)) = footnote_def(line) {
            let mut body: Vec<&str> = alloc::vec![first];
            i += 1;
            while i < lines.len() {
                let line = lines[i];
                if is_blank(line) {
                    let next = lines[i + 1..].iter().position(|l| !is_blank(l)).map(|p| i + 1 + p);
                    match next { Some(n) if indent(lines[n]).0 >= 4 => { body.push(""); i += 1; continue; } _ => break }
                }
                if indent(line).0 >= 4 { body.push(dedent(line, 4)); i += 1; continue; }
                if body.last().is_some_and(|l| !is_blank(l)) && !interrupts(line) && footnote_def(line).is_none() { body.push(line.trim_start()); i += 1; continue; }
                break;
            }
            out.push(Block::Footnote { label: label.to_string(), blocks: blocks(&body, Cx { tail: cx.tail && i == lines.len(), ..cx }) });
            continue;
        }
        if let Some((start, mark, _, _)) = marker(line) {
            let (list, next) = list(lines, i, start, mark, cx);
            out.push(list);
            i = next;
            continue;
        }
        // A table: a row, then its delimiter row with as many cells.
        if line.contains('|') && i + 1 < lines.len() {
            if let Some(align) = delimiter_row(lines[i + 1]) {
                let head = table_row(line);
                if head.len() == align.len() {
                    let cols = align.len();
                    let cell = |cells: &[&str], c: usize| cx.inlines(cells.get(c).copied().unwrap_or(""), false);
                    let head = (0..cols).map(|c| cell(&head, c)).collect();
                    i += 2;
                    let mut rows = Vec::new();
                    while i < lines.len() && !is_blank(lines[i]) && !interrupts(lines[i]) {
                        let cells = table_row(lines[i]);
                        rows.push((0..cols).map(|c| cell(&cells, c)).collect());
                        i += 1;
                    }
                    out.push(Block::Table { head, align, rows });
                    continue;
                }
            }
        }
        // A paragraph: to a blank line or a block that interrupts it; a
        // setext underline makes it a heading.
        let mut text: Vec<&str> = alloc::vec![rest];
        i += 1;
        let mut level = None;
        while i < lines.len() && !is_blank(lines[i]) {
            let (ind, r) = indent(lines[i]);
            if ind <= 3 && !r.is_empty() {
                let t = r.trim_end();
                if t.chars().all(|c| c == '=') { level = Some(1); i += 1; break; }
                if t.chars().all(|c| c == '-') { level = Some(2); i += 1; break; }
            }
            if interrupts(lines[i]) { break; }
            text.push(r);
            i += 1;
        }
        let joined = text.join("\n");
        let last = i == lines.len();
        match level {
            Some(level) => out.push(Block::Heading { level, inlines: cx.inlines(joined.trim(), last) }),
            None => out.push(Block::Paragraph(cx.inlines(joined.trim_end(), last))),
        }
    }
    out
}

/// The list starting at line `i` (numbered from `start`, or bulleted with
/// `mark`), and the line after it.
fn list(lines: &[&str], mut i: usize, start: Option<u32>, mark: char, cx: Cx<'_>) -> (Block, usize) {
    let mut items = Vec::new();
    while i < lines.len() {
        let Some((number, m, content, first)) = marker(lines[i]) else { break };
        if m != mark || number.is_some() != start.is_some() { break; }
        // The item's lines: its first less its marker, then those indented
        // past the marker, blank lines between, and lazy continuations.
        let mut body: Vec<&str> = alloc::vec![first];
        i += 1;
        while i < lines.len() {
            let line = lines[i];
            if is_blank(line) {
                // A blank line stays inside only if more of the item follows.
                let next = lines[i + 1..].iter().position(|l| !is_blank(l)).map(|p| i + 1 + p);
                match next { Some(n) if indent(lines[n]).0 >= content => { body.push(""); i += 1; continue; } _ => break }
            }
            if indent(line).0 >= content { body.push(dedent(line, content)); i += 1; continue; }
            // A lazy continuation of the item's paragraph.
            if body.last().is_some_and(|l| !is_blank(l)) && !interrupts(line) && marker(line).is_none() { body.push(line.trim_start()); i += 1; continue; }
            break;
        }
        // Blank lines may part items of one list.
        let mut gap = 0;
        while i + gap < lines.len() && is_blank(lines[i + gap]) { gap += 1; }
        let continues = i + gap < lines.len() && marker(lines[i + gap]).is_some_and(|(n, m, _, _)| m == mark && n.is_some() == start.is_some());
        // A task's box.
        let mut task = None;
        if let Some(first) = body.first_mut() {
            for (pre, done) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
                if let Some(rest) = first.strip_prefix(pre) { task = Some(done); *first = rest; break; }
            }
        }
        items.push(Item { task, blocks: blocks(&body, Cx { tail: cx.tail && i == lines.len(), ..cx }) });
        if continues { i += gap; } else { break; }
    }
    (Block::List { start, items }, i)
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(|n| n.is_ascii_punctuation()) { out.push(chars.next().unwrap()); } else { out.push(c); }
    }
    out
}

/// The inlines of `text` (a paragraph's or a heading's), as [`parse`]
/// reads them (no footnotes are defined).
pub fn inlines(text: &str) -> Vec<Inline> {
    Cx { options: Options::default(), footnotes: &[], tail: false }.inlines(text, false)
}

/// Adjacent texts joined.
fn merge(list: Vec<Inline>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    for inline in list {
        match (out.last_mut(), inline) {
            (Some(Inline::Text(a)), Inline::Text(b)) => a.push_str(&b),
            (_, inline) => out.push(inline),
        }
    }
    out
}

/// The inline parser over `text`. `partial`: `text` ends the document,
/// and what it leaves open is closed ([`Options::close_partial`]).
struct Inlines<'t, 'a> { text: &'t str, at: usize, cx: Cx<'a>, partial: bool }

impl<'t> Inlines<'t, '_> {
    fn rest(&self) -> &'t str { &self.text[self.at..] }

    /// The inlines of `text` inside this one (a link's label).
    fn inner(&self, text: &str) -> Vec<Inline> { self.cx.inlines(text, false) }

    /// Inlines up to `until` (a closing delimiter) or the end; whether it
    /// found `until`.
    fn run(&mut self, out: &mut Vec<Inline>, until: Option<&str>) -> bool {
        let mut text = String::new();
        let flush = |text: &mut String, out: &mut Vec<Inline>| if !text.is_empty() { out.push(Inline::Text(core::mem::take(text))); };
        while self.at < self.text.len() {
            let rest = self.rest();
            if let Some(close) = until {
                if rest.starts_with(close) && self.closes(close) {
                    flush(&mut text, out);
                    self.at += close.len();
                    return true;
                }
            }
            let c = rest.chars().next().unwrap();
            match c {
                '\\' => {
                    let next = rest[1..].chars().next();
                    match next {
                        Some(n) if n.is_ascii_punctuation() => { text.push(n); self.at += 1 + n.len_utf8(); }
                        Some('\n') => { flush(&mut text, out); out.push(Inline::Break); self.at += 2; }
                        _ => { text.push('\\'); self.at += 1; }
                    }
                }
                '\n' => {
                    // Two trailing spaces make a hard break; else a soft one, a
                    // space (or a break, with `soft_break_as_hard_break`).
                    if text.ends_with("  ") || self.cx.options.soft_break_as_hard_break { let t = text.trim_end().len(); text.truncate(t); flush(&mut text, out); out.push(Inline::Break); }
                    else { let t = text.trim_end().len(); text.truncate(t); text.push(' '); }
                    self.at += 1;
                    let skip = self.rest().len() - self.rest().trim_start_matches([' ', '\t']).len();
                    self.at += skip;
                }
                '`' => {
                    let n = rest.chars().take_while(|c| *c == '`').count();
                    let ticks = &rest[..n];
                    let after = &rest[n..];
                    // The closing run of exactly as many backticks.
                    let mut search = 0;
                    let mut found = None;
                    while let Some(p) = after[search..].find(ticks) {
                        let p = search + p;
                        let run = after[p..].chars().take_while(|c| *c == '`').count();
                        if run == n { found = Some(p); break; }
                        search = p + run;
                    }
                    match found {
                        Some(p) => {
                            flush(&mut text, out);
                            let mut code = after[..p].replace('\n', " ");
                            if code.len() > 1 && code.starts_with(' ') && code.ends_with(' ') && !code.trim().is_empty() { code = code[1..code.len() - 1].to_string(); }
                            out.push(Inline::Code(code));
                            self.at += n + p + n;
                        }
                        // Still streaming in: code to the end.
                        None if self.partial && !after.is_empty() => {
                            flush(&mut text, out);
                            out.push(Inline::Code(after.replace('\n', " ")));
                            self.at = self.text.len();
                        }
                        None => { text.push_str(ticks); self.at += n; }
                    }
                }
                '!' if rest.starts_with("![") => {
                    if let Some((label, url, len)) = link_at(&rest[1..]) {
                        flush(&mut text, out);
                        out.push(Inline::Image { url, alt: plain(&self.inner(label)) });
                        self.at += 1 + len;
                    } else if let Some(label) = self.partial.then(|| partial_link(&rest[1..])).flatten() {
                        // A picture whose address is still arriving: its words.
                        flush(&mut text, out);
                        out.push(Inline::Text(plain(&self.inner(label))));
                        self.at = self.text.len();
                    } else { text.push('!'); self.at += 1; }
                }
                '[' => {
                    if let Some((label, len)) = footnote_ref(rest).filter(|(l, _)| self.cx.footnotes.iter().any(|f| f.eq_ignore_ascii_case(l))) {
                        flush(&mut text, out);
                        out.push(Inline::FootnoteRef(label.to_string()));
                        self.at += len;
                    } else if let Some((label, url, len)) = link_at(rest) {
                        flush(&mut text, out);
                        out.push(Inline::Link { url, children: self.inner(label) });
                        self.at += len;
                    } else if let Some(label) = self.partial.then(|| partial_link(rest)).flatten() {
                        // A link whose address is still arriving: its words,
                        // not yet a link (to nowhere).
                        flush(&mut text, out);
                        out.extend(self.inner(label));
                        self.at = self.text.len();
                    } else { text.push('['); self.at += 1; }
                }
                '<' => {
                    let end = rest.find('>');
                    let inner = end.map(|e| &rest[1..e]);
                    match inner.filter(|u| (u.contains("://") || u.starts_with("mailto:")) && !u.contains(char::is_whitespace)) {
                        Some(url) => { flush(&mut text, out); out.push(Inline::Link { url: url.to_string(), children: alloc::vec![Inline::Text(url.to_string())] }); self.at += url.len() + 2; }
                        None => { text.push('<'); self.at += 1; }
                    }
                }
                '*' | '_' | '~' => {
                    let n = rest.chars().take_while(|x| *x == c).count();
                    let delim: &str = match (c, n) {
                        ('~', 1) => "~",
                        ('~', 2) => "~~",
                        ('~', _) => { text.push_str(&rest[..n]); self.at += n; continue; }
                        (_, n) if n >= 2 => if c == '*' { "**" } else { "__" },
                        _ => if c == '*' { "*" } else { "_" },
                    };
                    if self.opens(delim) {
                        let save = self.at;
                        self.at += delim.len();
                        let mut inner = Vec::new();
                        if self.run(&mut inner, Some(delim)) && !inner.is_empty() {
                            flush(&mut text, out);
                            let inner = merge(inner);
                            out.push(match delim { "~" | "~~" => Inline::Strike(inner), "**" | "__" => Inline::Strong(inner), _ => Inline::Emphasis(inner) });
                            continue;
                        }
                        self.at = save;
                    }
                    text.push_str(&rest[..n]);
                    self.at += n;
                }
                _ => { text.push(c); self.at += c.len_utf8(); }
            }
        }
        flush(&mut text, out);
        // At the end of a document still streaming in, what is open closes.
        until.is_none() || self.partial
    }

    /// Whether `delim` at the cursor can open: followed by a non-space,
    /// and for `_` not inside a word.
    fn opens(&self, delim: &str) -> bool {
        let after = self.rest()[delim.len()..].chars().next();
        if after.is_none_or(char::is_whitespace) { return false; }
        if delim.starts_with('_') && self.text[..self.at].chars().last().is_some_and(char::is_alphanumeric) { return false; }
        true
    }

    /// Whether `delim` at the cursor can close: after a non-space, and for
    /// `_` not inside a word.
    fn closes(&self, delim: &str) -> bool {
        let before = self.text[..self.at].chars().last();
        if before.is_none_or(char::is_whitespace) { return false; }
        // Tildes close only a run as long as the one they opened.
        if delim.starts_with('~') && self.rest().chars().take_while(|c| *c == '~').count() != delim.len() { return false; }
        if delim.starts_with('_') && self.rest()[delim.len()..].chars().next().is_some_and(char::is_alphanumeric) { return false; }
        true
    }
}

/// A footnote reference at the start of `text` (`[^label]`, not a
/// definition's `[^label]:`): its label and how long it is.
fn footnote_ref(text: &str) -> Option<(&str, usize)> {
    let inner = text.strip_prefix("[^")?;
    let end = inner.find(']')?;
    let label = &inner[..end];
    if label.is_empty() || label.contains(char::is_whitespace) || inner[end + 1..].starts_with(':') { return None; }
    Some((label, 2 + end + 1))
}

/// A link at the start of `text` whose address has not all arrived
/// (`[label](htt`, to the end): its label.
fn partial_link(text: &str) -> Option<&str> {
    let mut depth = 0;
    for (i, c) in text.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => { depth -= 1; if depth == 0 { return text[i + 1..].strip_prefix('(').filter(|a| !a.contains(')')).map(|_| &text[1..i]); } }
            _ => {}
        }
    }
    None
}

/// A link at the start of `text` (`[label](url "title")`): its label, its
/// address and how long it is.
fn link_at(text: &str) -> Option<(&str, String, usize)> {
    let mut depth = 0;
    let mut close = None;
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        if escaped { escaped = false; continue; }
        match c {
            '\\' => escaped = true,
            '[' => depth += 1,
            ']' => { depth -= 1; if depth == 0 { close = Some(i); break; } }
            '`' => {}
            _ => {}
        }
    }
    let close = close?;
    let after = &text[close + 1..];
    let inner = after.strip_prefix('(')?;
    let end = inner.find(')')?;
    let target = inner[..end].trim();
    let url = match target.strip_prefix('<') {
        Some(t) => t.split('>').next().unwrap_or(""),
        None => target.split_whitespace().next().unwrap_or(""),
    };
    Some((&text[1..close], unescape(url), close + 1 + 1 + end + 1))
}

/// The texts of `blocks`' runs, in document order: each heading's,
/// paragraph's, table cell's and code block's ([`Point`]'s `run` counts
/// them).
pub fn runs(blocks: &[Block]) -> Vec<String> {
    fn walk(blocks: &[Block], out: &mut Vec<String>) {
        for block in blocks {
            match block {
                Block::Heading { inlines, .. } | Block::Paragraph(inlines) => out.push(plain(inlines)),
                Block::Code { text, .. } => out.push(text.clone()),
                Block::Quote { blocks, .. } | Block::Footnote { blocks, .. } => walk(blocks, out),
                Block::List { items, .. } => for item in items { walk(&item.blocks, out) },
                Block::Rule => {}
                Block::Table { head, rows, .. } => out.extend(head.iter().chain(rows.iter().flatten()).map(|cell| plain(cell))),
            }
        }
    }
    let mut out = Vec::new();
    walk(blocks, &mut out);
    out
}

/// A place in a document's text: a run (each block of text, in document
/// order: a heading, a paragraph, a table's cell, a code block) and a byte
/// offset into it. Text arriving at the document's end moves no place
/// before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Point {
    /// The run, counted from 0 in document order.
    pub run: usize,
    /// The byte in it.
    pub offset: usize,
}

impl Point {
    /// The place `offset` bytes into run `run`.
    pub fn new(run: usize, offset: usize) -> Self { Point { run, offset } }
}

/// Text selected in a document, across its runs: where the selection
/// started (its anchor) and where it reaches (its head, which a drag
/// moves). The kit's [`Markdown`](crate::rx::components::Markdown) keeps
/// one, which a drag over its words sets.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Selection {
    ends: Option<(Point, Point)>,
    text: Option<String>,
}

impl Selection {
    /// Nothing selected.
    pub fn new() -> Self { Selection::default() }

    /// A press at `at`: the anchor and the head, nothing selected yet.
    pub fn begin(&mut self, at: Point) { self.ends = Some((at, at)); }

    /// The head moved to `to` (a drag): what lies between it and the
    /// anchor is selected. Nothing, before a [`begin`](Self::begin).
    pub fn extend(&mut self, to: Point) {
        if let Some((_, head)) = &mut self.ends { *head = to; }
    }

    /// Selects from `anchor` to `head` (in either order).
    pub fn select(&mut self, anchor: Point, head: Point) { self.ends = Some((anchor, head)); }

    /// Selects `range` of run `run` (a word, on a double click:
    /// [`editing::word_range_at`](crate::editing::word_range_at)).
    pub fn select_in_run(&mut self, run: usize, range: Range<usize>) { self.select(Point::new(run, range.start), Point::new(run, range.end)); }

    /// Selects nothing.
    pub fn clear(&mut self) { *self = Selection::default(); }

    /// Whether nothing is selected: never begun, cleared, or a press that
    /// never moved.
    pub fn is_empty(&self) -> bool { self.range().is_none() }

    /// The selection's start and end, in document order, whichever way
    /// it was dragged; `None` when it is empty.
    pub fn range(&self) -> Option<(Point, Point)> {
        let (a, b) = self.ends?;
        (a != b).then(|| (a.min(b), a.max(b)))
    }

    /// The bytes selected in run `run`, `len` bytes long: all of a run
    /// between the ends, from or to the offset in a run at an end, an
    /// offset past the run clamped to its end; `None` when none of it is.
    pub fn range_in_run(&self, run: usize, len: usize) -> Option<Range<usize>> {
        let (start, end) = self.range()?;
        if run < start.run || run > end.run { return None; }
        let from = if run == start.run { start.offset.min(len) } else { 0 };
        let to = if run == end.run { end.offset.min(len) } else { len };
        (from < to).then_some(from..to)
    }

    /// The selected text of `runs` (each run's number and text, in
    /// document order), one line for each run it covers. A run missing
    /// from `runs` adds nothing; an offset inside a character takes in
    /// the whole character. `None` when nothing is selected.
    pub fn selected_text<'t>(&self, runs: impl IntoIterator<Item = (usize, &'t str)>) -> Option<String> {
        self.range()?;
        let parts: Vec<&str> = runs.into_iter().filter_map(|(run, text)| {
            let range = self.range_in_run(run, text.len())?;
            Some(&text[floor_char(text, range.start)..ceil_char(text, range.end)])
        }).collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    }

    /// The selected text as the document last read it
    /// ([`remember`](Self::remember)): what a copy puts on the clipboard.
    /// The document reads it again after each change to the selection.
    pub fn text(&self) -> Option<&str> { self.text.as_deref() }

    /// Keeps `text` as the selected text ([`text`](Self::text)).
    pub fn remember(&mut self, text: Option<String>) { self.text = text; }
}

/// `at` on the character boundary at or before it.
fn floor_char(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) { at -= 1; }
    at
}

/// `at` on the character boundary at or after it.
fn ceil_char(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) { at += 1; }
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use Inline::*;

    fn t(s: &str) -> Inline { Text(s.to_string()) }

    #[test]
    fn headings_paragraphs_and_rules() {
        assert_eq!(parse("# One\n\nSome *text*\nwraps.\n\n---\n## Two ##"), vec![
            Block::Heading { level: 1, inlines: vec![t("One")] },
            Block::Paragraph(vec![t("Some "), Emphasis(vec![t("text")]), t(" wraps.")]),
            Block::Rule,
            Block::Heading { level: 2, inlines: vec![t("Two")] },
        ]);
        assert_eq!(parse("Title\n===\nSub\n---"), vec![Block::Heading { level: 1, inlines: vec![t("Title")] }, Block::Heading { level: 2, inlines: vec![t("Sub")] }]);
        assert_eq!(parse("#no space"), vec![Block::Paragraph(vec![t("#no space")])], "a heading needs its space");
    }

    #[test]
    fn inline_marks() {
        assert_eq!(inlines("**bold** and _it_ and ~~gone~~ and `a*b`"), vec![
            Strong(vec![t("bold")]), t(" and "), Emphasis(vec![t("it")]), t(" and "), Strike(vec![t("gone")]), t(" and "), Code("a*b".into()),
        ]);
        assert_eq!(inlines("**bold *both***"), vec![Strong(vec![t("bold "), Emphasis(vec![t("both")])])]);
        assert_eq!(inlines("snake_case_name"), vec![t("snake_case_name")], "no emphasis inside a word");
        assert_eq!(inlines("2 * 3 * 4"), vec![t("2 * 3 * 4")], "a spaced star is a star");
        assert_eq!(inlines("\\*not\\*"), vec![t("*not*")]);
        assert_eq!(inlines("``a ` b``"), vec![Code("a ` b".into())]);
        assert_eq!(inlines("**open"), vec![t("**open")], "an unclosed mark stays text");
    }

    #[test]
    fn links_images_and_breaks() {
        assert_eq!(inlines("see [the *docs*](https://x.dev \"t\") or <https://y.dev>"), vec![
            t("see "), Link { url: "https://x.dev".into(), children: vec![t("the "), Emphasis(vec![t("docs")])] },
            t(" or "), Link { url: "https://y.dev".into(), children: vec![t("https://y.dev")] },
        ]);
        assert_eq!(inlines("![a cat](cat.png)"), vec![Image { url: "cat.png".into(), alt: "a cat".into() }]);
        assert_eq!(inlines("[not a link]"), vec![t("[not a link]")]);
        assert_eq!(inlines("one  \ntwo\nthree"), vec![t("one"), Break, t("two three")]);
    }

    #[test]
    fn code_blocks() {
        assert_eq!(parse("```rust\nfn main() {}\n```\nafter"), vec![
            Block::Code { language: Some("rust".into()), text: "fn main() {}".into(), closed: true }, Block::Paragraph(vec![t("after")]),
        ]);
        assert_eq!(parse("```\nstill\nstreaming"), vec![Block::Code { language: None, text: "still\nstreaming".into(), closed: false }], "an open fence runs to the end");
        assert_eq!(parse("    indented\n    code\n\npara"), vec![Block::Code { language: None, text: "indented\ncode".into(), closed: true }, Block::Paragraph(vec![t("para")])]);
    }

    #[test]
    fn lists_nest_and_take_tasks() {
        let item = |s: &str| Item { task: None, blocks: vec![Block::Paragraph(vec![t(s)])] };
        assert_eq!(parse("- a\n- b\n  - c\n- d"), vec![Block::List { start: None, items: vec![
            item("a"),
            Item { task: None, blocks: vec![Block::Paragraph(vec![t("b")]), Block::List { start: None, items: vec![item("c")] }] },
            item("d"),
        ] }]);
        assert_eq!(parse("3. three\n4. four"), vec![Block::List { start: Some(3), items: vec![item("three"), item("four")] }]);
        assert_eq!(parse("- [ ] todo\n- [x] done"), vec![Block::List { start: None, items: vec![
            Item { task: Some(false), blocks: vec![Block::Paragraph(vec![t("todo")])] },
            Item { task: Some(true), blocks: vec![Block::Paragraph(vec![t("done")])] },
        ] }]);
        assert_eq!(parse("- a\n\n- b"), vec![Block::List { start: None, items: vec![item("a"), item("b")] }], "a blank line between items keeps one list");
        assert_eq!(parse("text\n- item"), vec![Block::Paragraph(vec![t("text")]), Block::List { start: None, items: vec![item("item")] }], "a bullet interrupts a paragraph");
        assert_eq!(parse("year\n2024. was"), vec![Block::Paragraph(vec![t("year 2024. was")])], "a number other than 1 does not");
    }

    #[test]
    fn quotes_and_tables() {
        assert_eq!(parse("> quoted\nlazy\n> # head"), vec![Block::Quote { alert: None, blocks: vec![
            Block::Paragraph(vec![t("quoted lazy")]), Block::Heading { level: 1, inlines: vec![t("head")] },
        ] }]);
        assert_eq!(parse("| a | b |\n|:--|--:|\n| 1 | `x|y` |\n| 2 |"), vec![Block::Table {
            head: vec![vec![t("a")], vec![t("b")]],
            align: vec![Align::Left, Align::Right],
            rows: vec![vec![vec![t("1")], vec![Code("x|y".into())]], vec![vec![t("2")], vec![]]],
        }]);
    }

    #[test]
    fn plain_text_drops_marks() {
        assert_eq!(plain(&inlines("a **b** [c](u) `d`")), "a b c d");
    }
}
