//! A test's run, recorded as it runs, in the Common Test Report Format
//! ([CTRF](https://ctrf.io), spec 0.3.0): a [`Test`] with flat [`Step`]s,
//! one per action a [`Harness`](crate::app::Harness) takes (a click, a
//! key, typed text, a wait) and one per check made after it, gathered into
//! a [`Report`] that any CTRF tool reads (`ctrf-io/github-test-reporter`,
//! `ctrf-cli validate`). A test needs nothing for this: run it inside
//! [`record`] and its harnesses record themselves.
//!
//! What CTRF has no field for lives under the step's `extra`, namespaced
//! `craft_ui.`: an action's window, where its target was and the window's
//! size. In memory an action also keeps the frame it left, which the
//! gallery replays a step at a time; recorded with [`Capture::svg`], each
//! frame is also an SVG [`Attachment`] that [`Report::write`] saves beside
//! the report.
//!
//! Timed with a clock (native builds), each step also has when it ran and
//! an action how long it took and the engine's work ([`Work`](crate::debug::Work)): layout
//! producers evaluated, elements repainted. [`Report::to_chrome_trace`]
//! writes that as the Chrome trace event format, which
//! [Perfetto](https://ui.perfetto.dev) and `chrome://tracing` open: a track
//! per test and window, a slice per action, a counter of work, a mark per
//! check.
//!
//! ```
//! use craft_ui::prelude::*;
//! use craft_ui::rx::components::Button;
//! use craft_ui::trace::{self, Status};
//! let ((), test) = trace::record(|| {
//!     let mut app = Harness::rx(200.0, 100.0, |cx| {
//!         let n = cx.input(0u32);
//!         Button::new(Text::untranslated("More")).on_click(move |cx| cx[n] += 1).into()
//!     });
//!     app.click("More");
//!     trace::check("pressed", None);
//! });
//! let names: Vec<&str> = test.steps.iter().map(|s| s.name.as_str()).collect();
//! assert_eq!(names, ["open 200x100", "click:More", "pressed"]);
//! assert_eq!(test.status, Status::Passed);
//! let report = trace::Report::new(vec![test.named("counts clicks")]);
//! assert!(report.to_json().starts_with(r#"{"reportFormat":"CTRF","specVersion":"0.3.0""#));
//! ```

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::paint::{Bounds, Scene};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::fmt::Write as _;

/// The CTRF version these reports follow.
pub const SPEC_VERSION: &str = "0.3.0";

/// How a test or step ended (CTRF's status).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// The test or step completed successfully.
    Passed,
    /// A check failed or the test runner caught a panic.
    Failed,
    /// The runner deliberately omitted the test or step.
    Skipped,
    /// The test or step is awaiting a result.
    Pending,
    /// The outcome falls outside the other CTRF categories.
    Other,
}

impl Status {
    /// Its CTRF name.
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Passed => "passed",
            Status::Failed => "failed",
            Status::Skipped => "skipped",
            Status::Pending => "pending",
            Status::Other => "other",
        }
    }
}

/// A test's run (a CTRF test).
#[derive(Clone, Debug)]
pub struct Test {
    /// Its name; [`record`] leaves it empty, [`Test::named`] sets it.
    pub name: String,
    /// Failed if any check failed (or, under [`run`], it panicked).
    pub status: Status,
    /// How long it ran, in milliseconds (0 without a clock).
    pub duration: u64,
    /// When it started, in milliseconds since the Unix epoch (0 without a
    /// clock).
    pub start: u64,
    /// When it stopped, likewise.
    pub stop: u64,
    /// The suites it is in, outermost first (`["kit", "switch"]`).
    pub suite: Vec<String>,
    /// Its file.
    pub file_path: Option<String>,
    /// Its line in the file.
    pub line: Option<u32>,
    /// What went wrong first.
    pub message: Option<String>,
    /// The panic's full text, under [`run`].
    pub trace: Option<String>,
    /// What it did and checked, in order.
    pub steps: Vec<Step>,
    /// Files that go with it: its frames as SVG, under [`Capture::svg`].
    pub attachments: Vec<Attachment>,
    /// [`micros`] when it started: steps count from here.
    origin_us: u64,
}

