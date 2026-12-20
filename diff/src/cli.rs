//! `craft-diff`: the command line.
//!
//! ```text
//! craft-diff [options] BEFORE AFTER
//! craft-diff [options] PATH OLD-FILE OLD-HEX OLD-MODE NEW-FILE NEW-HEX NEW-MODE [NEW-PATH INFO]
//! craft-diff git configure [--write] [--local]
//! ```
//!
//! The second form is how git calls an external diff (`GIT_EXTERNAL_DIFF`,
//! `diff.external`): seven arguments, nine for a rename (the eighth is the
//! new path). Options: `--side-by-side` (`-s`), `--width N`, `--color`
//! (`--color=always|never|auto`, `--no-color`), `-U N` (`--context N`),
//! `--syntax` and `--no-syntax`. Colour is on by default when standard
//! output is a terminal. Built with the `syntax` feature, the structural
//! diff marks the changed tokens of `.rs` and `.json` files (by the name
//! git gives, else the after path) unless `--no-syntax`; the rows, and so
//! the OSC 1717 records, are the same either way.
//!
//! With `OSC1717` naming `V1`, the output carries OSC 1717 records
//! (`osc.rs`), each line's taken from git's own `-U0` patch of the pair.

use crate::atoms::Words;
use crate::osc;
use crate::patch::{self, PatchMap};
use crate::render::{self, Records, Style};
use crate::{diff_texts, layout, split_lines};
use std::ffi::{OsStr, OsString};
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::string::String;
use std::vec::Vec;
use std::format;

/// Set in the environment of the git this command runs for its patch. A
/// `craft-diff` started with it set is git calling back into us (a
/// configuration we did not foresee): it writes nothing and fails, so git
/// fails and no records are written rather than wrong ones.
const PROBE: &str = "CRAFT_DIFF_GIT_PROBE";

/// Lines of context around changes.
const CONTEXT: usize = 3;

const USAGE: &str = "usage: craft-diff [--side-by-side] [--width N] [--color[=WHEN]] [-U N] [--[no-]syntax] BEFORE AFTER\n       craft-diff [options] PATH OLD-FILE OLD-HEX OLD-MODE NEW-FILE NEW-HEX NEW-MODE [NEW-PATH INFO]\n       craft-diff git configure [--write] [--local]\n";

/// Runs the command with the process's arguments and environment, writes
/// its output, and returns its exit status.
pub fn main() -> i32 {
    if std::env::var_os(PROBE).is_some() { return 125; }
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let env = Env {
        osc1717: std::env::var("OSC1717").ok(),
        columns: std::env::var("COLUMNS").ok().and_then(|c| c.parse().ok()),
        tty: std::io::stdout().is_terminal(),
    };
    let out = run(&args, &env);
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(&out.stdout);
    let _ = stdout.flush();
    let _ = std::io::stderr().write_all(&out.stderr);
    out.status
}

/// What the command reads of its environment.
pub struct Env {
    /// `OSC1717`.
    pub osc1717: Option<String>,
    /// `COLUMNS`.
    pub columns: Option<usize>,
    /// Whether standard output is a terminal.
    pub tty: bool,
}

/// What the command writes.
pub struct Output { pub stdout: Vec<u8>, pub stderr: Vec<u8>, pub status: i32 }

/// Runs the command (see the module docs).
pub fn run(args: &[OsString], env: &Env) -> Output {
    let mut out = Output { stdout: Vec::new(), stderr: Vec::new(), status: 0 };
    let negotiated = osc::negotiated(env.osc1717.as_deref());
    match parse(args, env) {
        Ok(Task::Diff(job)) => diff(&job, negotiated, &mut out),
        Ok(Task::Configure { write, local }) => configure(write, local, &mut out),
        Ok(Task::Unmerged(path)) => out.stdout.extend_from_slice(format!("* Unmerged path {}\n", path.to_string_lossy()).as_bytes()),
        Err(msg) => { out.stderr.extend_from_slice(format!("craft-diff: {msg}\n{USAGE}").as_bytes()); out.status = 2; }
    }
    // The handshake comes first on every path that writes anything.
    if negotiated && (!out.stdout.is_empty() || !out.stderr.is_empty()) {
        let mut s = osc::HANDSHAKE.to_vec();
        s.extend_from_slice(&out.stdout);
        out.stdout = s;
    }
    out
}

/// One pair to diff.
struct Job {
    before: OsString,
    after: OsString,
    /// The path git named (for records).
    file: OsString,
    header: String,
    style: Style,
    context: usize,
    /// `--syntax` (`Some(true)`), `--no-syntax`, or by the file's name.
    syntax: Option<bool>,
}

enum Task { Diff(Job), Configure { write: bool, local: bool }, Unmerged(OsString) }

