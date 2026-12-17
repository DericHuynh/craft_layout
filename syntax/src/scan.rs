//! Scanners for named tokens: hand-written, each reporting where its
//! token ends and how far it looked ([`Scan`]), which an incremental
//! reparse relies on (a token is lexed again when an edit touches any
//! byte it looked at, the end of the text included).

use crate::grammar::Scan;

/// Reads bytes, remembering how far it read.
struct Cur<'a> {
    s: &'a [u8],
    peek: usize,
}

impl Cur<'_> {
    #[inline]
    fn get(&mut self, i: usize) -> Option<u8> {
        if i + 1 > self.peek { self.peek = i + 1; }
        self.s.get(i).copied()
    }
    #[inline]
    fn is(&mut self, i: usize, f: impl Fn(u8) -> bool) -> bool { self.get(i).is_some_and(f) }
    fn ok(self, end: usize) -> Scan { Scan { end, peek: self.peek.max(end) } }
    fn none(self, at: usize) -> Scan { Scan { end: at, peek: self.peek.max(at + 1) } }
}

fn digit(b: u8) -> bool { b.is_ascii_digit() }
fn hex(b: u8) -> bool { b.is_ascii_hexdigit() }

// ---------------------------------------------------------------- JSON

/// A JSON string, as RFC 8259 and serde_json have it: no control
/// characters, the escapes `\" \\ \/ \b \f \n \r \t \uXXXX`, surrogates
/// in pairs.
pub fn json_string(s: &[u8], at: usize) -> Scan {
    let mut c = Cur { s, peek: at };
    if c.get(at) != Some(b'"') { return c.none(at); }
    let mut i = at + 1;
    loop {
        match c.get(i) {
            None => return c.none(at),
            Some(b'"') => return c.ok(i + 1),
            Some(b'\\') => match c.get(i + 1) {
                Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => i += 2,
                Some(b'u') => {
                    let Some(n) = hex4(&mut c, i + 2) else { return c.none(at) };
                    match n {
                        0xDC00..=0xDFFF => return c.none(at),
                        0xD800..=0xDBFF => {
                            if c.get(i + 6) != Some(b'\\') || c.get(i + 7) != Some(b'u') { return c.none(at); }
                            match hex4(&mut c, i + 8) {
                                Some(0xDC00..=0xDFFF) => i += 12,
                                _ => return c.none(at),
                            }
                        }
                        _ => i += 6,
                    }
                }
                _ => return c.none(at),
            },
            Some(0..=0x1f) => return c.none(at),
            Some(_) => i += 1,
        }
    }
}

fn hex4(c: &mut Cur, i: usize) -> Option<u32> {
    let mut n = 0u32;
    for k in 0..4 {
        let b = c.get(i + k)?;
        n = n * 16 + (b as char).to_digit(16)?;
    }
    Some(n)
}

/// A JSON number: `-? (0 | [1-9][0-9]*) (. [0-9]+)? ([eE] [+-]? [0-9]+)?`.
pub fn json_number(s: &[u8], at: usize) -> Scan {
    let mut c = Cur { s, peek: at };
    let mut i = at;
    if c.get(i) == Some(b'-') { i += 1; }
    match c.get(i) {
        Some(b'0') => i += 1,
        Some(b'1'..=b'9') => { i += 1; while c.is(i, digit) { i += 1; } }
        _ => return c.none(at),
    }
    if c.get(i) == Some(b'.') {
        if !c.is(i + 1, digit) { return c.ok(i); }
        i += 2;
        while c.is(i, digit) { i += 1; }
    }
    if matches!(c.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(c.get(j), Some(b'+' | b'-')) { j += 1; }
        if !c.is(j, digit) { return c.ok(i); }
        j += 1;
        while c.is(j, digit) { j += 1; }
        i = j;
    }
    c.ok(i)
}

pub fn starts_json_number(b: u8) -> bool { b == b'-' || digit(b) }
pub fn starts_quote(b: u8) -> bool { b == b'"' }
pub fn json_whitespace(b: u8) -> bool { matches!(b, b' ' | b'\t' | b'\n' | b'\r') }

// ---------------------------------------------------------------- Rust

fn ident_start(b: u8) -> bool { b.is_ascii_alphabetic() || b == b'_' || b >= 0x80 }
fn ident_char(b: u8) -> bool { b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80 }

pub fn starts_ident(b: u8) -> bool { ident_start(b) }

/// An identifier (bytes past ASCII count as letters), or a raw one
/// (`r#match`).
pub fn rust_ident(s: &[u8], at: usize) -> Scan {
    let mut c = Cur { s, peek: at };
    let mut i = at;
    if c.get(i) == Some(b'r') && c.get(i + 1) == Some(b'#') && c.is(i + 2, ident_start) { i += 2; }
    if !c.is(i, ident_start) { return c.none(at); }
    i += 1;
    while c.is(i, ident_char) { i += 1; }
    c.ok(i)
}

