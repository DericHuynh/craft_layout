//! Storage-only replay against actual UTF-8 source. Rendering is measured by
//! the separate GPUI/Rune/Craft project replay.
#[path = "../../../ui/src/rx/editor_storage.rs"]
mod tree;
extern crate alloc;

use std::{collections::{HashSet, VecDeque}, ops::Range, sync::Arc, time::{Duration, Instant}};
use tree::{Document, Storage};

const HISTORY: usize = 48;
const STEPS: usize = 192;
const ROUNDS: usize = 9;

#[derive(Clone)]
struct Flat { text: Arc<String>, starts: Arc<[usize]> }

impl Flat {
    fn open(text: String) -> Self {
        let starts = std::iter::once(0).chain(line_starts(&text, 0)).collect();
        Self { text: Arc::new(text), starts }
    }

    fn replace(&self, old: Range<usize>, replacement: &str) -> Self {
        let mut text = String::with_capacity(self.text.len() - old.len() + replacement.len());
        text.push_str(&self.text[..old.start]);
        text.push_str(replacement);
        text.push_str(&self.text[old.end..]);
        let first = self.starts.partition_point(|&at| at <= old.start);
        let last = self.starts.partition_point(|&at| at <= old.end);
        let mut starts = Vec::with_capacity(self.starts.len() - (last - first) + replacement.matches('\n').count());
        starts.extend_from_slice(&self.starts[..first]);
        starts.extend(line_starts(replacement, old.start));
        starts.extend(self.starts[last..].iter().map(|&at| at - old.end + old.start + replacement.len()));
        Self { text: Arc::new(text), starts: starts.into() }
    }

    fn retained_bytes(snapshots: &[Self]) -> usize {
        let mut seen_text = HashSet::new();
        let mut seen_starts = HashSet::new();
        snapshots.iter().map(|doc| {
            let text = if seen_text.insert(Arc::as_ptr(&doc.text)) { doc.text.capacity() + size_of::<String>() + 2 * size_of::<usize>() } else { 0 };
            let starts = if seen_starts.insert(Arc::as_ptr(&doc.starts).cast::<usize>()) { size_of_val(doc.starts.as_ref()) + 2 * size_of::<usize>() } else { 0 };
            text + starts
        }).sum()
    }
}

fn line_starts(text: &str, offset: usize) -> impl Iterator<Item = usize> + '_ {
    text.match_indices('\n').map(move |(at, _)| offset + at + 1)
}

#[derive(Clone, Copy, Debug)]
enum Backend { Flat, Rope, Pieces }

#[derive(Clone)]
enum Buffer { Flat(Flat), Tree(Document) }

impl Buffer {
    fn open(text: String, mode: Backend) -> Self {
        match mode {
            Backend::Flat => Self::Flat(Flat::open(text)),
            Backend::Rope => Self::Tree(Document::open(text, Storage::Rope)),
            Backend::Pieces => Self::Tree(Document::open(text, Storage::Pieces)),
        }
    }

    fn len(&self) -> usize {
        match self { Self::Flat(doc) => doc.text.len(), Self::Tree(doc) => doc.len() }
    }

    fn lines(&self) -> usize {
        match self { Self::Flat(doc) => doc.starts.len(), Self::Tree(doc) => doc.lines() }
    }

    fn line_start(&self, line: usize) -> usize {
        match self { Self::Flat(doc) => doc.starts[line], Self::Tree(doc) => doc.line_start(line) }
    }

    fn utf16_offset(&self, at: usize) -> usize {
        match self { Self::Flat(doc) => doc.text[..at].encode_utf16().count(), Self::Tree(doc) => doc.utf16_offset(at) }
    }

    fn append(&self, range: Range<usize>, out: &mut String) {
        match self { Self::Flat(doc) => out.push_str(&doc.text[range]), Self::Tree(doc) => doc.append_range(range, out) }
    }

    fn replace(&self, old: Range<usize>, replacement: &str) -> Buffer {
        match self {
            Self::Flat(doc) => Self::Flat(doc.replace(old, replacement)),
            Self::Tree(doc) => Self::Tree(doc.replace(old, replacement)),
        }
    }

    fn retained_bytes(history: &VecDeque<Self>, current: &Self) -> usize {
        let all = history.iter().chain(std::iter::once(current));
        match current {
            Self::Flat(_) => Flat::retained_bytes(&all.filter_map(|doc| match doc { Self::Flat(doc) => Some(doc.clone()), _ => None }).collect::<Vec<_>>()),
            Self::Tree(_) => Document::retained_bytes(&all.filter_map(|doc| match doc { Self::Tree(doc) => Some(doc.clone()), _ => None }).collect::<Vec<_>>()),
        }
    }
}

