//! The headless text renderer: a file's diff as terminal text, stacked (one
//! column, as a unified diff) or side by side (two columns, each wrapping
//! its own lines), coloured or plain, with OSC 1717 records when asked.
//!
//! Display text is the line without its newline (and a `\r` before it);
//! tabs go to the next multiple of four; other control characters show as
//! `�`. Every character counts one column (wide characters are not
//! measured).

use crate::intern::display;
use crate::osc;
use crate::patch::{self, Kind, PatchMap};
use crate::rows::{self, Region, Row, RowKind};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// How to draw.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub side_by_side: bool,
    /// Columns, for side by side.
    pub width: usize,
    pub color: bool,
}

/// OSC 1717 records to write: the file named in them (`None`: a path that
/// cannot be named, so no records), and git's patch of the pair (`None`:
/// not known, so only file records).
pub struct Records<'p> {
    pub file: Option<&'p str>,
    pub patch: Option<&'p PatchMap>,
}

const RESET: &str = "\x1b[0m";
const DIM: &str = "\x1b[2m";
const BOLD: &str = "\x1b[1m";

/// Colours of a line, and of its changed spans.
fn colors(kind: RowKind, moved: bool) -> (&'static str, &'static str) {
    match (kind, moved) {
        (RowKind::Same, _) => ("", ""),
        (RowKind::Deleted, false) => ("\x1b[31m", "\x1b[1;37;41m"),
        (RowKind::Added, false) => ("\x1b[32m", "\x1b[1;30;42m"),
        (RowKind::Deleted, true) => ("\x1b[35m", "\x1b[1;37;45m"),
        (RowKind::Added, true) => ("\x1b[36m", "\x1b[1;30;46m"),
    }
}

fn sign(row: &Row) -> char {
    match (row.kind, row.moved) { (RowKind::Same, _) => ' ', (RowKind::Deleted, false) => '-', (RowKind::Added, false) => '+', (RowKind::Deleted, true) => '<', (RowKind::Added, true) => '>' }
}

/// A line's display cells: each a character and whether it changed.
fn cells(line: &[u8], row: &Row) -> Vec<(char, bool)> {
    let text = String::from_utf8_lossy(display(line));
    let whole = row.kind != RowKind::Same && row.spans.is_none();
    let in_span = |b: usize| row.spans.as_ref().is_some_and(|s: &Vec<Range<usize>>| s.iter().any(|r| r.contains(&b)));
    let mut out = Vec::with_capacity(text.len());
    for (b, c) in text.char_indices() {
        let changed = !whole && in_span(b);
        if c == '\t' {
            let n = 4 - out.len() % 4;
            for _ in 0..n { out.push((' ', changed)); }
        } else if c.is_control() {
            out.push(('\u{fffd}', changed));
        } else {
            out.push((c, changed));
        }
    }
    out
}

/// Writes cells, switching to the span colour over changed ones.
fn write_cells(out: &mut String, cells: &[(char, bool)], base: &str, span: &str, color: bool) {
    let mut on = false;
    if color && !base.is_empty() { out.push_str(base); }
    for &(c, changed) in cells {
        if color && changed != on {
            out.push_str(RESET);
            out.push_str(if changed { span } else { base });
            on = changed;
        }
        out.push(c);
    }
    if color && (on || !base.is_empty()) { out.push_str(RESET); }
}

/// Digits of the widest line number.
fn digits(n: usize) -> usize { let mut d = 1; let mut n = n; while n >= 10 { n /= 10; d += 1; } d }

fn number(n: Option<u32>, w: usize) -> String { n.map_or_else(|| format!("{:w$}", ""), |n| format!("{:>w$}", n + 1)) }

/// The record of a stacked row: the lines it shows, as git's patch has
/// them (one `c` when both are the same context line).
fn row_records(out: &mut Vec<u8>, row: &Row, rec: &Records<'_>) {
    let (Some(file), Some(patch)) = (rec.file, rec.patch) else { return };
    let b = row.old.map(|o| patch.before(o as usize));
    let a = row.new.map(|n| patch.after(n as usize));
    match (b, a) {
        (Some(b), Some(a)) if b.kind == Kind::Context && a.kind == Kind::Context && b.new == a.new && b.old == a.old => osc::line_record(out, a, file),
        _ => {
            if let Some(b) = b { osc::line_record(out, b, file); }
            if let Some(a) = a { osc::line_record(out, a, file); }
        }
    }
}

/// The `h` record of a region: its first new line.
fn heading_record(out: &mut Vec<u8>, region: &Region, lens: [usize; 2], rec: &Records<'_>) {
    let (Some(file), Some(_)) = (rec.file, rec.patch) else { return };
    let new = if lens[1] == 0 { 0 } else { region.before[1] as u32 + 1 };
    osc::record(out, 'h', Some(new), None, file);
}

fn heading_text(region: &Region) -> String {
    let [b, a] = region.ranges();
    let mut s = patch::header(&crate::lines::Hunk { before: b, after: a });
    if region.skipped > 0 { s.push_str(&format!(" ··· {} unchanged line{}", region.skipped, if region.skipped == 1 { "" } else { "s" })); }
    s
}

