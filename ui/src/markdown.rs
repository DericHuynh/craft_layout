//! Markdown parsed into blocks and inlines, for the kit's
//! [`Markdown`](crate::rx::components::Markdown).
//!
//! The CommonMark most documents use, with GitHub's tables, task lists and
//! strikethrough: ATX and setext headings, paragraphs with hard and soft
//! breaks, fenced and indented code, block quotes, ordered and bullet
//! lists (nested, loose or tight), thematic breaks; and inline code,
//! emphasis, strong emphasis, strikethrough, links, images, autolinks and
//! backslash escapes. HTML is kept as text. A fence left open runs to the
//! end, so a document still streaming in reads as it will once complete.
//!
//! The parser is a pure function of the text (`parse`), so a view keyed on
//! its blocks rebuilds only the blocks that changed.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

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
        /// The language its fence named (`rust` in ```` ```rust ````).
        language: Option<String>,
        /// Its lines.
        text: String,
    },
    /// A block quote.
    Quote(Vec<Block>),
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
    /// Struck through (`~~x~~`).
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
    /// A hard line break.
    Break,
}

/// The blocks of `source`.
pub fn parse(source: &str) -> Vec<Block> {
    let lines: Vec<&str> = source.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    blocks(&lines)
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

fn blocks(lines: &[&str]) -> Vec<Block> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if is_blank(line) { i += 1; continue; }
        let (ind, rest) = indent(line);
        // Fenced code: to its closing fence, or the end.
        if let Some((c, n, info)) = fence(line) {
            let language = info.split_whitespace().next().map(|l| unescape(l));
            let mut text = String::new();
            i += 1;
            while i < lines.len() {
                if let Some((c2, n2, info2)) = fence(lines[i]) { if c2 == c && n2 >= n && info2.is_empty() { i += 1; break; } }
                text.push_str(dedent(lines[i], ind));
                text.push('\n');
                i += 1;
            }
            text.pop();
            out.push(Block::Code { language, text });
            continue;
        }
        // Indented code.
        if ind >= 4 {
            let mut code: Vec<&str> = Vec::new();
            while i < lines.len() && (indent(lines[i]).0 >= 4 || is_blank(lines[i])) { code.push(dedent(lines[i], 4)); i += 1; }
            while code.last().is_some_and(|l| is_blank(l)) { code.pop(); }
            out.push(Block::Code { language: None, text: code.join("\n") });
            continue;
        }
        if let Some((level, text)) = heading(line) {
            out.push(Block::Heading { level, inlines: inlines(text) });
            i += 1;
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
            out.push(Block::Quote(blocks(&inner)));
            continue;
        }
        if let Some((start, mark, _, _)) = marker(line) {
            let (list, next) = list(lines, i, start, mark);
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
                    let cell = |cells: &[&str], c: usize| inlines(cells.get(c).copied().unwrap_or(""));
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
        match level {
            Some(level) => out.push(Block::Heading { level, inlines: inlines(joined.trim()) }),
            None => out.push(Block::Paragraph(inlines(joined.trim_end()))),
        }
    }
    out
}

/// The list starting at line `i` (numbered from `start`, or bulleted with
/// `mark`), and the line after it.
fn list(lines: &[&str], mut i: usize, start: Option<u32>, mark: char) -> (Block, usize) {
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
        items.push(Item { task, blocks: blocks(&body) });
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

/// The inlines of `text` (a paragraph's or a heading's).
pub fn inlines(text: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    Inlines { text, at: 0 }.run(&mut out, None);
    merge(out)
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

struct Inlines<'t> { text: &'t str, at: usize }

impl<'t> Inlines<'t> {
    fn rest(&self) -> &'t str { &self.text[self.at..] }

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
                    // Two trailing spaces make a hard break; else a soft one, a space.
                    if text.ends_with("  ") { let t = text.trim_end().len(); text.truncate(t); flush(&mut text, out); out.push(Inline::Break); }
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
                        None => { text.push_str(ticks); self.at += n; }
                    }
                }
                '!' if rest.starts_with("![") => {
                    if let Some((label, url, len)) = link_at(&rest[1..]) {
                        flush(&mut text, out);
                        out.push(Inline::Image { url, alt: plain(&inlines(label)) });
                        self.at += 1 + len;
                    } else { text.push('!'); self.at += 1; }
                }
                '[' => {
                    if let Some((label, url, len)) = link_at(rest) {
                        flush(&mut text, out);
                        out.push(Inline::Link { url, children: inlines(label) });
                        self.at += len;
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
                        ('~', n) if n >= 2 => "~~",
                        ('~', _) => { text.push('~'); self.at += 1; continue; }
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
                            out.push(match delim { "~~" => Inline::Strike(inner), "**" | "__" => Inline::Strong(inner), _ => Inline::Emphasis(inner) });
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
        until.is_none()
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
        if delim.starts_with('_') && self.rest()[delim.len()..].chars().next().is_some_and(char::is_alphanumeric) { return false; }
        true
    }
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
            Block::Code { language: Some("rust".into()), text: "fn main() {}".into() }, Block::Paragraph(vec![t("after")]),
        ]);
        assert_eq!(parse("```\nstill\nstreaming"), vec![Block::Code { language: None, text: "still\nstreaming".into() }], "an open fence runs to the end");
        assert_eq!(parse("    indented\n    code\n\npara"), vec![Block::Code { language: None, text: "indented\ncode".into() }, Block::Paragraph(vec![t("para")])]);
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
        assert_eq!(parse("> quoted\nlazy\n> # head"), vec![Block::Quote(vec![
            Block::Paragraph(vec![t("quoted lazy")]), Block::Heading { level: 1, inlines: vec![t("head")] },
        ])]);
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
