//! Bench-side editor. Rust-analyzer runs in a separate process.
extern crate alloc;

#[path = "../../../../../ui/src/rx/editor_storage.rs"]
mod storage;

use craft_syntax::highlight::{Captured, Highlighter, paint};
use craft_syntax::{Document, NodeId};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{self, BufRead, Write};
use std::ops::Range;
use std::time::Instant;
use storage::{Document as Buffer, Storage};

const HISTORY: usize = 48;

struct Undo {
    root: Buffer,
    range: Range<usize>,
    replaced: String,
}

fn lsp_position(doc: &Buffer, byte: usize) -> Value {
    let line = doc.row_at(byte);
    let character = doc.utf16_offset(byte) - doc.utf16_offset(doc.line_start(line));
    json!({ "line": line, "character": character })
}

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let storage = match args.next().as_deref() {
        Some("rope") => Storage::Rope,
        Some("pieces") => Storage::Pieces,
        _ => panic!("expected rope or pieces"),
    };
    let initial = std::fs::read_to_string(args.next().expect("Rust source file"))?;
    let lang = craft_syntax::langs::by_name("rust").unwrap();
    let (query, _, _) = craft_syntax::langs::queries("rust").unwrap();
    let highlighter = Highlighter::new(lang.clone(), query).unwrap();
    let mut syntax = Document::parse(lang, initial.clone());
    let mut root = Buffer::open(initial, storage);
    let mut history = VecDeque::<Undo>::with_capacity(HISTORY);
    let mut captures: HashMap<NodeId, Vec<Captured>> = HashMap::new();
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    writeln!(stdout, "{{\"ready\":true}}")?;
    stdout.flush()?;

    for command in io::stdin().lock().lines() {
        let command: Value = serde_json::from_str(&command?).expect("replay command");
        if let Some(path) = command["finish"].as_str() {
            // Verify after reporting the kernel high-water mark. The oracle
            // output's full materialization is outside the editing workload.
            let status = std::fs::read_to_string("/proc/self/status")?;
            let kib = status
                .lines()
                .find_map(|line| {
                    line.strip_prefix("VmHWM:")?
                        .split_whitespace()
                        .next()?
                        .parse::<usize>()
                        .ok()
                })
                .unwrap();
            let mut text = String::with_capacity(root.len());
            root.append_range(0..root.len(), &mut text);
            assert_eq!(text, syntax.text(), "syntax consumed the same edit journal");
            std::fs::write(path, text)?;
            writeln!(stdout, "{}", json!({ "peak_kib": kib }))?;
            stdout.flush()?;
            break;
        }

        let start = Instant::now();
        let undo = command["undo"].as_bool().unwrap_or(false);
        let (range, replacement, next) = if undo {
            let step = history.pop_back().expect("retained undo step");
            (step.range, step.replaced, step.root)
        } else {
            let range = command["start"].as_u64().unwrap() as usize
                ..command["end"].as_u64().unwrap() as usize;
            let replacement = command["text"].as_str().unwrap().to_owned();
            let replaced = root.slice(range.clone()).into_owned();
            let next = root.replace(range.clone(), &replacement);
            if history.len() == HISTORY {
                history.pop_front();
            }
            history.push_back(Undo {
                root: root.clone(),
                range: range.start..range.start + replacement.len(),
                replaced,
            });
            (range, replacement, next)
        };

        let lsp = json!({
            "range": { "start": lsp_position(&root, range.start), "end": lsp_position(&root, range.end) },
            "text": replacement,
        });
        let lsp_ready = start.elapsed();
        writeln!(
            stdout,
            "{}",
            json!({ "change": lsp, "lsp_ready_us": lsp_ready.as_secs_f64() * 1e6 })
        )?;
        stdout.flush()?;

        let row = next.row_at(range.start);
        let visible = next.line_start(row.saturating_sub(12))..if row + 29 < next.lines() {
            next.line_start(row + 29)
        } else {
            next.len()
        };
        syntax.edit(range, &replacement);
        let changes = syntax.reparse();
        for node in changes.removed {
            captures.remove(&node);
        }
        let tree = syntax.tree();
        let chunks = highlighter.chunks_in(tree, visible.clone());
        for chunk in &chunks {
            captures.entry(chunk.node).or_insert_with(|| {
                highlighter.chunk_captures(
                    tree.node(chunk.node).unwrap(),
                    chunk.whole,
                    syntax.text(),
                )
            });
        }
        let spans = paint(
            chunks
                .iter()
                .map(|chunk| (chunk, captures[&chunk.node].as_slice())),
        );
        let visible_bytes = next.slice(visible.clone());
        let mut signature = 0u64;
        for span in spans {
            let low = span.range.start.max(visible.start);
            let high = span.range.end.min(visible.end);
            if low >= high || highlighter.class(span.capture).is_none() {
                continue;
            }
            let text = &visible_bytes[low - visible.start..high - visible.start];
            signature = signature
                .wrapping_mul(31)
                .wrapping_add(span.capture as u64 + 1);
            for byte in text.bytes() {
                signature = signature.wrapping_mul(31).wrapping_add(u64::from(byte));
            }
        }
        let highlights = start.elapsed();
        root = next;
        writeln!(
            stdout,
            "{}",
            json!({
                "highlights_us": highlights.as_secs_f64() * 1e6,
                "signature": signature,
                "reused_nodes": changes.reused,
            })
        )?;
        stdout.flush()?;
    }
    Ok(())
}
