//! No leftover debug (ROADMAP §3): the sources carry no `dbg!` and no `DBG`
//! markers, print only where printing is the point, and every ignored test
//! says why it is ignored.
//!
//! A print that is meant to stay is added to `PRINTS` with the reason.

use std::path::{Path, PathBuf};

/// Library sources, relative to `ui/`.
const SOURCES: [&str; 6] = ["src", "scene/src", "gallery/src", "../flat/src", "../space/src", "../reactive/planes/src"];

/// Test sources, relative to `ui/`.
const TESTS: [&str; 2] = ["tests", "gallery/tests"];

/// The prints that stay, by file: how many, and why.
const PRINTS: [(&str, usize, &str); 13] = [
    ("src/log.rs", 1, "warnings with no boundary to go to, on stderr under std"),
    ("src/graph/scene.rs", 2, "the engine report asked for with CRAFT_FLAT_REPORT"),
    ("src/text/outline.rs", 2, "the error measured by two rasteriser tests"),
    ("src/text.rs", 1, "a font test saying it skipped for want of the font"),
    ("src/blame.rs", 1, "which element a panic unwound through"),
    ("../reactive/planes/src/trace.rs", 1, "which rule or effect a panic unwound through"),
    ("../reactive/planes/src/hot.rs", 1, "a failed native hot patch, in the terminal of a development build"),
    ("../reactive/planes/src/hot/automatic/watch.rs", 1, "why a live edit was not taken, in the terminal of a development build"),
    ("../reactive/planes/src/hot/rules/watch.rs", 1, "why an edited rule was not taken, in the terminal of a development build"),
    ("gallery/src/bin/craft.rs", 10, "the output of the `craft i18n` command"),
    ("gallery/src/bin/craft/preview.rs", 2, "the output of the `craft i18n` command"),
    ("src/highlight.rs", 1, "a print in Rust source that a highlighter test colors"),
    ("gallery/src/stories/inputs.rs", 1, "a print in the code editor story's Rust sample"),
];

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The code of a line: none for a comment line, else up to a `//` comment.
fn code(line: &str) -> Option<&str> {
    let t = line.trim_start();
    if t.starts_with("//") {
        return None;
    }
    Some(t.split(" // ").next().unwrap_or(t))
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `path` as the tables above name it: relative to `ui/`.
fn relative(path: &Path) -> String {
    path.strip_prefix(root()).unwrap_or(path).display().to_string()
}

#[test]
fn sources_carry_no_debug_and_print_only_where_meant() {
    let mut paths = vec![];
    for dir in SOURCES {
        files(&root().join(dir), &mut paths);
    }
    assert!(paths.len() > 100, "found only {} source files", paths.len());
    let mut faults = vec![];
    let mut prints = std::collections::BTreeMap::<String, Vec<usize>>::new();
    for path in &paths {
        let text = std::fs::read_to_string(path).unwrap();
        let name = relative(path);
        for (i, line) in text.lines().enumerate() {
            let Some(code) = code(line) else { continue };
            if code.contains("dbg!(") {
                faults.push(format!("{name}:{}: dbg!", i + 1));
            }
            if code.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|w| w == "DBG") {
                faults.push(format!("{name}:{}: a DBG marker", i + 1));
            }
            if ["println!(", "eprintln!(", "print!(", "eprint!("].iter().any(|m| code.contains(m)) {
                prints.entry(name.clone()).or_default().push(i + 1);
            }
        }
    }
    for (file, lines) in &prints {
        match PRINTS.iter().find(|(f, ..)| f == file) {
            Some((_, n, _)) if lines.len() <= *n => {}
            Some((_, n, why)) => faults.push(format!("{file}: {} prints at lines {lines:?}, {n} allowed ({why})", lines.len())),
            None => faults.push(format!("{file}: prints at lines {lines:?}; remove them, or add the file to PRINTS with the reason")),
        }
    }
    assert!(faults.is_empty(), "leftover debug:\n{}", faults.join("\n"));
}

#[test]
fn every_ignored_test_says_why() {
    let mut paths = vec![];
    for dir in TESTS {
        files(&root().join(dir), &mut paths);
    }
    let mut faults = vec![];
    for path in &paths {
        let text = std::fs::read_to_string(path).unwrap();
        for (i, line) in text.lines().enumerate() {
            // Spelled in two halves so that this line does not match itself.
            if code(line).is_some_and(|c| c.contains(concat!("#[", "ignore]"))) {
                faults.push(format!("{}:{}", relative(path), i + 1));
            }
        }
    }
    assert!(faults.is_empty(), "ignored without a reason (write #[ignore = \"why\"]):\n{}", faults.join("\n"));
}
