//! Every story, checked three ways, on a phone and on a desktop:
//!
//! - **Accessibility**: craft_ui's audit (`a11y::audit::tree`) finds
//!   nothing as the story opens, nor after any of its controls changes the
//!   component (a disabled, failed or loading state included); every
//!   control on the stage is reached by Tab; every text meets WCAG AA in
//!   the light and the dark theme.
//! - **Styling**: every control in the story's panel changes what the
//!   stage paints, or, for an option that shows only once the component
//!   is used (a menu item's, an open dialog's, a toast's), a case of the
//!   story uses it and checks what it does. A control that does neither is
//!   a broken or an untested option. (`tests/controls.rs` turns them on
//!   every sample, and checks the code shown.)
//! - **Functionality**: every story has its own runnable cases and the
//!   component's unit tests (`tests/cases/`).
//!
//! The findings are also written as SARIF (`target/tmp/stories.sarif`).

use craft_ui::a11y::audit::{self, Finding, Rule};
use craft_ui::a11y::{A11yNode, Role};
use craft_ui::prelude::{Bounds, Key};
use craft_ui::web::WebApp;
use craft_ui_gallery::{Story, app as gallery};

/// The gallery and its simulated clock.
struct Page { app: WebApp, now: f64 }

impl Page {
    fn new(width: f32, dark: bool) -> Page {
        let mut app = WebApp::rx(width, 900.0, gallery);
        app.frame(0.0);
        // The gallery opens dark.
        if !dark { app.harness().click("#Ids::Theme"); }
        Page { app, now: 0.0 }
    }

    /// Lets `ms` pass, with a frame after.
    fn wait(&mut self, ms: f64) {
        self.app.harness().advance(ms);
        self.now += ms;
        self.app.frame(self.now);
    }

    fn open(&mut self, story: Story) {
        self.app.harness().click(story);
        self.wait(600.0);
    }

    /// The story opened afresh: another first, so it is built anew.
    fn fresh(&mut self, story: Story) {
        let other = if story == Story::ALL[0] { Story::ALL[1] } else { Story::ALL[0] };
        self.open(other);
        self.open(story);
    }

    fn nodes(&mut self) -> Vec<A11yNode> { self.app.harness().accessibility() }

    fn bounds(&mut self, id: &str) -> Bounds { self.app.harness().bounds(id) }

    /// The controls in the story's panel, in reading order: switches,
    /// option pills, sliders and fields (not the panel's own tabs).
    fn controls(&mut self) -> Vec<A11yNode> {
        let panel = self.bounds("#Ids::Arguments");
        self.nodes().into_iter()
            .filter(|n| inside(&n.bounds, &panel))
            .filter(|n| matches!(n.role, Role::Switch | Role::Tab | Role::Slider | Role::TextInput))
            .collect()
    }
}

fn inside(b: &Bounds, of: &Bounds) -> bool {
    b.width > 0.0 && b.x >= of.x - 0.5 && b.y >= of.y - 0.5 && b.x + b.width <= of.x + of.width + 0.5 && b.y + b.height <= of.y + of.height + 0.5
}

fn center(b: &Bounds) -> (f32, f32) { (b.x + b.width / 2.0, b.y + b.height / 2.0) }

/// Changes the control `n` the way a person would: flips a switch, picks
/// an option, moves a slider, types into a field. Whether it was a change
/// (an option already chosen is not).
fn change(page: &mut Page, n: &A11yNode) -> bool {
    let h = page.app.harness();
    match n.role {
        Role::Switch => { h.click(center(&n.bounds)); }
        Role::Tab if n.selected == Some(true) => return false,
        Role::Tab => { h.click(center(&n.bounds)); }
        Role::Slider => { h.click(center(&n.bounds)); h.press(Key::End); }
        Role::TextInput => { h.click(center(&n.bounds)); h.press(Key::End); h.type_text("Zq"); }
        _ => return false,
    }
    page.wait(400.0);
    true
}

