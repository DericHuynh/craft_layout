//! OSC 1717 with the structural diff on: on real Rust changes, the
//! command's records with `--syntax` are those without it, row for row,
//! and every line git changes has a row named as git's patch names it.
//! Only the colours of the changed spans differ.

mod support;
use craft_diff::split_lines;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::lazygit::{self, LineType};

fn bin() -> &'static str { env!("CARGO_BIN_EXE_craft-diff") }

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(args: &[&std::ffi::OsStr], cwd: &Path) -> Vec<u8> {
    let out = Command::new(bin()).args(args).current_dir(cwd).env_remove("COLUMNS").env("OSC1717", "V1").output().unwrap();
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

fn git_u0(a: &Path, b: &Path) -> String {
    let out = Command::new("git").args(["diff", "--no-index", "--no-color", "--no-ext-diff", "-U0", "--inter-hunk-context=0", "--"]).arg(a).arg(b).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Checks rendered output against git's patch of the pair.
fn check(out: &[u8], file: &str, before: &[u8], after: &[u8], patch: &str, stacked: bool, what: &str) {
    let lens = [split_lines(before).len() as i64, split_lines(after).len() as i64];
    let (handshake, rows) = lazygit::read(out);
    assert!(handshake, "{what}: handshake first");
    let git = lazygit::git_lines(patch, lens);
    let (mut seen_old, mut seen_new) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    let mut files = 0;
    for (r, row) in rows.iter().enumerate() {
        if stacked { assert!(row.records_lead, "{what}: row {r}'s records come first: {row:?}"); }
        for rec in &row.records {
            let p = lazygit::parse_diff_line_metadata(rec).unwrap_or_else(|| panic!("{what}: unreadable record {rec:?}"));
            assert_eq!(p.path, file, "{what}");
            match p.kind {
                LineType::FileHeader => { assert_eq!(r, 0, "{what}: f on the first row"); files += 1; }
                LineType::HunkHeader => assert!(p.new >= 0 && p.new <= lens[1] + 1, "{what}: h {rec}"),
                LineType::Deleted => { assert_eq!(git.deleted.get(&p.old), Some(&p.new), "{what}: d {rec}"); seen_old.insert(p.old); }
                LineType::Added => { assert!(git.added.contains(&p.new), "{what}: a {rec}"); seen_new.insert(p.new); }
                LineType::Context => {
                    assert_eq!(git.same.get(&p.old), Some(&p.new), "{what}: c {rec}");
                    seen_old.insert(p.old);
                    seen_new.insert(p.new);
                }
            }
        }
        if stacked && r > 0 { assert!(!row.records.is_empty(), "{what}: row {r} has a record: {row:?}"); }
    }
    assert_eq!(files, 1, "{what}: one file header");
    for o in git.deleted.keys() { assert!(seen_old.contains(o), "{what}: deleted line {o} has a row"); }
    for n in &git.added { assert!(seen_new.contains(n), "{what}: added line {n} has a row"); }
}

#[test]
fn records_with_syntax_are_records_without() {
    let pairs = support::corpus::rust_pairs(support::corpus::size(300));
    if pairs.is_empty() { eprintln!("no corpus: git or its history is missing"); return; }
    let d = dir("structural_git");
    let (a, b) = (d.join("a.rs"), d.join("b.rs"));
    let mut checked = 0;
    let mut differ = 0;
    for p in pairs.iter().step_by(6) {
        std::fs::write(&a, &p.before).unwrap();
        std::fs::write(&b, &p.after).unwrap();
        let patch = git_u0(&a, &b);
        for side in [false, true] {
            for color in ["--color", "--no-color"] {
                let mut base: Vec<&std::ffi::OsStr> = vec![color.as_ref(), "--width".as_ref(), "100".as_ref(), a.as_os_str(), b.as_os_str()];
                if side { base.insert(0, "-s".as_ref()); }
                let with = { let mut v = base.clone(); v.insert(0, "--syntax".as_ref()); run(&v, &d) };
                let without = { let mut v = base.clone(); v.insert(0, "--no-syntax".as_ref()); run(&v, &d) };
                let what = format!("{} side {side} {color}", p.name);
                check(&with, b.to_str().unwrap(), p.before.as_bytes(), p.after.as_bytes(), &patch, !side, &what);
                let records = |o: &[u8]| lazygit::read(o).1.into_iter().map(|r| r.records).collect::<Vec<_>>();
                assert_eq!(records(&with), records(&without), "{what}: the same records row for row");
                // By default (a `.rs` name) syntax is on.
                assert_eq!(run(&base, &d), with, "{what}: on by default");
                differ += (with != without) as usize;
                checked += 1;
            }
        }
    }
    assert!(differ > 0);
    eprintln!("{checked} renderings with --syntax checked against git and against --no-syntax ({differ} differ in colour or moved marks)");
}
