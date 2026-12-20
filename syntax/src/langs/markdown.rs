//! Markdown's blocks (CommonMark with GitHub's tables and task lists):
//! headings, paragraphs, fenced and indented code, block quotes, lists,
//! thematic breaks and tables. Node kinds as tree-sitter-markdown's; the
//! text inside a block is an `inline` node (or a `pipe_table_cell`), which
//! [`super::markdown_inline`] parses, as an injection.
//!
//! The lexer is context-free, so the line structure is in the tokens:
//! - A block's marker (`#`, `>`, `-`, `1.`, a fence, ...) is a token only
//!   at the start of a line (past spaces); the text scanner will not
//!   start where one is.
//! - A line break is a token whose kind says what the next line is: blank,
//!   plain text (and how far indented), a block marker, a list item, a
//!   quote, a table's head (a delimiter row follows it) or a setext
//!   underline. Each block's rule then knows from one token whether the
//!   next line continues it.
//! - A fence's info string and its code are on-demand tokens
//!   ([`Grammar::on_demand`]): the code runs to the closing fence of the
//!   same character and at least the same length (lengths 3, 4 and 5 or
//!   more are told apart).
//!
//! Where the grammars differ:
//! - Lists are flat: a nested list's items are items of the outer list
//!   (the marker's indentation is not kept). An item's later blocks are
//!   those indented at least two columns, after a blank line or a block
//!   marker.
//! - A block quote holds paragraphs only: markers after `>` are text.
//! - Indented code that a blank line splits is two blocks.
//! - No HTML blocks or link reference definitions: they are paragraphs.
//! - A table's delimiter row is one token (no cells).
//! - A fence opened on the last line, with no line after it, is an error.
//! - A table needs a line break before it: the document's first line is
//!   a paragraph.

use crate::grammar::*;
use crate::scan::Cur;
use crate::{choice, seq, Language};
use alloc::format;
use alloc::sync::Arc;
use alloc::vec::Vec;

/// The marker kinds, as [`line_marker`] tells them.
const RULE: u8 = 13;
const SETEXT_H1: u8 = 14;
const SETEXT_H2: u8 = 15;
const QUOTE: u8 = 7;
/// A fence's kind: 16 to 18 backticks of 3, 4, 5+; 19 to 21 tildes.
const FENCE: u8 = 16;

/// The line-break kinds, by what the next line is.
const NL_BLANK: u8 = 0;
const NL_SOFT: u8 = 1;
const NL_SOFT_IN: u8 = 2;
const NL_SOFT_CODE: u8 = 3;
const NL_BREAK: u8 = 4;
const NL_BREAK_IN: u8 = 5;
const NL_ITEM: u8 = 6;
const NL_QUOTE: u8 = 7;
const NL_TABLE: u8 = 8;
const NL_SETEXT: u8 = 9;

/// The fence tokens' names, by kind from [`FENCE`].
const FENCES: [&str; 6] = ["_fence_bt3", "_fence_bt4", "_fence_bt5", "_fence_tl3", "_fence_tl4", "_fence_tl5"];

