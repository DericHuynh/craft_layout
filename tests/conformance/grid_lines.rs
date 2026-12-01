//! CSS grid line resolution for the translator: a track list's named lines
//! and an item's placement properties (`grid-column-start` and the rest),
//! resolved to origin-zero lines (the explicit grid's first line is 0, lines
//! before it negative) as CSS Grid §8.3 does.

// Shelved mid-integration: `template` parses the track lists; `resolve`
// (named and implicit lines) is not wired into the translator yet.
#![allow(dead_code)]

use std::collections::BTreeMap;

use craft_layout::Track;

/// A track list with the names of its lines (origin zero).
#[derive(Clone, Debug, Default)]
pub struct Template {
    pub tracks: Vec<Track>,
    pub names: BTreeMap<String, Vec<i32>>,
}

impl Template {
    fn name_line(&mut self, name: &str, line: i32) {
        let lines = self.names.entry(name.to_string()).or_default();
        if !lines.contains(&line) {
            lines.push(line);
            lines.sort();
        }
    }

    fn append(&mut self, other: &Template) {
        let offset = self.tracks.len() as i32;
        self.tracks.extend_from_slice(&other.tracks);
        for (name, lines) in &other.names {
            for line in lines { self.name_line(name, line + offset); }
        }
    }

    fn explicit(&self) -> i32 { self.tracks.len() as i32 }

    fn lines_named(&self, name: &str) -> &[i32] {
        self.names.get(name).map_or(&[], |lines| lines.as_slice())
    }

    /// The `n`th line named in `lines` from `first` on; past the named
    /// ones, every implicit line after the explicit grid counts.
    fn nth_forwards(&self, lines: &[i32], first: i32, n: i32) -> i32 {
        let first = first.max(0);
        let after: Vec<i32> = lines.iter().copied().filter(|&line| line >= first).collect();
        match after.get(n as usize - 1) {
            Some(&line) => line,
            None => first.max(self.explicit() + 1) + (n - after.len() as i32) - 1,
        }
    }

    /// The `n`th line named in `lines` back from `last`; past the named
    /// ones, every implicit line before the explicit grid counts.
    fn nth_backwards(&self, lines: &[i32], last: i32, n: i32) -> i32 {
        let last = last.min(self.explicit());
        let before: Vec<i32> = lines.iter().copied().filter(|&line| line <= last).collect();
        match before.len().checked_sub(n as usize) {
            Some(index) => before[index],
            None => last.min(-1) - (n - before.len() as i32) + 1,
        }
    }

    /// A line given by name (with `index`, from 1; negative from the end;
    /// 0 when none was given), at an item's start or end edge.
    fn named_line(&self, name: &str, index: i32, end: bool) -> i32 {
        if index == 0 {
            // A name alone first matches a named area's edge.
            let edge = format!("{name}-{}", if end { "end" } else { "start" });
            if let Some(&line) = self.lines_named(&edge).first() {
                return line;
            }
        }
        let lines = self.lines_named(name);
        if index >= 0 { self.nth_forwards(lines, 0, index.max(1)) } else { self.nth_backwards(lines, self.explicit(), -index) }
    }
}

/// Splits on spaces outside parentheses and brackets.
pub fn split(raw: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0i32, 0);
    for (i, c) in raw.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ' ' if depth == 0 => {
                if i > start { parts.push(&raw[start..i]); }
                start = i + 1;
            }
            _ => {}
        }
    }
    if raw.len() > start { parts.push(&raw[start..]); }
    parts
}

/// Parses a track list with its line names; `track` parses one track (or
/// fails, returning the error).
pub fn template(raw: &str, track: &dyn Fn(&str) -> Result<Vec<Track>, String>) -> Result<Template, String> {
    let mut out = Template::default();
    for part in split(raw) {
        if let Some(names) = part.strip_prefix('[').and_then(|p| p.strip_suffix(']')) {
            let line = out.explicit();
            for name in names.split_whitespace() { out.name_line(name, line); }
        } else if let Some(inner) = part.strip_prefix("repeat(").and_then(|p| p.strip_suffix(')')) {
            let (count, list) = inner.split_once(',').ok_or("repeat")?;
            let count: usize = count.trim().parse().map_err(|_| format!("track repeat({count})"))?;
            let one = template(list.trim(), track)?;
            for _ in 0..count { out.append(&one); }
        } else {
            out.tracks.extend(track(part)?);
        }
    }
    Ok(out)
}

/// One side of a placement.
#[derive(Clone, Debug, PartialEq)]
enum Side {
    Auto,
    /// A line: its index (0 when only named) and name.
    Line(i32, Option<String>),
    /// A span: its count (0 when only named) and name.
    Span(i32, Option<String>),
}

fn side(raw: Option<&str>) -> Result<Side, String> {
    let raw = raw.unwrap_or("auto").trim();
    if raw == "auto" { return Ok(Side::Auto); }
    let (mut span, mut index, mut name) = (false, None, None);
    for token in raw.split_whitespace() {
        if token == "span" { span = true; }
        else if let Ok(n) = token.parse::<i32>() { index = Some(n); }
        else { name = Some(token.to_string()); }
    }
    Ok(match (span, index) {
        (true, n) => {
            let n = n.unwrap_or(0);
            if n < 0 || (n == 0 && name.is_none()) { return Err(format!("grid span {raw}")); }
            Side::Span(n, name)
        }
        (false, Some(0)) => return Err(format!("grid line {raw}")),
        (false, n) => Side::Line(n.unwrap_or(0), name),
    })
}

/// An item's placement on one axis: origin-zero lines, or automatic with a span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Definite(i32, i32),
    Auto(i32),
}

/// Resolves an item's start and end properties against `template`.
pub fn resolve(template: &Template, start: Option<&str>, end: Option<&str>) -> Result<Placement, String> {
    let explicit = template.explicit();
    let line = |side: &Side, end_edge: bool| -> Option<i32> {
        match side {
            Side::Line(n, Some(name)) => Some(template.named_line(name, *n, end_edge)),
            Side::Line(n, None) if *n > 0 => Some(n - 1),
            Side::Line(n, None) => Some(explicit + 1 + n),
            _ => None,
        }
    };
    let (start, end) = (side(start)?, side(end)?);
    let (first, last) = (line(&start, false), line(&end, true));
    Ok(match (first, last) {
        (Some(a), Some(b)) => if a == b { Placement::Definite(a, a + 1) } else { Placement::Definite(a.min(b), a.max(b)) },
        (Some(a), None) => match &end {
            Side::Span(n, Some(name)) => Placement::Definite(a, template.nth_forwards(template.lines_named(name), a + 1, (*n).max(1))),
            Side::Span(n, None) => Placement::Definite(a, a + n),
            _ => Placement::Definite(a, a + 1),
        },
        (None, Some(b)) => match &start {
            Side::Span(n, Some(name)) => Placement::Definite(template.nth_backwards(template.lines_named(name), b - 1, (*n).max(1)), b),
            Side::Span(n, None) => Placement::Definite(b - n, b),
            _ => Placement::Definite(b - 1, b),
        },
        // Automatic: a span on the start side counts; a named span is one track.
        (None, None) => match (&start, &end) {
            (Side::Span(n, None), _) | (Side::Auto, Side::Span(n, None)) => Placement::Auto(*n),
            _ => Placement::Auto(1),
        },
    })
}
