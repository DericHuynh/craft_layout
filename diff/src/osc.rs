//! OSC 1717 v1: a renderer states, per row, which diff line the row shows,
//! so a host (lazygit) can act on the row under its cursor even though the
//! rendering is no unified diff.
//!
//! - The host asks by setting `OSC1717` to a comma-separated list of the
//!   versions it reads; `V1` among them (items trimmed) turns it on.
//!   Otherwise nothing changes: the output is byte for byte the plain one.
//! - Turned on, the first bytes written are the handshake,
//!   `ESC ] 1717 ; 1 ESC \`, on every path that writes anything.
//! - A record is `ESC ] 1717 ; 1 ; TYPE ; NEW ; OLD ; FILE ESC \`, the first
//!   bytes of its row (before any colour or gutter). The file is last, so
//!   it may hold `;`. `f`: a file's header (no NEW). `h`: the row heading a
//!   shown region, with the region's first new line. `c`, `a`, `d`: a
//!   line of the file, as git's patch has it (`patch.rs`).
//! - A path that is not UTF-8 or holds a control character gets no
//!   records at all.

use crate::patch::{Ident, Kind};
use alloc::string::String;
use alloc::vec::Vec;

/// The handshake: the version alone.
pub const HANDSHAKE: &[u8] = b"\x1b]1717;1\x1b\\";

/// Whether an `OSC1717` value asks for version 1.
pub fn negotiated(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.split(',').any(|item| item.trim() == "V1"))
}

/// The path to name in records: `None` when it is not UTF-8 or holds a
/// control character.
pub fn file_field(path: &[u8]) -> Option<&str> {
    let s = core::str::from_utf8(path).ok()?;
    (!s.chars().any(char::is_control)).then_some(s)
}

/// Appends a record. `kind` is one of `f`, `h`, `c`, `a`, `d`.
pub fn record(out: &mut Vec<u8>, kind: char, new: Option<u32>, old: Option<u32>, file: &str) {
    let mut s = String::with_capacity(24 + file.len());
    s.push_str("\x1b]1717;1;");
    s.push(kind);
    s.push(';');
    if let Some(n) = new { push_num(&mut s, n); }
    s.push(';');
    if let Some(o) = old { push_num(&mut s, o); }
    s.push(';');
    s.push_str(file);
    s.push_str("\x1b\\");
    out.extend_from_slice(s.as_bytes());
}

/// Appends the record of a line, given its identity in git's patch.
pub fn line_record(out: &mut Vec<u8>, id: Ident, file: &str) {
    match id.kind {
        Kind::Deleted => record(out, 'd', Some(id.new), id.old, file),
        Kind::Added => record(out, 'a', Some(id.new), None, file),
        Kind::Context => record(out, 'c', Some(id.new), id.old, file),
    }
}

fn push_num(s: &mut String, n: u32) {
    let mut buf = [0u8; 10];
    let mut i = buf.len();
    let mut n = n;
    loop { i -= 1; buf[i] = b'0' + (n % 10) as u8; n /= 10; if n == 0 { break; } }
    s.push_str(core::str::from_utf8(&buf[i..]).unwrap());
}