/// One step: an action a harness took, or a check after it.
#[derive(Clone, Debug)]
pub struct Step {
    /// An action in the harness's text form (`click:Save`, `key:Tab`,
    /// `type:Ada`, `open 300x200`, `wait 400ms`), or a check as the test's
    /// code says it.
    pub name: String,
    /// Passed, or failed for a check that did not hold.
    pub status: Status,
    /// An action or a check.
    pub kind: Kind,
    /// When it ran, in microseconds from the test's start (0 without a
    /// clock).
    pub at_us: u64,
}

/// What a step was.
#[derive(Clone, Debug)]
pub enum Kind {
    /// An action, and the window it left.
    Action(Action),
    /// A check; `found` is what was found instead, when it failed.
    Check {
        /// What was found instead.
        found: Option<String>,
    },
    /// A heading over the steps after it, up to the next heading of its
    /// level or an outer one: level 0 a part of the test (the same steps
    /// on another window size), 1 a step in words with its action and
    /// checks ([`Harness::play`](crate::app::Harness::play)'s).
    Section {
        /// How deep: 0 outermost.
        level: u8,
    },
}

/// An action's window, target and frame.
#[derive(Clone, Debug)]
pub struct Action {
    /// Which of the test's windows it acted on, counted from 0 in the order
    /// they opened.
    pub window: usize,
    /// Where its target was just before, in the window: a ring goes there.
    pub target: Option<Bounds>,
    /// The window's size.
    pub size: (f32, f32),
    /// The window's background after the step.
    pub background: crate::style::Rgba,
    /// The scene of the frame after the step.
    pub frame: Rc<Scene>,
    /// The index in [`Test::attachments`] of that frame as SVG, if captured.
    pub attachment: Option<usize>,
    /// How long the action took to settle, in microseconds (0 without a
    /// clock).
    pub duration_us: u64,
    /// What the engine did for it: layout producers evaluated while it
    /// settled, and elements repainted for frames taken meanwhile (a host's,
    /// or `Harness::frame`; a harness alone paints no frames).
    pub work: crate::graph::Work,
}

/// A file that goes with a test (a CTRF attachment).
#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    /// What it is.
    pub name: String,
    /// Its MIME type.
    pub content_type: String,
    /// Where [`Report::write`] puts it, relative to the report (set by
    /// [`Report::new`]).
    pub path: String,
    /// Its contents, while in memory.
    pub body: Rc<str>,
}

impl Test {
    fn new() -> Test {
        Test { name: String::new(), status: Status::Passed, duration: 0, start: now(), stop: 0, suite: Vec::new(), file_path: None, line: None, message: None, trace: None, steps: Vec::new(), attachments: Vec::new(), origin_us: micros() }
    }

    /// It, named.
    pub fn named(mut self, name: impl Into<String>) -> Test { self.name = name.into(); self }

    /// It, in these suites (outermost first).
    pub fn in_suite<S: Into<String>>(mut self, suite: impl IntoIterator<Item = S>) -> Test { self.suite = suite.into_iter().map(Into::into).collect(); self }

    /// It, at this file and line.
    pub fn at(mut self, file: impl Into<String>, line: u32) -> Test { self.file_path = Some(file.into()); self.line = Some(line); self }

    /// Whether it passed.
    pub fn passed(&self) -> bool { self.status == Status::Passed }

    /// Its actions, in order.
    pub fn actions(&self) -> impl Iterator<Item = (&Step, &Action)> {
        self.steps.iter().filter_map(|s| match &s.kind { Kind::Action(a) => Some((s, a)), _ => None })
    }

    /// The checks made after action `i` (counted among actions), before
    /// the next; checks before the first action count as after it.
    pub fn checks_after(&self, i: usize) -> impl Iterator<Item = &Step> {
        let mut action = 0usize;
        let mut seen = false;
        self.steps.iter().filter(move |s| match s.kind {
            Kind::Action(_) => { if seen { action += 1 } seen = true; false }
            Kind::Check { .. } => action == i,
            Kind::Section { .. } => false,
        })
    }

    /// How many checks it made.
    pub fn checks(&self) -> usize { self.steps.iter().filter(|s| matches!(s.kind, Kind::Check { .. })).count() }