/// A lifetime or label: `'a`, `'static` (not a character: `'a'`).
pub fn rust_lifetime(s: &[u8], at: usize) -> Scan {
    let mut c = Cur { s, peek: at };
    if c.get(at) != Some(b'\'') || !c.is(at + 1, ident_start) { return c.none(at); }
    let mut i = at + 2;
    while c.is(i, ident_char) { i += 1; }
    if c.get(i) == Some(b'\'') { return c.none(at); }
    c.ok(i)
}

pub fn starts_lifetime(b: u8) -> bool { b == b'\'' }

/// A character or byte: `'x'`, `'\n'`, `'\u{1F600}'`, `b'x'`.
pub fn rust_char(s: &[u8], at: usize) -> Scan {
    let mut c = Cur { s, peek: at };
    let mut i = at;
    if c.get(i) == Some(b'b') { i += 1; }
    if c.get(i) != Some(b'\'') { return c.none(at); }
    i += 1;
    match c.get(i) {
        Some(b'\\') => {
            match c.get(i + 1) {
                Some(b'u') => {
                    if c.get(i + 2) != Some(b'{') { return c.none(at); }
                    let mut j = i + 3;
                    while c.is(j, hex) { j += 1; }
                    if c.get(j) != Some(b'}') { return c.none(at); }
                    i = j + 1;
                }
                Some(b'x') => {
                    if !c.is(i + 2, hex) || !c.is(i + 3, hex) { return c.none(at); }
                    i += 4;
                }
                Some(_) => i += 2,
                None => return c.none(at),
            }
        }
        Some(b'\'' | b'\n') | None => return c.none(at),
        Some(b) => i += utf8_len(b),
    }
    if c.get(i) != Some(b'\'') { return c.none(at); }
    c.ok(i + 1)
}

pub fn starts_char(b: u8) -> bool { b == b'\'' || b == b'b' }

/// A string: `"…"`, `b"…"`, `c"…"` (escapes skipped, lines spanned).
pub fn rust_string(s: &[u8], at: usize) -> Scan {
    let mut c = Cur { s, peek: at };
    let mut i = at;
    if matches!(c.get(i), Some(b'b' | b'c')) { i += 1; }
    if c.get(i) != Some(b'"') { return c.none(at); }
    i += 1;
    loop {
        match c.get(i) {
            None => return c.none(at),
            Some(b'"') => return c.ok(i + 1),
            Some(b'\\') => { if c.get(i + 1).is_none() { return c.none(at); } i += 2; }
            Some(_) => i += 1,
        }
    }
}

pub fn starts_string(b: u8) -> bool { matches!(b, b'"' | b'b' | b'c') }

/// A raw string: `r"…"`, `r#"…"#`, `br##"…"##`, `cr"…"`.
pub fn rust_raw_string(s: &[u8], at: usize) -> Scan {
    let mut c = Cur { s, peek: at };
    let mut i = at;
    if matches!(c.get(i), Some(b'b' | b'c')) { i += 1; }
    if c.get(i) != Some(b'r') { return c.none(at); }
    i += 1;
    let mut hashes = 0;
    while c.get(i) == Some(b'#') { hashes += 1; i += 1; }
    if c.get(i) != Some(b'"') { return c.none(at); }
    i += 1;
    loop {
        match c.get(i) {
            None => return c.none(at),
            Some(b'"') => {
                let mut k = 0;
                while k < hashes && c.get(i + 1 + k) == Some(b'#') { k += 1; }
                if k == hashes { return c.ok(i + 1 + hashes); }
                i += 1;
            }
            Some(_) => i += 1,
        }
    }
}

pub fn starts_raw_string(b: u8) -> bool { matches!(b, b'r' | b'b' | b'c') }

/// A number: integers in any base with `_` and a suffix, floats with a
/// fraction, an exponent or both (`1.` alone when no `.`, digit or name
/// follows).
pub fn rust_number(s: &[u8], at: usize) -> Scan { number(s, at).0 }

/// An integer literal (a number with no fraction or exponent).
pub fn rust_integer(s: &[u8], at: usize) -> Scan {
    let (scan, float) = number(s, at);
    if float { Scan { end: at, peek: scan.peek } } else { scan }
}

/// A float literal (a number with a fraction or an exponent).
pub fn rust_float(s: &[u8], at: usize) -> Scan {
    let (scan, float) = number(s, at);
    if float { scan } else { Scan { end: at, peek: scan.peek } }
}

