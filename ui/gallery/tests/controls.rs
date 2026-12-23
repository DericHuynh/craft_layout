//! Every control of every story, in the story as it opens and in every
//! state one turn from there in which it is offered:
//!
//! - turning it changes something: what the stage or an overlay shows or
//!   says to assistive technology, at once or, for an option that shows
//!   only in use, once the component is used (`differ_in_use`). A control
//!   that does nothing on a sample is not offered there
//!   (`ArgControl::when`), and turned before the sample is chosen it
//!   changes nothing there;
//! - the code follows it: what changes the component changes its code;
//! - every call in the code exists: a method of the type it is called on,
//!   taking as many arguments, by ui/API_INVENTORY.md and the sources; and
//!   what it declares stands where a declaration can.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use craft_ui::a11y::{A11yNode, Role, audit};
use craft_ui::prelude::{Harness, Key, Modifiers, Target};
use craft_ui::script::Script;
use craft_ui_gallery::Story;
use craft_ui_gallery::testing::{C, s, story_page};

/// Controls that this test cannot see at work, and why.
const UNSEEN: &[(Story, &str, &str)] = &[
    (Story::Shortcuts, "Mac keys", "for the whole thread, so for both of the pages compared; tests/cases/actions.rs has it"),
    (Story::ContextMenu, "Mac keys", "as for Shortcuts; tests/cases/overlays.rs has it"),
];

fn unseen(story: Story, arg: &str) -> bool { UNSEEN.iter().any(|(s, a, _)| *s == story && *a == arg) }

/// Switches after which the others have nothing to act on, of every story
/// or of one: at once, or after the first press.
const SPENT: &[(Option<Story>, &str)] = &[(None, "disabled"), (Some(Story::Button), "loading"), (Some(Story::Button), "disable once pressed")];

/// Controls that change the stage and leave the code as it is, and why.
const QUIET: &[(Story, &str, &str)] = &[
    (Story::Shortcuts, "Mac keys", "the platform the page is on, which no component sets"),
    (Story::ContextMenu, "Mac keys", "the platform the page is on, which no component sets"),
    (Story::Markdown, "Markdown", "the text shown, which the code names `source`"),
    (Story::DiffView, "Change", "the texts compared, which the code names `before` and `after`"),
];

/// One way to turn one control: a switch, an option of a choice, a slider
/// or a field.
#[derive(Clone, Debug, PartialEq)]
struct Turn { arg: String, kind: Kind, option: String }

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind { Switch, Option, Slider, Field }

impl core::fmt::Display for Turn {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.arg)?;
        if self.option.is_empty() { Ok(()) } else { write!(f, " {:?}", self.option) }
    }
}

/// A story's page, and the nodes under its stage: the panel and the tests.
struct Page { h: Harness, below: HashSet<u64> }

fn above<'n>(n: &'n A11yNode, nodes: &'n [A11yNode]) -> impl Iterator<Item = &'n A11yNode> {
    core::iter::successors(Some(n), move |n| n.parent.and_then(|p| nodes.iter().find(|m| m.id == p)))
}

/// The controls' own part of the panel.
fn arguments(nodes: &[A11yNode]) -> Option<u64> { nodes.iter().find(|n| n.key().as_deref() == Some("Ids::ControlsTab")).and_then(|n| n.controls) }

fn center(n: &A11yNode) -> (f32, f32) { (n.bounds.x + n.bounds.width / 2.0, n.bounds.y + n.bounds.height / 2.0) }

impl Page {
    /// `story` alone with `state` made, the focus in the panel.
    fn new(story: Story, state: Option<&Turn>) -> Page {
        let mut page = Page::made(story, state);
        page.free();
        page.rest();
        page
    }

    /// `story` alone, with `turn` made.
    fn made(story: Story, turn: Option<&Turn>) -> Page {
        let mut page = Page { h: Harness::rx(1280.0, 2600.0, story_page(story)), below: HashSet::new() };
        page.h.advance(400.0);
        let top = page.h.bounds("#Ids::Panel").y;
        page.below = page.h.accessibility().iter().filter(|n| n.bounds.y >= top).map(|n| n.id).collect();
        if let Some(turn) = turn { page.turn(turn); }
        page
    }

