//! Markdown's inline text (CommonMark with GitHub's strikethrough): code
//! spans, emphasis, strong emphasis, strikethrough, links, images,
//! autolinks, HTML tags, escapes, entities and hard line breaks. Node
//! kinds as tree-sitter-markdown-inline's. [`super::markdown`] injects it
//! into its `inline` nodes.
//!
//! Delimiters are tokens by what CommonMark's flanking rules let them do
//! (open, close, or both); an opener needs a closer of its character
//! somewhere after it, and `[` a matching `]`. Where a delimiter could
//! open, or close, or be text, the parse forks, and emphasis weighs more.
//!
//! Where the grammars differ:
//! - The delimiter run rules are simplified: runs are read two at a time
//!   (`***` is `**` then `*`), with no "multiple of 3" rule.
//! - A code span is one token (no delimiter children).
//! - Unicode punctuation counts as a letter for flanking.
//! - An opener looks for a closer no farther than 4 KB ahead, and `[` for
//!   its `]` as far.

use crate::grammar::*;
use crate::scan::Cur;
use crate::{choice, seq, Language};
use alloc::format;
use alloc::sync::Arc;
use alloc::vec::Vec;

/// How far an opener looks for a closer.
const REACH: usize = 4096;

/// Delimiter kinds.
const OPEN: u8 = 0;
const CLOSE: u8 = 1;
const BOTH: u8 = 2;

/// The grammar.
pub fn grammar() -> Grammar {
    let mut g = Grammar::new("markdown_inline");
    let delims: Vec<Rule> = DELIMS.iter().map(|(n, _, _)| s(n)).collect();
    // A delimiter of character `c` and length `n` that may open (or close).
    let ends = |c: &str, n: u8, kind: u8| -> Rule {
        let names = [format!("_{c}{n}_{}", if kind == OPEN { "open" } else { "close" }), format!("_{c}{n}_both")];
        choice(names.iter().map(|x| alias(s(x), "emphasis_delimiter")).collect::<Vec<_>>())
    };
    // (No stray bracket inside: a link's brackets are the link's.)
    let span = |c: &str, n: u8| seq![ends(c, n, OPEN), repeat1(s("_item_nb")), ends(c, n, CLOSE)];
    let mut atom = alloc::vec![
        s("_text"), s("_stray"), s("_newline"), s("hard_line_break"), s("code_span"), s("backslash_escape"),
        s("entity_reference"), s("numeric_character_reference"), s("uri_autolink"), s("email_autolink"),
        s("html_tag"), Rule::from("("), Rule::from(")"),
    ];
    atom.extend(delims);
    let target = || seq![
        "](", opt(s("_newline")), opt(s("link_destination")), opt(s("_newline")), opt(s("link_title")), opt(s("_newline")), ")"
    ];
    g.rule("inline", repeat(s("_item")))
        .rule("_item", choice![s("_item_nb"), "]", "](", "]["])
        .rule("_item_nb", choice![s("_atom"), s("emphasis"), s("strong_emphasis"), s("strikethrough"), s("_link")])
        .rule("_atom", choice(atom))
        .rule("emphasis", prec_dynamic(1, choice![span("star", 1), span("under", 1)]))
        .rule("strong_emphasis", prec_dynamic(1, choice![span("star", 2), span("under", 2)]))
        .rule("strikethrough", prec_dynamic(1, choice![span("tilde", 1), span("tilde", 2)]))
        .rule("_link", choice![s("inline_link"), s("full_reference_link"), s("shortcut_link"), s("image")])
        .rule("inline_link", seq![s("_link_open"), opt(s("link_text")), target()])
        .rule("full_reference_link", seq![s("_ref_open"), opt(s("link_text")), "][", opt(s("link_label")), "]"])
        .rule("shortcut_link", seq![s("_ref_open"), opt(s("link_text")), "]"])
        .rule("image", choice![
            seq![s("_image_open"), opt(s("image_description")), target()],
            seq![s("_image_ref_open"), opt(s("image_description")), choice![seq!["][", opt(s("link_label")), "]"], "]"]]
        ])
        .rule("link_text", repeat1(s("_item_nb")))
        .rule("link_label", repeat1(s("_item_nb")))
        .rule("image_description", repeat1(s("_item_nb")))
        .tokens(&SCANNERS)
        .on_demand(&["link_destination", "link_title"])
        // A reference link's `]` before a `(` that starts no address.
        .split("](", "]", "(")
        // The next link right after a label (`[a][b][c]`).
        .split("][", "]", "")
        .whitespace(|b| matches!(b, b' ' | b'\t' | b'\r'));
    g
}

