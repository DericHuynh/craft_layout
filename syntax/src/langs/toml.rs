//! TOML (1.0, with 1.1's trailing commas and optional seconds): pairs,
//! tables, arrays of tables, inline tables, and every value form. Node
//! kinds as tree-sitter-toml's.
//!
//! Where the grammars differ: newlines are whitespace (a pair need not
//! end its line), and a key that lexes as a number, a date or a boolean
//! (`1 = "a"`, `true = 1`) is a `bare_key` around that token.

use crate::grammar::*;
use crate::scan::{Cur, utf8_len};
use crate::{choice, seq, Language};
use alloc::sync::Arc;

/// The grammar.
pub fn grammar() -> Grammar {
    let mut g = Grammar::new("toml");
    let pairs = || repeat(s("pair"));
    g.rule("document", seq![pairs(), repeat(choice![s("table"), s("table_array_element")])])
        .rule("table", seq!["[", s("_key"), "]", pairs()])
        .rule("table_array_element", seq!["[[", s("_key"), "]]", pairs()])
        .rule("pair", seq![s("_key"), "=", s("_inline_value")])
        .rule("_key", choice![s("_simple_key"), s("dotted_key")])
        .rule("dotted_key", seq![choice![s("dotted_key"), s("_simple_key")], ".", s("_simple_key")])
        .rule("_simple_key", choice![
            s("bare_key"), alias(s("string"), "quoted_key"),
            alias(s("integer"), "bare_key"), alias(s("float"), "bare_key"), alias(s("boolean"), "bare_key"),
            alias(s("local_date"), "bare_key")
        ])
        .rule("_inline_value", choice![
            s("string"), s("integer"), s("float"), s("boolean"),
            s("offset_date_time"), s("local_date_time"), s("local_date"), s("local_time"),
            s("array"), s("inline_table")
        ])
        .rule("boolean", choice!["true", "false"])
        .rule("array", seq!["[", opt(seq![sep1(s("_inline_value"), ","), opt(",")]), "]"])
        .rule("inline_table", seq!["{", opt(seq![sep1(s("pair"), ","), opt(",")]), "}"])
        .tokens(SCANNERS)
        .extras(&["comment"])
        .whitespace(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        .split("[[", "[", "[")
        .split("]]", "]", "]")
        .skeleton(&["[", "{", "[["], &["]", "}", "]]"], 0, &["]", "]]"]);
    g
}

/// The named tokens. Of equally long ones the first listed wins: a date
/// or a number before a bare key.
pub const SCANNERS: &[TokenScanner] = &[
    ("comment", comment, |b| b == b'#'),
    ("string", string, |b| b == b'"' || b == b'\''),
    ("offset_date_time", offset_date_time, digit),
    ("local_date_time", local_date_time, digit),
    ("local_date", local_date, digit),
    ("local_time", local_time, digit),
    ("float", float, starts_number),
    ("integer", integer, starts_number),
    ("bare_key", bare_key, bare),
];

/// The compiled language, read from the tables `build.rs` compiled.
pub fn language() -> Arc<Language> { super::shipped!("toml", SCANNERS) }

/// The compiled tables, as bytes (a data file's contents).
pub const TABLES: &[u8] = super::tables!("toml");

/// Highlights, tree-sitter-toml's names.
pub const HIGHLIGHTS: &str = r#"
(comment) @comment
(table (bare_key) @type)
(table (dotted_key (bare_key) @type))
(table_array_element (bare_key) @type)
(table_array_element (dotted_key (bare_key) @type))
(bare_key) @property
(quoted_key) @string
(string) @string
(integer) @number
(float) @number
(boolean) @constant.builtin
[(offset_date_time) (local_date_time) (local_date) (local_time)] @string.special
"=" @operator
["." ","] @punctuation.delimiter
["[" "]" "[[" "]]" "{" "}"] @punctuation.bracket
"#;

fn digit(b: u8) -> bool { b.is_ascii_digit() }
fn bare(b: u8) -> bool { b.is_ascii_alphanumeric() || b == b'_' || b == b'-' }
fn starts_number(b: u8) -> bool { b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'i' | b'n') }

/// `#` to the end of the line.
fn comment(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) != Some(b'#') { return c.none(at); }
    let end = c.line_end(at);
    c.ok(end)
}

/// A key's bytes: letters, digits, `_` and `-`.
fn bare_key(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let mut i = at;
    while c.is(i, bare) { i += 1; }
    if i == at { c.none(at) } else { c.ok(i) }
}

/// A basic, literal, or multi-line string (escapes are not checked).
fn string(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let Some(q) = c.get(at) else { return c.none(at) };
    if q != b'"' && q != b'\'' { return c.none(at); }
    let escapes = q == b'"';
    if c.get(at + 1) == Some(q) && c.get(at + 2) == Some(q) {
        // Multi-line: up to three quotes, which may follow up to two more.
        let mut i = at + 3;
        loop {
            match c.get(i) {
                None => return c.none(at),
                Some(b'\\') if escapes => i += 2,
                Some(b) if b == q && c.get(i + 1) == Some(q) && c.get(i + 2) == Some(q) => {
                    let mut end = i + 3;
                    while end < i + 5 && c.get(end) == Some(q) { end += 1; }
                    return c.ok(end);
                }
                Some(b) => i += utf8_len(b),
            }
        }
    }
    let mut i = at + 1;
    loop {
        match c.get(i) {
            None | Some(b'\n') => return c.none(at),
            Some(b'\\') if escapes => i += 2,
            Some(b) if b == q => return c.ok(i + 1),
            Some(b) => i += utf8_len(b),
        }
    }
}