/// Writes a file's header row: `header` (the paths), with its `f` record.
pub fn file_header(out: &mut Vec<u8>, header: &str, style: &Style, rec: &Records<'_>) {
    if let Some(file) = rec.file { osc::record(out, 'f', None, None, file); }
    let text = format!("── {header} ──");
    if style.color { out.extend_from_slice(format!("{BOLD}{text}{RESET}\n").as_bytes()) } else { out.extend_from_slice(text.as_bytes()); out.push(b'\n'); }
}

/// Writes a notice row under a file header (binary files, no changes).
pub fn notice(out: &mut Vec<u8>, text: &str, style: &Style) {
    if style.color { out.extend_from_slice(format!("{DIM}{text}{RESET}\n").as_bytes()) } else { out.extend_from_slice(text.as_bytes()); out.push(b'\n'); }
}

/// Writes the regions of a file's diff.
pub fn regions(out: &mut Vec<u8>, regions: &[Region], lines: [&[&[u8]]; 2], style: &Style, rec: &Records<'_>) {
    let lens = [lines[0].len(), lines[1].len()];
    let w = digits(lens[0].max(lens[1]));
    for region in regions {
        if style.side_by_side { side_region(out, region, lines, lens, w, style, rec) } else { stacked_region(out, region, lines, lens, w, style, rec) }
    }
}

fn stacked_region(out: &mut Vec<u8>, region: &Region, lines: [&[&[u8]]; 2], lens: [usize; 2], w: usize, style: &Style, rec: &Records<'_>) {
    heading_record(out, region, lens, rec);
    let head = heading_text(region);
    if style.color { out.extend_from_slice(format!("{DIM}{head}{RESET}\n").as_bytes()) } else { out.extend_from_slice(head.as_bytes()); out.push(b'\n'); }
    for row in &region.rows {
        row_records(out, row, rec);
        let mut s = String::new();
        let gutter = format!("{} {} {} ", number(row.old, w), number(row.new, w), sign(row));
        if style.color { s.push_str(DIM); s.push_str(&gutter); s.push_str(RESET); } else { s.push_str(&gutter); }
        let line = match row.kind { RowKind::Added => lines[1][row.new.unwrap() as usize], _ => lines[0][row.old.unwrap() as usize] };
        let (base, span) = colors(row.kind, row.moved);
        write_cells(&mut s, &cells(line, row), base, span, style.color);
        s.push('\n');
        out.extend_from_slice(s.as_bytes());
    }
}

/// One column's part of a side-by-side row: its lines, wrapped.
struct Column<'r> { row: &'r Row, number: Option<u32>, parts: Vec<Vec<(char, bool)>> }

fn side_region(out: &mut Vec<u8>, region: &Region, lines: [&[&[u8]]; 2], lens: [usize; 2], w: usize, style: &Style, rec: &Records<'_>) {
    let half = style.width.saturating_sub(3) / 2;
    let text_w = half.saturating_sub(w + 3).max(8);
    let half = text_w + w + 3;
    // The heading: its record in the after column only.
    let head = heading_text(region);
    let mut s = Vec::new();
    let left = format!("{:half$}", "");
    s.extend_from_slice(left.as_bytes());
    s.extend_from_slice(" │ ".as_bytes());
    heading_record(&mut s, region, lens, rec);
    if style.color { s.extend_from_slice(format!("{DIM}{head}{RESET}\n").as_bytes()) } else { s.extend_from_slice(head.as_bytes()); s.push(b'\n'); }
    out.extend_from_slice(&s);
    for pair in rows::side_by_side(&region.rows) {
        let column = |side: usize, at: Option<usize>| at.map(|r| {
            let row = &region.rows[r];
            let number = if side == 0 { row.old } else { row.new };
            let line = lines[side][number.unwrap() as usize];
            let cells = cells(line, row);
            let parts: Vec<Vec<(char, bool)>> = if cells.is_empty() { alloc::vec![Vec::new()] } else { cells.chunks(text_w).map(<[_]>::to_vec).collect() };
            Column { row, number, parts }
        });
        let cols = [column(0, pair.left), column(1, pair.right)];
        let height = cols.iter().flatten().map(|c| c.parts.len()).max().unwrap_or(1);
        for k in 0..height {
            let mut line = Vec::new();
            for (side, col) in cols.iter().enumerate() {
                if side == 1 { line.extend_from_slice(" │ ".as_bytes()); }
                let Some(col) = col.as_ref().filter(|c| k < c.parts.len()) else {
                    if side == 0 { line.extend_from_slice(format!("{:half$}", "").as_bytes()); }
                    continue;
                };
                // Each half starts with its record; wrapped parts repeat it.
                if let (Some(file), Some(patch)) = (rec.file, rec.patch) {
                    let id = if side == 0 { patch.before(col.number.unwrap() as usize) } else { patch.after(col.number.unwrap() as usize) };
                    osc::line_record(&mut line, id, file);
                }
                let mut s = String::new();
                let gutter = format!("{} {} ", if k == 0 { number(col.number, w) } else { format!("{:w$}", "") }, if k == 0 { sign(col.row) } else { ' ' });
                if style.color { s.push_str(DIM); s.push_str(&gutter); s.push_str(RESET); } else { s.push_str(&gutter); }
                let (base, span) = colors(col.row.kind, col.row.moved);
                let part = &col.parts[k];
                write_cells(&mut s, part, base, span, style.color);
                if side == 0 { for _ in part.len()..text_w { s.push(' '); } }
                line.extend_from_slice(s.as_bytes());
            }
            line.push(b'\n');
            out.extend_from_slice(&line);
        }
    }
}
