//! `pulse [OPTIONS] FILE...`: goes through request logs, or follows them.

use craft_pulse::{Event, Limits, Monitor, follow, notify::Channel};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};

const HELP: &str = "\
pulse [OPTIONS] FILE...        goes through logs, printing alerts and a report
pulse --follow [OPTIONS] FILE  watches them as they grow (- is standard input)

  --window SECONDS   how much is looked at (60)
  --set NAME=NUMBER  a limit: errors (0.05), p95 in ms (1000), least requests (20)
  --limits FILE      limits, one NAME=NUMBER a line; read again when it changes
  --notify COMMAND   run for each alert, its text on standard input
  --every SECONDS    following, how often to print the report (10; 0 for never)

A log line: ts=1734840000.25 svc=api route=/cart status=200 ms=41";

struct Options {
    window: u64,
    limits: Limits,
    limits_file: Option<PathBuf>,
    notify: Option<String>,
    follow: bool,
    every: u64,
    files: Vec<PathBuf>,
}

fn options() -> Result<Options, String> {
    let mut o = Options { window: 60, limits: Limits::default(), limits_file: None, notify: None, follow: false, every: 10, files: Vec::new() };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        let seconds = |s: String| s.parse::<u64>().map_err(|_| format!("{arg}: not a number of seconds: {s}"));
        match arg.as_str() {
            "--window" => o.window = seconds(value()?)?.max(1),
            "--every" => o.every = seconds(value()?)?,
            "--set" => o.limits.set(&value()?)?,
            "--limits" => o.limits_file = Some(value()?.into()),
            "--notify" => o.notify = Some(value()?),
            "--follow" => o.follow = true,
            "-h" | "--help" => {
                println!("{HELP}");
                std::process::exit(0)
            }
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            s => o.files.push(s.into()),
        }
    }
    if o.files.is_empty() {
        return Err(format!("no files\n\n{HELP}"));
    }
    if let Some(path) = &o.limits_file {
        read_limits(path, &mut o.limits)?;
    }
    Ok(o)
}

fn read_limits(path: &PathBuf, limits: &mut Limits) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        limits.set(line).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let result = options().and_then(|o| if o.follow { watch(o) } else { replay(o) });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("pulse: {why}");
            ExitCode::FAILURE
        }
    }
}

fn channel(o: &Options) -> Channel {
    o.notify.clone().map_or_else(Channel::none, Channel::command)
}

fn print_log(m: &mut Monitor) {
    m.log().iter().for_each(|line| println!("{line}"));
}

/// A flag threads raise to wake the main one.
#[derive(Clone, Default)]
struct Bell(Arc<(Mutex<bool>, Condvar)>);

impl Bell {
    fn ring(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_one();
    }
    fn wait(&self, most: Duration) {
        let rung = self.0.0.lock().unwrap();
        let (mut rung, _) = self.0.1.wait_timeout_while(rung, most, |rung| !*rung).unwrap();
        *rung = false;
    }
}

/// The files' events by time, a second at a time.
fn replay(o: Options) -> Result<(), String> {
    let mut events: Vec<Event> = Vec::new();
    let mut lines = follow::Lines::default();
    for path in &o.files {
        let mut bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        bytes.push(b'\n');
        events.extend(lines.push(&bytes));
    }
    if lines.bad > 0 {
        eprintln!("pulse: {} lines are not requests", lines.bad);
    }
    events.sort_by(|a, b| a.ts.total_cmp(&b.ts));
    let mut m = Monitor::new(o.window, o.limits.clone(), channel(&o));
    let bell = Bell::default();
    let ring = bell.clone();
    m.on_work(move || ring.ring());
    let mut events = events.into_iter().peekable();
    while let Some(first) = events.next() {
        // Seconds without events pass one by one, as they did.
        while m.now() > 0.0 && m.now() + 1.0 < first.ts.floor() && !m.report().is_empty() {
            m.advance(m.now() + 1.0);
        }
        let second = first.ts.floor();
        let mut batch = vec![first];
        while let Some(e) = events.next_if(|e| e.ts.floor() == second) {
            batch.push(e);
        }
        m.ingest(batch);
        m.pump();
        print_log(&mut m);
    }
    while m.pending() > 0 {
        bell.wait(Duration::from_secs(1));
        m.pump();
    }
    print_log(&mut m);
    print!("{}", m.text());
    Ok(())
}

fn watch(o: Options) -> Result<(), String> {
    let mut m = Monitor::new(o.window, o.limits.clone(), channel(&o));
    let bell = Bell::default();
    let ring = bell.clone();
    m.on_work(move || ring.ring());
    let ended = Arc::new(Mutex::new(false));
    for path in &o.files {
        let send = m.sender();
        if path.as_os_str() == "-" {
            let (ended, bell) = (ended.clone(), bell.clone());
            follow::stdin(send, move || {
                *ended.lock().unwrap() = true;
                bell.ring();
            });
        } else {
            follow::file(path.clone(), send);
        }
    }
    let only_stdin = o.files.iter().all(|p| p.as_os_str() == "-");
    let changed_at = |p: &PathBuf| -> Option<SystemTime> { std::fs::metadata(p).ok()?.modified().ok() };
    let mut limits_at = o.limits_file.as_ref().and_then(changed_at);
    let mut limits = o.limits.clone();
    // Between events the log's clock goes on with this machine's.
    let (mut seen, mut since, mut printed) = (0.0, Instant::now(), Instant::now());
    loop {
        bell.wait(Duration::from_secs(1));
        let end = only_stdin && *ended.lock().unwrap();
        m.pump();
        if m.now() > seen {
            (seen, since) = (m.now(), Instant::now());
        } else if seen > 0.0 && since.elapsed() >= Duration::from_secs(1) {
            m.advance(seen + since.elapsed().as_secs_f64());
            (seen, since) = (m.now(), Instant::now());
        }
        if let Some(path) = &o.limits_file {
            let at = changed_at(path);
            if at.is_some() && at != limits_at {
                limits_at = at;
                match read_limits(path, &mut limits) {
                    Ok(()) => m.set_limits(limits.clone()),
                    Err(why) => eprintln!("pulse: {why}"),
                }
            }
        }
        print_log(&mut m);
        let idle = m.pending() == 0;
        if (end && idle) || (o.every > 0 && printed.elapsed().as_secs() >= o.every) {
            print!("{}", m.text());
            printed = Instant::now();
        }
        if end && idle {
            return Ok(());
        }
    }
}
