//! `CONTEXT_METHODS` is every public method of craft_planes and craft_ui
//! whose closure parameter receives a context, including `&Self` in `Cx` impls.

use std::path::Path;

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { rust_files(&path, out); } else if path.extension().is_some_and(|e| e == "rs") { out.push(path); }
    }
}

/// Whether a parameter list takes a closure given a context.
fn takes_context(params: &str, before: &str) -> bool {
    ["Fn(", "FnMut(", "FnOnce("].iter().any(|f| params.match_indices(f).any(|(i, _)| {
        let rest = params[i + f.len()..].trim_start();
        let Some(rest) = rest.strip_prefix('&') else { return false };
        let rest = rest.trim_start();
        let rest = rest.strip_prefix("mut ").unwrap_or(rest).trim_start();
        let ty = rest.split(['<', ',', ')', ' ']).next().unwrap_or_default();
        if ty == "Self" {
            // e.g. Cx::transaction and Cx::on_cleanup spell the context
            // as Self. Keep unrelated callbacks like Harness::trace_updates out.
            let Some((_, block)) = before.rsplit_once("\nimpl") else { return false };
            let declaration = block.split('{').next().unwrap_or_default();
            return declaration.contains(" Cx<");
        }
        matches!(ty, "Cx" | "Ctx" | "Ui" | "Sub" | "Row")
    }))
}

/// A signature without its return type: the parameter list is the first
/// `(` outside the generics' angle brackets (an `->` in them is not one).
fn taken(signature: &str) -> String {
    let b = signature.as_bytes();
    let (mut angle, mut i) = (0i32, 0);
    while i < b.len() {
        match b[i] {
            b'-' if b.get(i + 1) == Some(&b'>') => i += 1,
            b'<' => angle += 1,
            b'>' => angle -= 1,
            b'(' if angle == 0 => break,
            _ => {}
        }
        i += 1;
    }
    let mut depth = 0;
    let mut close = b.len();
    for (j, &c) in b.iter().enumerate().skip(i) {
        match c { b'(' => depth += 1, b')' => { depth -= 1; if depth == 0 { close = j; break; } } _ => {} }
    }
    let after = &signature[(close + 1).min(signature.len())..];
    let clauses = after.find("where").map_or("", |w| &after[w..]);
    format!("{}{clauses}", &signature[..(close + 1).min(signature.len())])
}

#[test]
fn the_list_matches_the_sources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    rust_files(&root.join("reactive/planes/src"), &mut files);
    rust_files(&root.join("ui/src"), &mut files);
    let mut names = std::collections::BTreeSet::new();
    for file in files {
        let src = std::fs::read_to_string(&file).unwrap();
        for (i, _) in src.match_indices("pub fn ").chain(src.match_indices("pub(crate) fn ")).chain(src.match_indices("pub(super) fn ")) {
            let rest = &src[i..];
            let rest = &rest[rest.find("fn ").unwrap() + 3..];
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            // The signature up to the body or the `;`, less its return
            // type: what the method takes (generics, parameters, `where`).
            let end = rest.find(['{', ';']).unwrap_or(rest.len());
            if takes_context(&taken(&rest[..end]), &src[..i]) { names.insert(name); }
        }
    }
    let listed: std::collections::BTreeSet<String> = cargo_craft::CONTEXT_METHODS.iter().map(|s| s.to_string()).collect();
    let missing: Vec<_> = names.difference(&listed).collect();
    let stale: Vec<_> = listed.difference(&names).collect();
    assert!(missing.is_empty() && stale.is_empty(), "add to src/methods.rs: {missing:?}; remove: {stale:?}");
}