    fn finish(&mut self) {
        self.stop = now();
        self.duration = self.stop.saturating_sub(self.start);
        if let Some((said, found)) = self.steps.iter().find_map(|s| match &s.kind { Kind::Check { found: Some(f) } => Some((&s.name, f)), _ => None }) {
            self.status = Status::Failed;
            if self.message.is_none() { self.message = Some(alloc::format!("{said}: found {found}")) }
        }
    }
}

/// Milliseconds since the Unix epoch, where there is a clock.
fn now() -> u64 {
    #[cfg(all(feature = "std", not(target_arch = "wasm32")))]
    { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }
    #[cfg(not(all(feature = "std", not(target_arch = "wasm32"))))]
    { 0 }
}

/// A monotonic clock in microseconds, from the first call; 0 without one
/// (`no_std`, or wasm, where steps are then laid out one after another).
pub(crate) fn micros() -> u64 {
    #[cfg(all(feature = "std", not(target_arch = "wasm32")))]
    {
        static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        ORIGIN.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
    }
    #[cfg(not(all(feature = "std", not(target_arch = "wasm32"))))]
    { 0 }
}

/// What a recording keeps besides the scenes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capture {
    /// Each frame as an SVG attachment too.
    pub svg: bool,
}

impl Capture {
    /// Frames as SVG attachments.
    pub const fn svg() -> Capture { Capture { svg: true } }
}

crate::local::ui_local! {
    static RECORDING: RefCell<Option<(Test, Capture)>> = RefCell::new(None);
    /// Windows opened while recording, to number them.
    static WINDOWS: Cell<usize> = Cell::new(0);
    /// Inside a compound action (a drag): its parts are not steps.
    static QUIET: Cell<u32> = Cell::new(0);
}

/// Runs `f`, recording every step its harnesses take: its result and the
/// test (unnamed; see [`Test::named`]).
pub fn record<R>(f: impl FnOnce() -> R) -> (R, Test) { record_with(Capture::default(), f) }

/// As [`record`], keeping what `capture` asks for.
pub fn record_with<R>(capture: Capture, f: impl FnOnce() -> R) -> (R, Test) {
    RECORDING.with(|r| *r.borrow_mut() = Some((Test::new(), capture)));
    WINDOWS.with(|w| w.set(0));
    QUIET.with(|q| q.set(0));
    let out = f();
    let mut test = RECORDING.with(|r| r.borrow_mut().take()).map(|(t, _)| t).unwrap_or_else(Test::new);
    test.finish();
    (out, test)
}

/// Runs the test function `f` as [`record_with`] does, a panic included:
/// one that panics is failed, with the panic's text as its message.
#[cfg(feature = "std")]
pub fn run(name: impl Into<String>, capture: Capture, f: fn()) -> Test {
    let mut panicked = None;
    let ((), test) = record_with(capture, || {
        if let Err(payload) = std::panic::catch_unwind(f) {
            panicked = Some(payload.downcast_ref::<&str>().map(|s| String::from(*s)).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_else(|| "panicked".into()));
        }
    });
    let mut test = test.named(name);
    if let Some(text) = panicked {
        test.status = Status::Failed;
        test.message = Some(text.lines().next().unwrap_or_default().into());
        test.trace = Some(text);
    }
    test
}

/// Whether a trace is being recorded.
pub fn recording() -> bool { RECORDING.with(|r| r.borrow().is_some()) && QUIET.with(|q| q.get() == 0) }

/// Whether recorded frames should also be SVG.
pub(crate) fn capturing_svg() -> bool { RECORDING.with(|r| r.borrow().as_ref().is_some_and(|(_, c)| c.svg)) }

/// Records a check (`failed`: what was found instead). Does nothing when
/// not recording.
pub fn check(said: &str, failed: Option<String>) {
    RECORDING.with(|r| {
        let mut r = r.borrow_mut();
        let Some((test, _)) = r.as_mut() else { return };
        let status = if failed.is_some() { Status::Failed } else { Status::Passed };
        let at_us = micros().saturating_sub(test.origin_us);
        test.steps.push(Step { name: said.into(), status, kind: Kind::Check { found: failed }, at_us });
    });
}