/// A number and whether it is a float.
fn number(s: &[u8], at: usize) -> (Scan, bool) {
    let mut c = Cur { s, peek: at };
    if !c.is(at, digit) { return (c.none(at), false); }
    let mut i = at;
    let radix = if c.get(at) == Some(b'0') { match c.get(at + 1) { Some(b'x') => 16, Some(b'o') => 8, Some(b'b') => 2, _ => 10 } } else { 10 };
    if radix != 10 {
        i += 2;
        let d = |b: u8| b == b'_' || (b as char).is_digit(radix);
        if !c.is(i, d) { return (c.ok(at + 1), false); }
        while c.is(i, d) { i += 1; }
        return (suffix(&mut c, i), false);
    }
    while c.is(i, |b| digit(b) || b == b'_') { i += 1; }
    let mut float = false;
    if c.get(i) == Some(b'.') && !c.is(i + 1, |b| b == b'.' || ident_start(b)) {
        float = true;
        i += 1;
        while c.is(i, |b| digit(b) || b == b'_') { i += 1; }
    }
    if matches!(c.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(c.get(j), Some(b'+' | b'-')) { j += 1; }
        while c.get(j) == Some(b'_') { j += 1; }
        if c.is(j, digit) {
            while c.is(j, |b| digit(b) || b == b'_') { j += 1; }
            i = j;
            float = true;
        }
    }
    let scan = suffix(&mut c, i);
    // `1f32` is a float by its suffix.
    let float = float || (scan.end > i && s[i] == b'f');
    (scan, float)
}

/// A number's type suffix (`u8`, `f32`, …), if a name follows.
fn suffix(c: &mut Cur, i: usize) -> Scan {
    let mut j = i;
    if c.is(j, |b| b.is_ascii_alphabetic()) {
        while c.is(j, ident_char) { j += 1; }
    }
    let end = j;
    Scan { end, peek: c.peek.max(end) }
}

pub fn starts_digit(b: u8) -> bool { digit(b) }

/// A line comment, to the end of the line (the newline left out).
pub fn line_comment(s: &[u8], at: usize) -> Scan {
    let mut c = Cur { s, peek: at };
    if c.get(at) != Some(b'/') || c.get(at + 1) != Some(b'/') { return c.none(at); }
    let mut i = at + 2;
    loop {
        match c.get(i) {
            None | Some(b'\n') => return c.ok(i),
            Some(_) => i += 1,
        }
    }
}

/// A block comment, nesting (`/* /* */ */`).
pub fn block_comment(s: &[u8], at: usize) -> Scan {
    let mut c = Cur { s, peek: at };
    if c.get(at) != Some(b'/') || c.get(at + 1) != Some(b'*') { return c.none(at); }
    let mut depth = 1;
    let mut i = at + 2;
    loop {
        match c.get(i) {
            None => return c.none(at),
            Some(b'*') if c.get(i + 1) == Some(b'/') => { depth -= 1; i += 2; if depth == 0 { return c.ok(i); } }
            Some(b'/') if c.get(i + 1) == Some(b'*') => { depth += 1; i += 2; }
            Some(_) => i += 1,
        }
    }
}

pub fn starts_slash(b: u8) -> bool { b == b'/' }

fn utf8_len(b: u8) -> usize {
    match b { 0..=0x7f => 1, 0xc0..=0xdf => 2, 0xe0..=0xef => 3, 0xf0..=0xff => 4, _ => 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanners_report_ends_and_reach() {
        assert_eq!(json_string(br#""a\n" x"#, 0), Scan { end: 5, peek: 5 });
        assert_eq!(json_string(br#""a"#, 0).end, 0);
        // It looked at the end (one past the last byte).
        assert_eq!(json_string(br#""a"#, 0).peek, 3);
        assert_eq!(json_number(b"-12.5e+3,", 0), Scan { end: 8, peek: 9 });
        assert_eq!(json_number(b"12", 0), Scan { end: 2, peek: 3 });
        assert_eq!(json_number(b"01", 0).end, 1);
        assert_eq!(rust_ident(b"r#match x", 0).end, 7);
        assert_eq!(rust_lifetime(b"'static", 0).end, 7);
        assert_eq!(rust_lifetime(b"'a'", 0).end, 0);
        assert_eq!(rust_char(b"'a'", 0).end, 3);
        assert_eq!(rust_char(b"'\\u{1F600}'", 0).end, 11);
        assert_eq!(rust_raw_string(br###"r##"a"#b"## "###, 0).end, 11);
        assert_eq!(rust_number(b"1..2", 0).end, 1);
        assert_eq!(rust_number(b"1.5f32", 0).end, 6);
        assert_eq!(rust_number(b"0xffu8", 0).end, 6);
        assert_eq!(rust_number(b"1.max(2)", 0).end, 1);
        assert_eq!(block_comment(b"/* /* */ */x", 0).end, 11);
        assert_eq!(line_comment(b"// a\nb", 0).end, 4);
        assert_eq!(rust_integer(b"12u8", 0).end, 4);
        assert_eq!(rust_integer(b"1.5", 0).end, 0);
        assert_eq!(rust_float(b"1.5", 0).end, 3);
        assert_eq!(rust_float(b"1e3", 0).end, 3);
        assert_eq!(rust_float(b"2f32", 0).end, 4);
        assert_eq!(rust_float(b"0x1f", 0).end, 0);
    }
}