/// The grammar.
pub fn grammar() -> Grammar {
    let mut g = Grammar::new("markdown");
    let soft = || choice![s("_soft"), s("_soft_in"), s("_soft_code")];
    // Every token a line of text may hold.
    // (A task box follows a list marker only, so it is never text.)
    let tok = || choice![s("_text"), "|", s("pipe_table_delimiter_row"), s("setext_h1_underline")];
    let cell_tok = || choice![s("_text"), s("pipe_table_delimiter_row"), s("setext_h1_underline")];
    let mut fenced = Vec::new();
    for (k, open) in FENCES.iter().enumerate() {
        // A fence closes with one of its character, as long or longer.
        let base = if k < 3 { 0 } else { 3 };
        let close: Vec<Rule> = (k..base + 3).map(|j| alias(s(FENCES[j]), "fenced_code_block_delimiter")).collect();
        let open_name = format!("_content_open{k}");
        let closed_name = format!("_content{k}");
        fenced.push(seq![
            alias(s(open), "fenced_code_block_delimiter"), opt(s("info_string")),
            choice![
                seq![alias(s(&closed_name), "code_fence_content"), choice(close)],
                alias(s(&open_name), "code_fence_content")
            ]
        ]);
    }
    let headings: Vec<Rule> = (1..=6).map(|n| s(&format!("atx_h{n}_marker"))).collect();
    g.rule("document", seq![opt(s("_first")), repeat(s("_part"))])
        // The first block has no line break before it.
        .rule("_first", choice![
            s("_paragraph_like"), s("_marked"), s("block_quote"), s("list"),
            alias(s("setext_h2_underline"), "thematic_break")
        ])
        .rule("_part", choice![
            s("_blank"),
            seq![choice![s("_soft"), s("_soft_in")], s("_paragraph_like")],
            seq![s("_soft_code"), s("indented_code_block")],
            seq![choice![s("_break"), s("_break_in")], s("_marked")],
            seq![s("_quote"), s("block_quote")],
            seq![s("_item"), s("list")],
            seq![s("_table"), s("pipe_table")],
            seq![s("_setext"), choice![alias(s("setext_h2_underline"), "thematic_break"), s("_paragraph_like")]]
        ])
        .rule("_marked", choice![s("atx_heading"), s("fenced_code_block"), s("thematic_break")])
        .rule("_paragraph_like", choice![s("paragraph"), s("setext_heading")])
        .rule("paragraph", s("inline"))
        .rule("inline", s("_lines"))
        // Lines joined by soft breaks; a break continues them rather than
        // ending them.
        .rule("_lines", choice![s("_line"), prec(1, seq![s("_lines"), soft(), s("_line")])])
        .rule("_line", repeat1(tok()))
        .rule("setext_heading", prec(1, seq![
            field("heading_content", s("paragraph")), s("_setext"),
            choice![s("setext_h1_underline"), s("setext_h2_underline")]
        ]))
        .rule("atx_heading", seq![choice(headings), opt(field("heading_content", s("heading_inline")))])
        .rule_as("heading_inline", "inline", s("_line"))
        .rule("info_string", choice![seq![s("language"), opt(s("_info_rest"))], s("_info_rest")])
        .rule("fenced_code_block", choice(fenced))
        .rule("indented_code_block", s("_code_lines"))
        .rule("_code_lines", choice![s("_line"), prec(1, seq![s("_code_lines"), s("_soft_code"), s("_line")])])
        .rule("block_quote", s("_quote_lines"))
        .rule("_quote_lines", choice![
            seq![s("block_quote_marker"), opt(s("paragraph"))],
            prec(1, seq![s("_quote_lines"), s("_quote"), s("block_quote_marker"), opt(s("paragraph"))])
        ])
        .rule("list", s("_items"))
        .rule("_items", choice![s("list_item"), prec(1, seq![s("_items"), s("_item"), s("list_item")])])
        .rule("list_item", s("_item_parts"))
        .rule("_item_parts", choice![
            seq![
                choice![s("list_marker_minus"), s("list_marker_plus"), s("list_marker_star"), s("list_marker_dot"), s("list_marker_parenthesis")],
                opt(choice![s("task_list_marker_checked"), s("task_list_marker_unchecked")]),
                opt(s("_paragraph_like"))
            ],
            // Blank lines, then blocks indented under the marker.
            prec(1, seq![s("_item_parts"), choice![
                s("_blank"),
                seq![choice![s("_soft_in"), s("_soft_code")], s("_paragraph_like")],
                seq![s("_break_in"), s("_marked")]
            ]])
        ])
        .rule("pipe_table", prec_dynamic(1, s("_table_rows")))
        .rule("_table_rows", choice![
            seq![s("pipe_table_header"), soft(), s("pipe_table_delimiter_row")],
            prec(1, seq![s("_table_rows"), soft(), s("pipe_table_row")])
        ])
        .rule("pipe_table_header", s("_row"))
        .rule("pipe_table_row", s("_row"))
        .rule("_row", choice![s("pipe_table_cell"), seq![opt(s("pipe_table_cell")), repeat1(seq!["|", opt(s("pipe_table_cell"))])]])
        .rule("pipe_table_cell", repeat1(cell_tok()))
        .tokens(SCANNERS)
        .on_demand(&ON_DEMAND)
        .whitespace(|b| matches!(b, b' ' | b'\t' | b'\r'))
        .skeleton(&[], &[], 0, &["_blank"]);
    g
}