/// Records a heading over the steps that follow ([`Kind::Section`]).
/// Does nothing when not recording.
pub fn section(level: u8, name: &str) {
    if !recording() { return }
    RECORDING.with(|r| if let Some((test, _)) = r.borrow_mut().as_mut() {
        let at_us = micros().saturating_sub(test.origin_us);
        test.steps.push(Step { name: name.into(), status: Status::Passed, kind: Kind::Section { level }, at_us });
    });
}

/// A test an app offers to run: what the script protocol's `tests.list`
/// lists and `tests.run` runs ([`offer`]), and what a test viewer shows.
#[derive(Clone, Debug)]
pub struct Offered {
    /// Its suites, outermost first: its file, then its modules.
    pub suite: Vec<String>,
    /// Its name: the test function's.
    pub name: String,
    /// Its file and line.
    pub file: Option<(String, u32)>,
    /// The test function: a check that fails is recorded, not a stop,
    /// while it is recorded.
    pub test: fn(),
}

impl Offered {
    /// Where it is: its suites and name, joined by `::`.
    pub fn path(&self) -> String {
        let mut path = self.suite.join("::");
        if !path.is_empty() { path.push_str("::") }
        path + &self.name
    }

    /// Runs it, recorded, as on a thread of its own: the app's settings
    /// (theme, locale, reduced motion) at their defaults for it, and back
    /// after ([`window::apart`](crate::window::apart)).
    pub fn run(&self) -> Test {
        let test = crate::window::apart(|| record(self.test).1).named(self.name.clone()).in_suite(self.suite.iter().cloned());
        match &self.file { Some((file, line)) => test.at(file.clone(), *line), None => test }
    }
}

crate::local::ui_local! {
    static OFFERS: Cell<Option<fn() -> Vec<Offered>>> = Cell::new(None);
}

/// The tests the app offers ([`Offered`]). Set once, at its start.
pub fn offer(tests: fn() -> Vec<Offered>) { OFFERS.with(|o| o.set(Some(tests))) }

/// The tests the app offers; none unless it [`offer`]s some.
pub fn offered() -> Vec<Offered> { OFFERS.with(|o| o.get()).map(|f| f()).unwrap_or_default() }

/// A number for a window opening now, while recording.
pub(crate) fn opened() -> usize { WINDOWS.with(|w| { let n = w.get(); w.set(n + 1); n }) }

/// Records an action a harness took, begun at [`micros`] `began`; `svg`,
/// its frame as SVG.
pub(crate) fn step(name: String, mut action: Action, began: u64, svg: Option<String>) {
    if !recording() { return }
    RECORDING.with(|r| if let Some((test, _)) = r.borrow_mut().as_mut() {
        let n = test.steps.len();
        if let Some(svg) = svg {
            action.attachment = Some(test.attachments.len());
            test.attachments.push(Attachment { name: alloc::format!("frame after step {n}: {name}"), content_type: "image/svg+xml".into(), path: String::new(), body: svg.into() });
        }
        let at_us = began.saturating_sub(test.origin_us);
        test.steps.push(Step { name, status: Status::Passed, kind: Kind::Action(action), at_us });
    });
}

/// `f`, its own steps not recorded: the parts of one action.
pub(crate) fn quietly<R>(f: impl FnOnce() -> R) -> R {
    QUIET.with(|q| q.set(q.get() + 1));
    let out = f();
    QUIET.with(|q| q.set(q.get() - 1));
    out
}

/// A CTRF report: tests run by one tool.
#[derive(Clone, Debug)]
pub struct Report {
    /// Its tests.
    pub tests: Vec<Test>,
    /// The tool's name and version (`craft_ui` and its version unless set).
    pub tool: (String, String),
    /// `results.environment` fields (`appName`, `branchName`, `commit`, ..).
    pub environment: Vec<(String, String)>,
}

