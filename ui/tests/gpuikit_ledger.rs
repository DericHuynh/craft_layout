//! The GPUI-Kit test ledger (`tests/gpuikit/*.ledger`, see its README):
//! every ported test exists, and what is left only shrinks.

use std::collections::BTreeMap;
use std::path::Path;

/// How many lines may still say `gap` or `todo`: lower it as they go.
const OPEN_AT_MOST: usize = 512;

#[test]
fn every_ported_gpuikit_test_names_a_test_that_exists() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut seen = BTreeMap::new();
    let (mut ported, mut open, mut not_applicable) = (0, 0, 0);
    let mut wrong = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(root.join("tests/gpuikit")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "ledger")).collect();
    files.sort();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#')) {
            let at = format!("{}:{}", file.file_name().unwrap().to_string_lossy(), n + 1);
            let cols: Vec<&str> = line.split('\t').collect();
            if let Some(before) = seen.insert(cols[0].to_string(), at.clone()) { wrong.push(format!("{at}: {} is also at {before}", cols[0])); }
            match cols.get(1).copied() {
                Some("ported") => {
                    ported += 1;
                    let Some((path, name)) = cols.get(2).and_then(|t| t.split_once("::")) else { wrong.push(format!("{at}: ported, but to what?")); continue };
                    match std::fs::read_to_string(root.join(path)) {
                        Ok(src) if src.contains(&format!("fn {name}(")) => {}
                        Ok(_) => wrong.push(format!("{at}: {path} has no fn {name}")),
                        Err(_) => wrong.push(format!("{at}: no file {path}")),
                    }
                }
                Some("n/a") if cols.get(2).is_some_and(|r| !r.trim().is_empty()) => not_applicable += 1,
                Some("gap") | Some("todo") => open += 1,
                _ => wrong.push(format!("{at}: unreadable: {line}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    eprintln!("GPUI-Kit tests: {ported} ported, {not_applicable} not applicable, {open} open");
    assert!(open <= OPEN_AT_MOST, "{open} open; at most {OPEN_AT_MOST}");
}
