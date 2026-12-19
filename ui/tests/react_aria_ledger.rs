//! The React Aria accessibility ledger (`tests/react_aria/*.ledger`, see its
//! README): every React Aria test case is ported, not applicable, or an open
//! gap; every ported one names a test that exists, and what is open only
//! shrinks.

use std::collections::BTreeMap;
use std::path::Path;

/// Cases in the pinned upstream inventory, including the cases marked n/a.
const INVENTORY_CASES: usize = 3353;

/// How many lines may still say `gap` or `todo`: lower it as they close.
const OPEN_AT_MOST: usize = 280;

/// A case is ported as a story case (`gallery/tests/cases/`), so it plays
/// in the gallery's test explorer, step by step, on the component's own
/// story. How many ported lines still cite a test outside the stories:
/// lower it as they move.
const BESIDE_STORIES_AT_MOST: usize = 282;

#[test]
fn every_react_aria_case_is_accounted_for() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut seen = BTreeMap::new();
    let (mut ported, mut gaps, mut todo, mut not_applicable, mut beside) = (0, 0, 0, 0, 0);
    let mut wrong = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(root.join("tests/react_aria")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "ledger")).collect();
    files.sort();
    assert!(!files.is_empty(), "no ledgers in tests/react_aria");
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#')) {
            let at = format!("{}:{}", file.file_name().unwrap().to_string_lossy(), n + 1);
            let cols: Vec<&str> = line.split('\t').collect();
            if !cols[0].contains("::") { wrong.push(format!("{at}: the id names no file: {}", cols[0])); }
            if let Some(before) = seen.insert(cols[0].to_string(), at.clone()) { wrong.push(format!("{at}: {} is also at {before}", cols[0])); }
            let reason = cols.get(2).is_some_and(|r| !r.trim().is_empty());
            match cols.get(1).copied() {
                Some("ported") => {
                    ported += 1;
                    let Some((path, name)) = cols.get(2).and_then(|t| t.split_once("::")) else { wrong.push(format!("{at}: ported, but to what?")); continue };
                    if !path.starts_with("gallery/tests/cases/") { beside += 1; }
                    match std::fs::read_to_string(root.join(path)) {
                        Ok(src) if src.contains(&format!("fn {name}(")) => {}
                        Ok(_) => wrong.push(format!("{at}: {path} has no fn {name}")),
                        Err(_) => wrong.push(format!("{at}: no file {path}")),
                    }
                }
                Some("n/a") if reason => not_applicable += 1,
                Some("gap") if reason => gaps += 1,
                Some("todo") => todo += 1,
                Some("n/a") | Some("gap") => wrong.push(format!("{at}: {} without a reason", cols[1])),
                _ => wrong.push(format!("{at}: unreadable: {line}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(seen.len(), INVENTORY_CASES, "the ledger must account for the full upstream inventory");
    let open = gaps + todo;
    eprintln!("React Aria tests: {ported} ported, {not_applicable} not applicable, {gaps} gaps, {todo} to judge");
    assert!(open <= OPEN_AT_MOST, "{open} open; at most {OPEN_AT_MOST}");
    assert!(beside <= BESIDE_STORIES_AT_MOST, "{beside} ported cases cite a test outside the stories; at most {BESIDE_STORIES_AT_MOST}: port new cases as story cases (gallery/tests/cases)");
}
