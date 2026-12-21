//! Explicitly invoked project tools. No project programs run at startup.
use crate::project::{Hit, Result};
use serde_json::Value;
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

pub fn check(root: &Path) -> Result<(String, Vec<Hit>)> {
    let result = Command::new("cargo")
        .args(["check", "--message-format=json"])
        .current_dir(root)
        .output()
        .map_err(|e| e.to_string())?;
    let mut hits = vec![];
    for line in result.stdout.split(|b| *b == b'\n') {
        let Ok(msg) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let d = &msg["message"];
        if let Some(span) = d["spans"]
            .as_array()
            .and_then(|s| s.iter().find(|s| s["is_primary"] == true))
            && let Some(file) = span["file_name"].as_str()
        {
            let p = Path::new(file);
            hits.push(Hit {
                path: p.strip_prefix(root).unwrap_or(p).into(),
                line: (span["line_start"].as_u64().unwrap_or(1) as usize).saturating_sub(1),
                column: (span["column_start"].as_u64().unwrap_or(1) as usize).saturating_sub(1),
                label: format!(
                    "{}: {}",
                    d["level"].as_str().unwrap_or(""),
                    d["message"].as_str().unwrap_or("")
                ),
            });
        }
    }
    Ok((String::from_utf8_lossy(&result.stderr).into_owned(), hits))
}

pub fn format(root: &Path, body: String) -> Result<String> {
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(body.as_bytes()));
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    writer
        .join()
        .map_err(|_| "formatter pipe failed")?
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}
