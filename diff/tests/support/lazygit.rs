//! The reader's side of OSC 1717, ported from lazygit (MIT) as a test
//! oracle: `parseDiffLineMetadata` (pkg/gui/controllers/helpers/
//! diff_line_parser.go), and the record handling of its escape interpreter
//! (pkg/gocui/escape.go): an OSC ends at BEL or ESC \, a 1717 payload with
//! no `;` (the handshake) attaches to no row, and records written back to
//! back all stay with their row.
#![allow(dead_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineType { Context, Added, Deleted, FileHeader, HunkHeader }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed { pub path: String, pub kind: LineType, pub new: i64, pub old: i64 }

/// `parseDiffLineMetadata`: `None` for a payload of an unknown version or
/// shape.
pub fn parse_diff_line_metadata(payload: &str) -> Option<Parsed> {
    let fields: Vec<&str> = payload.splitn(5, ';').collect();
    if fields.len() < 5 || fields[0] != "1" { return None; }
    let kind = match fields[1] { "c" => LineType::Context, "a" => LineType::Added, "d" => LineType::Deleted, "f" => LineType::FileHeader, "h" => LineType::HunkHeader, _ => return None };
    let new = if !fields[2].is_empty() { fields[2].parse().ok()? } else if kind != LineType::FileHeader { return None } else { 0 };
    let old = if !fields[3].is_empty() { fields[3].parse().ok()? } else { 0 };
    Some(Parsed { path: fields[4].to_string(), kind, new, old })
}

/// A rendered row: the 1717 payloads it carries (in order), whether they
/// all come before its first other byte, and its text with every escape
/// sequence taken out.
#[derive(Debug, Default)]
pub struct Row { pub records: Vec<String>, pub records_lead: bool, pub text: String }

/// Reads output as a host would: whether it starts with the handshake, and
/// its rows.
pub fn read(out: &[u8]) -> (bool, Vec<Row>) {
    let handshake = out.starts_with(b"\x1b]1717;1\x1b\\");
    let mut rows = Vec::new();
    let mut row = Row { records_lead: true, ..Row::default() };
    let mut text: Vec<u8> = Vec::new();
    let mut seen_other = false;
    let mut i = 0;
    while i < out.len() {
        let b = out[i];
        if b == b'\n' {
            row.text = String::from_utf8_lossy(&text).into_owned();
            rows.push(std::mem::replace(&mut row, Row { records_lead: true, ..Row::default() }));
            text.clear();
            seen_other = false;
            i += 1;
            continue;
        }
        if b == 0x1b && out.get(i + 1) == Some(&b']') {
            // OSC: number, ';', payload, then BEL or ESC \.
            let mut j = i + 2;
            while j < out.len() && out[j] != 0x07 && !(out[j] == 0x1b && out.get(j + 1) == Some(&b'\\')) { j += 1; }
            let body = String::from_utf8_lossy(&out[i + 2..j]).into_owned();
            let end = if j < out.len() && out[j] == 0x07 { j + 1 } else { j + 2 };
            if let Some(payload) = body.strip_prefix("1717;") {
                // The handshake (no ';') attaches to nothing.
                if payload.contains(';') {
                    if seen_other { row.records_lead = false; }
                    row.records.push(payload.to_string());
                }
            } else {
                seen_other = true;
            }
            i = end;
            continue;
        }
        if b == 0x1b && out.get(i + 1) == Some(&b'[') {
            let mut j = i + 2;
            while j < out.len() && !(0x40..=0x7e).contains(&out[j]) { j += 1; }
            seen_other = true;
            i = j + 1;
            continue;
        }
        seen_other = true;
        text.push(b);
        i += 1;
    }
    if !text.is_empty() || !row.records.is_empty() { row.text = String::from_utf8_lossy(&text).into_owned(); rows.push(row); }
    (handshake, rows)
}

/// What git's `-U0` patch says of each line, worked out here from its
/// hunk headers alone (independently of the crate's `patch.rs`): the
/// deleted before lines with the after line each stands before, the added
/// after lines, and the line across from every other line.
pub struct GitLines {
    pub deleted: std::collections::BTreeMap<i64, i64>,
    pub added: std::collections::BTreeSet<i64>,
    /// Before line -> after line, for lines neither deleted nor added.
    pub same: std::collections::BTreeMap<i64, i64>,
}

pub fn git_lines(patch: &str, lens: [i64; 2]) -> GitLines {
    let mut g = GitLines { deleted: Default::default(), added: Default::default(), same: Default::default() };
    let (mut o, mut n) = (1i64, 1i64);
    let mut hunks = Vec::new();
    for line in patch.lines().filter(|l| l.starts_with("@@ ")) {
        let mut parts = line.split(' ');
        parts.next();
        let side = |s: &str| -> (i64, i64) { let s = &s[1..]; match s.split_once(',') { Some((a, b)) => (a.parse().unwrap(), b.parse().unwrap()), None => (s.parse().unwrap(), 1) } };
        hunks.push((side(parts.next().unwrap()), side(parts.next().unwrap())));
    }
    for ((os, oc), (ns, nc)) in hunks {
        // First line of the hunk on each side (a side with none: the line
        // after the one named).
        let (of, nf) = (if oc == 0 { os + 1 } else { os }, if nc == 0 { ns + 1 } else { ns });
        while o < of { g.same.insert(o, n); o += 1; n += 1; }
        for k in 0..oc { g.deleted.insert(of + k, if lens[1] == 0 { 0 } else { nf }); }
        for k in 0..nc { g.added.insert(nf + k); }
        o = of + oc;
        n = nf + nc;
    }
    while o <= lens[0] { g.same.insert(o, n); o += 1; n += 1; }
    g
}