fn parse(args: &[OsString], env: &Env) -> Result<Task, String> {
    let mut side = false;
    let mut width: Option<usize> = None;
    let mut color: Option<bool> = None;
    let mut context = CONTEXT;
    let mut syntax: Option<bool> = None;
    let mut write = false;
    let mut local = false;
    let mut pos: Vec<OsString> = Vec::new();
    let mut it = args.iter();
    let number = |v: Option<&OsString>, name: &str| -> Result<usize, String> { v.and_then(|v| v.to_str()).and_then(|v| v.parse().ok()).ok_or_else(|| format!("{name} needs a number")) };
    let mut options = true;
    while let Some(a) = it.next() {
        let s = a.to_str().unwrap_or("");
        if !options || !s.starts_with('-') || s == "-" { pos.push(a.clone()); continue; }
        match s {
            "--" => options = false,
            "-s" | "--side-by-side" => side = true,
            "--width" | "-w" => width = Some(number(it.next(), "--width")?),
            "--color" | "--color=always" => color = Some(true),
            "--no-color" | "--color=never" => color = Some(false),
            "--color=auto" => color = None,
            "-U" | "--context" | "--unified" => context = number(it.next(), "-U")?,
            "--syntax" => syntax = Some(true),
            "--no-syntax" => syntax = Some(false),
            "--write" => write = true,
            "--local" => local = true,
            "-h" | "--help" => return Err("help".into()),
            _ if s.starts_with("--width=") => width = Some(number(Some(&OsString::from(&s[8..])), "--width")?),
            _ if s.starts_with("-U") && s.len() > 2 => context = number(Some(&OsString::from(&s[2..])), "-U")?,
            _ if s.starts_with("--unified=") => context = number(Some(&OsString::from(&s[10..])), "-U")?,
            _ => return Err(format!("unknown option {s}")),
        }
    }
    let style = Style { side_by_side: side, width: width.or(env.columns).or_else(|| if env.tty { terminal_width() } else { None }).unwrap_or(120), color: color.unwrap_or(env.tty) };
    let job = |before: &OsString, after: &OsString, file: &OsString, header: String| Task::Diff(Job { before: before.clone(), after: after.clone(), file: file.clone(), header, style, context, syntax });
    let show = |p: &OsStr| p.to_string_lossy().into_owned();
    match pos.as_slice() {
        [g, c] if g == "git" && c == "configure" => Ok(Task::Configure { write, local }),
        [path] => Ok(Task::Unmerged(path.clone())),
        [before, after] => Ok(job(before, after, after, format!("{} → {}", show(before), show(after)))),
        [path, old, _, _, new, _, _] => Ok(job(old, new, path, show(path))),
        [path, old, _, _, new, _, _, new_path, _] => Ok(job(old, new, new_path, format!("{} → {}", show(path), show(new_path)))),
        _ => Err(format!("expected 2, 7 or 9 arguments, got {}", pos.len())),
    }
}

fn diff(job: &Job, negotiated: bool, out: &mut Output) {
    let read = |p: &OsString| std::fs::read(p).map_err(|e| format!("cannot read {}: {e}", p.to_string_lossy()));
    let (before, after) = match (read(&job.before), read(&job.after)) {
        (Ok(b), Ok(a)) => (b, a),
        (Err(e), _) | (_, Err(e)) => { out.stderr.extend_from_slice(format!("craft-diff: {e}\n").as_bytes()); out.status = 2; return; }
    };
    if before == after { return; }
    let file_bytes = job.file.as_encoded_bytes();
    let file = if negotiated { osc::file_field(file_bytes) } else { None };
    let binary = |t: &[u8]| t[..t.len().min(8000)].contains(&0);
    if binary(&before) || binary(&after) {
        render::file_header(&mut out.stdout, &job.header, &job.style, &Records { file, patch: None });
        render::notice(&mut out.stdout, "Binary files differ", &job.style);
        return;
    }
    let lines = [split_lines(&before), split_lines(&after)];
    let (d, _) = diff_texts(&before, &after);
    // Git's patch, when records are to be written.
    let patch = file.and_then(|_| git_patch(Path::new(&job.before), Path::new(&job.after))).and_then(|h| PatchMap::new(h, [lines[0].len(), lines[1].len()]));
    let (force_b, force_a) = patch.as_ref().map(PatchMap::changed).unwrap_or_default();
    let regions = regions(job, &d, [&before, &after], [&lines[0], &lines[1]], [&force_b, &force_a], out);
    let rec = Records { file, patch: patch.as_ref() };
    render::file_header(&mut out.stdout, &job.header, &job.style, &rec);
    render::regions(&mut out.stdout, &regions, [&lines[0], &lines[1]], &job.style, &rec);
}

