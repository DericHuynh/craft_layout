//! Test scripts a person can watch: a component's test as steps, each an
//! input in its text form ([`Input`](crate::input::Input)'s, `click:#Id`,
//! `key:Down`, `type:hello`) with what it shows and what must hold after
//! it. The same script runs two ways:
//!
//! - in a test, [`Harness::play`](crate::app::Harness::play) does each step
//!   and checks it at once, failing with the step that went wrong;
//! - in a running app, [`play`] replays it live, a step at a time, on the
//!   app's own clock: the host does each input as the window's pointer and
//!   keyboard would, and [`follow`] shows where it acts, what it says and
//!   how each check went.
//!
//! ```
//! use craft_ui::prelude::*;
//! use craft_ui::rx::components::Button;
//! use craft_ui::script::{Check, Script, Step};
//! let script = Script::new("counter", vec![
//!     Step::new("click:#Ids::More", "Press the button").check(Check::text("#Ids::Count", "1")),
//! ]);
//! # #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)] enum Ids { More, Count }
//! # impl Names<kind::Id> for Ids {}
//! let mut app = Harness::rx(200.0, 100.0, |cx| {
//!     let n = cx.input(0);
//!     column()
//!         .child(Button::new(Text::untranslated("More")).id(Ids::More).on_click(move |cx| cx[n] += 1))
//!         .child(text(move |cx| Text::data(cx[n].to_string())).id(Ids::Count))
//!         .into()
//! });
//! app.play(&script).unwrap();
//! ```

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::app::{Harness, Target};
use crate::env::EnvKey;
use crate::paint::Bounds;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

/// How long a step's input has to take effect before its check (an
/// animation, a menu opening): the same in a test and live.
pub const SETTLE_MS: f64 = 400.0;
/// Live, how long the place a step acts on shows before it acts.
pub const AIM_MS: f64 = 500.0;
/// Live, how long a step's outcome shows before the next.
pub const READ_MS: f64 = 450.0;