/// The tokens the parser scans for where its state asks.
const ON_DEMAND: [&str; 14] = [
    "language", "_info_rest",
    "_content0", "_content1", "_content2", "_content3", "_content4", "_content5",
    "_content_open0", "_content_open1", "_content_open2", "_content_open3", "_content_open4", "_content_open5",
];

/// The named tokens. Markers and line breaks first; the text scanner
/// declines where a marker starts.
pub const SCANNERS: &[TokenScanner] = &[
    ("_blank", newline::<NL_BLANK>, nl),
    ("_soft", newline::<NL_SOFT>, nl),
    ("_soft_in", newline::<NL_SOFT_IN>, nl),
    ("_soft_code", newline::<NL_SOFT_CODE>, nl),
    ("_break", newline::<NL_BREAK>, nl),
    ("_break_in", newline::<NL_BREAK_IN>, nl),
    ("_item", newline::<NL_ITEM>, nl),
    ("_quote", newline::<NL_QUOTE>, nl),
    ("_table", newline::<NL_TABLE>, nl),
    ("_setext", newline::<NL_SETEXT>, nl),
    ("atx_h1_marker", marker::<1>, hash),
    ("atx_h2_marker", marker::<2>, hash),
    ("atx_h3_marker", marker::<3>, hash),
    ("atx_h4_marker", marker::<4>, hash),
    ("atx_h5_marker", marker::<5>, hash),
    ("atx_h6_marker", marker::<6>, hash),
    ("block_quote_marker", marker::<QUOTE>, |b| b == b'>'),
    ("list_marker_minus", marker::<8>, |b| b == b'-'),
    ("list_marker_plus", marker::<9>, |b| b == b'+'),
    ("list_marker_star", marker::<10>, |b| b == b'*'),
    ("list_marker_dot", marker::<11>, digit),
    ("list_marker_parenthesis", marker::<12>, digit),
    ("thematic_break", marker::<RULE>, |b| matches!(b, b'-' | b'*' | b'_')),
    ("setext_h1_underline", marker::<SETEXT_H1>, |b| b == b'='),
    ("setext_h2_underline", marker::<SETEXT_H2>, |b| b == b'-'),
    ("_fence_bt3", marker::<FENCE>, |b| b == b'`'),
    ("_fence_bt4", marker::<{ FENCE + 1 }>, |b| b == b'`'),
    ("_fence_bt5", marker::<{ FENCE + 2 }>, |b| b == b'`'),
    ("_fence_tl3", marker::<{ FENCE + 3 }>, |b| b == b'~'),
    ("_fence_tl4", marker::<{ FENCE + 4 }>, |b| b == b'~'),
    ("_fence_tl5", marker::<{ FENCE + 5 }>, |b| b == b'~'),
    ("task_list_marker_checked", task::<true>, |b| b == b'['),
    ("task_list_marker_unchecked", task::<false>, |b| b == b'['),
    ("pipe_table_delimiter_row", delimiter_row, |b| matches!(b, b'|' | b'-' | b':')),
    ("_text", text, |b| b != b'\n' && b != b'|'),
    ("language", fence_language, |_| false),
    ("_info_rest", info_rest, |_| false),
    ("_content0", content::<0, true>, |_| false),
    ("_content1", content::<1, true>, |_| false),
    ("_content2", content::<2, true>, |_| false),
    ("_content3", content::<3, true>, |_| false),
    ("_content4", content::<4, true>, |_| false),
    ("_content5", content::<5, true>, |_| false),
    ("_content_open0", content::<0, false>, |_| false),
    ("_content_open1", content::<1, false>, |_| false),
    ("_content_open2", content::<2, false>, |_| false),
    ("_content_open3", content::<3, false>, |_| false),
    ("_content_open4", content::<4, false>, |_| false),
    ("_content_open5", content::<5, false>, |_| false),
];