impl Report {
    /// A report of `tests`, made by craft_ui. Attachments without a path
    /// get `attachments/{test}-{n}.{ext}`.
    pub fn new(tests: Vec<Test>) -> Report {
        let mut report = Report { tests, tool: ("craft_ui".into(), env!("CARGO_PKG_VERSION").into()), environment: Vec::new() };
        for (t, test) in report.tests.iter_mut().enumerate() {
            for (n, a) in test.attachments.iter_mut().enumerate() {
                if a.path.is_empty() {
                    let ext = match a.content_type.as_str() { "image/svg+xml" => "svg", "application/json" => "json", "image/png" => "png", _ => "bin" };
                    a.path = alloc::format!("attachments/{t}-{n}.{ext}");
                }
            }
        }
        report
    }

    /// With `results.environment.key = value` (a CTRF environment field:
    /// `appName`, `branchName`, `commit`, `osPlatform`, ..).
    pub fn environment(mut self, key: impl Into<String>, value: impl Into<String>) -> Report { self.environment.push((key.into(), value.into())); self }

    /// How many tests ended `status`.
    pub fn count(&self, status: Status) -> usize { self.tests.iter().filter(|t| t.status == status).count() }

    /// The report as CTRF JSON.
    pub fn to_json(&self) -> String {
        let mut o = String::new();
        o.push_str(r#"{"reportFormat":"CTRF","specVersion":"#);
        str(&mut o, SPEC_VERSION);
        let start = self.tests.iter().map(|t| t.start).min().unwrap_or(0);
        let stop = self.tests.iter().map(|t| t.stop).max().unwrap_or(0);
        if start > 0 {
            o.push_str(",\"timestamp\":");
            str(&mut o, &rfc3339(start));
        }
        o.push_str(",\"generatedBy\":\"craft_ui\",\"results\":{\"tool\":{\"name\":");
        str(&mut o, &self.tool.0);
        o.push_str(",\"version\":");
        str(&mut o, &self.tool.1);
        let _ = write!(o, "}},\"summary\":{{\"tests\":{},\"passed\":{},\"failed\":{},\"skipped\":{},\"pending\":{},\"other\":{},\"start\":{start},\"stop\":{stop},\"duration\":{}}}",
            self.tests.len(), self.count(Status::Passed), self.count(Status::Failed), self.count(Status::Skipped), self.count(Status::Pending), self.count(Status::Other), stop.saturating_sub(start));
        o.push_str(",\"tests\":[");
        for (i, t) in self.tests.iter().enumerate() {
            if i > 0 { o.push(',') }
            test_json(&mut o, t);
        }
        o.push(']');
        if !self.environment.is_empty() {
            o.push_str(",\"environment\":{");
            for (i, (k, v)) in self.environment.iter().enumerate() {
                if i > 0 { o.push(',') }
                str(&mut o, k);
                o.push(':');
                let bare = (k == "buildNumber" && v.parse::<u64>().is_ok()) || (k == "healthy" && (v == "true" || v == "false"));
                if bare { o.push_str(v) } else { str(&mut o, v) }
            }
            o.push('}');
        }
        o.push_str("}}");
        o
    }

    /// The report in the Chrome trace event format (JSON), for
    /// [Perfetto](https://ui.perfetto.dev) and `chrome://tracing`: each
    /// test a process, its run a slice on a "test" thread with its checks
    /// as marks there, each window a thread with a slice per action
    /// (`args`: the engine's work) and a "work" counter. Without a clock
    /// the steps are laid out a millisecond apart, in order.
    pub fn to_chrome_trace(&self) -> String {
        let mut o = String::from("{\"displayTimeUnit\":\"ms\",\"traceEvents\":[");
        let mut first = true;
        let mut event = |o: &mut String, body: core::fmt::Arguments<'_>| {
            if !first { o.push(',') }
            first = false;
            let _ = o.write_fmt(body);
        };
        let earliest = self.tests.iter().map(|t| t.start).filter(|&s| s > 0).min();
        let mut next = 0u64;
        for (i, t) in self.tests.iter().enumerate() {
            let pid = i + 1;
            let timed = t.steps.iter().any(|s| s.at_us > 0 || matches!(&s.kind, Kind::Action(a) if a.duration_us > 0));
            // Where each step starts and how long it lasts, in microseconds.
            let spans: Vec<(u64, u64)> = t.steps.iter().enumerate().map(|(n, s)| match (&s.kind, timed) {
                (Kind::Action(a), true) => (s.at_us, a.duration_us.max(1)),
                (Kind::Check { .. } | Kind::Section { .. }, true) => (s.at_us, 0),
                (_, false) => (n as u64 * 1000, if matches!(s.kind, Kind::Action(_)) { 1000 } else { 0 }),
            }).collect();
            let length = spans.iter().map(|&(at, d)| at + d).max().unwrap_or(0).max(t.duration * 1000).max(1);
            let base = match (earliest, t.start) { (Some(e), s) if s > 0 => (s - e) * 1000, _ => next };
            next = base + length + 1000;
            let name = if t.suite.is_empty() { t.name.clone() } else { alloc::format!("{}::{}", t.suite.join("::"), t.name) };
            let mut s = String::new();
            str(&mut s, &name);
            event(&mut o, format_args!("{{\"ph\":\"M\",\"name\":\"process_name\",\"pid\":{pid},\"args\":{{\"name\":{s}}}}}"));
            event(&mut o, format_args!("{{\"ph\":\"M\",\"name\":\"thread_name\",\"pid\":{pid},\"tid\":0,\"args\":{{\"name\":\"test\"}}}}"));
            event(&mut o, format_args!("{{\"ph\":\"X\",\"cat\":\"test\",\"name\":{s},\"pid\":{pid},\"tid\":0,\"ts\":{base},\"dur\":{length},\"args\":{{\"status\":\"{}\"}}}}", t.status.as_str()));
            let mut windows: Vec<usize> = Vec::new();
            for (step, &(at, dur)) in t.steps.iter().zip(&spans) {
                let mut s = String::new();
                str(&mut s, &step.name);
                let ts = base + at;
                match &step.kind {
                    Kind::Action(a) => {
                        let tid = a.window + 1;
                        if !windows.contains(&a.window) {
                            windows.push(a.window);
                            event(&mut o, format_args!("{{\"ph\":\"M\",\"name\":\"thread_name\",\"pid\":{pid},\"tid\":{tid},\"args\":{{\"name\":\"window {}\"}}}}", a.window));
                        }
                        let w = a.work;
                        event(&mut o, format_args!("{{\"ph\":\"X\",\"cat\":\"action\",\"name\":{s},\"pid\":{pid},\"tid\":{tid},\"ts\":{ts},\"dur\":{dur},\"args\":{{\"layout\":{},\"painted\":{},\"reused\":{}}}}}", w.layout, w.painted, w.reused));
                        event(&mut o, format_args!("{{\"ph\":\"C\",\"name\":\"work\",\"pid\":{pid},\"tid\":{tid},\"ts\":{ts},\"args\":{{\"layout\":{},\"painted\":{}}}}}", w.layout, w.painted));
                    }
                    Kind::Check { found } => {
                        let mut f = String::new();
                        if let Some(found) = found { f.push_str(",\"found\":"); str(&mut f, found); }
                        event(&mut o, format_args!("{{\"ph\":\"i\",\"s\":\"t\",\"cat\":\"check\",\"name\":{s},\"pid\":{pid},\"tid\":0,\"ts\":{ts},\"args\":{{\"status\":\"{}\"{f}}}}}", step.status.as_str()));
                    }
                    Kind::Section { level } => {
                        event(&mut o, format_args!("{{\"ph\":\"i\",\"s\":\"p\",\"cat\":\"section\",\"name\":{s},\"pid\":{pid},\"tid\":0,\"ts\":{ts},\"args\":{{\"level\":{level}}}}}"));
                    }
                }
            }
        }
        o.push_str("]}");
        o
    }