/// What must hold after a step. Targets are in the text form (`#Ids::Row(3)`
/// for an id, else an element's exact text).
#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    /// The target's text is this.
    Text(&'static str, &'static str),
    /// The target exists.
    Shows(&'static str),
    /// Nothing matches the target.
    Hides(&'static str),
    /// The target has keyboard focus.
    Focused(&'static str),
    /// The target's text has this in it.
    Contains(&'static str, &'static str),
    /// The control named this (its accessible name, or `#Id`) is selected
    /// (a tab, an option).
    Selected(&'static str),
    /// The control named this (or `#Id`) is checked, or not (a checkbox, a
    /// switch).
    Checked(&'static str, bool),
    /// The control named this is expanded, or not (a disclosure, a menu
    /// button).
    Expanded(&'static str, bool),
    /// The control named this has this value (a slider, a rating).
    Value(&'static str, f32),
    /// The target is laid out this many times as wide as it is tall,
    /// within a hundredth.
    Aspect(&'static str, f32),
    /// The target (with what is inside it) draws with the color of this
    /// token where it is, or not: a destructive item in `Danger`, a
    /// selected tab in `Primary`.
    Painted(&'static str, crate::theme::ColorToken, bool),
    /// The target (with what is inside it) draws this many icons.
    Icons(&'static str, usize),
    /// The target is placed toward this side of the window.
    Near(&'static str, Side),
}

/// Where in the window a target is placed ([`Check::Near`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Nearer the top than the bottom.
    Top,
    /// Nearer the bottom than the top.
    Bottom,
    /// Nearer the left than the right.
    Left,
    /// Nearer the right than the left.
    Right,
    /// Centered both ways, within a tenth of the window.
    Middle,
}

impl Side {
    fn name(self) -> &'static str {
        match self { Side::Top => "the top", Side::Bottom => "the bottom", Side::Left => "the left", Side::Right => "the right", Side::Middle => "the middle" }
    }
}

impl Check {
    /// The target's text is `want`.
    pub const fn text(target: &'static str, want: &'static str) -> Check { Check::Text(target, want) }
    /// The target exists.
    pub const fn shows(target: &'static str) -> Check { Check::Shows(target) }
    /// Nothing matches the target.
    pub const fn hides(target: &'static str) -> Check { Check::Hides(target) }
    /// The target has keyboard focus.
    pub const fn focused(target: &'static str) -> Check { Check::Focused(target) }

    /// The target's text has `part` in it.
    pub const fn contains(target: &'static str, part: &'static str) -> Check { Check::Contains(target, part) }
    /// The control named `name` is selected.
    pub const fn selected(name: &'static str) -> Check { Check::Selected(name) }
    /// The control named `name` is checked (`true`) or not.
    pub const fn checked(name: &'static str, on: bool) -> Check { Check::Checked(name, on) }
    /// The control named `name` is expanded (`true`) or not.
    pub const fn expanded(name: &'static str, open: bool) -> Check { Check::Expanded(name, open) }
    /// The control named `name` has `value`.
    pub const fn value(name: &'static str, value: f32) -> Check { Check::Value(name, value) }
    /// The target is `ratio` times as wide as it is tall.
    pub const fn aspect(target: &'static str, ratio: f32) -> Check { Check::Aspect(target, ratio) }
    /// The target draws with `token`'s color.
    pub const fn painted(target: &'static str, token: crate::theme::ColorToken) -> Check { Check::Painted(target, token, true) }
    /// The target draws nothing in `token`'s color.
    pub const fn unpainted(target: &'static str, token: crate::theme::ColorToken) -> Check { Check::Painted(target, token, false) }
    /// The target is placed toward `side` of the window.
    pub const fn near(target: &'static str, side: Side) -> Check { Check::Near(target, side) }
    /// The target draws `count` icons.
    pub const fn icons(target: &'static str, count: usize) -> Check { Check::Icons(target, count) }

    /// Whether it holds in `harness` now; if not, what was found.
    pub fn holds(&self, harness: &Harness) -> Result<(), String> {
        // The control of that name that has the state asked about (a page
        // link may share a tab's name); `#Id`, the control with that id.
        let named = |name: &str, has: fn(&crate::a11y::A11yNode) -> bool| {
            let is = |n: &crate::a11y::A11yNode| match name.strip_prefix('#') {
                Some(id) => n.element_id.is_some_and(|e| alloc::format!("{e}") == id),
                None => n.name == name,
            };
            let nodes: Vec<_> = harness.accessibility().into_iter().filter(is).collect();
            if nodes.is_empty() { return Err(alloc::format!("no control is named {name:?}")); }
            Ok(nodes.iter().find(|n| has(n)).unwrap_or(&nodes[0]).clone())
        };
        match *self {
            Check::Contains(target, part) => match harness.try_text(target_of(target)) {
                Some(got) if got.contains(part) => Ok(()),
                Some(got) => Err(alloc::format!("{target} says {got:?}, without {part:?}")),
                None => Err(missing(harness, target)),
            },
            Check::Selected(name) => { let n = named(name, |n| n.selected == Some(true))?; if n.selected == Some(true) { Ok(()) } else { Err(alloc::format!("{name:?} is not selected")) } }
            Check::Checked(name, on) => { let n = named(name, |n| n.checked.is_some())?; if n.checked == Some(on) { Ok(()) } else { Err(alloc::format!("{name:?} is {:?}, not checked {on}", n.checked)) } }
            Check::Expanded(name, open) => { let n = named(name, |n| n.expanded.is_some())?; if n.expanded == Some(open) { Ok(()) } else { Err(alloc::format!("{name:?} is {:?}, not expanded {open}", n.expanded)) } }
            Check::Value(name, want) => {
                let n = named(name, |n| n.value.is_some())?;
                match n.value { Some([v, _, _]) if (v - want).abs() < 0.5 => Ok(()), got => Err(alloc::format!("{name:?} has {:?}, not {want}", got.map(|v| v[0]))) }
            }
            Check::Text(target, want) => match harness.try_text(target_of(target)) {
                Some(got) if got == want => Ok(()),
                Some(got) => Err(alloc::format!("{target} says {got:?}, not {want:?}")),
                None => Err(missing(harness, target)),
            },
            Check::Shows(target) => if harness.exists(target_of(target)) { Ok(()) } else { Err(missing(harness, target)) },
            Check::Hides(target) => if harness.exists(target_of(target)) { Err(alloc::format!("{target} is still shown")) } else { Ok(()) },
            Check::Aspect(target, want) => {
                if !harness.exists(target_of(target)) { return Err(missing(harness, target)); }
                let b = harness.bounds(target_of(target));
                let got = if b.height > 0.0 { b.width / b.height } else { f32::INFINITY };
                if (got - want).abs() <= want * 0.01 { Ok(()) } else { Err(alloc::format!("{target} is {} by {}, {got:.3} to 1, not {want:.3}", b.width, b.height)) }
            }
            Check::Painted(target, token, want) => {
                if !harness.exists(target_of(target)) { return Err(missing(harness, target)); }
                let theme = harness.theme_at(target_of(target));
                let colors = harness.paint_of(target_of(target)).colors();
                match (colors.contains(&theme.color(token)), want) {
                    (true, true) | (false, false) => Ok(()),
                    (false, true) => Err(alloc::format!("{target} draws nothing in {}; it draws {}", token.name(), Drawn(&colors, &theme))),
                    (true, false) => Err(alloc::format!("{target} draws in {}", token.name())),
                }
            }
            Check::Icons(target, want) => {
                if !harness.exists(target_of(target)) { return Err(missing(harness, target)); }
                let got = harness.paint_of(target_of(target)).icons();
                if got == want { Ok(()) } else { Err(alloc::format!("{target} draws {got} icons, not {want}")) }
            }
            Check::Near(target, side) => {
                if !harness.exists(target_of(target)) { return Err(missing(harness, target)); }
                let b = harness.bounds(target_of(target));
                let view = crate::viewport();
                let (left, right) = (b.x, view.x - (b.x + b.width));
                let (top, bottom) = (b.y, view.y - (b.y + b.height));
                let held = match side {
                    Side::Top => top < bottom,
                    Side::Bottom => bottom < top,
                    Side::Left => left < right,
                    Side::Right => right < left,
                    Side::Middle => (left - right).abs() <= view.x * 0.1 && (top - bottom).abs() <= view.y * 0.1,
                };
                if held { Ok(()) } else { Err(alloc::format!("{target} is at {} {} ({} by {}) in a {} by {} window, not toward {}", b.x, b.y, b.width, b.height, view.x, view.y, side.name())) }
            }
            Check::Focused(target) => if harness.exists(target_of(target)) && harness.is_focused(target_of(target)) { Ok(()) } else { Err(alloc::format!("{target} does not have focus")) },
        }
    }
}

/// What the check asks, as a test lists it: `#Ids::Count has text "1"`.
impl core::fmt::Display for Check {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            Check::Text(target, want) => write!(f, "{target} has text {want:?}"),
            Check::Shows(target) => write!(f, "{target} is shown"),
            Check::Hides(target) => write!(f, "{target} is gone"),
            Check::Focused(target) => write!(f, "{target} has focus"),
            Check::Contains(target, part) => write!(f, "{target} contains {part:?}"),
            Check::Selected(name) => write!(f, "{name} is selected"),
            Check::Checked(name, on) => write!(f, "{name} is {}", if on { "checked" } else { "not checked" }),
            Check::Expanded(name, open) => write!(f, "{name} is {}", if open { "expanded" } else { "collapsed" }),
            Check::Value(name, value) => write!(f, "{name} has value {value}"),
            Check::Aspect(target, ratio) => write!(f, "{target} is {ratio} to 1"),
            Check::Painted(target, token, true) => write!(f, "{target} draws in {}", token.name()),
            Check::Painted(target, token, false) => write!(f, "{target} draws nothing in {}", token.name()),
            Check::Near(target, side) => write!(f, "{target} is toward {}", side.name()),
            Check::Icons(target, count) => write!(f, "{target} draws {count} icon{}", if count == 1 { "" } else { "s" }),
        }
    }
}

/// Why `target` matched nothing: for an id, the live ids like it (the same
/// last part but for its arguments), which shows a wrong key or scope.
fn missing(harness: &Harness, target: &str) -> String {
    let Some(id) = target.strip_prefix('#') else { return alloc::format!("nothing matches {target}") };
    let last = id.rsplit(" / ").next().unwrap_or(id);
    let stem = last.split('(').next().unwrap_or(last);
    let mut like: Vec<String> = harness.accessibility().iter().filter_map(|n| n.key()).filter(|k| k.contains(stem)).collect();
    like.dedup();
    if like.is_empty() { alloc::format!("nothing matches {target}") } else { alloc::format!("nothing matches {target}; there are {}", like.join(", ")) }
}

/// Colors drawn, once each, by the tokens they are in `theme` (else as
/// colors): for a failure message.
struct Drawn<'a>(&'a [crate::style::Rgba], &'a crate::theme::Theme);

impl core::fmt::Display for Drawn<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut seen: Vec<String> = Vec::new();
        for c in self.0 {
            let tokens: Vec<&str> = crate::theme::ColorToken::ALL.iter().filter(|t| self.1.color(**t) == *c).map(|t| t.name()).collect();
            let said = if tokens.is_empty() { alloc::format!("{c:?}") } else { tokens.join(" or ") };
            if !seen.contains(&said) { seen.push(said); }
        }
        if seen.is_empty() { f.write_str("nothing") } else { f.write_str(&seen.join(", ")) }
    }
}

/// A target's text form, as an input names it.
fn target_of(text: &str) -> Target<'_> { Target::from(text) }

/// One step: an input (none: only checks), what it does in words, and the
/// checks after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// The input, in its text form.
    pub input: Option<&'static str>,
    /// What the step does, as the gallery says it.
    pub say: &'static str,
    /// What must hold after it.
    pub checks: Vec<Check>,
}

impl Step {
    /// A step doing `input` (`click:#Ids::Save`, `key:Down`, `type:hi`).
    pub fn new(input: &'static str, say: &'static str) -> Step { Step { input: Some(input), say, checks: Vec::new() } }
    /// A step that only checks.
    pub fn see(say: &'static str) -> Step { Step { input: None, say, checks: Vec::new() } }
    /// And `check` must hold after it.
    pub fn check(mut self, check: Check) -> Step { self.checks.push(check); self }

    /// Where it acts, if its input names an element or a point.
    pub fn target(&self) -> Option<&'static str> {
        let input = self.input?;
        let (verb, rest) = input.split_once(':')?;
        match verb {
            "click" | "right-click" | "hover" => Some(rest),
            "scroll" => rest.rsplit_once(':').map(|(t, _)| t),
            _ => None,
        }
    }
}

/// A named list of steps: one test of a component. Tests of the same
/// thing share a suite (a storybook's story: `Button`'s "Variant and
/// size", "Edit the label").
#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    /// Its name, unique in its suite.
    pub name: &'static str,
    /// The suite it is in (empty: none).
    pub suite: &'static str,
    /// Its steps, in order.
    pub steps: Vec<Step>,
}

impl Script {
    /// A script of `steps`.
    pub fn new(name: &'static str, steps: Vec<Step>) -> Script { Script { name, suite: "", steps } }

    /// The script, in `suite`.
    pub fn in_suite(mut self, suite: &'static str) -> Script { self.suite = suite; self }
}

/// Does `step` in `harness`: its input, time to settle, its checks.
pub(crate) fn run(harness: &mut Harness, step: &Step) -> Result<(), String> {
    if let Some(input) = step.input {
        let input = crate::input::Input::parse(input).map_err(|e| alloc::format!("{input}: {e}"))?;
        crate::input::Host::send(harness, input)?;
    }
    harness.advance(SETTLE_MS);
    check(harness, step)
}

fn check(harness: &Harness, step: &Step) -> Result<(), String> {
    for c in &step.checks { c.holds(harness)?; }
    Ok(())
}

impl Harness {
    /// Runs `script`: each step's input, then its checks. The first that
    /// fails stops it: `Err` names the step and what was found.
    pub fn play(&mut self, script: &Script) -> Result<(), String> {
        for (i, step) in script.steps.iter().enumerate() {
            run(self, step).map_err(|e| alloc::format!("{} step {} ({}): {e}", script.name, i + 1, step.say))?;
        }
        Ok(())
    }
}

impl Harness {
    /// Plays `scripts` live, as a run in the app does ([`play_all`]), on
    /// the harness's clock until the run ends; how each went. Unlike
    /// [`play`](Harness::play), each script starts the way a live run's
    /// does (the app sees [`Playing`] name it first), and a failure moves
    /// on to the next.
    pub fn play_live(&mut self, scripts: Vec<Script>) -> Vec<Ran> {
        play_all(scripts);
        self.finish_run();
        results()
    }

    /// Advances the clock, a live step at a time, until the run playing
    /// ([`play_all`], or one the app started) ends.
    pub fn finish_run(&mut self) -> &mut Self {
        while running() {
            let wait = due().map_or(SETTLE_MS, |at| at - crate::tasks::now());
            self.advance(wait.max(1.0));
        }
        self
    }
}

/// How a step went, live.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Not reached yet.
    Waiting,
    /// Being done now.
    Running,
    /// Done, its checks held.
    Passed,
    /// Done, a check failed: what was found.
    Failed(String),
}

/// A script being played live, as [`follow`] shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    /// The script's name.
    pub name: &'static str,
    /// Its suite.
    pub suite: &'static str,
    /// Its place in the run: which of how many scripts ([`play_all`]).
    pub run: (usize, usize),
    /// Each step's words and outcome.
    pub steps: Vec<(&'static str, Outcome)>,
    /// The step being done (`steps.len()` when finished).
    pub at: usize,
    /// Where the step acts, in window pixels.
    pub target: Option<Bounds>,
    /// It ran to its end (or stopped at a failure).
    pub done: bool,
    /// The run waits before step `at` ([`pause`]) until it is resumed or
    /// stepped.
    pub paused: bool,
}

impl Progress {
    /// Whether every step passed.
    pub fn passed(&self) -> bool { self.done && self.steps.iter().all(|(_, o)| *o == Outcome::Passed) }
}

/// The script playing live, if any: window-wide.
pub struct Playing;
impl EnvKey for Playing {
    const SUBTREE: bool = false;
    type Value = Option<Progress>;
    fn default() -> Option<Progress> { None }
}

/// How one script of a run went.
#[derive(Clone, Debug, PartialEq)]
pub struct Ran {
    /// Its suite.
    pub suite: &'static str,
    /// Its name.
    pub name: &'static str,
    /// Waiting its turn, running, passed, or failed and why.
    pub outcome: Outcome,
    /// The step it failed at (0-based), or how many it did.
    pub step: usize,
    /// How long it took, in milliseconds (live, so with the pauses a
    /// person watches).
    pub ms: f64,
    /// The window after each step it did, the failed one included: what
    /// a person steps back through.
    pub shots: Vec<Shot>,
}

/// The window as a step left it: its frame, to draw again
/// ([`Canvas::scene`](crate::render::Canvas::scene)), inset and scaled.
#[derive(Clone, Debug)]
pub struct Shot {
    /// The frame, every operation where it lands (logical pixels).
    pub scene: alloc::rc::Rc<crate::paint::Scene>,
    /// The window's size then.
    pub size: (f32, f32),
    /// What a renderer clears to before the scene.
    pub background: crate::style::Rgba,
}

/// The same picture: shots are taken once and shared, never changed.
impl PartialEq for Shot {
    fn eq(&self, other: &Shot) -> bool { alloc::rc::Rc::ptr_eq(&self.scene, &other.scene) }
}

impl Shot {
    /// The window `harness` shows now.
    fn take(harness: &Harness) -> Shot {
        let size = crate::graph::viewport();
        Shot { scene: alloc::rc::Rc::new(harness.paint()), size: (size.x, size.y), background: harness.background() }
    }
}

/// The last run's scripts, each with how it went (the run playing, or the
/// one that finished): window-wide. A new run replaces it.
pub struct Results;
impl EnvKey for Results {
    const SUBTREE: bool = false;
    type Value = Vec<Ran>;
    fn default() -> Vec<Ran> { Vec::new() }
}

/// The scripts an app offers to run (a storybook's every case), as the
/// protocol's `tests.list` lists them and `tests.run` finds them. Set once,
/// at the app's start.
pub fn catalog(scripts: fn() -> Vec<Script>) {
    CATALOG.with(|c| *c.borrow_mut() = Some(scripts));
}

/// The app's scripts ([`catalog`]); none if it offers none.
pub fn scripts() -> Vec<Script> { CATALOG.with(|c| *c.borrow()).map(|f| f()).unwrap_or_default() }

/// The last run's results ([`Results`]), outside a rule.
pub fn results() -> Vec<Ran> { crate::env::window_value::<Results>().unwrap_or_default() }

/// The last run as a [CTRF](https://ctrf.io) report: each script a test in
/// its suite, `pending` until it has run.
pub fn results_ctrf(results: &[Ran]) -> String {
    use crate::json::Value;
    let status = |o: &Outcome| match o { Outcome::Passed => "passed", Outcome::Failed(_) => "failed", Outcome::Running => "other", Outcome::Waiting => "pending" };
    let count = |s: &str| Value::Number(results.iter().filter(|r| status(&r.outcome) == s).count() as f64);
    let tests = results.iter().map(|r| {
        let mut fields = vec![
            ("name", Value::str(r.name)),
            ("status", Value::str(status(&r.outcome))),
            ("duration", Value::Number(libm::round(r.ms))),
            ("suite", Value::Array(if r.suite.is_empty() { Vec::new() } else { vec![Value::str(r.suite)] })),
        ];
        if let Outcome::Failed(why) = &r.outcome { fields.push(("message", Value::String(alloc::format!("step {}: {why}", r.step + 1)))); }
        Value::Object(fields.into_iter().map(|(k, v)| (String::from(k), v)).collect())
    }).collect();
    let summary = Value::object([
        ("tests", Value::Number(results.len() as f64)), ("passed", count("passed")), ("failed", count("failed")),
        ("pending", count("pending")), ("skipped", Value::Number(0.0)), ("other", count("other")),
        ("start", Value::Number(0.0)), ("stop", Value::Number(0.0)),
    ]);
    Value::object([
        ("reportFormat", Value::str("CTRF")), ("specVersion", Value::str("0.0.0")),
        ("results", Value::object([("tool", Value::object([("name", Value::str("craft_ui"))])), ("summary", summary), ("tests", Value::Array(tests))])),
    ]).to_json()
}

/// Where a live script is in a step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase { Aim, Act, Check, Next(usize) }

/// A run being played: its scripts, the one playing (`index`) and where it
/// is in it.
struct Player { scripts: Vec<Script>, index: usize, at: usize, phase: Phase, next: f64, started: f64, progress: Progress, results: Vec<Ran> }

impl Player {
    fn script(&self) -> &Script { &self.scripts[self.index] }

    /// Its last script ended (no next one waits).
    fn finished(&self) -> bool { self.progress.done && !matches!(self.phase, Phase::Next(_)) }

    /// Paused at the start of a step: nothing is due.
    fn waits(&self) -> bool { self.phase == Phase::Aim && !self.progress.done && HOLD.with(|h| h.get()) == Hold::Wait }

    /// Begins script `index` at `now`, the app given time to build what it
    /// tests (a storybook opens the story afresh when `Playing` names it).
    fn begin(&mut self, index: usize, now: f64) {
        self.index = index;
        self.at = 0;
        self.phase = Phase::Aim;
        self.next = now + SETTLE_MS;
        self.started = now;
        let script = &self.scripts[index];
        self.progress = Progress {
            name: script.name, suite: script.suite, run: (index, self.scripts.len()),
            steps: script.steps.iter().map(|s| (s.say, Outcome::Waiting)).collect(), at: 0, target: None, done: false, paused: false,
        };
        self.results[index].outcome = Outcome::Running;
        if script.steps.is_empty() { self.end(now, Ok(())); }
    }

    /// Ends the script playing: recorded, and the next begins, or the run
    /// is done.
    fn end(&mut self, now: f64, outcome: Result<(), String>) {
        let ran = &mut self.results[self.index];
        ran.ms = now - self.started;
        ran.step = self.at;
        ran.outcome = match outcome { Ok(()) => Outcome::Passed, Err(e) => Outcome::Failed(e) };
        self.progress.target = None;
        self.progress.done = true;
        if self.index + 1 < self.scripts.len() {
            // The outcome shows a moment before the next script begins.
            let index = self.index + 1;
            self.next = now + READ_MS;
            self.phase = Phase::Next(index);
        }
    }
}

crate::local::window_local! {
    static PLAYER: RefCell<Option<Player>> = RefCell::new(None);
    /// A run asked for by the app, started by the host at its next turn.
    static ASKED: RefCell<Option<Vec<Script>>> = RefCell::new(None);
    /// The app's scripts (`catalog`).
    static CATALOG: RefCell<Option<fn() -> Vec<Script>>> = RefCell::new(None);
    /// Whether the run waits before each step ([`pause`]).
    static HOLD: core::cell::Cell<Hold> = core::cell::Cell::new(Hold::Go);
}

/// How a run goes on at the start of a step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hold {
    /// On through every step.
    Go,
    /// Waits.
    Wait,
    /// Does one step, then waits.
    One,
}

/// Plays `script` live in the running window: the host does a step at a
/// time on the app's clock, and [`Playing`] says how it goes. Replaces a
/// run playing.
pub fn play(script: Script) { play_all(vec![script]); }

/// Plays `scripts` live, one after another, each from its start: a
/// failure is recorded ([`Results`]) and the run goes on to the next.
/// Replaces a run playing.
pub fn play_all(scripts: Vec<Script>) {
    ASKED.with(|a| *a.borrow_mut() = Some(scripts));
}

/// The script playing live, as the window has it now (outside a rule;
/// a rule reads [`Playing`] with [`env::get`](crate::env::get)).
pub fn progress() -> Option<Progress> { crate::env::window_value::<Playing>().flatten() }

/// Pauses the run playing before its next step: it waits there,
/// [`Progress::paused`], until [`resume`] or [`step`].
pub fn pause() { set_hold(Hold::Wait); }

/// Goes on with a paused run.
pub fn resume() { set_hold(Hold::Go); }

/// Does the paused run's next step, then pauses again.
pub fn step() { set_hold(Hold::One); }

/// Whether a run is paused, or will pause before its next step.
pub fn paused() -> bool { HOLD.with(|h| h.get()) == Hold::Wait }

fn set_hold(hold: Hold) {
    HOLD.with(|h| h.set(hold));
    // A waiting run goes on now, or shows that it waits.
    PLAYER.with(|p| if let Some(player) = p.borrow_mut().as_mut() {
        player.next = player.next.min(crate::tasks::now());
        player.progress.paused = player.waits();
        if player.progress.paused { player.progress.at = player.at; }
        publish(player);
    });
}

/// Stops the script playing live.
pub fn stop() {
    ASKED.with(|a| *a.borrow_mut() = None);
    PLAYER.with(|p| *p.borrow_mut() = None);
    HOLD.with(|h| h.set(Hold::Go));
    crate::env::set(Playing, None);
}

/// Whether a run is asked for or playing.
pub fn running() -> bool {
    ASKED.with(|a| a.borrow().is_some()) || PLAYER.with(|p| p.borrow().as_ref().is_some_and(|p| !p.finished()))
}

/// When the host should next call [`tick`]: a script is asked for or
/// playing.
pub(crate) fn due() -> Option<f64> {
    if ASKED.with(|a| a.borrow().is_some()) { return Some(crate::tasks::now()); }
    PLAYER.with(|p| p.borrow().as_ref().filter(|p| !p.waits()).map(|p| p.next))
}

/// The host's turn: starts a script asked for, and does what is due of the
/// one playing.
pub(crate) fn tick(harness: &mut Harness) {
    let now = crate::tasks::now();
    if let Some(scripts) = ASKED.with(|a| a.borrow_mut().take()) {
        if scripts.is_empty() { return stop(); }
        let results = scripts.iter().map(|s| Ran { suite: s.suite, name: s.name, outcome: Outcome::Waiting, step: 0, ms: 0.0, shots: Vec::new() }).collect();
        let empty = Progress { name: "", suite: "", run: (0, 0), steps: Vec::new(), at: 0, target: None, done: false, paused: false };
        let mut player = Player { scripts, index: 0, at: 0, phase: Phase::Aim, next: now, started: now, progress: empty, results };
        player.begin(0, now);
        publish(&player);
        PLAYER.with(|p| *p.borrow_mut() = Some(player));
    }
    loop {
        let Some(mut player) = PLAYER.with(|p| p.borrow_mut().take()) else { return };
        let finished = player.finished();
        if player.waits() && !player.progress.paused {
            // Waiting before step `at`: that is the one it shows.
            player.progress.paused = true;
            player.progress.at = player.at;
            publish(&player);
        }
        if player.next > now || finished || player.waits() {
            // A finished run stays, for what it shows, until the next.
            if !finished { PLAYER.with(|p| *p.borrow_mut() = Some(player)); }
            return;
        }
        match player.phase {
            Phase::Next(index) => player.begin(index, now),
            Phase::Aim => {
                // One step asked for: this one, then a wait.
                if HOLD.with(|h| h.get()) == Hold::One { HOLD.with(|h| h.set(Hold::Wait)); }
                player.progress.paused = false;
                // Shown where it acts, brought into view as a person's
                // pointer would need it.
                let target = player.script().steps[player.at].target();
                player.progress.at = player.at;
                player.progress.steps[player.at].1 = Outcome::Running;
                player.progress.target = target.and_then(|t| harness.reveal(target_of(t)));
                player.phase = Phase::Act;
                player.next = now + if player.progress.target.is_some() { AIM_MS } else { AIM_MS / 2.0 };
            }
            Phase::Act => {
                let sent = match player.script().steps[player.at].input.map(crate::input::Input::parse) {
                    Some(Ok(input)) => crate::input::Host::send(harness, input),
                    Some(Err(e)) => Err(alloc::format!("{e}")),
                    None => Ok(()),
                };
                match sent {
                    Ok(()) => { player.phase = Phase::Check; player.next = crate::tasks::now() + SETTLE_MS; }
                    Err(e) => { player.results[player.index].shots.push(Shot::take(harness)); fail(&mut player, now, e) }
                }
            }
            Phase::Check => {
                let step = player.script().steps[player.at].clone();
                match check(harness, &step) {
                    Ok(()) => {
                        player.results[player.index].shots.push(Shot::take(harness));
                        player.progress.steps[player.at].1 = Outcome::Passed;
                        player.at += 1;
                        player.phase = Phase::Aim;
                        player.next = now + READ_MS;
                        if player.at == player.script().steps.len() {
                            player.progress.at = player.at;
                            player.end(now, Ok(()));
                        }
                    }
                    Err(e) => { player.results[player.index].shots.push(Shot::take(harness)); fail(&mut player, now, e) }
                }
            }
        }
        publish(&player);
        PLAYER.with(|p| *p.borrow_mut() = Some(player));
    }
}

/// Says how the run goes: the script playing, and every script's outcome.
fn publish(player: &Player) {
    crate::env::set(Playing, Some(player.progress.clone()));
    crate::env::set(Results, player.results.clone());
}

fn fail(player: &mut Player, now: f64, e: String) {
    player.progress.steps[player.at].1 = Outcome::Failed(e.clone());
    player.end(now, Err(e));
}

/// The widest a step's caption gets, and about how tall it is on one line.
const CAPTION_W: f32 = 280.0;
const CAPTION_H: f32 = 40.0;

/// What a live script shows over the window: a ring where the step acts,
/// and a caption saying the step and how it went. Put it once in the app.
pub fn follow<'b>() -> crate::rx::View<'b> {
    use crate::rx::{div, portal, text, At, Text};
    use crate::style::{px, Styled};
    let colors = crate::theme::colors();
    let ring = div()
        .pointer_events_none()
        .rounded_md()
        .border_2()
        .border_color(crate::style::Sides::ALL, colors.ring)
        .style_with(move |cx, s| match crate::env::get(cx, Playing).and_then(|p| p.target) {
            Some(b) => s.w(px(b.width + 8.0)).h(px(b.height + 8.0)).opacity(1.0),
            None => s.w(px(0.0)).h(px(0.0)).opacity(0.0),
        })
        .place(At::overlay_with(|cx, at| match crate::env::get(cx, Playing).and_then(|p| p.target) {
            Some(b) => at.left(px(b.x - 4.0)).top(px(b.y - 4.0)),
            None => at.left(px(0.0)).top(px(0.0)),
        }));
    let caption = div()
        .pointer_events_none()
        .px_3()
        .py_2()
        .rounded_md()
        .text_sm()
        .bg(colors.foreground)
        .text_color(colors.background)
        .max_w(px(CAPTION_W))
        .style_with(move |cx, s| if crate::env::get(cx, Playing).is_some_and(|p| p.target.is_some()) { s.opacity(1.0) } else { s.opacity(0.0) })
        // Inside the window: from the target's right edge where it would
        // run off on the right, above it where it would below.
        .place(At::overlay_with(|cx, at| match crate::env::get(cx, Playing).and_then(|p| p.target) {
            Some(b) => {
                let _ = crate::rx::env::track(cx, crate::rx::env::Env::Window);
                let window = crate::graph::window_size();
                let at = if b.x + CAPTION_W > window.x - 8.0 { at.right(px((window.x - b.x - b.width).max(8.0))) } else { at.left(px(b.x)) };
                if b.y + b.height + 10.0 + CAPTION_H > window.y { at.bottom(px(window.y - b.y + 10.0)) } else { at.top(px(b.y + b.height + 10.0)) }
            }
            None => at.left(px(0.0)).top(px(0.0)),
        }))
        .child(text(|cx| match crate::env::get(cx, Playing) {
            Some(p) if p.at < p.steps.len() => Text::data(alloc::format!("{}. {}", p.at + 1, p.steps[p.at].0)),
            _ => Text::default(),
        }));
    portal(div().pointer_events_none().child(ring).child(caption))
}