/// The compiled language, read from the tables `build.rs` compiled.
pub fn language() -> Arc<Language> { super::shipped!("markdown", SCANNERS) }

/// The compiled tables, as bytes (a data file's contents).
pub const TABLES: &[u8] = super::tables!("markdown");

/// Highlights, tree-sitter-markdown's names.
pub const HIGHLIGHTS: &str = r#"
(atx_heading (inline) @text.title)
(setext_heading (paragraph) @text.title)
[(atx_h1_marker) (atx_h2_marker) (atx_h3_marker) (atx_h4_marker) (atx_h5_marker) (atx_h6_marker)
 (setext_h1_underline) (setext_h2_underline)] @punctuation.special
[(indented_code_block) (fenced_code_block)] @text.literal
(fenced_code_block_delimiter) @punctuation.delimiter
(info_string) @label
(language) @label
[(list_marker_plus) (list_marker_minus) (list_marker_star) (list_marker_dot) (list_marker_parenthesis)
 (thematic_break)] @punctuation.special
[(task_list_marker_checked) (task_list_marker_unchecked)] @punctuation.special
(block_quote_marker) @punctuation.special
(pipe_table_header) @text.title
["|"] @punctuation.delimiter
(pipe_table_delimiter_row) @punctuation.delimiter
"#;