/// The audit of what is shown now, each finding placed at `at`.
fn audited(page: &mut Page, at: &str, out: &mut Vec<Finding>) {
    for f in audit::tree(&page.nodes()) {
        let f = f.at(at.to_string());
        if !out.iter().any(|o| o.message == f.message) { out.push(f); }
    }
}

/// Tab from the page's top reaches every control on the stage.
fn tab_reaches_the_stage(page: &mut Page, at: &str, out: &mut Vec<Finding>) {
    let nodes = page.nodes();
    // In the stage's subtree (not only over it: a bar above can overlap it).
    let in_stage = |n: &A11yNode| {
        let mut at = Some(n);
        while let Some(node) = at {
            if node.key().as_deref() == Some("Ids::Stage") { return true }
            at = node.parent.and_then(|p| nodes.iter().find(|m| m.id == p));
        }
        false
    };
    let stops: Vec<u64> = nodes.iter().filter(|n| audit::tab_stop(n) && in_stage(n)).map(|n| n.id).collect();
    if stops.is_empty() { return }
    let all = page.nodes().iter().filter(|n| audit::tab_stop(n)).count();
    let mut seen = Vec::new();
    for _ in 0..all + 2 {
        page.app.harness().press(Key::Tab);
        if let Some(n) = page.nodes().into_iter().find(|n| n.focused) { seen.push(n.id) }
    }
    for id in stops.iter().filter(|id| !seen.contains(id)) {
        let name = page.nodes().into_iter().find(|n| n.id == *id).map(|n| format!("{:?} {:?}", n.role, n.name)).unwrap_or_default();
        out.push(Finding::new(Rule::FocusOrder, format!("Tab never reaches {name}")).at(at.to_string()));
    }
}

/// Every story's accessibility, as it opens and after each control
/// changes it, on a phone and a desktop.
fn accessibility() -> Vec<Finding> {
    let mut out = Vec::new();
    for width in [390.0, 1280.0] {
        let mut page = Page::new(width, true);
        for &story in Story::ALL {
            page.open(story);
            let at = format!("{width} px, {story:?}");
            audited(&mut page, &at, &mut out);
            tab_reaches_the_stage(&mut page, &at, &mut out);
            if width < 700.0 { continue }
            let mut i = 0;
            loop {
                let controls = page.controls();
                let Some(n) = controls.get(i).cloned() else { break };
                i += 1;
                if change(&mut page, &n) {
                    audited(&mut page, &format!("{at}, after {:?} {:?}", n.role, n.name), &mut out);
                }
            }
        }
    }
    out
}

/// The argument a control in the panel sets (`Arg::Size`): its own id's,
/// or, for an option pill, its bar's.
fn arg_of(n: &A11yNode, nodes: &[A11yNode]) -> Option<String> {
    let mut at = Some(n);
    while let Some(node) = at {
        if let Some(key) = node.key().filter(|k| k.starts_with("Arg::")) { return Some(key) }
        at = node.parent.and_then(|p| nodes.iter().find(|m| m.id == p));
    }
    None
}

/// Whether a case of `story` uses the control: names its argument's id,
/// or, for an option pill, clicks its words.
fn exercised(story: Story, n: &A11yNode, nodes: &[A11yNode]) -> bool {
    let arg = arg_of(n, nodes).map(|a| format!("#{a}"));
    let linked = craft_ui_gallery::explorer::of(story);
    let cases = linked.iter().copied().filter(|t| t.is_case());
    if n.role != Role::Tab {
        return arg.is_some_and(|arg| cases.clone().any(|t| names(t.source, &arg)));
    }
    if n.name.is_empty() { return false; }
    let clicks = [format!("click:{}", n.name), format!("click:@{}", n.name)];
    let literals = clicks.each_ref().map(|click| format!("{click:?}"));
    let mentions = |t: &craft_ui_gallery::tests::Test| literals.iter().any(|target| t.source.contains(target));
    if cases.clone().any(mentions) { return true; }

    // A supplementary module can open this story explicitly. A shared
    // helper can also supply a step missing from the test function's
    // source. In either case require a successful replay and an actual
    // click on the exact target. A check or a comment cannot satisfy it.
    let play = format!("play(Story::{story:?},");
    let supplementary = craft_ui_gallery::tests::all().iter().filter(|t| {
        t.is_case() && t.source.contains(&play) && mentions(t)
    });
    supplementary.chain(cases).any(|case| {
        let replay = case.run();
        replay.passed() && replay.actions().any(|(step, _)| clicks.contains(&step.name))
    })
}

