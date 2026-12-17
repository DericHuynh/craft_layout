//! The command line: its argument forms (as git calls it too), `git
//! configure`, and what it writes on every path, OSC 1717 on and off.

mod support;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use support::lazygit;

fn bin() -> &'static str { env!("CARGO_BIN_EXE_craft-diff") }

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cli_{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run<S: AsRef<OsStr>>(args: &[S], osc: bool, cwd: &Path) -> Output {
    let mut c = Command::new(bin());
    c.args(args).current_dir(cwd).env_remove("OSC1717").env_remove("COLUMNS").env_remove("GIT_EXTERNAL_DIFF");
    if osc { c.env("OSC1717", "V1"); }
    c.output().unwrap()
}

fn records(out: &[u8]) -> Vec<String> { lazygit::read(out).1.into_iter().flat_map(|r| r.records).collect() }

fn pair(d: &Path, a: &[u8], b: &[u8]) -> (PathBuf, PathBuf) {
    let (pa, pb) = (d.join("a.txt"), d.join("b.txt"));
    std::fs::write(&pa, a).unwrap();
    std::fs::write(&pb, b).unwrap();
    (pa, pb)
}

#[test]
fn seven_arguments_name_the_path_git_gave() {
    let d = dir("seven");
    let (a, b) = pair(&d, b"x\ny\n", b"x\nz\n");
    let args: Vec<&OsStr> = vec!["dir/file.rs".as_ref(), a.as_os_str(), "abc".as_ref(), "100644".as_ref(), b.as_os_str(), "def".as_ref(), "100644".as_ref()];
    let out = run(&args, true, &d);
    assert!(out.status.success());
    let recs = records(&out.stdout);
    assert_eq!(recs[0], "1;f;;;dir/file.rs");
    assert!(recs.contains(&"1;d;2;2;dir/file.rs".to_string()) && recs.contains(&"1;a;2;;dir/file.rs".to_string()), "{recs:?}");
}

/// git itself calls the command as its external diff, for a plain diff
/// (seven arguments) and a rename (nine).
#[test]
fn git_calls_it_as_its_external_diff() {
    let d = dir("external");
    let git = |args: &[&str]| {
        let out = Command::new("git").args(args).current_dir(&d)
            .env("GIT_EXTERNAL_DIFF", bin()).env("OSC1717", "V1")
            .env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@t").env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@t")
            .env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1")
            .output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        out.stdout
    };
    git(&["init", "-q"]);
    let body: String = (0..30).map(|i| format!("line number {i}\n")).collect();
    std::fs::write(d.join("old.txt"), &body).unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "one"]);
    // Seven arguments: a change in place.
    std::fs::write(d.join("old.txt"), body.replace("line number 7\n", "line seven\n")).unwrap();
    let out = git(&["diff", "--ext-diff"]);
    let (handshake, rows) = lazygit::read(&out);
    assert!(handshake, "{}", String::from_utf8_lossy(&out));
    let recs: Vec<String> = rows.into_iter().flat_map(|r| r.records).collect();
    assert!(recs.contains(&"1;f;;;old.txt".to_string()), "{recs:?}");
    assert!(recs.contains(&"1;d;8;8;old.txt".to_string()) && recs.contains(&"1;a;8;;old.txt".to_string()), "{recs:?}");
    // Nine arguments: a rename with a change.
    git(&["checkout", "-q", "old.txt"]);
    git(&["mv", "old.txt", "new.txt"]);
    std::fs::write(d.join("new.txt"), body.replace("line number 20\n", "line twenty\n")).unwrap();
    git(&["add", "."]);
    let out = git(&["diff", "--cached", "-M", "--ext-diff"]);
    let recs = records(&out);
    assert!(recs.contains(&"1;f;;;new.txt".to_string()), "{recs:?}");
    assert!(recs.contains(&"1;a;21;;new.txt".to_string()), "{recs:?}");
    assert!(String::from_utf8_lossy(&out).contains("old.txt → new.txt"));
}

#[test]
fn errors_and_notices_start_with_the_handshake() {
    let d = dir("errors");
    // Bad arguments.
    let out = run(&["one", "two", "three"], true, &d);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(out.stdout, craft_diff::osc::HANDSHAKE);
    assert!(String::from_utf8_lossy(&out.stderr).contains("expected 2, 7 or 9 arguments"));
    let plain = run(&["one", "two", "three"], false, &d);
    assert!(plain.stdout.is_empty());
    // A file that cannot be read.
    let out = run(&["missing-a", "missing-b"], true, &d);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(out.stdout, craft_diff::osc::HANDSHAKE);
    // A binary file: the handshake, the file header, a notice; no lines.
    let (a, b) = pair(&d, b"a\0b", b"a\0c");
    let out = run(&[&a, &b], true, &d);
    assert!(out.stdout.starts_with(craft_diff::osc::HANDSHAKE));
    assert_eq!(records(&out.stdout), vec![format!("1;f;;;{}", b.display())]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("Binary files differ"));
    // Unmerged (one argument).
    let out = run(&["conflicted.rs"], true, &d);
    assert!(out.stdout.starts_with(craft_diff::osc::HANDSHAKE));
    assert!(String::from_utf8_lossy(&out.stdout).contains("* Unmerged path conflicted.rs"));
    // The same files: nothing at all.
    let (a, _) = pair(&d, b"same\n", b"same\n");
    let out = run(&[&a, &a], true, &d);
    assert!(out.stdout.is_empty() && out.status.success());
}