    /// Closes what covers the page, by its own ways.
    fn free(&mut self) {
        self.h.click("#Ids::CodeTab");
        for i in 0.. {
            if self.h.try_text("#Ids::CodeBlock").is_some() { break }
            self.h.press(Key::Escape);
            self.h.advance(700.0);
            let targets = self.targets();
            if i > 0 && let Some(&(_, at)) = targets.iter().rev().nth((i - 1) % targets.len().max(1)) { self.h.click(at); self.h.advance(700.0); }
            self.h.click("#Ids::CodeTab");
            assert!(i < 20, "the panel is reached");
        }
    }

    fn rest(&mut self) { self.h.click("#Ids::ControlsTab"); self.h.advance(400.0); }

    /// The controls offered now, each way each can be turned, and whether
    /// it is turned so already.
    fn turns(&self) -> Vec<(Turn, bool, A11yNode)> {
        let nodes = self.h.accessibility();
        let panel = arguments(&nodes);
        let mut arg = "";
        nodes.iter().filter(|n| above(n, &nodes).any(|n| Some(n.id) == panel)).filter_map(|n| {
            // A row's name is before its control.
            if n.role == Role::Text && n.parent == panel { arg = &n.name; }
            let kind = match n.role {
                Role::Switch => Kind::Switch,
                Role::Tab => Kind::Option,
                Role::Slider => Kind::Slider,
                Role::TextInput => Kind::Field,
                _ => return None,
            };
            let option = if kind == Kind::Option { n.name.clone() } else { String::new() };
            Some((Turn { arg: arg.into(), kind, option }, n.selected == Some(true), n.clone()))
        }).collect()
    }

    fn turn(&mut self, turn: &Turn) {
        let turns = self.turns();
        let (_, _, n) = turns.iter().find(|(t, ..)| t == turn).unwrap_or_else(|| panic!("{turn} is offered"));
        self.h.click(center(n));
        match turn.kind {
            // Off the end it may stand on already.
            Kind::Slider => { self.h.press(if n.value.is_some_and(|[now, _, max]| now == max) { Key::Home } else { Key::End }); }
            Kind::Field => { self.h.press(Key::End); self.h.type_text("Zq"); }
            _ => {}
        }
        self.h.advance(400.0);
    }

    /// What the stage holds, and what is over the page.
    fn shown(&self) -> Vec<A11yNode> {
        let nodes = self.h.accessibility();
        let panel = arguments(&nodes);
        nodes.iter().filter(|n| !self.below.contains(&n.id) && !above(n, &nodes).any(|n| Some(n.id) == panel)).cloned().collect()
    }

    /// What is shown and said outside the panel.
    fn look(&self) -> String {
        let mut out = format!("{:?}", self.h.paint_of("#Ids::Stage").ops);
        let nodes = self.shown();
        let place: HashMap<u64, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        let at = |id: Option<u64>| id.and_then(|id| place.get(&id)).map(|&i| i as u64);
        for mut n in nodes {
            n.id = 0;
            for of in [&mut n.parent, &mut n.active_descendant, &mut n.controls, &mut n.labelled_by, &mut n.also_labelled_by, &mut n.described_by, &mut n.also_described_by, &mut n.details] { *of = at(*of); }
            let said = format!("{n:?}");
            // Not which element it is: it can be another that is the same.
            let (before, element) = said.split_once("element: El {").unwrap_or((&said, "}"));
            let _ = write!(out, "\n{before}{}", element.split_once('}').map_or("", |(_, rest)| rest));
        }
        // What an overlay's controls look like: the stage's paint is without.
        let nodes = self.h.accessibility();
        for n in nodes.iter().filter(|n| n.focusable && !n.name.is_empty() && above(n, &nodes).any(|n| matches!(n.role, Role::Dialog | Role::AlertDialog | Role::Menu))) {
            let _ = write!(out, "\n{:?}", self.h.paint_of(Target::Named(&n.name)).ops);
        }
        for said in self.h.announced() { let _ = write!(out, "\nsaid {said}"); }
        out
    }

    fn code(&mut self) -> String {
        self.free();
        let code = self.h.text("#Ids::CodeBlock");
        self.rest();
        code
    }

