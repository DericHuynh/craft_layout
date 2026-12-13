//! Message schemas on disk (`ui/docs/design/REDESIGN.md` 3.10, fix 5): a lock file per
//! message enum, written by the build's tests and committed, so a change
//! to a message is seen in review as a database schema change is; and the
//! migrations that record how one schema became the next, mostly on their
//! own, so translations kept outside the repository can follow.
//!
//! An app's test checks each enum:
//!
//! ```ignore
//! #[test]
//! fn messages_match_their_lock() {
//!     craft_ui::strings::lock::check::<TaskMsg>("locks/TaskMsg.lock").unwrap();
//! }
//! ```
//!
//! It fails, saying what changed, when the enum and its lock file differ.
//! Run with `CRAFT_UPDATE_LOCKS=1` to write the lock again: renames of a
//! message (the same English, arguments and their names under a new name)
//! and of its fields (the same message, same count, other names) are
//! appended to `TaskMsg.lock.migrations` by themselves; a message gone
//! with no match is recorded as deleted, one whose English changed as
//! reworded (its translations go stale). Splits and merges cannot be
//! guessed: write them by hand (`split Save -> SaveDraft, Publish`).

use super::Schema;
use crate::name::Message;
use std::fmt::Write as _;
use std::string::String;
use std::vec::Vec;

/// The lock file of `M`: its schema, a message a line.
pub fn text<M: Message>() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# {}: written by craft_ui::strings::lock. Commit it; update it with CRAFT_UPDATE_LOCKS=1.", core::any::type_name::<M>());
    for message in M::schema() {
        let _ = writeln!(out, "{}", message.line());
    }
    out
}

/// A lock file line read back: what a migration compares.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Locked {
    name: String,
    arity: usize,
    names: Vec<String>,
    stamp: u32,
}

impl Locked {
    fn of(schema: &Schema) -> Self {
        Locked { name: schema.name.into(), arity: schema.arity, names: schema.names.iter().map(|n| String::from(*n)).collect(), stamp: schema.stamp }
    }

    /// `Due { date } "Due on {date}" #3f2a1b2c`.
    fn parse(line: &str) -> Option<Self> {
        let (head, stamp) = line.rsplit_once(" #")?;
        let stamp = u32::from_str_radix(stamp.trim(), 16).ok()?;
        let head = &head[..head.find(" \"")?];
        let (name, arity, names) = if let Some((name, fields)) = head.split_once(" {") {
            let names: Vec<String> = fields.trim_end_matches('}').split(',').map(|f| f.trim().into()).filter(|f: &String| !f.is_empty()).collect();
            (name.trim(), names.len(), names)
        } else if let Some((name, count)) = head.split_once('(') {
            (name.trim(), count.trim_end_matches(')').trim().parse().ok()?, Vec::new())
        } else {
            (head.trim(), 0, Vec::new())
        };
        Some(Locked { name: name.into(), arity, names, stamp })
    }
}

/// What changed between a lock file and the enum, as migration lines:
/// those found by themselves, and a description of the rest.
fn migrations(old: &[Locked], new: &[Locked]) -> Vec<String> {
    let mut out = Vec::new();
    let removed: Vec<&Locked> = old.iter().filter(|o| !new.iter().any(|n| n.name == o.name)).collect();
    let mut added: Vec<&Locked> = new.iter().filter(|n| !old.iter().any(|o| o.name == n.name)).collect();
    for gone in removed {
        // The same message under a new name: what the editor's rename does.
        match added.iter().position(|a| a.stamp == gone.stamp) {
            Some(at) => out.push(format!("rename {} -> {}", gone.name, added.remove(at).name)),
            None => out.push(format!("delete {}", gone.name)),
        }
    }
    for now in new {
        let Some(was) = old.iter().find(|o| o.name == now.name) else { continue };
        if was.stamp == now.stamp { continue; }
        if was.arity == now.arity && was.names.len() == now.names.len() && was.names != now.names {
            for (a, b) in was.names.iter().zip(&now.names) {
                if a != b { out.push(format!("rename-field {}.{a} -> {}.{b}", now.name, now.name)); }
            }
        } else {
            out.push(format!("reword {}", now.name));
        }
    }
    out
}

/// Checks `M` against its lock file at `path`: `Ok` when they agree;
/// with `CRAFT_UPDATE_LOCKS` set, the lock is written again and what
/// changed is appended to `path.migrations`; otherwise an error naming
/// each change.
pub fn check<M: Message>(path: impl AsRef<std::path::Path>) -> Result<(), String> {
    let path = path.as_ref();
    let now = text::<M>();
    let before = std::fs::read_to_string(path).unwrap_or_default();
    if before == now { return Ok(()); }
    let old: Vec<Locked> = before.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).filter_map(Locked::parse).collect();
    let new: Vec<Locked> = M::schema().iter().map(Locked::of).collect();
    let changes = migrations(&old, &new);
    if std::env::var_os("CRAFT_UPDATE_LOCKS").is_some() {
        if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
        std::fs::write(path, &now).map_err(|e| format!("{}: {e}", path.display()))?;
        if !before.is_empty() && !changes.is_empty() {
            let file = path.with_extension("lock.migrations");
            let mut log = std::fs::read_to_string(&file).unwrap_or_default();
            let version = log.lines().filter(|l| l.starts_with("# version")).count() + 1;
            let _ = writeln!(log, "# version {version}");
            for change in &changes { let _ = writeln!(log, "{change}"); }
            std::fs::write(&file, log).map_err(|e| format!("{}: {e}", file.display()))?;
        }
        return Ok(());
    }
    if before.is_empty() {
        return Err(format!("{} has no lock file at {}: run the tests with CRAFT_UPDATE_LOCKS=1 to write it", core::any::type_name::<M>(), path.display()));
    }
    Err(format!("{} differs from its lock file {}:\n  {}\nrun the tests with CRAFT_UPDATE_LOCKS=1 to update it and record these", core::any::type_name::<M>(), path.display(), changes.join("\n  ")))
}

/// Writes today's stamp (`#[from(0x..)]`) before each entry of `M` in the
/// `translations!` file at `path` whose message is in `reviewed` (every
/// entry when `None`): what a translator's review does, so [`stale`](super::stale)
/// stops listing it. An entry is a line that starts with `M::Variant`,
/// after an earlier stamp if it has one.
pub fn stamp_file<M: Message>(path: impl AsRef<std::path::Path>, enum_name: &str, reviewed: Option<&[&str]>) -> Result<usize, String> {
    let path = path.as_ref();
    let source = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = String::new();
    let mut stamped = 0;
    for line in source.lines() {
        let indent = &line[..line.len() - line.trim_start().len()];
        let mut rest = line.trim_start();
        if let Some(after) = rest.strip_prefix("#[from(") && let Some(end) = after.find(")]") {
            rest = after[end + 2..].trim_start();
        }
        let variant = rest.strip_prefix(enum_name).and_then(|r| r.strip_prefix("::")).map(|r| r.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or(""));
        match variant.and_then(|v| M::schema().iter().find(|s| s.name == v)) {
            Some(schema) if reviewed.is_none_or(|names| names.contains(&schema.name)) => {
                let _ = writeln!(out, "{indent}#[from(0x{:08x})] {rest}", schema.stamp);
                stamped += 1;
            }
            _ => { let _ = writeln!(out, "{line}"); }
        }
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(stamped)
}
