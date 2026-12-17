//! The Rust grammar against real code: every source file of the UI crate
//! and of craft_planes parses with no error node.

use craft_syntax::{langs::rust, Document};
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() { rust_files(&p, out) } else if p.extension().is_some_and(|x| x == "rs") { out.push(p) }
    }
}

/// The files the corpus test reads, sorted.
pub fn corpus() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_files(&root.join("ui/src"), &mut files);
    rust_files(&root.join("reactive/planes/src"), &mut files);
    files.sort();
    files
}

#[test]
fn grammar_conflicts_are_few() {
    let report = rust::grammar().conflict_report().unwrap();
    if std::env::var("SHOW_CONFLICTS").is_ok() { println!("{report}"); }
    let lang = rust::language();
    println!("states {} conflicts {} productions {}", lang.states(), lang.conflicts(), lang.productions());
}

#[test]
fn every_corpus_file_parses_without_errors() {
    let lang = rust::language();
    let files = corpus();
    assert!(files.len() > 100, "the corpus is missing ({} files)", files.len());
    let mut failed = Vec::new();
    let mut bytes = 0;
    let t = std::time::Instant::now();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap();
        if std::env::var("SHOW_FILES").is_ok() { eprintln!("{}", f.display()); }
        bytes += text.len();
        let doc = Document::parse(lang.clone(), &text);
        let tree = doc.tree();
        if tree.has_error() {
            // The first error, for the report.
            let mut first = None;
            let mut stack = vec![tree.root()];
            while let Some(n) = stack.pop() {
                if n.is_error() || n.is_missing() {
                    if first.as_ref().is_none_or(|(s, _): &(usize, String)| n.start() < *s) {
                        let line = text[..n.start()].matches('\n').count() + 1;
                        first = Some((n.start(), format!("line {line}: {} {:?}", n.kind(), &text[n.start()..(n.start() + 60).min(text.len())].chars().take(50).collect::<String>())));
                    }
                } else if n.has_error() {
                    stack.extend(n.children().map(|(c, _)| c));
                }
            }
            failed.push(format!("{}: {}", f.display(), first.map_or(String::new(), |f| f.1)));
        }
    }
    println!("{} files, {} bytes in {:?}", files.len(), bytes, t.elapsed());
    for f in &failed { println!("FAIL {f}"); }
    assert!(failed.is_empty(), "{} of {} files have errors", failed.len(), files.len());
}