    /// What can be used outside the panel, but for the stage's own width.
    fn targets(&self) -> Vec<(u64, (f32, f32))> {
        let width = self.h.bounds("#Ids::Width");
        let nodes = self.shown();
        nodes.iter().filter(|n| (audit::tab_stop(n) || matches!(n.role, Role::Option | Role::MenuItem | Role::TreeItem | Role::Row | Role::Cell | Role::Tab | Role::Radio | Role::Button))
                && n.bounds.width > 0.0 && !(n.role == Role::Tab && width.contains(center(n).0, center(n).1)))
            .map(|n| (n.id, center(n))).collect()
    }
}

/// Whether a use of the component comes out differently on two pages which
/// look the same: hovers, clicks, keys and drags of every kind, on each
/// thing on the stage and in what it opens. After how many steps, if so and
/// within `most`.
fn differ_in_use(p: &mut Page, q: &mut Page, most: usize) -> Option<usize> {
    type Step<'s> = &'s dyn Fn(&mut Harness);
    fn differ(p: &mut Page, q: &mut Page, step: Step<'_>) -> bool {
        step(&mut p.h);
        step(&mut q.h);
        p.look() != q.look()
    }
    let mut steps = 0;
    macro_rules! step { (|$h:ident| $do:expr) => { steps += 1; if steps > most { return None } if differ(p, q, &|$h| { $do; }) { return Some(steps) } } }
    step!(|h| h.advance(3000.0));
    let shift = Modifiers { shift: true, ..Default::default() };
    let command = Modifiers { control: true, ..Default::default() };
    // The last first: what submits, or opens a list or a calendar, with
    // nothing filled in yet.
    let targets = p.targets();
    if let Some(&(_, last)) = targets.last() {
        step!(|h| { h.click(last); h.advance(700.0) });
        for j in 0..2 {
            let over: Vec<_> = p.targets().into_iter().filter(|(id, _)| !targets.iter().any(|(t, _)| t == id)).collect();
            if let Some(&(_, inner)) = over.get(over.len() / 2 + j) { step!(|h| { h.click(inner); h.advance(700.0) }); }
        }
        step!(|h| { h.press(Key::Escape); h.advance(700.0) });
    }
    for i in 0..p.targets().len().min(24) {
        let targets = p.targets();
        let Some(&(_, at)) = targets.get(i) else { break };
        // Now: what opens can hide it from assistive technology.
        let text: Vec<_> = p.shown().iter().filter(|n| n.role == Role::Text && n.bounds.width > 0.0).map(center).collect();
        let over = |p: &Page| p.targets().into_iter().filter(|(id, _)| !targets.iter().any(|(t, _)| t == id)).map(|(_, at)| at).collect::<Vec<_>>();
        step!(|h| { h.hover(at); h.advance(1200.0) });
        step!(|h| { h.hover((2.0, 2.0)); h.advance(100.0) });
        step!(|h| { h.pointer_down(at); h.advance(16.0) });
        step!(|h| { h.pointer_up(at); h.advance(700.0) });
        for key in [Key::Up, Key::Down, Key::Down, Key::Down, Key::Right, Key::Left, Key::Up, Key::End, Key::Down, Key::Home, Key::Right, Key::Left, Key::Up, Key::PageDown, Key::Char('a'), Key::Backspace, Key::Space, Key::Enter, Key::Down, Key::Enter, Key::Delete, Key::Escape] {
            step!(|h| { h.press(key); h.advance(120.0) });
        }
        step!(|h| { h.click(at); h.advance(700.0) });
        for key in [Key::Char('a'), Key::Char('s'), Key::Down, Key::End] { step!(|h| { h.press_with(key, command); h.advance(120.0) }); }
        for input in ["key-repeat:ctrl-s", "key-composing:ctrl-s", "copy", "paste:Zq", "cut"] {
            steps += 1;
            if steps > most { return None }
            // What it copies is in the failed check's words.
            let copied = |p: &mut Page| p.h.play(&Script::new("", vec![s(input, "").check(C::clipboard(Some("nothing")))]));
            if copied(p) != copied(q) || p.look() != q.look() { return Some(steps) }
        }
        step!(|h| { h.press(Key::Escape); h.advance(700.0) });
        for typed in ["1234567", "Zq"] {
            step!(|h| { h.click(at); h.advance(700.0) });
            step!(|h| { h.press_with(Key::Char('a'), command); h.type_text(typed); h.advance(700.0) });
            for key in [Key::Enter, Key::Tab] { step!(|h| { h.press(key); h.advance(700.0) }); }
        }
        step!(|h| { h.click(at); h.press(Key::Escape); h.advance(700.0) });
        for key in [Key::Down, Key::Right, Key::Tab] { step!(|h| { h.press_with(key, shift); h.advance(120.0) }); }
        // Off it and on again, held.
        step!(|h| { h.pointer_down(at); h.pointer_move((at.0, at.1 + 60.0), true); h.advance(120.0) });
        step!(|h| { h.pointer_move(at, true); h.pointer_up(at); h.advance(700.0) });
        // What it opens, thing by thing.
        for j in 0..6 {
            if over(p).is_empty() { step!(|h| { h.click(at); h.advance(700.0) }); }
            let Some(&inner) = over(p).get(j) else { break };
            step!(|h| { h.hover(inner); h.advance(700.0) });
            step!(|h| { h.click(inner); h.advance(700.0) });
            step!(|h| { h.press(Key::Escape); h.advance(700.0) });
            if over(p).is_empty() { step!(|h| { h.click(at); h.advance(700.0) }); }
            step!(|h| { h.press(Key::Tab); h.advance(120.0) });
        }
        // The corners, the other controls and some of the text.
        let beside = [(2.0, 2.0), (1278.0, 2598.0)].into_iter().chain(targets.iter().map(|(_, at)| *at).filter(|to| *to != at).take(8))
            .chain(text.iter().copied().step_by(text.len() / 6 + 1));
        for corner in beside {
            if over(p).is_empty() { step!(|h| { h.click(at); h.advance(700.0) }); }
            step!(|h| { h.pointer_down(corner); h.advance(16.0) });
            step!(|h| { h.pointer_up(corner); h.advance(700.0) });
        }
        step!(|h| { h.press(Key::Escape); h.advance(700.0) });
        step!(|h| { h.click_with(at, command); h.advance(700.0) });
        step!(|h| { h.press(Key::Escape); h.advance(700.0) });
        step!(|h| { h.right_click(at); h.advance(700.0) });
        step!(|h| { h.press(Key::Escape); h.advance(700.0) });
        // A long press, let go of beside it.
        step!(|h| { h.pointer_down(at); h.advance(1200.0) });
        step!(|h| { h.pointer_move((at.0, at.1 + 60.0), true); h.advance(120.0) });
        step!(|h| { h.pointer_up((at.0, at.1 + 60.0)); h.advance(2000.0) });
        if let Some(&(_, to)) = targets.get(i + 1) {
            step!(|h| { h.drag(at, to); h.advance(2000.0) });
        }
        step!(|h| { h.scroll(at, 60.0); h.advance(700.0) });
        step!(|h| { h.press(Key::Escape); h.advance(700.0) });
    }
    for _ in 0..8 { step!(|h| { h.press(Key::Tab); h.advance(120.0) }); }
    None
}