    /// The report as JUnit XML, for CI tools that read only that (GitLab,
    /// Jenkins, Azure DevOps): a `testsuite` per suite path, a `testcase`
    /// per test with its file, line and seconds, a `failure` naming its
    /// failed checks, and its steps in `system-out`. CTRF fields JUnit has
    /// no place for (step extras, attachments) are left out.
    pub fn to_junit(&self) -> String {
        let secs = |ms: u64| alloc::format!("{}.{:03}", ms / 1000, ms % 1000);
        let mut suites: Vec<(String, Vec<&Test>)> = Vec::new();
        for t in &self.tests {
            let name = if t.suite.is_empty() { self.tool.0.clone() } else { t.suite.join("::") };
            match suites.iter_mut().find(|(n, _)| *n == name) {
                Some((_, tests)) => tests.push(t),
                None => suites.push((name, alloc::vec![t])),
            }
        }
        let failed = |ts: &[&Test]| ts.iter().filter(|t| t.status == Status::Failed).count();
        let skipped = |ts: &[&Test]| ts.iter().filter(|t| matches!(t.status, Status::Skipped | Status::Pending)).count();
        let total: u64 = self.tests.iter().map(|t| t.duration).sum();
        let all: Vec<&Test> = self.tests.iter().collect();
        let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        let _ = write!(o, "<testsuites name=\"{}\" tests=\"{}\" failures=\"{}\" skipped=\"{}\" time=\"{}\">\n", xml(&self.tool.0), all.len(), failed(&all), skipped(&all), secs(total));
        for (name, tests) in &suites {
            let time: u64 = tests.iter().map(|t| t.duration).sum();
            let _ = write!(o, "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" skipped=\"{}\" time=\"{}\"", xml(name), tests.len(), failed(tests), skipped(tests), secs(time));
            if let Some(start) = tests.iter().map(|t| t.start).filter(|&s| s > 0).min() { let _ = write!(o, " timestamp=\"{}\"", &rfc3339(start)[..19]); }
            o.push_str(">\n");
            for t in tests {
                let _ = write!(o, "    <testcase name=\"{}\" classname=\"{}\" time=\"{}\"", xml(&t.name), xml(name), secs(t.duration));
                if let Some(f) = &t.file_path { let _ = write!(o, " file=\"{}\"", xml(f)); }
                if let Some(l) = t.line { let _ = write!(o, " line=\"{l}\""); }
                o.push_str(">\n");
                match t.status {
                    Status::Failed => {
                        let _ = write!(o, "      <failure message=\"{}\">", xml(t.message.as_deref().unwrap_or("failed")));
                        for s in t.steps.iter().filter(|s| s.status == Status::Failed) {
                            if let Kind::Check { found } = &s.kind { let _ = writeln!(o, "{}: found {}", xml(&s.name), xml(found.as_deref().unwrap_or("?"))); }
                        }
                        if let Some(trace) = &t.trace { o.push_str(&xml(trace)) }
                        o.push_str("</failure>\n");
                    }
                    Status::Skipped | Status::Pending => o.push_str("      <skipped/>\n"),
                    Status::Passed | Status::Other => {}
                }
                if !t.steps.is_empty() {
                    o.push_str("      <system-out>");
                    for s in &t.steps {
                        let mark = match (&s.kind, s.status) { (Kind::Action(_), _) => "", (Kind::Section { .. }, _) => "§ ", (_, Status::Failed) => "✗ ", _ => "✓ " };
                        let _ = writeln!(o, "{mark}{}", xml(&s.name));
                    }
                    o.push_str("</system-out>\n");
                }
                o.push_str("    </testcase>\n");
            }
            o.push_str("  </testsuite>\n");
        }
        o.push_str("</testsuites>\n");
        o
    }