/// Whether `input` names the id `a` (and not one that starts with it).
fn names(input: &str, a: &str) -> bool {
    input.match_indices(a).any(|(i, _)| !input[i + a.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '('))
}

/// Controls that change nothing on the stage and that no case uses.
fn inert_controls() -> Vec<String> {
    let mut out = Vec::new();
    let mut page = Page::new(1280.0, true);
    for &story in Story::ALL {
        page.open(story);
        let mut i = 0;
        loop {
            // Each control from the story as it opens, not after the others.
            page.fresh(story);
            let controls = page.controls();
            let Some(n) = controls.get(i).cloned() else { break };
            i += 1;
            let before = page.app.harness().paint_of("#Ids::Stage");
            let nodes = page.nodes();
            if change(&mut page, &n) && page.app.harness().paint_of("#Ids::Stage") == before && !exercised(story, &n, &nodes) {
                out.push(format!("{story:?}: {:?} {:?} ({}) changes nothing on the stage, and no case uses it", n.role, n.name, arg_of(&n, &nodes).unwrap_or_default()));
            }
        }
    }
    out
}

fn contrast(dark: bool) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    let mut page = Page::new(1280.0, dark);
    for &story in Story::ALL {
        page.open(story);
        let at = format!("{}/{story:?}", if dark { "dark" } else { "light" });
        for f in audit::contrast(&page.app.harness().text_contrasts()) {
            if !out.iter().any(|o| o.message == f.message) { out.push(f.at(at.clone())); }
        }
    }
    out
}

fn sarif(name: &str, findings: &[Finding]) {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, audit::to_sarif(findings, "ui/gallery/src/stories/mod.rs")).expect("write SARIF");
}

#[test]
fn every_story_is_accessible_in_every_state() {
    let found = accessibility();
    sarif("stories.sarif", &found);
    let lines: Vec<String> = found.iter().map(ToString::to_string).collect();
    assert!(found.is_empty(), "{} accessibility findings:\n{}", found.len(), lines.join("\n"));
}

#[test]
fn every_story_text_meets_wcag_aa_in_both_themes() {
    let mut found = contrast(false);
    found.extend(contrast(true));
    sarif("stories-contrast.sarif", &found);
    let lines: Vec<String> = found.iter().map(ToString::to_string).collect();
    assert!(found.is_empty(), "{} texts below WCAG AA:\n{}", found.len(), lines.join("\n"));
}

#[test]
fn every_story_control_changes_the_stage() {
    let inert = inert_controls();
    assert!(inert.is_empty(), "{} controls change nothing:\n{}", inert.len(), inert.join("\n"));
}

#[test]
fn every_story_has_cases_and_unit_tests() {
    let missing: Vec<String> = Story::ALL.iter()
        .map(|&s| { let all = craft_ui_gallery::explorer::of(s); let cases = all.iter().filter(|t| t.is_case()).count(); (s, cases, all.len() - cases) })
        .filter(|&(_, cases, unit)| cases == 0 || unit == 0)
        .map(|(s, cases, unit)| format!("{s:?}: {cases} cases, {unit} unit tests"))
        .collect();
    assert!(missing.is_empty(), "{} stories without both:\n{}", missing.len(), missing.join("\n"));
}