/// Whether `turn`, made in `state`, comes out once the component is used.
/// `back` undoes it: a page with it made and undone must not come out so
/// too, or it is not the turn that shows.
fn shows_in_use(story: Story, state: Option<&Turn>, turn: &Turn, back: Option<&Turn>) -> bool {
    let page = |turns: &[&Turn]| {
        let mut page = Page::new(story, state);
        for turn in turns { page.turn(turn); }
        page.rest();
        page.h.advance(400.0 * (2 - turns.len()) as f64);
        page
    };
    if let Some(steps) = differ_in_use(&mut page(&[]), &mut page(&[turn]), usize::MAX) {
        let undone = back.and_then(|back| differ_in_use(&mut page(&[]), &mut page(&[turn, back]), steps));
        if undone.is_none() { return true }
    }
    // Made first, for a state that covers the panel.
    let Some(state) = state else { return false };
    let mut without = Page::made(story, None);
    if !without.turns().iter().any(|(t, ..)| t == turn) { return false }
    let mut with = Page::made(story, Some(turn));
    if !with.turns().iter().any(|(t, ..)| t == state) { return false }
    without.h.advance(400.0);
    for page in [&mut without, &mut with] {
        page.turn(state);
        page.h.click((2.0, 2.0));
        page.h.advance(700.0);
    }
    without.look() != with.look() || differ_in_use(&mut without, &mut with, usize::MAX).is_some()
}

