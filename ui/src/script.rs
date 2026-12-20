//! Test scripts: a test as steps, each an input in its text form
//! ([`Input`](crate::input::Input)'s, `click:#Id`, `key:Down`,
//! `type:hello`) with what it does in words and what must hold after it.
//! [`Harness::play`](crate::app::Harness::play) does each step and checks
//! it at once, failing with the step that went wrong. While a trace is
//! recorded ([`trace`](crate::trace)), each step is a section named by its
//! words, with its action and its checks under it: what a test viewer
//! shows a step at a time.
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
use alloc::string::String;
use alloc::vec::Vec;

/// How long a step's input has to take effect before its check (an
/// animation, a menu opening).
pub const SETTLE_MS: f64 = 400.0;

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
    /// The target does not have keyboard focus.
    Unfocused(&'static str),
    /// No element in the window has focus.
    NoFocus,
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
    /// The window's ARIA snapshot (Playwright's form) has a line with this
    /// in it: `option "Two" [selected]`, `button "Bold" [pressed]`.
    Aria(&'static str),
    /// A Playwright-style accessibility snapshot template matches the window's tree.
    AriaTree(&'static str),
    /// No line of the ARIA snapshot has this in it.
    NoAria(&'static str),
    /// Whether the target is drawn bigger than a pixel (`false`: visually
    /// hidden, though still in the accessibility tree).
    Drawn(&'static str, bool),
    /// The target's bounds intersect the named viewport.
    VisibleIn(&'static str, &'static str),
    /// The target's entire bounds are inside the named viewport.
    EntirelyVisibleIn(&'static str, &'static str),
    /// Two targets start at the same top-left point within one logical pixel.
    SameOrigin(&'static str, &'static str),
    /// The control named this is this place of this many in its set
    /// ("2 of 3"), as assistive technology reads it.
    Position(&'static str, usize, usize),
    /// The item named this is the active one: it has focus, or the focused
    /// composite points at it as its active descendant.
    Active(&'static str),
    /// The named composite points to an active descendant of this name.
    ActiveDescendant(&'static str, &'static str),
    /// A live region has announced this (since the test began).
    Announced(&'static str),
    /// The control named the first opens a popup of the second kind
    /// (`aria-haspopup`: `menu`, `listbox`, `dialog`).
    Popup(&'static str, &'static str),
    /// A control points at the exposed target of the given role and name.
    Controls(&'static str, &'static str, &'static str),
    /// A node has an accessible naming relationship to the given node.
    LabelledBy(&'static str, &'static str, &'static str),
    /// A node's accessible description comes from the given node.
    DescribedBy(&'static str, &'static str, &'static str),
    /// The first element exposes a structured details relation to the named target.
    Details(&'static str, &'static str, &'static str),
    /// A node exposes this link destination.
    Href(&'static str, &'static str),
    /// Where the control named the first stands in a tree or a grid says
    /// the second: `row 2 of 5`, `column 3`, `sorted ascending`, `level 2`
    /// (as [`Structure`](crate::a11y::Structure) writes it).
    Structure(&'static str, &'static str),
    /// The target is in the state, or not, as its styles see it
    /// ([`Harness::in_state`]): hovered, pressed, showing a focus ring.
    State(&'static str, crate::a11y::State, bool),
    /// The rendered style of the target draws an outline, or does not.
    Outline(&'static str, bool),
    /// What assistive technology is told of the control named the first
    /// has a fact starting with the second, or not: `described "…"`,
    /// `read only`, `required`, `invalid`, `disabled`, `pressed`, `current`,
    /// `busy`, `vertical`, `tab stop` ([`facts`]).
    Says(&'static str, &'static str, bool),
    /// The accessibility audit (`Harness::audit`) finds a breach of the
    /// rule with this id (`landmark-unique`), or does not.
    Flagged(&'static str, bool),
    /// The control named the first has a description (`aria-describedby`)
    /// with the second in it.
    Described(&'static str, &'static str),
    /// The focused text field's text with its selection marked: `|` where
    /// the caret is when nothing is selected, `[` and `]` around what is
    /// (`Ask |@ada`, `A[sk @a]da`).
    Caret(&'static str),
    /// The focused search field requests a Go key and turns off spelling
    /// and autocorrection for its search terms.
    SearchKeyboard,
    /// The addresses last opened, joined by spaces.
    Opened(&'static str),
    /// The complete list of addresses opened by the harness's script steps.
    OpenedExactly(&'static str),
    /// The text returned by the last host copy or cut operation.
    Clipboard(Option<&'static str>),
    /// The control named the first is marked as the second says:
    /// `readonly`, `invalid` or `required` (`!invalid`: not marked).
    Marked(&'static str, &'static str),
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
    /// The target does not have keyboard focus.
    pub const fn unfocused(target: &'static str) -> Check { Check::Unfocused(target) }
    /// Checks that the window has no focused element.
    pub const fn no_focus() -> Check { Check::NoFocus }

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
    /// The ARIA snapshot has a line with `line` in it.
    pub const fn aria(line: &'static str) -> Check { Check::Aria(line) }
    /// The window's accessibility tree matches this snapshot template.
    pub const fn aria_tree(template: &'static str) -> Check { Check::AriaTree(template) }
    /// No line of the ARIA snapshot has `line` in it.
    pub const fn no_aria(line: &'static str) -> Check { Check::NoAria(line) }
    /// The target is drawn (`true`), or is visually hidden: there, but no
    /// bigger than a pixel.
    pub const fn drawn(target: &'static str, on: bool) -> Check { Check::Drawn(target, on) }
    /// Some of the target is within the named viewport's bounds.
    pub const fn visible_in(target: &'static str, viewport: &'static str) -> Check { Check::VisibleIn(target, viewport) }
    /// The target fits within the viewport to the nearest logical pixel.
    pub const fn entirely_visible_in(target: &'static str, viewport: &'static str) -> Check { Check::EntirelyVisibleIn(target, viewport) }
    /// The target and reference share their top-left point.
    pub const fn same_origin(target: &'static str, reference: &'static str) -> Check { Check::SameOrigin(target, reference) }
    /// The control named `name` is `place` of `of` in its set.
    pub const fn position(name: &'static str, place: usize, of: usize) -> Check { Check::Position(name, place, of) }
    /// The item named `name` is the active one (focused, or the focused
    /// composite's active descendant).
    pub const fn active(name: &'static str) -> Check { Check::Active(name) }
    /// Checks the relationship even while another element has keyboard focus.
    pub const fn active_descendant(owner: &'static str, target: &'static str) -> Check { Check::ActiveDescendant(owner, target) }
    /// A live region has announced `text`.
    pub const fn announced(text: &'static str) -> Check { Check::Announced(text) }
    /// The control named `name` opens a popup of kind `kind`
    /// (`aria-haspopup`: `menu`, `listbox`, `dialog`).
    pub const fn popup(name: &'static str, kind: &'static str) -> Check { Check::Popup(name, kind) }
    /// Check the actual aria-controls relationship, resolving the target id.
    pub const fn controls(name: &'static str, role: &'static str, target: &'static str) -> Check { Check::Controls(name, role, target) }
    /// Check the exposed target of an aria-labelledby relationship.
    pub const fn labelled_by(name: &'static str, role: &'static str, target: &'static str) -> Check { Check::LabelledBy(name, role, target) }
    /// Checks an accessible description's source element.
    pub const fn described_by(name: &'static str, role: &'static str, target: &'static str) -> Check { Check::DescribedBy(name, role, target) }
    /// Checks the actual aria-details relationship, resolving the target id.
    pub const fn details(name: &'static str, role: &'static str, target: &'static str) -> Check { Check::Details(name, role, target) }
    /// The accessible node named `name` exposes the link destination `url`.
    pub const fn href(name: &'static str, url: &'static str) -> Check { Check::Href(name, url) }
    /// Where the control named `name` stands in a tree or a grid says
    /// `part` (`row 2 of 5`, `column 3`, `sorted ascending`).
    pub const fn structure(name: &'static str, part: &'static str) -> Check { Check::Structure(name, part) }
    /// The target is hovered (`true`) or not, as its styles see it.
    pub const fn hovered(target: &'static str, on: bool) -> Check { Check::State(target, crate::a11y::State::Hover, on) }
    /// The target is pressed (`true`) or not, as its styles see it.
    pub const fn pressed(target: &'static str, on: bool) -> Check { Check::State(target, crate::a11y::State::Pressed, on) }
    /// The target shows a focus ring (`true`: focus came from the keyboard)
    /// or not.
    pub const fn ring(target: &'static str, on: bool) -> Check { Check::State(target, crate::a11y::State::FocusVisible, on) }
    /// The target draws an outline even when its focus is managed by a parent.
    pub const fn outline(target: &'static str, on: bool) -> Check { Check::Outline(target, on) }
    /// Whether focus is inside the element at `target` (`State::FocusWithin`).
    pub const fn within(target: &'static str, on: bool) -> Check { Check::State(target, crate::a11y::State::FocusWithin, on) }
    /// What the control named `name` tells assistive technology has a fact
    /// starting with `fact` ([`facts`]).
    pub const fn says(name: &'static str, fact: &'static str) -> Check { Check::Says(name, fact, true) }
    /// What the control named `name` tells assistive technology has no
    /// fact starting with `fact`.
    pub const fn never_says(name: &'static str, fact: &'static str) -> Check { Check::Says(name, fact, false) }
    /// The accessibility audit finds a breach of the rule `id`
    /// (`landmark-unique`), or (`false`) none.
    pub const fn flagged(id: &'static str, found: bool) -> Check { Check::Flagged(id, found) }
    /// The control named `name` has a description with `part` in it.
    pub const fn described(name: &'static str, part: &'static str) -> Check { Check::Described(name, part) }
    /// The focused text field's text with its selection marked (`|` the
    /// caret, `[` `]` a selection).
    pub const fn caret(marked: &'static str) -> Check { Check::Caret(marked) }
    /// Verify the host editing metadata for a suggestion search field.
    pub const fn search_keyboard() -> Check { Check::SearchKeyboard }
    /// The addresses last asked to be opened, oldest first, joined by
    /// spaces.
    pub const fn opened(urls: &'static str) -> Check { Check::Opened(urls) }
    /// Addresses opened during script steps, oldest first. An empty string expects none.
    pub const fn opened_exactly(urls: &'static str) -> Check { Check::OpenedExactly(urls) }
    /// Checks the last copy or cut response, including an unhandled request.
    pub const fn clipboard(text: Option<&'static str>) -> Check { Check::Clipboard(text) }
    /// The control named `name` is marked `mark` (`readonly`, `invalid`,
    /// `required`), or with `!` before it, is not.
    pub const fn marked(name: &'static str, mark: &'static str) -> Check { Check::Marked(name, mark) }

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
            Check::Unfocused(target) => if !harness.exists(target_of(target)) { Err(missing(harness, target)) } else if harness.is_focused(target_of(target)) { Err(alloc::format!("{target} has focus")) } else { Ok(()) },
            Check::NoFocus => {
                harness.enter_window();
                if crate::graph::with(|graph| graph.focus.focused.is_none()).unwrap_or(true) {
                    Ok(())
                } else {
                    Err(String::from("an element still has focus"))
                }
            }
            Check::Aria(line) => {
                let snapshot = harness.aria_snapshot();
                if snapshot.lines().any(|l| l.contains(line)) { Ok(()) } else { Err(alloc::format!("no line of the ARIA snapshot has {line:?}:\n{snapshot}")) }
            }
            Check::AriaTree(template) => crate::a11y::aria::matches(&harness.accessibility(), template),
            Check::Drawn(target, want) => {
                if !harness.exists(target_of(target)) { return Err(missing(harness, target)); }
                let b = harness.bounds(target_of(target));
                if (b.width > 1.5 && b.height > 1.5) == want { Ok(()) } else { Err(alloc::format!("{target} is {} by {}", b.width, b.height)) }
            }
            Check::VisibleIn(target, viewport) | Check::EntirelyVisibleIn(target, viewport) => {
                for selector in [target, viewport] {
                    if !harness.exists(target_of(selector)) { return Err(missing(harness, selector)); }
                }
                let bounds = harness.bounds(target_of(target));
                let overlap = bounds.intersect(&harness.bounds(target_of(viewport)));
                let visible = overlap.width > 0.0 && overlap.height > 0.0;
                let entirely = overlap.width + 1.0 >= bounds.width && overlap.height + 1.0 >= bounds.height;
                if visible && (!matches!(self, Check::EntirelyVisibleIn(..)) || entirely) { Ok(()) }
                else { Err(alloc::format!("{target} has bounds {bounds:?} with visible portion {overlap:?} in {viewport}")) }
            }
            Check::SameOrigin(target, reference) => {
                for selector in [target, reference] {
                    if !harness.exists(target_of(selector)) { return Err(missing(harness, selector)); }
                }
                let a = harness.bounds(target_of(target));
                let b = harness.bounds(target_of(reference));
                if (a.x - b.x).abs() <= 1.0 && (a.y - b.y).abs() <= 1.0 { Ok(()) }
                else { Err(alloc::format!("{target} starts at ({}, {}), and {reference} starts at ({}, {})", a.x, a.y, b.x, b.y)) }
            }
            Check::NoAria(line) => {
                let snapshot = harness.aria_snapshot();
                if snapshot.lines().any(|l| l.contains(line)) { Err(alloc::format!("a line of the ARIA snapshot has {line:?}:\n{snapshot}")) } else { Ok(()) }
            }
            Check::Position(name, place, of) => {
                let n = named(name, |n| n.pos_in_set.is_some())?;
                if (n.pos_in_set, n.size_of_set) == (Some(place), Some(of)) { Ok(()) } else { Err(alloc::format!("{name:?} is {:?} of {:?}, not {place} of {of}", n.pos_in_set, n.size_of_set)) }
            }
            Check::Active(name) => {
                let all = harness.accessibility();
                let Some(focused) = all.iter().find(|n| n.focused) else { return Err(String::from("nothing has focus")) };
                let active = match focused.active_descendant { Some(id) => all.iter().find(|n| n.id == id).unwrap_or(focused), None => focused };
                let is = match name.strip_prefix('#') { Some(id) => active.element_id.is_some_and(|e| alloc::format!("{e}") == id), None => active.name == name };
                if is { Ok(()) } else { Err(alloc::format!("the active item is {:?} ({:?}), not {name:?}", active.name, active.role)) }
            }
            Check::ActiveDescendant(owner, target) => {
                let owner = named(owner, |node| node.active_descendant.is_some())?;
                let nodes = harness.accessibility();
                let active = nodes.iter().find(|node| Some(node.id) == owner.active_descendant);
                if active.is_some_and(|node| node.name == target) { Ok(()) }
                else { Err(alloc::format!("{} points to {:?}, not {target:?}", owner.name, active.map(|node| node.name.as_str()))) }
            }
            Check::Popup(name, kind) => {
                let n = named(name, |n| n.has_popup.is_some())?;
                match n.has_popup { Some(p) if p.aria() == kind => Ok(()), got => Err(alloc::format!("{name:?} opens {:?}, not a {kind}", got.map(|p| p.aria()))) }
            }
            Check::Controls(name, role, target) => {
                let nodes = harness.accessibility();
                if nodes.iter().any(|n| n.name == name && n.controls.is_some_and(|id| nodes.iter().any(|t| t.id == id && t.role.aria() == role && t.name == target))) {
                    Ok(())
                } else { Err(alloc::format!("{name:?} does not control {role} {target:?}")) }
            }
            Check::Structure(name, part) => {
                let says = |n: &crate::a11y::A11yNode| alloc::format!("{}", crate::a11y::Structure { level: n.level, ..n.structure });
                let n = named(name, |n| n.structure != crate::a11y::Structure::default())?;
                let got = says(&n);
                if got.contains(part) { Ok(()) } else { Err(alloc::format!("{name:?} says {got:?}, without {part:?}")) }
            }
            Check::State(target, state, want) => match harness.in_state(target_of(target), state) {
                None => Err(missing(harness, target)),
                Some(got) if got == want => Ok(()),
                Some(_) => Err(alloc::format!("{self} does not hold")),
            },
            Check::Outline(target, want) => {
                let element = target_of(target);
                if !harness.exists(element) { return Err(missing(harness, target)); }
                let style = harness.computed_style(element);
                let drawn = style.outline_color.is_some() && style.outline.iter().any(|&width| width > 0.0);
                if drawn == want { Ok(()) } else { Err(alloc::format!("{self} does not hold")) }
            }
            Check::Says(name, fact, want) => {
                let has = |n: &crate::a11y::A11yNode| facts(n).iter().any(|f| f.starts_with(fact));
                let n = named(name, |_| false)?;
                let nodes: Vec<_> = harness.accessibility().into_iter().filter(|m| match name.strip_prefix('#') { Some(id) => m.element_id.is_some_and(|e| alloc::format!("{e}") == id), None => m.name == name }).collect();
                let n = nodes.iter().find(|m| has(m) == want).unwrap_or(&n);
                if has(n) == want { Ok(()) } else { Err(alloc::format!("{name:?} says {}", facts(n).join(", "))) }
            }
            Check::Flagged(id, want) => {
                let found: Vec<String> = harness.audit().into_iter().filter(|f| f.rule.id() == id).map(|f| f.message).collect();
                if found.is_empty() != want { Ok(()) } else if want { Err(alloc::format!("the audit finds nothing against {id}")) } else { Err(alloc::format!("the audit finds {}", found.join("; "))) }
            }
            Check::Described(name, part) => {
                let n = named(name, |n| !n.description.is_empty())?;
                if n.description.contains(part) { Ok(()) } else { Err(alloc::format!("{name:?} is described as {:?}, without {part:?}", n.description)) }
            }
            Check::Caret(want) => {
                harness.enter_window();
                let Some(state) = crate::editing::text_input_state() else { return Err(String::from("no text field has focus")) };
                let byte = |at: usize| crate::editing::byte_of_utf16(&state.text, at);
                let (a, c) = (byte(state.selection.0), byte(state.selection.1));
                let (from, to) = (a.min(c), a.max(c));
                let got = if from == to { alloc::format!("{}|{}", &state.text[..from], &state.text[from..]) } else { alloc::format!("{}[{}]{}", &state.text[..from], &state.text[from..to], &state.text[to..]) };
                if got == want { Ok(()) } else { Err(alloc::format!("the field says {got:?}, not {want:?}")) }
            }
            Check::Marked(name, mark) => {
                let (want, mark) = match mark.strip_prefix('!') { Some(m) => (false, m), None => (true, mark) };
                let of = |n: &crate::a11y::A11yNode| match mark { "readonly" => Some(n.read_only), "invalid" => Some(n.invalid), "required" => Some(n.required), _ => None };
                let n = named(name, |_| true)?;
                match of(&n) {
                    Some(got) if got == want => Ok(()),
                    Some(got) => Err(alloc::format!("{name:?} is{} {mark}", if got { "" } else { " not" })),
                    None => Err(alloc::format!("no mark {mark:?}: readonly, invalid or required")),
                }
            }
            Check::LabelledBy(name, role, target) | Check::DescribedBy(name, role, target) | Check::Details(name, role, target) => {
                let nodes = harness.accessibility();
                let is_source = |n: &crate::a11y::A11yNode| match name.strip_prefix('#') {
                    Some(id) => n.element_id.is_some_and(|e| alloc::format!("{e}") == id),
                    None => n.name == name,
                };
                let found = nodes.iter().filter(|n| is_source(n)).any(|n| {
                    let references = match self {
                        Check::DescribedBy(..) => [n.described_by, n.also_described_by],
                        Check::Details(..) => [n.details, None],
                        _ => [n.labelled_by, n.also_labelled_by],
                    };
                    references.into_iter().flatten().any(|id| nodes.iter().any(|t| t.id == id && t.role.aria() == role && t.name == target))
                });
                if found { Ok(()) } else { Err(alloc::format!("{self} does not hold")) }
            }
            Check::Href(name, url) => {
                let n = named(name, |n| n.href.is_some())?;
                if n.href.as_deref() == Some(url) { Ok(()) } else { Err(alloc::format!("{name:?} exposes {:?} as its link destination", n.href)) }
            }
            Check::SearchKeyboard => {
                harness.enter_window();
                let Some(state) = crate::editing::text_input_state() else { return Err(String::from("no text field has focus")); };
                if state.input_kind == crate::editing::InputKind::Search
                    && state.enter_action == Some(crate::editing::EnterAction::Go)
                    && !state.autocorrect && !state.spellcheck
                {
                    Ok(())
                } else {
                    Err(alloc::format!("keyboard reports {:?}, {:?}, autocorrect {}, spellcheck {}", state.input_kind, state.enter_action, state.autocorrect, state.spellcheck))
                }
            }
            Check::Opened(want) => {
                harness.enter_window();
                let all = crate::platform::open_requests();
                let n = want.split(' ').filter(|w| !w.is_empty()).count();
                let got = all[all.len().saturating_sub(n)..].join(" ");
                if got == want { Ok(()) } else { Err(alloc::format!("last opened {got:?}, not {want:?}")) }
            }
            Check::OpenedExactly(want) => {
                let got = harness.opened_in_steps().join(" ");
                if got == want { Ok(()) } else { Err(alloc::format!("opened {got:?}, expected {want:?}")) }
            }
            Check::Clipboard(want) => {
                let got = harness.clipboard_text();
                if got == want { Ok(()) } else { Err(alloc::format!("clipboard response was {got:?}")) }
            }
            Check::Announced(text) => {
                let said = harness.announced();
                if said.iter().any(|s| s.contains(text)) { Ok(()) } else { Err(alloc::format!("nothing announced {text:?}; announced {said:?}")) }
            }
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
            Check::Unfocused(target) => write!(f, "{target} does not have focus"),
            Check::NoFocus => f.write_str("nothing has focus"),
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
            Check::Aria(line) => write!(f, "the accessibility tree has {line}"),
            Check::AriaTree(template) => write!(f, "the accessibility tree matches:\n{template}"),
            Check::NoAria(line) => write!(f, "the accessibility tree has no {line}"),
            Check::Drawn(target, true) => write!(f, "{target} is drawn"),
            Check::VisibleIn(target, viewport) => write!(f, "{target} is visible inside {viewport}"),
            Check::EntirelyVisibleIn(target, viewport) => write!(f, "all of {target} is visible inside {viewport}"),
            Check::SameOrigin(target, reference) => write!(f, "{target} and {reference} start at the same point"),
            Check::Drawn(target, false) => write!(f, "{target} is visually hidden"),
            Check::Position(name, place, of) => write!(f, "{name} is {place} of {of}"),
            Check::Active(name) => write!(f, "{name} is the active item"),
            Check::ActiveDescendant(owner, target) => write!(f, "{owner} points to {target} as its active descendant"),
            Check::Announced(text) => write!(f, "{text:?} is announced"),
            Check::Popup(name, kind) => write!(f, "{name} opens a {kind}"),
            Check::Controls(name, role, target) => write!(f, "{name} controls {role} {target}"),
            Check::LabelledBy(name, role, target) => write!(f, "{name} is labelled by {role} {target}"),
            Check::DescribedBy(name, role, target) => write!(f, "{name} is described by {role} {target}"),
            Check::Details(name, role, target) => write!(f, "{name} has details in {role} {target}"),
            Check::Href(name, url) => write!(f, "{name} links to {url}"),
            Check::Structure(name, part) => write!(f, "{name} says {part}"),
            Check::State(target, state, on) => {
                let what = match state { crate::a11y::State::Hover => "hovered", crate::a11y::State::Pressed => "pressed", crate::a11y::State::FocusVisible => "showing a focus ring", crate::a11y::State::FocusWithin => "holding focus", _ => "in its state" };
                write!(f, "{target} is {}{what}", if on { "" } else { "not " })
            }
            Check::Outline(target, true) => write!(f, "{target} draws an outline"),
            Check::Outline(target, false) => write!(f, "{target} draws no outline"),
            Check::Says(name, fact, true) => write!(f, "{name} tells assistive technology {fact}"),
            Check::Says(name, fact, false) => write!(f, "{name} does not tell assistive technology {fact}"),
            Check::Flagged(id, true) => write!(f, "the accessibility audit flags {id}"),
            Check::Flagged(id, false) => write!(f, "the accessibility audit does not flag {id}"),
            Check::Described(name, part) => write!(f, "{name} is described as {part:?}"),
            Check::Caret(marked) => write!(f, "the field reads {marked:?}"),
            Check::SearchKeyboard => write!(f, "the search field requests Go without autocorrection or spellcheck"),
            Check::Opened(urls) => write!(f, "opened {urls:?}"),
            Check::OpenedExactly(urls) => write!(f, "opened exactly {urls:?}"),
            Check::Clipboard(want) => write!(f, "clipboard response is {want:?}"),
            Check::Marked(name, mark) => write!(f, "{name} is marked {mark}"),
        }
    }
}

/// What a node tells assistive technology beyond its role, name and the
/// ARIA snapshot's states, one fact each: `described "…"`, `disabled`,
/// `invalid`, `read only`, `required`, `busy`, `pressed` or `not pressed`
/// (a toggle button), `current`, `horizontal` or `vertical`, `tab stop`,
/// `focusable` (focus, but not by Tab).
pub fn facts(n: &crate::a11y::A11yNode) -> Vec<String> {
    let mut out = Vec::new();
    if !n.description.is_empty() { out.push(alloc::format!("described {:?}", n.description)); }
    if n.current { out.push(alloc::format!("current {}", n.current_kind.aria())); }
    for (on, fact) in [(n.disabled, "disabled"), (n.invalid, "invalid"), (n.read_only, "read only"), (n.required, "required"), (n.busy, "busy"), (n.current, "current")] {
        if on { out.push(String::from(fact)); }
    }
    if n.role == crate::a11y::Role::Button && let Some(on) = n.checked { out.push(String::from(if on { "pressed" } else { "not pressed" })); }
    if let Some(selected) = n.selected { out.push(String::from(if selected { "selection state selected" } else { "selection state unselected" })); }
    if let Some(row) = n.structure.row_index { out.push(alloc::format!("row index {row}")); }
    if n.controls.is_some() { out.push(String::from("controls")); }
    if n.multiselectable { out.push(String::from("multiselectable")); }
    if n.labelled_by.is_some() { out.push(String::from("labelled by")); }
    if !n.role_description.is_empty() { out.push(alloc::format!("role description {}", n.role_description)); }
    if let Some(a) = n.autocomplete { out.push(alloc::format!("autocomplete {}", a.aria())); }
    if let Some([_, min, max]) = n.value { out.push(alloc::format!("range {min}..{max}")); }
    if let Some(text) = &n.value_text { out.push(alloc::format!("value text {text:?}")); }
    if let Some(o) = n.orientation { out.push(String::from(o.aria())); }
    if n.focusable { out.push(String::from(if n.skip_tab { "focusable" } else { "tab stop" })); }
    out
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
    /// How long to settle after the input, in milliseconds.
    pub settle_ms: f64,
}

impl Step {
    /// A step doing `input` (`click:#Ids::Save`, `key:Down`, `type:hi`).
    pub fn new(input: &'static str, say: &'static str) -> Step { Step { input: Some(input), say, checks: Vec::new(), settle_ms: SETTLE_MS } }
    /// A step that only checks.
    pub fn see(say: &'static str) -> Step { Step { input: None, say, checks: Vec::new(), settle_ms: SETTLE_MS } }
    /// And `check` must hold after it.
    pub fn check(mut self, check: Check) -> Step { self.checks.push(check); self }
    /// Waits this long before checking the step, instead of [`SETTLE_MS`].
    /// Zero checks the frame immediately after the input.
    pub fn settle_ms(mut self, milliseconds: f64) -> Step { self.settle_ms = milliseconds; self }

    /// Where it acts, if its input names an element or a point.
    pub fn target(&self) -> Option<&'static str> {
        let input = self.input?;
        let (verb, rest) = input.split_once(':')?;
        match verb {
            "click" | "right-click" | "shift-click" | "hover" => Some(rest),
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
/// Recorded, the input and the settling are one action (`look` for a step
/// that only checks), its frame the window settled.
pub(crate) fn run(harness: &mut Harness, step: &Step) -> Result<(), String> {
    let input = match step.input {
        Some(text) => Some(crate::input::Input::parse(text).map_err(|e| alloc::format!("{text}: {e}"))?),
        None => None,
    };
    harness.settled_step(input, step.settle_ms)?;
    check(harness, step)
}

/// Each of `step`'s checks, recorded; the first that fails stops it.
fn check(harness: &Harness, step: &Step) -> Result<(), String> {
    for c in &step.checks {
        let held = c.holds(harness);
        crate::trace::check(&alloc::format!("{c}"), held.clone().err());
        held?;
    }
    Ok(())
}

impl Harness {
    /// Runs `script`: each step's input, then its checks. The first that
    /// fails stops it: `Err` names the step and what was found. Recorded,
    /// each step is a section of its words ([`trace::section`]), each check
    /// a check.
    ///
    /// [`trace::section`]: crate::trace::section
    pub fn play(&mut self, script: &Script) -> Result<(), String> {
        for (i, step) in script.steps.iter().enumerate() {
            crate::trace::section(1, step.say);
            run(self, step).map_err(|e| alloc::format!("{} step {} ({}): {e}", script.name, i + 1, step.say))?;
        }
        Ok(())
    }
}
