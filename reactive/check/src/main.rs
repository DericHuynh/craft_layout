//! `cargo craft <check|build|test|clippy|..> [args]`: the cargo command,
//! with craft notes added to the borrow errors rustc words in its own
//! terms (see the library's docs).
//!
//! Without `--message-format`, it prints the diagnostics as cargo would.
//! With `--message-format=json..` (rust-analyzer's
//! `check.overrideCommand`), it passes cargo's JSON through, the notes
//! added to each diagnostic's children and rendered text.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const USAGE: &str = "cargo craft <check|build|test|clippy|..> [cargo args]

Runs the cargo command and adds a `help: craft: ..` line to the borrow
errors on craft_reactive / craft_ui contexts and handles.

For rust-analyzer, set
  \"rust-analyzer.check.overrideCommand\": [\"cargo\", \"craft\", \"check\", \"--workspace\", \"--all-targets\", \"--message-format=json\"]";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "craft") { args.remove(0); }
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let sub = args.remove(0);
    let json_out = args.iter().any(|a| a.starts_with("--message-format"));
    let ansi = !json_out && std::io::stderr().is_terminal() && !args.iter().any(|a| a == "--color=never");
    if !json_out { args.push(format!("--message-format={}", if ansi { "json-diagnostic-rendered-ansi" } else { "json" })); }
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut child = match Command::new(cargo).arg(&sub).args(&args).stdout(Stdio::piped()).spawn() {
        Ok(child) => child,
        Err(e) => { eprintln!("cargo craft: could not run cargo: {e}"); return ExitCode::FAILURE; }
    };
    let mut files: HashMap<PathBuf, Option<String>> = HashMap::new();
    let (stdout, stderr) = (std::io::stdout(), std::io::stderr());
    let (mut out, mut err) = (stdout.lock(), stderr.lock());
    for line in BufReader::new(child.stdout.take().expect("piped")).lines() {
        let Ok(line) = line else { break };
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&line) else { let _ = writeln!(out, "{line}"); continue };
        if value["reason"] != "compiler-message" {
            if json_out { let _ = writeln!(out, "{line}"); }
            continue;
        }
        let dir = value["manifest_path"].as_str().and_then(|m| Path::new(m).parent()).map(Path::to_path_buf).unwrap_or_default();
        let mut load = |file: &str| -> Option<String> {
            let path = dir.ancestors().map(|a| a.join(file)).find(|p| p.exists()).unwrap_or_else(|| PathBuf::from(file));
            files.entry(path.clone()).or_insert_with(|| std::fs::read_to_string(&path).ok()).clone()
        };
        let notes = cargo_craft::explain(&value["message"], &mut load);
        cargo_craft::annotate(&mut value["message"], &notes, ansi);
        if json_out {
            let _ = writeln!(out, "{value}");
        } else if let Some(rendered) = value["message"]["rendered"].as_str() {
            let _ = write!(err, "{rendered}");
        }
    }
    match child.wait() {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8),
        Err(_) => ExitCode::FAILURE,
    }
}