/// The controls that `state` takes away and that still show in it once
/// turned: made before `state`, they must leave it as it is alone.
fn traces(story: Story, state: &Turn) -> Vec<String> {
    let alone = Page::new(story, None).turns();
    let mut page = Page::new(story, Some(state));
    let offered = page.turns();
    page.h.advance(400.0);
    let shown = |page: &Page| page.look().lines().filter(|l| !l.starts_with("said ")).collect::<Vec<_>>().join("\n");
    let look = shown(&page);
    page.h.advance(400.0);
    // One that moves is nowhere the same twice.
    if shown(&page) != look { return Vec::new() }
    alone.iter().filter(|(t, on, _)| !(t.kind == Kind::Option && *on) && !offered.iter().any(|(o, ..)| o.arg == t.arg)).filter_map(|(turn, ..)| {
        let mut page = Page::new(story, Some(turn));
        // It takes the state away.
        if !page.turns().iter().any(|(t, ..)| t == state) { return None }
        page.turn(state);
        page.free();
        page.rest();
        // As old as the other: a page of rows takes its time.
        page.h.advance(400.0);
        (shown(&page) != look).then(|| turn.to_string())
    }).collect()
}

/// What was found of one story.
#[derive(Default)]
struct Found {
    /// Controls that change nothing, not even in use.
    inert: BTreeSet<String>,
    /// Controls that change a sample they are not offered on.
    traces: BTreeSet<String>,
    /// Turns that change the component and not its code.
    quiet: BTreeSet<String>,
    /// Every code shown, and a state that shows it.
    codes: BTreeMap<String, String>,
}

fn check(story: Story) -> Found {
    let mut found = Found::default();
    let mut states: Vec<Option<Turn>> = vec![None];
    let mut at = 0;
    while let Some(state) = states.get(at).cloned() {
        at += 1;
        let state = state.as_ref();
        let place = |turn: &dyn core::fmt::Display| match state { Some(state) => format!("{story:?}, {state}: {turn}"), None => format!("{story:?}: {turn}") };
        if let Some(state) = state { found.traces.extend(traces(story, state).iter().map(|turn| place(turn))); }
        let mut page = Page::new(story, state);
        let code = page.code();
        found.codes.entry(code.clone()).or_insert_with(|| place(&"as it is"));
        let look = page.look();
        page.h.advance(400.0);
        // One that moves is compared with a page as old.
        let moves = page.look() != look;
        let offered = page.turns();
        let mut args: Vec<&str> = offered.iter().map(|(t, ..)| &*t.arg).collect();
        args.dedup();
        for arg in args.into_iter().filter(|arg| state.is_none_or(|s| s.arg != *arg)) {
            let turns = || offered.iter().filter(|(t, ..)| t.arg == arg);
            let back = |turn: &'_ Turn| match turn.kind {
                Kind::Switch => Some(turn.clone()),
                Kind::Option => turns().find(|(_, already, _)| *already).map(|(t, ..)| t.clone()),
                _ => None,
            };
            let (mut seen, mut says) = (false, false);
            let mut quiet = Vec::new();
            for (turn, _, _) in turns().filter(|(t, already, _)| t.kind != Kind::Option || !already) {
                let mut beside = moves.then(|| { let mut p = Page::new(story, state); p.h.advance(400.0); p.look() });
                if moves { page = Page::new(story, state); }
                page.turn(turn);
                let before = beside.take().unwrap_or_else(|| look.clone());
                let now = page.look();
                let changed = now != before;
                seen |= changed;
                let after = page.code();
                if after != code { says = true } else if changed { quiet.push(place(turn)) }
                found.codes.entry(after).or_insert_with(|| place(turn));
                // A sample of its own: the other controls, there too.
                if state.is_none() && (!SPENT.iter().any(|(s, a)| s.is_none_or(|s| s == story) && *a == arg) && !unseen(story, arg) && matches!(turn.kind, Kind::Switch | Kind::Option) || page.turns().iter().map(|(t, ..)| &t.arg).ne(offered.iter().map(|(t, ..)| &t.arg))) {
                    states.push(Some(turn.clone()));
                }
                if !moves && let Some(back) = back(turn) && page.turns().iter().any(|(t, ..)| *t == back) {
                    page.turn(&back);
                    page.rest();
                }
                if !moves && (page.look() != look || page.turns().iter().map(|(t, on, _)| (t, *on)).ne(offered.iter().map(|(t, on, _)| (t, *on)))) {
                    page = Page::new(story, state);
                }
            }
            if !says { quiet.push(place(&arg)); }
            if !QUIET.iter().any(|(s, a, _)| *s == story && a == &arg) { found.quiet.extend(quiet); }
            if !seen && !unseen(story, arg) {
                if !turns().filter(|(t, already, _)| t.kind != Kind::Option || !already).any(|(turn, ..)| shows_in_use(story, state, turn, back(turn).as_ref())) {
                    found.inert.insert(place(&arg));
                }
            }
        }
    }
    found
}

