//! Files read as they grow, each on a thread.

use crate::event::Event;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Lines sent at once at most.
const BATCH: usize = 1000;

/// Whole lines out of what has been read so far.
#[derive(Default)]
pub struct Lines {
    partial: Vec<u8>,
    pub bad: u64,
}

impl Lines {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Event> {
        self.partial.extend_from_slice(bytes);
        let Some(end) = self.partial.iter().rposition(|b| *b == b'\n') else { return Vec::new() };
        let rest = self.partial.split_off(end + 1);
        let whole = std::mem::replace(&mut self.partial, rest);
        let mut events = Vec::new();
        for line in String::from_utf8_lossy(&whole).lines().filter(|l| !l.trim().is_empty()) {
            match Event::parse(line) {
                Ok(e) => events.push(e),
                Err(_) => self.bad += 1,
            }
        }
        events
    }
}

/// Reads a file from its end and goes on as it grows, or from its start
/// again when it is cut short or replaced by a shorter one.
pub fn file(path: PathBuf, send: impl Fn(Vec<Event>) + Send + 'static) {
    std::thread::spawn(move || {
        let mut at = std::fs::metadata(&path).map_or(0, |m| m.len());
        let mut lines = Lines::default();
        loop {
            match more(&path, &mut at, &mut lines) {
                Ok(events) if !events.is_empty() => send(events),
                // Not there now: it may be again.
                Ok(_) | Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    });
}

fn more(path: &Path, at: &mut u64, lines: &mut Lines) -> std::io::Result<Vec<Event>> {
    let mut f = std::fs::File::open(path)?;
    if f.metadata()?.len() < *at {
        *at = 0;
        *lines = Lines { bad: lines.bad, ..Lines::default() };
    }
    f.seek(SeekFrom::Start(*at))?;
    let mut bytes = Vec::new();
    *at += f.take(256 * 1024).read_to_end(&mut bytes)? as u64;
    Ok(lines.push(&bytes))
}

/// Reads standard input to its end, then calls `done`.
pub fn stdin(send: impl Fn(Vec<Event>) + Send + 'static, done: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        let mut input = BufReader::new(std::io::stdin().lock());
        let mut events = Vec::new();
        let mut line = Vec::new();
        while matches!(input.read_until(b'\n', &mut line), Ok(n) if n > 0) {
            events.extend(Event::parse(String::from_utf8_lossy(&line).trim_end()).ok());
            line.clear();
            // Send when a read would wait.
            if events.len() >= BATCH || input.buffer().is_empty() {
                send(std::mem::take(&mut events));
            }
        }
        send(events);
        done();
    });
}