/// The emphasis and strikethrough delimiters: by character, length and
/// what the flanking rules let them do.
pub const DELIMS: [TokenScanner; 18] = [
    ("_star1_open", delim::<b'*', 1, OPEN>, star), ("_star1_close", delim::<b'*', 1, CLOSE>, star), ("_star1_both", delim::<b'*', 1, BOTH>, star),
    ("_star2_open", delim::<b'*', 2, OPEN>, star), ("_star2_close", delim::<b'*', 2, CLOSE>, star), ("_star2_both", delim::<b'*', 2, BOTH>, star),
    ("_under1_open", delim::<b'_', 1, OPEN>, under), ("_under1_close", delim::<b'_', 1, CLOSE>, under), ("_under1_both", delim::<b'_', 1, BOTH>, under),
    ("_under2_open", delim::<b'_', 2, OPEN>, under), ("_under2_close", delim::<b'_', 2, CLOSE>, under), ("_under2_both", delim::<b'_', 2, BOTH>, under),
    ("_tilde1_open", delim::<b'~', 1, OPEN>, tilde), ("_tilde1_close", delim::<b'~', 1, CLOSE>, tilde), ("_tilde1_both", delim::<b'~', 1, BOTH>, tilde),
    ("_tilde2_open", delim::<b'~', 2, OPEN>, tilde), ("_tilde2_close", delim::<b'~', 2, CLOSE>, tilde), ("_tilde2_both", delim::<b'~', 2, BOTH>, tilde),
];

/// The other named tokens but the stray character.
const BASE: [TokenScanner; 16] = [
    ("hard_line_break", hard_line_break, |b| b == b'\n' || b == b'\\'),
    ("_newline", |s, at| { let c = Cur::new(s, at); if s.get(at) == Some(&b'\n') { c.ok(at + 1) } else { c.none(at) } }, |b| b == b'\n'),
    ("code_span", code_span, |b| b == b'`'),
    ("backslash_escape", backslash_escape, |b| b == b'\\'),
    ("entity_reference", entity_reference, |b| b == b'&'),
    ("numeric_character_reference", numeric_reference, |b| b == b'&'),
    ("uri_autolink", uri_autolink, |b| b == b'<'),
    ("email_autolink", email_autolink, |b| b == b'<'),
    ("html_tag", html_tag, |b| b == b'<'),
    ("_link_open", bracket::<false, true>, |b| b == b'['),
    ("_ref_open", bracket::<false, false>, |b| b == b'['),
    ("_image_open", bracket::<true, true>, |b| b == b'!'),
    ("_image_ref_open", bracket::<true, false>, |b| b == b'!'),
    ("link_destination", link_destination, |_| false),
    ("link_title", link_title, |_| false),
    ("_text", text, |b| !special(b)),
];

/// The named tokens. Of equally long ones the first listed wins: the
/// stray character last.
pub static SCANNERS: [TokenScanner; 35] = {
    let stray: TokenScanner = ("_stray", stray, |b| special(b) && b != b'\n');
    let mut all = [stray; 35];
    let mut i = 0;
    while i < BASE.len() { all[i] = BASE[i]; i += 1; }
    let mut k = 0;
    while k < DELIMS.len() { all[i + k] = DELIMS[k]; k += 1; }
    all
};

/// The compiled language, read from the tables `build.rs` compiled.
pub fn language() -> Arc<Language> { super::shipped!("markdown_inline", &SCANNERS) }

/// The compiled tables, as bytes (a data file's contents).
pub const TABLES: &[u8] = super::tables!("markdown_inline");