    /// Every attachment, for a host to save at its path.
    pub fn attachments(&self) -> impl Iterator<Item = &Attachment> { self.tests.iter().flat_map(|t| t.attachments.iter()) }

    /// Writes the report to `dir/ctrf-report.json` and its attachments
    /// beside it; the report's path.
    #[cfg(feature = "std")]
    pub fn write(&self, dir: impl AsRef<std::path::Path>) -> std::io::Result<std::path::PathBuf> {
        let dir = dir.as_ref();
        std::fs::create_dir_all(dir)?;
        for a in self.attachments() {
            let path = dir.join(&a.path);
            if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)? }
            std::fs::write(path, a.body.as_bytes())?;
        }
        let path = dir.join("ctrf-report.json");
        std::fs::write(&path, self.to_json())?;
        Ok(path)
    }
}

fn test_json(o: &mut String, t: &Test) {
    o.push_str("{\"name\":");
    str(o, &t.name);
    o.push_str(",\"status\":");
    str(o, t.status.as_str());
    let _ = write!(o, ",\"duration\":{}", t.duration);
    if t.start > 0 { let _ = write!(o, ",\"start\":{},\"stop\":{}", t.start, t.stop); }
    if !t.suite.is_empty() {
        o.push_str(",\"suite\":[");
        for (i, s) in t.suite.iter().enumerate() { if i > 0 { o.push(',') } str(o, s) }
        o.push(']');
    }
    if let Some(f) = &t.file_path { o.push_str(",\"filePath\":"); str(o, f) }
    if let Some(l) = t.line { let _ = write!(o, ",\"line\":{l}"); }
    if let Some(m) = &t.message { o.push_str(",\"message\":"); str(o, m) }
    if let Some(m) = &t.trace { o.push_str(",\"trace\":"); str(o, m) }
    let failures: Vec<&Step> = t.steps.iter().filter(|s| matches!(s.kind, Kind::Check { found: Some(_) })).collect();
    if !failures.is_empty() {
        o.push_str(",\"assertionFailures\":[");
        for (i, s) in failures.iter().enumerate() {
            if i > 0 { o.push(',') }
            o.push_str("{\"message\":");
            str(o, &s.name);
            if let Kind::Check { found: Some(found) } = &s.kind { o.push_str(",\"actual\":"); str(o, found) }
            o.push('}');
        }
        o.push(']');
    }
    if !t.steps.is_empty() {
        o.push_str(",\"steps\":[");
        for (i, s) in t.steps.iter().enumerate() {
            if i > 0 { o.push(',') }
            o.push_str("{\"name\":");
            str(o, &s.name);
            o.push_str(",\"status\":");
            str(o, s.status.as_str());
            o.push_str(",\"extra\":{");
            match &s.kind {
                Kind::Action(a) => {
                    let _ = write!(o, "\"craft_ui.kind\":\"action\",\"craft_ui.window\":{},\"craft_ui.size\":[{},{}]", a.window, a.size.0, a.size.1);
                    if let Some(b) = a.target { let _ = write!(o, ",\"craft_ui.target\":{{\"x\":{},\"y\":{},\"width\":{},\"height\":{}}}", b.x, b.y, b.width, b.height); }
                    if let Some(n) = a.attachment.and_then(|n| t.attachments.get(n)) { o.push_str(",\"craft_ui.frame\":"); str(o, &n.path) }
                }
                Kind::Check { found } => {
                    o.push_str("\"craft_ui.kind\":\"check\"");
                    if let Some(f) = found { o.push_str(",\"craft_ui.found\":"); str(o, f) }
                }
                Kind::Section { level } => { let _ = write!(o, "\"craft_ui.kind\":\"section\",\"craft_ui.level\":{level}"); }
            }
            o.push_str("}}");
        }
        o.push(']');
    }
    if !t.attachments.is_empty() {
        o.push_str(",\"attachments\":[");
        for (i, a) in t.attachments.iter().enumerate() {
            if i > 0 { o.push(',') }
            o.push_str("{\"name\":");
            str(o, &a.name);
            o.push_str(",\"contentType\":");
            str(o, &a.content_type);
            o.push_str(",\"path\":");
            str(o, &a.path);
            o.push('}');
        }
        o.push(']');
    }
    o.push('}');
}

/// `s` as a JSON string.
fn str(o: &mut String, s: &str) {
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => { let _ = write!(o, "\\u{:04x}", c as u32); }
            c => o.push(c),
        }
    }
    o.push('"');
}

/// `s` escaped for XML text and attributes, without the characters XML 1.0
/// forbids.
fn xml(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            '\n' | '\t' | '\r' => o.push(c),
            c if (c as u32) < 0x20 => {}
            c => o.push(c),
        }
    }
    o
}

/// Milliseconds since the Unix epoch as an RFC 3339 UTC time.
fn rfc3339(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    // Days to a civil date (Howard Hinnant's `civil_from_days`).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    alloc::format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", rem / 3600, rem / 60 % 60, rem % 60, ms % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_dates() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(rfc3339(951_782_400_123), "2000-02-29T00:00:00.123Z");
        assert_eq!(rfc3339(1_797_386_875_487), "2026-12-16T02:07:55.487Z");
    }
}