struct Edit { range: Range<usize>, replacement: &'static str, viewport: usize, undo: bool }

fn seq(source: &str) -> (Vec<Edit>, String) {
    let mut text = source.to_owned();
    let mut edits = Vec::new();
    let replacements = ["/", "*", " viewport edit", " */", "\n", "// keep: café 🦀\n", ""];
    let mut at = 0;
    for i in 0..STEPS {
        let starts: Vec<_> = std::iter::once(0).chain(line_starts(&text, 0)).collect();
        let part = i / replacements.len();
        let row = match part % 4 {
            0 => 8.min(starts.len() - 1),
            1 => starts.len() / 2,
            2 => starts.len().saturating_sub(12),
            _ => starts.len() / 3,
        };
        if i % replacements.len() == 0 { at = starts[row]; }
        let replacement = replacements[i % replacements.len()];
        let undo = i % 17 == 16;
        let count = if replacement.is_empty() { text[..at].chars().next_back().map_or(0, char::len_utf8) } else { 0 };
        let range = at - count..at;
        if !undo {
            text.replace_range(range.clone(), replacement);
            at = range.start + replacement.len();
        }
        edits.push(Edit { range, replacement, viewport: row.saturating_sub(8), undo });
    }
    (edits, text)
}

#[derive(Default)]
struct Timings {
    open: Vec<Duration>, edit: Vec<Duration>, scroll: Vec<Duration>, undo: Vec<Duration>,
    replay: Vec<Duration>, materialize: Vec<Duration>, retained: usize,
}

fn run(mode: Backend, source: String, edits: &[Edit], expected: &str, timings: &mut Timings) {
    let now = Instant::now();
    let mut doc = Buffer::open(source, mode);
    timings.open.push(now.elapsed());
    let mut history = VecDeque::with_capacity(HISTORY);
    let mut scratch = String::new();
    let now = Instant::now();
    for step in edits {
        let start = Instant::now();
        let next = doc.replace(step.range.clone(), step.replacement);
        if history.len() == HISTORY { history.pop_front(); }
        history.push_back(std::mem::replace(&mut doc, next));
        timings.edit.push(start.elapsed());
        let start = Instant::now();
        let first = doc.line_start(step.viewport);
        let end = if step.viewport + 40 < doc.lines() { doc.line_start(step.viewport + 40) } else { doc.len() };
        scratch.clear();
        doc.append(first..end, &mut scratch);
        std::hint::black_box((scratch.as_str(), doc.utf16_offset(first)));
        timings.scroll.push(start.elapsed());
        if step.undo {
            let start = Instant::now();
            doc = history.pop_back().unwrap();
            timings.undo.push(start.elapsed());
        }
    }
    timings.replay.push(now.elapsed());
    timings.retained = timings.retained.max(Buffer::retained_bytes(&history, &doc));
    let start = Instant::now();
    let mut complete = String::with_capacity(doc.len());
    doc.append(0..doc.len(), &mut complete);
    timings.materialize.push(start.elapsed());
    assert_eq!(complete, expected, "replay bytes for {mode:?}");
}

fn quantiles(times: &[Duration]) -> String {
    let mut sorted = times.to_vec();
    sorted.sort_unstable();
    let p50 = sorted[sorted.len() / 2].as_secs_f64() * 1e6;
    let p95 = sorted[(sorted.len() * 95).div_ceil(100) - 1].as_secs_f64() * 1e6;
    format!("{p50:.2} / {p95:.2}")
}

fn main() {
    let paths: Vec<_> = std::env::args_os().skip(1).collect();
    assert!(!paths.is_empty(), "pass one or more UTF-8 source files");
    for path in paths {
        let source = std::fs::read_to_string(&path).expect("read source fixture");
        let (edits, expected) = seq(&source);
        let modes = [Backend::Flat, Backend::Rope, Backend::Pieces];
        let mut measurements: [Timings; 3] = std::array::from_fn(|_| Timings::default());
        for round in 0..ROUNDS {
            for offset in 0..modes.len() {
                let index = (round + offset) % modes.len();
                run(modes[index], source.clone(), &edits, &expected, &mut measurements[index]);
            }
        }
        println!("\n{} ({} bytes, {} lines)", path.to_string_lossy(), source.len(), 1 + source.bytes().filter(|&b| b == b'\n').count());
        println!("| Buffer | Open (µs) | Edit (µs) | Viewport (µs) | Undo (µs) | Replay (µs) | Materialize (µs) | Retained (MiB) |\n|---|---:|---:|---:|---:|---:|---:|---:|");
        for (mode, times) in modes.into_iter().zip(measurements) {
            println!("| {mode:?} | {} | {} | {} | {} | {} | {} | {:.2} |", quantiles(&times.open), quantiles(&times.edit), quantiles(&times.scroll), quantiles(&times.undo), quantiles(&times.replay), quantiles(&times.materialize), times.retained as f64 / 1048576.0);
        }
    }
}