/// Highlights, tree-sitter-markdown-inline's names.
pub const HIGHLIGHTS: &str = r#"
(code_span) @text.literal
(emphasis) @text.emphasis
(strong_emphasis) @text.strong
(strikethrough) @text.strike
[(link_destination) (uri_autolink) (email_autolink)] @text.uri
[(link_label) (link_text) (image_description)] @text.reference
(link_title) @string
(emphasis_delimiter) @punctuation.delimiter
[(backslash_escape) (hard_line_break)] @string.escape
[(entity_reference) (numeric_character_reference)] @string.special
(html_tag) @tag
["](" ")" "][" "]"] @punctuation.bracket
"#;

fn star(b: u8) -> bool { b == b'*' }
fn under(b: u8) -> bool { b == b'_' }
fn tilde(b: u8) -> bool { b == b'~' }
fn ws(b: u8) -> bool { matches!(b, b' ' | b'\t' | b'\n' | b'\r') }
fn punct(b: u8) -> bool { b.is_ascii_punctuation() }

/// A byte that ends text: a token may start there.
fn special(b: u8) -> bool { matches!(b, b'*' | b'_' | b'~' | b'`' | b'[' | b']' | b')' | b'<' | b'\\' | b'&' | b'\n' | b'!') }

/// Text, up to a byte a token may start at (`!` only before `[`).
fn text(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let mut i = at;
    loop {
        match c.get(i) {
            None => break,
            Some(b'!') if c.get(i + 1) != Some(b'[') => i += 1,
            Some(b) if special(b) => break,
            Some(_) => i += 1,
        }
    }
    if i == at { c.none(at) } else { c.ok(i) }
}

/// A byte no other token takes (a run of backticks whole).
fn stray(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    match c.get(at) {
        Some(b'`') => {
            let mut i = at;
            while c.get(i) == Some(b'`') { i += 1; }
            c.ok(i)
        }
        Some(b) if special(b) && b != b'\n' => c.ok(at + 1),
        _ => c.none(at),
    }
}

/// A delimiter of `C`, `N` long (or the run's last one), that may do
/// what `KIND` says, by the flanking rules over its whole run.
fn delim<const C: u8, const N: usize, const KIND: u8>(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(C) { return c.none(at); }
    let mut start = at;
    while start > 0 && s[start - 1] == C { start -= 1; }
    let mut end = at;
    while c.get(end) == Some(C) { end += 1; }
    let (mut open, close) = flanking::<C>(&mut c, start, end);
    if open {
        // A closer of the same character somewhere after it.
        let mut j = end;
        let limit = (end + REACH).min(s.len());
        open = false;
        while j < limit {
            if c.get(j) == Some(C) {
                let r = j;
                while c.get(j) == Some(C) { j += 1; }
                if flanking::<C>(&mut c, r, j).1 { open = true; break; }
            } else {
                j += 1;
            }
        }
    }
    let kind = match (open, close) {
        (true, true) => BOTH,
        (true, false) => OPEN,
        (false, true) => CLOSE,
        _ => return c.none(at),
    };
    // Runs read two at a time; a closing run with one over closes the
    // inner one first (`***` after `*a **b` is `*` then `**`).
    let left = end - at;
    let single = left == 1 || (kind != OPEN && left % 2 == 1);
    if (N == 1) != single { return c.none(at); }
    if kind == KIND { c.ok(at + N) } else { c.none(at) }
}

/// Whether the run of `C` from `start` to `end` may open, and close, by
/// CommonMark's flanking rules.
fn flanking<const C: u8>(c: &mut Cur, start: usize, end: usize) -> (bool, bool) {
    let prev = if start == 0 { b'\n' } else { c.s[start - 1] };
    let next = c.get(end).unwrap_or(b'\n');
    let left = !ws(next) && (!punct(next) || ws(prev) || punct(prev));
    let right = !ws(prev) && (!punct(prev) || ws(next) || punct(next));
    if C == b'_' {
        (left && (!right || punct(prev)), right && (!left || punct(next)))
    } else {
        (left, right)
    }
}

/// A backslash before a line break, or a line break after two spaces.
fn hard_line_break(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    match c.get(at) {
        Some(b'\\') if c.get(at + 1) == Some(b'\n') => c.ok(at + 2),
        Some(b'\n') if at >= 2 && s[at - 1] == b' ' && s[at - 2] == b' ' => c.ok(at + 1),
        _ => c.none(at),
    }
}

