//! OSC 1717 against git: the command's output, read back as lazygit reads
//! it (`support/lazygit.rs`), names every line as git's own `-U0` patch
//! has it; and this crate's own patch space agrees with git's wherever
//! git's matching does.

mod support;
use craft_diff::render::{self, Records, Style};
use craft_diff::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::lazygit::{self, LineType};
use support::{seeds, Rng};

fn bin() -> &'static str { env!("CARGO_BIN_EXE_craft-diff") }

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Runs the command with `OSC1717` set as given.
fn run(args: &[&std::ffi::OsStr], osc: Option<&str>, cwd: &Path) -> Vec<u8> {
    let mut c = Command::new(bin());
    c.args(args).current_dir(cwd).env_remove("OSC1717").env_remove("COLUMNS");
    if let Some(v) = osc { c.env("OSC1717", v); }
    c.output().unwrap().stdout
}

fn git_u0(a: &Path, b: &Path) -> String {
    let out = Command::new("git").args(["diff", "--no-index", "--no-color", "--no-ext-diff", "-U0", "--inter-hunk-context=0", "--"]).arg(a).arg(b).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A random text: lines from a small vocabulary, some CRLF, the last one
/// with or without its newline.
fn random_text(rng: &mut Rng, n: usize) -> Vec<u8> {
    let mut t = Vec::new();
    for i in 0..n {
        let mut l = support::line(rng, 30);
        if rng.chance(8) { l.pop(); l.extend_from_slice(b"\r\n"); }
        if i + 1 == n && rng.chance(25) { l.pop(); }
        t.extend_from_slice(&l);
    }
    t
}

fn mutate(rng: &mut Rng, text: &[u8]) -> Vec<u8> {
    let mut lines: Vec<Vec<u8>> = split_lines(text).iter().map(|l| l.to_vec()).collect();
    for _ in 0..1 + rng.below(5) {
        let at = rng.below(lines.len() as u64 + 1) as usize;
        match rng.below(4) {
            0 if at < lines.len() => { lines.remove(at); }
            1 if at < lines.len() => { let l = lines.remove(at); let to = rng.below(lines.len() as u64 + 1) as usize; lines.insert(to, l); }
            _ => lines.insert(at, support::line(rng, 30)),
        }
    }
    // Keep a newline on every line but maybe the last.
    let n = lines.len();
    for (i, l) in lines.iter_mut().enumerate() { if i + 1 < n && !l.ends_with(b"\n") { l.push(b'\n'); } }
    lines.concat()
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
fn random_pairs_name_lines_as_git_does() {
    let d = dir("random_pairs");
    let (a, b) = (d.join("a.txt"), d.join("b.txt"));
    let mut checked = 0;
    for seed in 0..seeds(120) {
        let mut rng = Rng::new(seed);
        let before = { let n = rng.below(40) as usize; random_text(&mut rng, n) };
        let after = if rng.chance(10) { { let n = rng.below(10) as usize; random_text(&mut rng, n) } } else { mutate(&mut rng, &before) };
        if before == after { continue; }
        std::fs::write(&a, &before).unwrap();
        std::fs::write(&b, &after).unwrap();
        let patch = git_u0(&a, &b);
        let width = (30 + rng.below(80)).to_string();
        for side in [false, true] {
            let mut args: Vec<&std::ffi::OsStr> = vec!["--width".as_ref(), width.as_ref(), a.as_os_str(), b.as_os_str()];
            if side { args.insert(0, "-s".as_ref()); }
            let out = run(&args, Some("V1"), &d);
            check(&out, b.to_str().unwrap(), &before, &after, &patch, !side, &format!("seed {seed} side {side}"));
            checked += 1;
        }
    }
    eprintln!("{checked} renderings checked against git");
}

#[test]
fn edge_cases_name_lines_as_git_does() {
    let d = dir("edges");
    let cases: Vec<(&str, &[u8], &[u8])> = vec![
        ("empty before", b"", b"a\nb\n"),
        ("empty after", b"a\nb\nc\n", b""),
        ("newline added at end", b"a\nb", b"a\nb\n"),
        ("newline dropped at end", b"a\nb\n", b"a\nb"),
        ("crlf to lf", b"a\r\nb\r\nc\r\n", b"a\nb\nc\n"),
        ("one crlf line", b"a\nb\nc\n", b"a\nb\r\nc\n"),
        ("delete at top", b"x\ny\na\nb\n", b"a\nb\n"),
        ("delete at end", b"a\nb\nx\n", b"a\nb\n"),
        ("delete in middle", b"a\nb\nx\ny\nc\n", b"a\nb\nc\n"),
        ("moved line", b"m1 long enough to count as moved\na\nb\nc\n", b"a\nb\nc\nm1 long enough to count as moved\n"),
    ];
    for (name, before, after) in cases {
        let (a, b) = (d.join("before"), d.join("after"));
        std::fs::write(&a, before).unwrap();
        std::fs::write(&b, after).unwrap();
        let patch = git_u0(&a, &b);
        for side in [false, true] {
            let mut args: Vec<&std::ffi::OsStr> = vec![a.as_os_str(), b.as_os_str()];
            if side { args.insert(0, "-s".as_ref()); }
            let out = run(&args, Some("V1"), &d);
            check(&out, b.to_str().unwrap(), before, after, &patch, !side, name);
        }
    }
}

/// A rename, as git calls an external diff for one (nine arguments): the
/// records name the new path.
#[test]
fn a_rename_names_the_new_path() {
    let d = dir("rename");
    let (a, b) = (d.join("old_tmp"), d.join("new_tmp"));
    std::fs::write(&a, b"one\ntwo\nthree\n").unwrap();
    std::fs::write(&b, b"one\n2\nthree\n").unwrap();
    let args: Vec<&std::ffi::OsStr> = vec!["src/old.rs".as_ref(), a.as_os_str(), "0000".as_ref(), "100644".as_ref(), b.as_os_str(), "1111".as_ref(), "100644".as_ref(), "src/new;name.rs".as_ref(), "similarity index 66%\n".as_ref()];
    let out = run(&args, Some("V1"), &d);
    check(&out, "src/new;name.rs", b"one\ntwo\nthree\n", b"one\n2\nthree\n", &git_u0(&a, &b), true, "rename");
    assert!(String::from_utf8_lossy(&out).contains("src/old.rs → src/new;name.rs"));
}

/// Not negotiated (unset, another version, empty), the output is the same
/// bytes and has no records.
#[test]
fn without_v1_the_output_is_plain() {
    let d = dir("plain");
    let (a, b) = (d.join("a"), d.join("b"));
    std::fs::write(&a, b"a\nb\nc\nd\n").unwrap();
    std::fs::write(&b, b"a\nB\nc\nd\ne\n").unwrap();
    for side in [false, true] {
        let mut args: Vec<&std::ffi::OsStr> = vec![a.as_os_str(), b.as_os_str()];
        if side { args.insert(0, "-s".as_ref()); }
        let plain = run(&args, None, &d);
        assert!(!plain.windows(6).any(|w| w == b"\x1b]1717"));
        for v in ["V2", "", "v1", "V10", "XV1"] { assert_eq!(run(&args, Some(v), &d), plain, "OSC1717={v:?}"); }
        let on = run(&args, Some("V2 , V1 "), &d);
        assert!(on.starts_with(osc::HANDSHAKE));
    }
}

/// Without git (or when git fails), no content records: the handshake and
/// the file header only.
#[test]
fn without_git_only_the_file_is_named() {
    let d = dir("nogit");
    let (a, b) = (d.join("a"), d.join("b"));
    std::fs::write(&a, b"a\nb\n").unwrap();
    std::fs::write(&b, b"a\nc\n").unwrap();
    let out = Command::new(bin()).arg(&a).arg(&b).env("OSC1717", "V1").env("PATH", "").output().unwrap().stdout;
    let (handshake, rows) = lazygit::read(&out);
    assert!(handshake);
    let records: Vec<&String> = rows.iter().flat_map(|r| &r.records).collect();
    assert_eq!(records.len(), 1, "{records:?}");
    assert!(records[0].starts_with("1;f;;;"));
    assert!(rows.len() > 2, "the diff is still shown");
}

/// This crate's `-U0` patch against git's: on random pairs where git's
/// matching is this crate's, the patch text is git's byte for byte, and
/// the records rendered from either are the same.
#[test]
fn own_patch_space_agrees_with_git() {
    let d = dir("agree");
    let (a, b) = (d.join("a"), d.join("b"));
    let (mut agreed, mut total) = (0, 0);
    for seed in 0..seeds(200) {
        let mut rng = Rng::new(seed);
        let before = { let n = rng.below(40) as usize; random_text(&mut rng, n) };
        let after = mutate(&mut rng, &before);
        if before == after { continue; }
        std::fs::write(&a, &before).unwrap();
        std::fs::write(&b, &after).unwrap();
        total += 1;
        let Some(git_hunks) = cli::git_patch(&a, &b) else { panic!("seed {seed}: git's patch") };
        let (diff, _) = diff_texts(&before, &after);
        if diff.hunks() != git_hunks { continue; }
        agreed += 1;
        let lines = [split_lines(&before), split_lines(&after)];
        let text = git_u0(&a, &b);
        let body = &text[text.find("@@ ").unwrap()..];
        let ours = patch::format_u0(&diff.hunks(), &lines[0], &lines[1]);
        let strip = |s: &str| s.lines().map(|l| if l.starts_with("@@ ") { l[..l[2..].find(" @@").unwrap() + 5].to_string() } else { l.to_string() }).collect::<Vec<_>>();
        assert_eq!(strip(&String::from_utf8_lossy(&ours)), strip(body), "seed {seed}: -U0 text");
        let mine = PatchMap::from_diff(&diff);
        let theirs = PatchMap::new(git_hunks, [lines[0].len(), lines[1].len()]).unwrap();
        let (fb, fa) = theirs.changed();
        let regions = layout(&diff, [&lines[0], &lines[1]], 3, [&fb, &fa], &Words);
        for side_by_side in [false, true] {
            let style = Style { side_by_side, width: 80, color: false };
            let mut x = Vec::new();
            let mut y = Vec::new();
            render::regions(&mut x, &regions, [&lines[0], &lines[1]], &style, &Records { file: Some("f"), patch: Some(&mine) });
            render::regions(&mut y, &regions, [&lines[0], &lines[1]], &style, &Records { file: Some("f"), patch: Some(&theirs) });
            assert_eq!(x, y, "seed {seed}: records from either patch");
        }
    }
    eprintln!("{agreed} of {total} random pairs matched as git does");
    assert!(agreed * 2 > total, "most small edits match as git does");
}
