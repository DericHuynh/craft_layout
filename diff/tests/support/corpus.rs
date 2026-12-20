//! Real before/after pairs from this repository's history: for each
//! commit that changed a Rust file under `ui/src`, the file before and
//! after it (`git log` for the list, `git cat-file --batch` for the texts).

use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

/// A pair: where it came from, the text before and the text after.
pub struct Pair { pub name: String, pub before: String, pub after: String }

/// How many pairs to take (`CORPUS=` overrides).
pub fn size(normal: usize) -> usize { std::env::var("CORPUS").ok().and_then(|s| s.parse().ok()).unwrap_or(normal) }

/// Up to `limit` pairs, newest first; none when git or the history is not
/// there.
pub fn rust_pairs(limit: usize) -> Vec<Pair> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let Ok(log) = Command::new("git").arg("-C").arg(root).args(["log", "--format=@%H", "--diff-filter=M", "--name-only", "--", "ui/src/*.rs"]).output() else { return Vec::new() };
    let mut wanted: Vec<(String, String)> = Vec::new();
    let mut commit = String::new();
    for line in String::from_utf8_lossy(&log.stdout).lines() {
        if let Some(c) = line.strip_prefix('@') { commit = c.to_string(); continue; }
        if line.ends_with(".rs") && !commit.is_empty() { wanted.push((commit.clone(), line.to_string())); }
        if wanted.len() >= limit * 2 { break; }
    }
    let Ok(mut child) = Command::new("git").arg("-C").arg(root).args(["cat-file", "--batch"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn() else { return Vec::new() };
    let mut stdin = child.stdin.take().unwrap();
    let requests: String = wanted.iter().map(|(c, p)| format!("{c}^:{p}\n{c}:{p}\n")).collect();
    let writer = std::thread::spawn(move || { let _ = stdin.write_all(requests.as_bytes()); });
    let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut read_one = || -> Option<Option<Vec<u8>>> {
        let mut header = String::new();
        if out.read_line(&mut header).ok()? == 0 { return None; }
        if header.trim_end().ends_with("missing") { return Some(None); }
        let size: usize = header.split_whitespace().nth(2)?.parse().ok()?;
        let mut body = vec![0u8; size + 1];
        out.read_exact(&mut body).ok()?;
        body.pop();
        Some(Some(body))
    };
    let mut pairs = Vec::new();
    for (c, p) in &wanted {
        let (Some(b), Some(a)) = (read_one(), read_one()) else { break };
        let (Some(b), Some(a)) = (b, a) else { continue };
        let (Ok(b), Ok(a)) = (String::from_utf8(b), String::from_utf8(a)) else { continue };
        if b != a && pairs.len() < limit { pairs.push(Pair { name: format!("{}:{p}", &c[..10]), before: b, after: a }); }
    }
    let _ = writer.join();
    let _ = child.kill();
    let _ = child.wait();
    pairs
}