/// A run of backticks, the text, and a run as long.
fn code_span(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let mut i = at;
    while c.get(i) == Some(b'`') { i += 1; }
    let n = i - at;
    if n == 0 { return c.none(at); }
    loop {
        match c.get(i) {
            None => return c.none(at),
            Some(b'`') => {
                let r = i;
                while c.get(i) == Some(b'`') { i += 1; }
                if i - r == n { return c.ok(i); }
            }
            Some(_) => i += 1,
        }
    }
}

fn backslash_escape(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) == Some(b'\\') && c.is(at + 1, punct) { c.ok(at + 2) } else { c.none(at) }
}

/// `&name;`.
fn entity_reference(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(b'&') { return c.none(at); }
    let mut i = at + 1;
    while c.is(i, |b| b.is_ascii_alphanumeric()) && i - at <= 32 { i += 1; }
    if i > at + 1 && c.get(i) == Some(b';') { c.ok(i + 1) } else { c.none(at) }
}

/// `&#123;` or `&#x1F;`.
fn numeric_reference(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(b'&') || c.get(at + 1) != Some(b'#') { return c.none(at); }
    let hex = matches!(c.get(at + 2), Some(b'x' | b'X'));
    let mut i = if hex { at + 3 } else { at + 2 };
    let d = i;
    while c.is(i, |b| if hex { b.is_ascii_hexdigit() } else { b.is_ascii_digit() }) && i - d < 8 { i += 1; }
    if i > d && c.get(i) == Some(b';') { c.ok(i + 1) } else { c.none(at) }
}