/// Injections: the inline grammar into inline text, and a fence's
/// language into its code.
pub const INJECTIONS: &str = r#"
((inline) @injection.content (#set! injection.language "markdown_inline"))
((pipe_table_cell) @injection.content (#set! injection.language "markdown_inline"))
(fenced_code_block (info_string (language) @injection.language) (code_fence_content) @injection.content)
"#;

fn nl(b: u8) -> bool { b == b'\n' }
fn hash(b: u8) -> bool { b == b'#' }
fn digit(b: u8) -> bool { b.is_ascii_digit() }
fn space(b: u8) -> bool { b == b' ' || b == b'\t' || b == b'\r' }

/// Whether `i` starts a line, past spaces and tabs. Reads back over the
/// token's own padding to the line break before it, which ends the
/// previous token: a reparse lexes a subtree's first token afresh, and
/// the others' previous tokens are in the same subtree.
fn line_start(s: &[u8], i: usize) -> bool {
    let mut k = i;
    while k > 0 {
        match s[k - 1] {
            b' ' | b'\t' => k -= 1,
            b'\n' => return true,
            _ => return false,
        }
    }
    true
}

/// Whether the line ends at `i`, past spaces.
fn eol(c: &mut Cur, mut i: usize) -> bool {
    while c.is(i, space) { i += 1; }
    matches!(c.get(i), None | Some(b'\n'))
}

/// The block marker at `i` (where a line's text starts) and where it
/// ends, as the longest token there: the kinds are 1 to 6 for headings,
/// [`QUOTE`], 8 to 12 for list markers (`-`, `+`, `*`, `1.`, `1)`),
/// [`RULE`], the setext underlines, and the fences from [`FENCE`].
fn line_marker(c: &mut Cur, i: usize) -> Option<(u8, usize)> {
    let b = c.get(i)?;
    match b {
        b'=' | b'-' => {
            // A line of one character only: a setext underline.
            let mut k = i;
            while c.get(k) == Some(b) { k += 1; }
            if eol(c, k) { return Some((if b == b'=' { SETEXT_H1 } else { SETEXT_H2 }, k)); }
        }
        _ => {}
    }
    if matches!(b, b'-' | b'*' | b'_') {
        // Three or more of one character, spaces between: a rule.
        let (mut k, mut n, mut end) = (i, 0, i);
        loop {
            match c.get(k) {
                Some(x) if x == b => { n += 1; k += 1; end = k; }
                Some(b' ' | b'\t') => k += 1,
                _ => break,
            }
        }
        if n >= 3 && eol(c, k) { return Some((RULE, end)); }
    }
    let after = |c: &mut Cur, k: usize| matches!(c.get(k), None | Some(b' ' | b'\t' | b'\n' | b'\r'));
    match b {
        b'#' => {
            let mut k = i;
            while c.get(k) == Some(b'#') { k += 1; }
            let n = k - i;
            if n <= 6 && after(c, k) { return Some((n as u8, k)); }
            None
        }
        b'>' => Some((QUOTE, i + 1)),
        b'-' | b'+' | b'*' if after(c, i + 1) => Some((match b { b'-' => 8, b'+' => 9, _ => 10 }, i + 1)),
        b'0'..=b'9' => {
            let mut k = i;
            while c.is(k, digit) && k - i < 10 { k += 1; }
            if k - i > 9 { return None; }
            match c.get(k) {
                Some(b'.') if after(c, k + 1) => Some((11, k + 1)),
                Some(b')') if after(c, k + 1) => Some((12, k + 1)),
                _ => None,
            }
        }
        b'`' | b'~' => {
            let mut k = i;
            while c.get(k) == Some(b) { k += 1; }
            let n = k - i;
            if n < 3 { return None; }
            if b == b'`' {
                // A backtick fence's info string has no backtick.
                let end = c.line_end(k);
                if c.s[k..end].contains(&b'`') { return None; }
            }
            let class = (n.min(5) - 3) as u8 + if b == b'~' { 3 } else { 0 };
            Some((FENCE + class, k))
        }
        _ => None,
    }
}

/// The marker of kind `M`, at the start of a line.
fn marker<const M: u8>(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if !line_start(s, at) { return c.none(at); }
    match line_marker(&mut c, at) {
        Some((m, end)) if m == M => c.ok(end),
        _ => c.none(at),
    }
}

/// Where the list marker ending at `k` (spaces back) starts, if one does
/// at the start of a line.
fn list_marker_before(s: &[u8], mut k: usize) -> bool {
    while k > 0 && matches!(s[k - 1], b' ' | b'\t') { k -= 1; }
    if k == 0 { return false; }
    let mut j = k - 1;
    match s[j] {
        b'-' | b'+' | b'*' => {}
        b'.' | b')' => {
            while j > 0 && s[j - 1].is_ascii_digit() { j -= 1; }
            if j == k - 1 { return false; }
        }
        _ => return false,
    }
    // The marker starts its line and is a marker there.
    if !line_start(s, j) { return false; }
    let mut c = Cur::new(s, j);
    matches!(line_marker(&mut c, j), Some((8..=12, e)) if e == k || (e < k && s[e..k].iter().all(|&b| b == b' ' || b == b'\t')))
}

/// A task list box after a list marker: `[ ]`, or `[x]` checked.
fn task<const CHECKED: bool>(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let mark = c.get(at + 1);
    let ok = c.get(at) == Some(b'[') && c.get(at + 2) == Some(b']')
        && if CHECKED { matches!(mark, Some(b'x' | b'X')) } else { mark == Some(b' ') }
        && matches!(c.get(at + 3), None | Some(b' ' | b'\t' | b'\n' | b'\r'));
    if ok && list_marker_before(s, at) { c.ok(at + 3) } else { c.none(at) }
}

/// A table's delimiter row, the whole line: cells of `-` (with `:` for
/// alignment) between pipes, at least one pipe.
fn delimiter_row(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    match delimiter_row_end(&mut c, at) { Some(e) if line_start(s, at) => c.ok(e), _ => c.none(at) }
}

fn delimiter_row_end(c: &mut Cur, at: usize) -> Option<usize> {
    let (mut i, mut pipes, mut cells, mut end) = (at, 0, 0, at);
    loop {
        while c.is(i, |b| b == b' ' || b == b'\t') { i += 1; }
        match c.get(i) {
            Some(b'|') => { pipes += 1; i += 1; end = i; }
            Some(b':' | b'-') => {
                if c.get(i) == Some(b':') { i += 1; }
                let d = i;
                while c.get(i) == Some(b'-') { i += 1; }
                if i == d { return None; }
                if c.get(i) == Some(b':') { i += 1; }
                cells += 1;
                end = i;
            }
            None | Some(b'\n' | b'\r') => break,
            _ => return None,
        }
    }
    (pipes > 0 && cells > 0).then_some(end)
}

/// A line break, of kind `K` by the line after it.
fn newline<const K: u8>(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(b'\n') { return c.none(at); }
    if line_kind(&mut c, at + 1) == K { c.ok(at + 1) } else { c.none(at) }
}

/// What the line from `i` is, as a line break before it says.
fn line_kind(c: &mut Cur, i: usize) -> u8 {
    let (mut j, mut indent) = (i, 0);
    loop {
        match c.get(j) {
            Some(b' ') => indent += 1,
            Some(b'\t') => indent += 4 - indent % 4,
            Some(b'\r') => {}
            _ => break,
        }
        j += 1;
    }
    if matches!(c.get(j), None | Some(b'\n')) { return NL_BLANK; }
    if let Some((m, _)) = line_marker(c, j) {
        return match m {
            8..=12 => NL_ITEM,
            QUOTE => NL_QUOTE,
            SETEXT_H1 | SETEXT_H2 => NL_SETEXT,
            _ if indent >= 2 => NL_BREAK_IN,
            _ => NL_BREAK,
        };
    }
    // A table's head: a line with a pipe, then a delimiter row.
    let end = c.line_end(j);
    if c.s[j..end].contains(&b'|') && c.get(end) == Some(b'\n') {
        let mut k = end + 1;
        while c.is(k, |b| b == b' ' || b == b'\t') { k += 1; }
        if delimiter_row_end(c, k).is_some() { return NL_TABLE; }
    }
    match indent { 0..=1 => NL_SOFT, 2..=3 => NL_SOFT_IN, _ => NL_SOFT_CODE }
}

/// Text to the end of the line or a pipe (`\|` escapes one); not where a
/// marker starts a line, nor a task box.
fn text(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if matches!(c.get(at), None | Some(b'\n' | b'|')) { return c.none(at); }
    if line_start(s, at) && line_marker(&mut c, at).is_some() { return c.none(at); }
    if c.get(at) == Some(b'[') && (task::<true>(s, at).end > at || task::<false>(s, at).end > at) {
        return Scan { end: at, peek: c.peek.max(at + 4) };
    }
    let mut i = at;
    loop {
        match c.get(i) {
            None | Some(b'\n' | b'|') => break,
            Some(b'\\') if c.get(i + 1) == Some(b'|') => i += 2,
            Some(_) => i += 1,
        }
    }
    // Trailing spaces are the next token's padding.
    while i > at && matches!(s[i - 1], b' ' | b'\t' | b'\r') { i -= 1; }
    c.ok(i)
}

/// A fence's language: its info string's first word.
fn fence_language(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let mut i = at;
    while c.is(i, |b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b',' | b'{' | b'`')) { i += 1; }
    c.ok(i)
}

/// The rest of an info string, to the end of its line.
fn info_rest(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let mut i = c.line_end(at);
    while i > at && matches!(s[i - 1], b' ' | b'\t' | b'\r') { i -= 1; }
    c.ok(i)
}

/// A fence's code, from the line break after its first line: through the
/// line break before the closing fence (`CLOSED`), or to the end of the
/// text when no fence closes it (not `CLOSED`). `K` is the fence's kind
/// from [`FENCE`].
fn content<const K: u8, const CLOSED: bool>(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(b'\n') { return c.none(at); }
    let ch = if K < 3 { b'`' } else { b'~' };
    let min = 3 + (K % 3) as usize;
    let mut line = at + 1;
    loop {
        // Whether this line closes the fence.
        let mut k = line;
        while c.is(k, |b| b == b' ' || b == b'\t') { k += 1; }
        let r = k;
        while c.get(k) == Some(ch) { k += 1; }
        if k - r >= min && eol(&mut c, k) {
            return if CLOSED { c.ok(line) } else { c.none(at) };
        }
        let end = c.line_end(line);
        if end >= s.len() {
            return if CLOSED { c.none(at) } else { c.ok(s.len()) };
        }
        line = end + 1;
    }
}