/// The rows: with the structural diff deciding each changed line's spans
/// when the language is known (and `--no-syntax` is not given). Only the
/// spans differ from the rows without it, and the moved marks.
#[cfg(feature = "syntax")]
fn regions(job: &Job, d: &crate::LineDiff, text: [&[u8]; 2], lines: [&[&[u8]]; 2], force: [&[usize]; 2], _out: &mut Output) -> Vec<crate::Region> {
    use crate::syntax;
    let lang = match job.syntax {
        Some(false) => None,
        _ => syntax::language_for(&job.file.to_string_lossy()).or_else(|| syntax::language_for(&job.after.to_string_lossy())),
    };
    let texts = (std::str::from_utf8(text[0]), std::str::from_utf8(text[1]));
    let (Some(lang), (Ok(b), Ok(a))) = (lang, texts) else { return layout(d, lines, job.context, force, &Words) };
    let docs = [craft_syntax::Document::parse(lang.clone(), b), craft_syntax::Document::parse(lang, a)];
    let structure = syntax::structure(&docs[0], &docs[1], d);
    let starts = [syntax::line_starts(text[0]), syntax::line_starts(text[1])];
    let finer = structure.lines(text, [&starts[0], &starts[1]]);
    // Lines are still paired by words, so the rows (and the side-by-side
    // columns their records sit in) are exactly those without syntax.
    crate::layout_with(d, lines, job.context, force, &Words, Some(&finer))
}

/// The rows (built without the structural diff: `--syntax` is noted and
/// ignored).
#[cfg(not(feature = "syntax"))]
fn regions(job: &Job, d: &crate::LineDiff, _text: [&[u8]; 2], lines: [&[&[u8]]; 2], force: [&[usize]; 2], out: &mut Output) -> Vec<crate::Region> {
    if job.syntax == Some(true) { out.stderr.extend_from_slice(b"craft-diff: built without the syntax feature; --syntax ignored\n"); }
    layout(d, lines, job.context, force, &Words)
}

/// Git's `-U0` patch of two files: its hunks, or `None` when git is
/// missing, fails, or writes what is no such patch.
pub fn git_patch(before: &Path, after: &Path) -> Option<Vec<crate::Hunk>> {
    let out = Command::new("git")
        .args(["diff", "--no-index", "--no-ext-diff", "--no-color", "--no-textconv", "-U0", "--inter-hunk-context=0", "--"])
        .arg(before).arg(after)
        .env_remove("GIT_EXTERNAL_DIFF").env_remove("GIT_DIFF_OPTS").env_remove("OSC1717")
        .env(PROBE, "1")
        .stdin(Stdio::null()).stderr(Stdio::null())
        .output().ok()?;
    match out.status.code() {
        Some(0) => Some(Vec::new()),
        Some(1) => patch::parse_git(&out.stdout),
        _ => None,
    }
}

/// The git settings that make `git difftool` use craft-diff.
const SETTINGS: [(&str, &str); 3] = [
    ("difftool.craft-diff.cmd", "craft-diff \"$LOCAL\" \"$REMOTE\""),
    ("diff.tool", "craft-diff"),
    ("difftool.prompt", "false"),
];

fn configure(write: bool, local: bool, out: &mut Output) {
    let scope = if local { "--local" } else { "--global" };
    let mut text = String::new();
    for (key, value) in SETTINGS {
        text.push_str(&format!("git config {scope} {key} '{value}'\n"));
    }
    text.push_str(&format!("# For every `git diff` (git passes 7 or 9 arguments; --no-ext-diff skips it):\n# git config {scope} diff.external craft-diff\n"));
    text.push_str("# In lazygit (config.yml): git: { pagers: [ { externalDiffCommand: \"craft-diff --color\" } ] }\n");
    out.stdout.extend_from_slice(text.as_bytes());
    if !write { return; }
    for (key, value) in SETTINGS {
        let ok = Command::new("git").args(["config", scope, key, value]).stdin(Stdio::null()).status().is_ok_and(|s| s.success());
        if !ok { out.stderr.extend_from_slice(format!("craft-diff: git config {scope} {key} failed\n").as_bytes()); out.status = 1; return; }
    }
    out.stdout.extend_from_slice(format!("written ({})\n", &scope[2..]).as_bytes());
}

/// The terminal's width, from the kernel.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn terminal_width() -> Option<usize> {
    #[repr(C)]
    struct Size { rows: u16, cols: u16, x: u16, y: u16 }
    unsafe extern "C" { fn ioctl(fd: i32, request: std::os::raw::c_ulong, ...) -> i32; }
    #[cfg(target_os = "linux")]
    const TIOCGWINSZ: std::os::raw::c_ulong = 0x5413;
    #[cfg(target_os = "macos")]
    const TIOCGWINSZ: std::os::raw::c_ulong = 0x4008_7468;
    let mut size = Size { rows: 0, cols: 0, x: 0, y: 0 };
    // SAFETY: TIOCGWINSZ writes a `winsize` (four u16s) through the pointer.
    let r = unsafe { ioctl(1, TIOCGWINSZ, &mut size as *mut Size) };
    (r == 0 && size.cols > 0).then_some(size.cols as usize)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn terminal_width() -> Option<usize> { None }