/// A path git names with a control character, or not in UTF-8, gets no
/// records: only the handshake.
#[test]
fn unnameable_paths_get_no_records() {
    let d = dir("names");
    let (a, b) = pair(&d, b"x\n", b"y\n");
    let args: Vec<&OsStr> = vec!["bad\x07name".as_ref(), a.as_os_str(), "0".as_ref(), "100644".as_ref(), b.as_os_str(), "1".as_ref(), "100644".as_ref()];
    let out = run(&args, true, &d);
    assert!(out.stdout.starts_with(craft_diff::osc::HANDSHAKE));
    assert!(records(&out.stdout).is_empty());
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let args: Vec<&OsStr> = vec![OsStr::from_bytes(b"caf\xe9.txt"), a.as_os_str(), "0".as_ref(), "100644".as_ref(), b.as_os_str(), "1".as_ref(), "100644".as_ref()];
        let out = run(&args, true, &d);
        assert!(out.stdout.starts_with(craft_diff::osc::HANDSHAKE));
        assert!(records(&out.stdout).is_empty());
    }
}

/// Side by side, a long line wraps within its half, and each wrapped part
/// of a half repeats the half's record; the other half's blank rows carry
/// none.
#[test]
fn side_by_side_wraps_and_repeats_records() {
    let d = dir("wrap");
    let long = "word ".repeat(30);
    let (a, b) = pair(&d, format!("keep\n{long}\nend\n").as_bytes(), b"keep\nshort\nend\n");
    let out = run(&[OsStr::new("-s"), OsStr::new("--width"), OsStr::new("60"), a.as_os_str(), b.as_os_str()], true, &d);
    let (_, rows) = lazygit::read(&out.stdout);
    let file = b.display().to_string();
    let deleted = format!("1;d;2;2;{file}");
    let wrapped: Vec<&lazygit::Row> = rows.iter().filter(|r| r.records.contains(&deleted)).collect();
    assert!(wrapped.len() >= 3, "the long line wraps: {rows:#?}");
    for r in &rows[1..] { assert!(r.text.chars().count() <= 62, "fits the width: {:?}", r.text); }
    // The added line's record is on the first row only.
    let added = format!("1;a;2;;{file}");
    assert_eq!(rows.iter().filter(|r| r.records.contains(&added)).count(), 1);
    // Plain, the same rows without records.
    let plain = run(&[OsStr::new("-s"), OsStr::new("--width"), OsStr::new("60"), a.as_os_str(), b.as_os_str()], false, &d);
    let (_, plain_rows) = lazygit::read(&plain.stdout);
    assert_eq!(plain_rows.iter().map(|r| &r.text).collect::<Vec<_>>(), rows.iter().map(|r| &r.text).collect::<Vec<_>>());
}

#[test]
fn colour_follows_the_flag_and_records_still_lead() {
    let d = dir("colour");
    let (a, b) = pair(&d, b"let x = foo(1);\n", b"let x = bar(1);\n");
    let out = run(&[OsStr::new("--color"), a.as_os_str(), b.as_os_str()], true, &d);
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("\x1b[31m") && s.contains("\x1b[32m"), "{s}");
    // Only the changed word is highlighted.
    assert!(s.contains("\x1b[1;37;41mfoo\x1b[0m") && s.contains("\x1b[1;30;42mbar\x1b[0m"), "{s:?}");
    let (_, rows) = lazygit::read(&out.stdout);
    assert!(rows.iter().all(|r| r.records_lead));
    let plain = run(&[a.as_os_str(), b.as_os_str()], false, &d);
    assert!(!plain.stdout.contains(&0x1b), "no colour when not a terminal");
}

#[test]
fn git_configure_prints_and_writes_only_when_asked() {
    let d = dir("configure");
    let cfg = d.join("gitconfig");
    let out = Command::new(bin()).args(["git", "configure"]).env("GIT_CONFIG_GLOBAL", &cfg).output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("git config --global difftool.craft-diff.cmd 'craft-diff \"$LOCAL\" \"$REMOTE\"'"), "{s}");
    assert!(s.contains("diff.external"));
    assert!(!cfg.exists(), "nothing written without --write");
    let out = Command::new(bin()).args(["git", "configure", "--write"]).env("GIT_CONFIG_GLOBAL", &cfg).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let get = |k: &str| String::from_utf8(Command::new("git").args(["config", "--file"]).arg(&cfg).arg(k).output().unwrap().stdout).unwrap();
    assert_eq!(get("diff.tool").trim(), "craft-diff");
    assert_eq!(get("difftool.craft-diff.cmd").trim(), "craft-diff \"$LOCAL\" \"$REMOTE\"");
}

/// Started as git's callback while it fetches git's patch, the command
/// writes nothing and fails.
#[test]
fn the_git_probe_writes_nothing() {
    let out = Command::new(bin()).args(["a", "b"]).env("CRAFT_DIFF_GIT_PROBE", "1").env("OSC1717", "V1").output().unwrap();
    assert_eq!(out.status.code(), Some(125));
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
}