/// Every story, checked once for all the tests.
fn found() -> &'static Vec<(Story, Found)> {
    static FOUND: OnceLock<Vec<(Story, Found)>> = OnceLock::new();
    FOUND.get_or_init(|| {
        let (next, all) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
        std::thread::scope(|scope| for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(|| while let Some(&story) = Story::ALL.get(next.fetch_add(1, Ordering::Relaxed)) {
                let one = check(story);
                all.lock().unwrap().push((story, one));
            });
        });
        all.into_inner().unwrap()
    })
}

fn lines(of: impl Fn(&Found) -> &BTreeSet<String>) -> (usize, String) {
    let all: Vec<&str> = found().iter().flat_map(|(_, f)| of(f)).map(String::as_str).collect();
    (all.len(), all.join("\n"))
}

#[test]
fn every_control_does_something_where_it_is_offered() {
    let (count, inert) = lines(|f| &f.inert);
    assert!(count == 0, "{count} controls do nothing where they are offered:\n{inert}");
}

#[test]
fn a_control_not_offered_changes_nothing() {
    let (count, traces) = lines(|f| &f.traces);
    assert!(count == 0, "{count} controls change a sample they are not offered on:\n{traces}");
}

#[test]
fn the_code_follows_every_control() {
    let (count, quiet) = lines(|f| &f.quiet);
    assert!(count == 0, "{count} turns leave the code as it is:\n{quiet}");
}

/// The library's names, by ui/API_INVENTORY.md, and how many arguments
/// each function of its sources takes.
#[derive(Default)]
struct Api {
    /// Each type's own functions and variants.
    types: HashMap<String, BTreeSet<String>>,
    /// Every trait's functions: the inventory lists which types have them,
    /// but not the ones that all of a kind have.
    traits: BTreeSet<String>,
    /// Every type of the sources.
    named: BTreeSet<String>,
    /// By name: the counts of arguments, for a method and for others.
    methods: HashMap<String, BTreeSet<usize>>,
    others: HashMap<String, BTreeSet<usize>>,
}