/// `n` digits at `i`.
fn digits(c: &mut Cur, i: usize, n: usize) -> bool { (i..i + n).all(|k| c.is(k, digit)) }

/// `YYYY-MM-DD`: where it ends.
fn date(c: &mut Cur, at: usize) -> Option<usize> {
    (digits(c, at, 4) && c.get(at + 4) == Some(b'-') && digits(c, at + 5, 2) && c.get(at + 7) == Some(b'-') && digits(c, at + 8, 2)).then_some(at + 10)
}

/// `HH:MM`, then `:SS` and a fraction if there: where it ends.
fn time(c: &mut Cur, at: usize) -> Option<usize> {
    if !(digits(c, at, 2) && c.get(at + 2) == Some(b':') && digits(c, at + 3, 2)) { return None; }
    let mut i = at + 5;
    if c.get(i) == Some(b':') && digits(c, i + 1, 2) {
        i += 3;
        if c.get(i) == Some(b'.') && c.is(i + 1, digit) {
            i += 1;
            while c.is(i, digit) { i += 1; }
        }
    }
    Some(i)
}

/// A date, a `T`, `t` or space, and a time: where it ends.
fn date_time(c: &mut Cur, at: usize) -> Option<usize> {
    let d = date(c, at)?;
    if !matches!(c.get(d), Some(b'T' | b't' | b' ')) { return None; }
    time(c, d + 1)
}

fn local_date(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    match date(&mut c, at) { Some(e) => c.ok(e), None => c.none(at) }
}

fn local_time(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    match time(&mut c, at) { Some(e) => c.ok(e), None => c.none(at) }
}

fn local_date_time(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    match date_time(&mut c, at) { Some(e) => c.ok(e), None => c.none(at) }
}

fn offset_date_time(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let Some(e) = date_time(&mut c, at) else { return c.none(at) };
    match c.get(e) {
        Some(b'Z' | b'z') => c.ok(e + 1),
        Some(b'+' | b'-') if digits(&mut c, e + 1, 2) && c.get(e + 3) == Some(b':') && digits(&mut c, e + 4, 2) => c.ok(e + 6),
        _ => c.none(at),
    }
}

/// Digits with single underscores between them, as `ok` allows: where
/// they end.
fn run(c: &mut Cur, at: usize, ok: fn(u8) -> bool) -> Option<usize> {
    if !c.is(at, ok) { return None; }
    let mut i = at + 1;
    loop {
        if c.is(i, ok) { i += 1; } else if c.get(i) == Some(b'_') && c.is(i + 1, ok) { i += 2; } else { return Some(i); }
    }
}

/// An integer: decimal (signed), or `0x`, `0o`, `0b`.
fn integer(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    if c.get(at) == Some(b'0') {
        let radix: Option<fn(u8) -> bool> = match c.get(at + 1) {
            Some(b'x') => Some(|b: u8| b.is_ascii_hexdigit()),
            Some(b'o') => Some(|b: u8| (b'0'..=b'7').contains(&b)),
            Some(b'b') => Some(|b: u8| b == b'0' || b == b'1'),
            _ => None,
        };
        if let Some(ok) = radix {
            return match run(&mut c, at + 2, ok) { Some(e) => c.ok(e), None => c.none(at) };
        }
    }
    let start = if matches!(c.get(at), Some(b'+' | b'-')) { at + 1 } else { at };
    match run(&mut c, start, digit) { Some(e) => c.ok(e), None => c.none(at) }
}

/// A float: a fraction, an exponent or both; or `inf`, `nan` (signed).
fn float(s: &[u8], at: usize) -> Scan {
    let mut c = Cur::new(s, at);
    let start = if matches!(c.get(at), Some(b'+' | b'-')) { at + 1 } else { at };
    if c.at(start, b"inf") || c.at(start, b"nan") {
        return if c.is(start + 3, bare) { c.none(at) } else { c.ok(start + 3) };
    }
    let Some(mut i) = run(&mut c, start, digit) else { return c.none(at) };
    let mut float = false;
    if c.get(i) == Some(b'.') {
        let Some(e) = run(&mut c, i + 1, digit) else { return c.none(at) };
        i = e;
        float = true;
    }
    if matches!(c.get(i), Some(b'e' | b'E')) {
        let k = if matches!(c.get(i + 1), Some(b'+' | b'-')) { i + 2 } else { i + 1 };
        let Some(e) = run(&mut c, k, digit) else { return c.none(at) };
        i = e;
        float = true;
    }
    if float { c.ok(i) } else { c.none(at) }
}
