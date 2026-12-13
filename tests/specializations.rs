//! The batch fast paths never take a layout apart with a rest pattern.
//!
//! A fast path is one arrangement's implementation for the layouts it was
//! written for (`docs/history/LAYOUT.md` §2.2). It recognizes them through
//! `arrangement::{stack, wrap, greedy, lineless, equal_cells, any_grid}`, or
//! with a pattern that names every field of the layout. Either way a new
//! policy is a compile error at each of them, where its author decides
//! whether the fast path handles it. A pattern ending in `..` would accept
//! the new policy silently: wrap balance and lanes each had to be excluded
//! from fast paths by hand, after the fact.
//!
//! ```sh
//! cargo test --test specializations
//! ```
use std::path::{Path, PathBuf};

/// The scheduler, its fast paths and the preparation passes.
fn sources() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![root.join("sizing_fill.rs"), root.join("layout_tree/batch.rs")];
    for (folder, prefix) in [("layout_tree/batch", ""), ("", "prepare_")] {
        for entry in std::fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if name.ends_with(".rs") && name.starts_with(prefix) && path.is_file() {
                files.push(path);
            }
        }
    }
    files.sort();
    files.dedup();
    files
}

/// The rest patterns over a layout in `text`, by line: `ChildrenLayout::Sequence { .., .. }`
/// and `ChildrenLayout::Grid { .., .. }` whose braces close after a `..`.
fn rest_patterns(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    for variant in ["ChildrenLayout::Sequence", "ChildrenLayout::Grid"] {
        let mut from = 0;
        while let Some(at) = text[from..].find(variant) {
            let start = from + at + variant.len();
            from = start;
            let rest = text[start..].trim_start();
            if !rest.starts_with('{') { continue; }
            // To the brace that closes the variant's fields.
            let (mut depth, mut end) = (0usize, None);
            for (i, c) in rest.char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => { depth -= 1; if depth == 0 { end = Some(i); break; } }
                    _ => {}
                }
            }
            let Some(end) = end else { continue };
            // A rest pattern closes the braces; a struct update (`..base`) names a value.
            if rest[..end].trim_end().ends_with("..") {
                found.push(text[..start].matches('\n').count() + 1);
            }
        }
    }
    found.sort();
    found
}

#[test]
fn the_scanner_tells_a_rest_pattern_from_a_full_one() {
    assert_eq!(rest_patterns("match l { ChildrenLayout::Sequence { axis, lines: None, .. } => 1 }"), [1]);
    assert_eq!(rest_patterns("x\nlet ChildrenLayout::Grid {\n    main_axis,\n    ..\n} = l else { return };"), [2]);
    assert_eq!(rest_patterns("matches!(l, ChildrenLayout::Grid { .. })"), [1]);
    assert!(rest_patterns("ChildrenLayout::Sequence { axis, arrange: _, spacing: _, lines: Some(Lines { gap, .. }) }").is_empty());
    assert!(rest_patterns("ChildrenLayout::Sequence { axis, ..base }; ChildrenLayout::Free").is_empty());
}

#[test]
fn no_fast_path_takes_a_layout_apart_with_a_rest_pattern() {
    let files = sources();
    assert!(files.len() > 20, "the fast paths' sources: {}", files.len());
    let mut found = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        for line in rest_patterns(&text) {
            found.push(format!("{}:{line}", file.strip_prefix(env!("CARGO_MANIFEST_DIR")).unwrap().display()));
        }
    }
    assert!(found.is_empty(), "name every field, or ask `arrangement` for the specialization:\n{}", found.join("\n"));
}