/// `<scheme:...>`.
fn uri_autolink(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(b'<') || !c.is(at + 1, |b| b.is_ascii_alphabetic()) { return c.none(at); }
    let mut i = at + 2;
    while c.is(i, |b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-')) { i += 1; }
    if !(3..=33).contains(&(i - at)) || c.get(i) != Some(b':') { return c.none(at); }
    i += 1;
    loop {
        match c.get(i) {
            Some(b'>') => return c.ok(i + 1),
            Some(b) if b > b' ' && b != b'<' => i += 1,
            _ => return c.none(at),
        }
    }
}

/// `<name@domain>`.
fn email_autolink(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(b'<') { return c.none(at); }
    let local = |b: u8| b.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&b);
    let mut i = at + 1;
    while c.is(i, local) { i += 1; }
    if i == at + 1 || c.get(i) != Some(b'@') { return c.none(at); }
    i += 1;
    let d = i;
    while c.is(i, |b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.') { i += 1; }
    if i > d && c.get(i) == Some(b'>') { c.ok(i + 1) } else { c.none(at) }
}

/// An HTML tag: open (attributes not checked), closing, a comment, a
/// declaration or a processing instruction.
fn html_tag(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(b'<') { return c.none(at); }
    let until = |c: &mut Cur, from: usize, end: &[u8]| -> Option<usize> {
        let mut i = from;
        loop {
            if c.at(i, end) { return Some(i + end.len()); }
            c.get(i)?;
            i += 1;
        }
    };
    let end = match c.get(at + 1) {
        Some(b'!') if c.at(at + 2, b"--") => until(&mut c, at + 4, b"-->"),
        Some(b'!') if c.is(at + 2, |b| b.is_ascii_alphabetic()) => until(&mut c, at + 2, b">"),
        Some(b'?') => until(&mut c, at + 2, b"?>"),
        Some(b'/') if c.is(at + 2, |b| b.is_ascii_alphabetic()) => {
            let mut i = at + 3;
            while c.is(i, |b| b.is_ascii_alphanumeric() || b == b'-') { i += 1; }
            while c.is(i, ws) { i += 1; }
            (c.get(i) == Some(b'>')).then_some(i + 1)
        }
        Some(b) if b.is_ascii_alphabetic() => {
            let mut i = at + 2;
            while c.is(i, |b| b.is_ascii_alphanumeric() || b == b'-') { i += 1; }
            loop {
                match c.get(i) {
                    Some(b'>') => break Some(i + 1),
                    Some(b'<') | None => break None,
                    Some(b'"' | b'\'') => {
                        let q = c.get(i).unwrap();
                        i += 1;
                        while c.get(i).is_some_and(|b| b != q) { i += 1; }
                        if c.get(i).is_none() { break None; }
                        i += 1;
                    }
                    Some(b) if ws(b) || b.is_ascii_alphanumeric() || b"=/-_:.".contains(&b) => i += 1,
                    Some(_) => break None,
                }
            }
        }
        _ => None,
    };
    match end { Some(e) => c.ok(e), None => c.none(at) }
}

/// Where the `]` matching a `[` at `open` is, if within reach: nested
/// brackets counted, escapes and code spans skipped.
fn matching_bracket(c: &mut Cur, open: usize) -> Option<usize> {
    let (mut i, mut depth) = (open + 1, 0usize);
    let limit = open + REACH;
    while i < limit {
        match c.get(i)? {
            b'\\' => i += 2,
            b'[' => { depth += 1; i += 1; }
            b']' => {
                if depth == 0 { return Some(i); }
                depth -= 1;
                i += 1;
            }
            b'`' => {
                let s = code_span(c.s, i);
                if s.peek > c.peek { c.peek = s.peek; }
                if s.end > i { i = s.end; } else { while c.get(i) == Some(b'`') { i += 1; } }
            }
            _ => i += 1,
        }
    }
    None
}

/// `[` (`![` for an `IMAGE`) where a `]` matches it: followed by an
/// inline link's address part (`INLINE`), or not (a reference).
fn bracket<const IMAGE: bool, const INLINE: bool>(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let open = if IMAGE { at + 1 } else { at };
    if IMAGE && c.get(at) != Some(b'!') { return c.none(at); }
    if c.get(open) != Some(b'[') { return c.none(at); }
    let Some(close) = matching_bracket(&mut c, open) else { return c.none(at) };
    let inline = c.get(close + 1) == Some(b'(') && link_tail(&mut c, close + 2);
    if inline == INLINE { c.ok(open + 1) } else { c.none(at) }
}

/// Spaces, and at most one line break, from `i`: where they end.
fn skip_space(c: &mut Cur, mut i: usize) -> usize {
    let mut newline = false;
    loop {
        match c.get(i) {
            Some(b' ' | b'\t' | b'\r') => i += 1,
            Some(b'\n') if !newline => { newline = true; i += 1; }
            _ => return i,
        }
    }
}

/// Whether an inline link's address part follows `(` (ending before
/// `i`): an address, a title, both or neither, then `)`.
fn link_tail(c: &mut Cur, i: usize) -> bool {
    let mut i = skip_space(c, i);
    if c.get(i) == Some(b')') { return true; }
    let d = link_destination(c.s, i);
    if d.peek > c.peek { c.peek = d.peek; }
    if d.end > i {
        let j = skip_space(c, d.end);
        if c.get(j) == Some(b')') { return true; }
        if j == d.end { return false; }
        i = j;
    }
    let t = link_title(c.s, i);
    if t.peek > c.peek { c.peek = t.peek; }
    if t.end == i { return false; }
    let j = skip_space(c, t.end);
    c.get(j) == Some(b')')
}

/// A link's address: `<...>`, or bytes up to a space with parentheses
/// balanced.
fn link_destination(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) == Some(b'<') {
        let mut i = at + 1;
        loop {
            match c.get(i) {
                Some(b'>') => return c.ok(i + 1),
                Some(b'\\') => i += 2,
                None | Some(b'\n' | b'<') => return c.none(at),
                Some(_) => i += 1,
            }
        }
    }
    let (mut i, mut depth) = (at, 0usize);
    loop {
        match c.get(i) {
            Some(b'\\') if c.is(i + 1, punct) => i += 2,
            Some(b'(') => { depth += 1; i += 1; }
            Some(b')') if depth > 0 => { depth -= 1; i += 1; }
            Some(b')') => break,
            Some(b) if b > b' ' => i += 1,
            _ => break,
        }
    }
    if i > at && depth == 0 { c.ok(i) } else { c.none(at) }
}

/// A link's title: in double or single quotes, or parentheses.
fn link_title(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let close = match c.get(at) { Some(b'"') => b'"', Some(b'\'') => b'\'', Some(b'(') => b')', _ => return c.none(at) };
    let mut i = at + 1;
    loop {
        match c.get(i) {
            None => return c.none(at),
            Some(b'\\') => i += 2,
            Some(b) if b == close => return c.ok(i + 1),
            Some(_) => i += 1,
        }
    }
}