impl Api {
    fn read() -> Api {
        let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut api = Api::default();
        for line in std::fs::read_to_string(ui.join("API_INVENTORY.md")).unwrap().lines() {
            let Some((kind, rest)) = line.strip_prefix("- **").and_then(|l| l.split_once("** `")) else { continue };
            let (name, about) = rest.split_once('`').unwrap();
            let mut names = BTreeSet::new();
            for part in about.split(" *(also").next().unwrap().trim_start_matches(" — ").split(" · ") {
                let list = match part.split_once(' ') { Some(("methods" | "items", l)) => l.split_once(") ").map_or("", |(_, l)| l), Some(("variants" | "constants", l)) => l, _ => continue };
                names.extend(list.split(", ").map(String::from));
            }
            if kind == "trait" { api.traits.extend(names) } else if kind != "function" { api.types.entry(name.into()).or_default().extend(names) }
        }
        let mut folders = vec![ui.join("src"), ui.join("../reactive/planes/src")];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() { folders.push(path) } else if path.extension().is_some_and(|e| e == "rs") {
                    let source = std::fs::read_to_string(&path).unwrap();
                    api.count(&source, path.parent().is_some_and(|p| p.ends_with("style")));
                    // The inventory is of the default features only.
                    for kind in ["pub struct ", "pub enum "] {
                        api.named.extend(source.split(kind).skip(1).map(|rest| rest.chars().take_while(|c| c.is_alphanumeric()).collect::<String>()));
                    }
                }
            }
        }
        api
    }

    fn count(&mut self, source: &str, styles: bool) {
        for (at, _) in source.match_indices("fn ") {
            let rest = &source[at + 3..];
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if name.is_empty() { continue }
            let (mut depth, mut params, mut empty, mut method, mut commas, mut before, mut word) = (0, false, true, false, 0, ' ', String::new());
            for c in rest[name.len()..].chars() {
                match c {
                    '(' if depth == 0 && !params => { params = true; depth = 1; before = c; continue }
                    '(' | '[' | '{' | '<' => depth += 1,
                    '>' if before == '-' => {}
                    ')' | ']' | '}' | '>' => depth -= 1,
                    ',' if params && depth == 1 => { commas += 1; empty = true; before = c; word.clear(); continue }
                    // `fn` in a sentence, or a pointer's type.
                    _ if depth == 0 && !params => break,
                    _ => {}
                }
                if params && depth == 0 {
                    let count = commas + usize::from(!empty);
                    if method && styles { self.traits.insert(name.clone()); }
                    if method { self.methods.entry(name).or_default().insert(count - 1); } else { self.others.entry(name).or_default().insert(count); }
                    break;
                }
                if !c.is_whitespace() { empty = false; }
                if params && depth == 1 && commas == 0 {
                    if c.is_alphanumeric() || c == '_' { word.push(c) } else { word.clear() }
                    method |= word == "self";
                }
                before = c;
            }
        }
    }

    /// What is wrong with `call`, if anything.
    fn fault(&self, call: &Call) -> Option<String> {
        let Call { on, name, args, method } = call;
        let said = match (on, method) { (Some(on), _) => format!("{on}::{name}"), _ => format!(".{name}") };
        if STD.contains(&&**name) { return None }
        if let Some(on) = on {
            if STAND_INS.contains(&&**on) { return None }
            match self.types.get(on) {
                Some(own) => if !own.contains(name) && !self.traits.contains(name) { return Some(format!("{said}: {on} has none")) },
                None => if !self.named.contains(on) { return Some(format!("{said}: no type {on}")) },
            }
        } else if !self.methods.contains_key(name) && !self.traits.contains(name) { return Some(format!("{said}: nothing has it")) }
        let counts = if *method { self.methods.get(name) } else { self.others.get(name) };
        match (args, counts) {
            (Some(args), Some(counts)) if !counts.contains(args) => Some(format!("{said} takes {counts:?}, not {args}")),
            _ => None,
        }
    }
}

/// The standard library's, in the snippets.
const STD: &[&str] = &["abs", "as_str", "collect", "copied", "filter", "from", "from_iter", "into", "into_iter", "is_some", "is_some_and", "iter", "join", "map", "map_or", "or_else", "then_some", "to_lowercase", "zip"];
/// The application's own types and the standard library's, in the snippets.
const STAND_INS: &[&str] = &["Format", "Ids", "Msg", "Plan", "Run", "Sample", "Section", "String", "Trash", "Vec"];

/// A function called in a snippet, or a constant named (without `args`):
/// on the type its chain starts with, if it starts with one.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Call { on: Option<String>, name: String, args: Option<usize>, method: bool }

fn tokens(code: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() { continue }
        if c == '/' && chars.peek() == Some(&'/') { while chars.next().is_some_and(|c| c != '\n') {} continue }
        if c == '"' {
            while let Some(c) = chars.next() && c != '"' { if c == '\\' { chars.next(); } }
            out.push("\"".into());
        } else if c.is_alphanumeric() || c == '_' {
            let mut word = String::from(c);
            // A number's point, but not a range's.
            while let Some(&n) = chars.peek() && (n.is_alphanumeric() || n == '_' || n == '.' && c.is_ascii_digit() && chars.clone().nth(1).is_some_and(|d| d.is_ascii_digit())) { word.push(n); chars.next(); }
            out.push(word);
        } else if c == ':' && chars.peek() == Some(&':') { chars.next(); out.push("::".into()) }
        else { out.push(c.into()) }
    }
    out
}

fn calls(code: &str) -> Vec<Call> {
    struct Open { call: Option<Call>, commas: usize, empty: bool, bars: bool }
    let tokens = tokens(code);
    let is_name = |t: &str| t.starts_with(|c: char| c.is_alphabetic() || c == '_');
    let at = |i: usize| tokens.get(i).map_or("", String::as_str);
    // Past `::<..>`.
    let past = |mut i: usize| {
        if at(i) == "::" && at(i + 1) == "<" {
            let mut depth = 0;
            loop { i += 1; match at(i) { "<" => depth += 1, ">" => depth -= 1, "" => return i, _ => {} } if depth == 0 { return i + 1 } }
        }
        i
    };
    let (mut out, mut open, mut on, mut i) = (Vec::new(), vec![Open { call: None, commas: 0, empty: true, bars: false }], None::<String>, 0);
    while i < tokens.len() {
        let token = at(i);
        let before = if i == 0 { "" } else { at(i - 1) };
        let deep = open.len() > 1;
        let top = open.last_mut().unwrap();
        if is_name(token) {
            top.empty = false;
            let method = before == "." && at(i.wrapping_sub(2)) != ".";
            let (mut names, mut next) = (vec![token.to_string()], past(i + 1));
            while at(next) == "::" && is_name(at(next + 1)) { names.push(at(next + 1).into()); next = past(next + 2); }
            let name = names.pop().unwrap();
            let owner = if method { on.take() } else { names.pop().filter(|n| n.starts_with(char::is_uppercase)) };
            i = next;
            if at(next) == "(" && (method || owner.is_some()) {
                open.push(Open { call: Some(Call { on: owner, name, args: None, method }), commas: 0, empty: true, bars: false });
                i += 1;
            } else if let Some(owner) = owner && !method {
                out.push(Call { on: Some(owner), name, args: None, method });
                on = None;
            } else { on = None }
            continue;
        }
        match token {
            "(" | "[" | "{" => { top.empty = false; open.push(Open { call: None, commas: 0, empty: true, bars: false }); on = None }
            ")" | "]" | "}" if deep => {
                let closed = open.pop().unwrap();
                on = None;
                if let Some(mut call) = closed.call {
                    // `into` and such give another type.
                    if !matches!(&*call.name, "into" | "then" | "map" | "collect") { on = call.on.clone(); }
                    call.args = Some(closed.commas + usize::from(!closed.empty));
                    out.push(call);
                }
            }
            "|" if top.bars || matches!(before, "(" | "," | "move" | "=") => { top.empty = false; top.bars = !top.bars; on = None }
            "," if !top.bars => { top.commas += 1; top.empty = true; on = None }
            "." => {}
            _ => { top.empty = false; on = None }
        }
        i += 1;
    }
    out
}

#[test]
fn every_call_in_the_code_exists() {
    let api = Api::read();
    let mut faults = BTreeMap::<String, String>::new();
    for (code, place) in found().iter().flat_map(|(_, f)| &f.codes) {
        for call in calls(code) {
            if let Some(fault) = api.fault(&call) { faults.entry(fault).or_insert_with(|| place.clone()); }
        }
        // A closure without braces is one expression.
        if code.lines().zip(code.lines().skip(1)).any(|(line, next)| line.ends_with('|') && next.trim_start().starts_with("let ")) {
            faults.entry("a declaration where an expression goes".into()).or_insert_with(|| place.clone());
        }
    }
    let faults: Vec<String> = faults.iter().map(|(fault, place)| format!("{fault} ({place})")).collect();
    assert!(faults.is_empty(), "{} calls that do not exist:\n{}", faults.len(), faults.join("\n"));
}

#[test]
fn calls_are_read() {
    let call = |on: Option<&str>, name: &str, args, method| Call { on: on.map(String::from), name: name.into(), args, method };
    assert_eq!(calls("Table::new(rows) // .none()\n    .column(|c| c.text(\"a.b(\", |_, r| r.name), )\n    .sort::<u8>(Some((1, 2)), 0..3).into().x()"), [
        call(Some("Table"), "new", Some(1), false),
        call(None, "text", Some(2), true),
        call(Some("Table"), "column", Some(1), true),
        call(Some("Table"), "sort", Some(2), true),
        call(Some("Table"), "into", Some(0), true),
        call(None, "x", Some(0), true),
    ]);
    assert_eq!(calls("f(Size::Small, Vec::<u8>::new())"), [call(Some("Size"), "Small", None, false), call(Some("Vec"), "new", Some(0), false)]);
}
