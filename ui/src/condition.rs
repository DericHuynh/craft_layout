//! Conditions a style can depend on (`docs/history/STYLING.md` §4.2): one method,
//! `.when(condition, |s| ..)`, over keys rather than strings, and
//! conditions combine with `&`, `|` and `!`
//! (`.when(State::Hover & env::Pref(Pref::Dark), |s| ..)`).
//!
//! - the element's own state: `State::Hover`, `State::Checked`, an app's
//!   own `Names<kind::State>`;
//! - a group's or a peer's state: `State::group(Row::Card, State::Hover)`,
//!   `State::peer(Field::Email, State::Invalid)`;
//! - its subtree's: `State::has(State::Invalid)` (in that state, or any
//!   descendant is), kept incrementally by the graph;
//! - a preference: `env::Pref(Pref::ReducedMotion)`, or an app's own
//!   (`env::Pref(Density::Compact)`);
//! - a container's size: `Pane::Sidebar.width_below(240.0)`;
//! - a value now: `true`/`false` (applied while it is built), or a rule
//!   over cells (`rule(move |cx| cx[selected] == id)`), which runs as the
//!   element's own rule.
//!
//! The element's own interaction states (hover, pressed, focus) stay the
//! engine's: a hover costs no rule run. `State::Hover` and
//! `State::Pressed` hold only while the element is enabled (a disabled
//! control gives no pointer feedback).
//!
//! **Resolution order**, last wins:
//! 1. the defaults;
//! 2. the base style (with a recipe's look, applied where the element is
//!    built);
//! 3. reactive closures (`.reactive(…)`) and container queries
//!    (`.container_query(…)`), which compute the element's own dynamic
//!    base: selected, disabled, a value;
//! 4. the keyboard focus ring (`Recipe<FocusIndicator>`), unless the
//!    element draws its own outline;
//! 5. conditions, in the order they were declared;
//! 6. transitions, interpolating towards the result.
//!
//! The inspector lists each layer and what it sets (`Harness::inspect`).

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::rc::Rc;
use crate::a11y::State;
use crate::name::{Names, kind, NameId};
use core::cell::RefCell;
use crate::open_enum;

/// When a style applies: a state, a preference, a container's size, a
/// layout fact, or these combined (`&`, `|`, `!`).
#[derive(Clone, Debug, PartialEq)]
pub struct Condition(pub(crate) Expr);

/// A condition as the graph evaluates it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Expr {
    Term(Kind),
    And(Rc<(Expr, Expr)>),
    Or(Rc<(Expr, Expr)>),
    Not(Rc<Expr>),
}

impl Condition {
    fn term(kind: Kind) -> Condition { Condition(Expr::Term(kind)) }
}

/// The inputs to a set of conditions. Compute these once at mount (once
/// per template for lists), without collecting the leaves of every term.
#[derive(Default, Clone, Copy)]
pub(crate) struct ConditionReads {
    pub state: bool,
    pub has: bool,
    pub window: bool,
    pub graph: bool,
}

impl ConditionReads {
    pub(crate) fn of(tests: &[Condition]) -> Self {
        let mut reads = Self::default();
        for test in tests { reads.include(&test.0); }
        reads
    }

    fn include(&mut self, expr: &Expr) {
        match expr {
            Expr::Term(Kind::Own(_)) => self.state = true,
            Expr::Term(Kind::Has(_)) => { self.has = true; self.state = true; }
            Expr::Term(Kind::WindowBelow(_)) => self.window = true,
            Expr::Term(_) => self.graph = true,
            Expr::And(pair) | Expr::Or(pair) => { self.include(&pair.0); self.include(&pair.1); }
            Expr::Not(inner) => self.include(inner),
        }
    }
}

impl<R: Into<Condition>> core::ops::BitAnd<R> for Condition {
    type Output = Condition;
    /// Both hold.
    fn bitand(self, other: R) -> Condition { Condition(Expr::And(Rc::new((self.0, other.into().0)))) }
}

impl<R: Into<Condition>> core::ops::BitOr<R> for Condition {
    type Output = Condition;
    /// Either holds.
    fn bitor(self, other: R) -> Condition { Condition(Expr::Or(Rc::new((self.0, other.into().0)))) }
}

impl core::ops::Not for Condition {
    type Output = Condition;
    /// It does not hold.
    fn not(self) -> Condition { Condition(Expr::Not(Rc::new(self.0))) }
}

impl<R: Into<Condition>> core::ops::BitAnd<R> for State {
    type Output = Condition;
    fn bitand(self, other: R) -> Condition { Condition::from(self) & other }
}

impl<R: Into<Condition>> core::ops::BitOr<R> for State {
    type Output = Condition;
    fn bitor(self, other: R) -> Condition { Condition::from(self) | other }
}

impl core::ops::Not for State {
    type Output = Condition;
    fn not(self) -> Condition { !Condition::from(self) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    /// The element is in a state (its bit).
    Own(u32),
    /// The nearest ancestor in group `NameId` is.
    Group(NameId, u32),
    /// The nearest earlier sibling (of it or an ancestor) named as peer
    /// `NameId` is.
    Peer(NameId, u32),
    /// It or a descendant is.
    Has(u32),
    /// A preference is on.
    Pref(NameId),
    /// A breakpoint in window coordinates, independent of the parent container.
    WindowBelow(f32),
    /// A layout fact holds (`Fact`).
    Fact(Fact),
    /// The nearest container (named, or any) is narrower, or at least as
    /// wide (`below`), on an axis (`horizontal`).
    Container { name: Option<NameId>, horizontal: bool, below: bool, px: f32 },
}

impl<K: Names<kind::State>> From<K> for Condition {
    /// The element in state `key`; hovered and pressed only while enabled.
    fn from(key: K) -> Self {
        Condition::term(Kind::Own(state_bit(&key)))
    }
}

impl<K: Names<kind::Pref>> From<crate::env::Pref<K>> for Condition {
    /// Preference `K` is on.
    fn from(pref: crate::env::Pref<K>) -> Self { Condition::pref(pref.0) }
}

impl From<Fact> for Condition {
    fn from(fact: Fact) -> Self {
        Condition::term(Kind::Fact(fact))
    }
}

/// What the solved layout says about an element (`craft_flat::declare::LayoutFacts`),
/// as conditions: kept after each layout with its bounds, under the same
/// depth rule, so a style that changes them settles or is reported.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fact {
    /// Its content reaches outside its padded box across (`true`) or down.
    Overflowing(bool),
    /// In a wrap container, on a line after the first.
    Wrapped,
    /// In a wrap container, the first on its line.
    FirstInLine,
    /// In a wrap container, the last on its line.
    LastInLine,
    /// On wrap line `n` (from 0).
    Line(u32),
}

impl From<ContainerQuery> for Condition {
    fn from(query: ContainerQuery) -> Self {
        Condition::term(Kind::Container { name: query.name, horizontal: query.horizontal, below: query.below, px: query.px })
    }
}

impl State {
    /// `state` on the nearest ancestor in group `group` (Tailwind's
    /// `group-hover:` and friends).
    pub fn group(group: impl Names<kind::Group>, state: impl Names<kind::State>) -> Condition {
        let bit = state_bit(&state);
        Condition::term(Kind::Group(crate::name::intern(&group), bit))
    }

    /// `state` on the nearest earlier sibling named as peer `peer`
    /// (`.peer(Field::Email)`), or an ancestor's earlier sibling.
    pub fn peer(peer: impl Names<kind::Peer>, state: impl Names<kind::State>) -> Condition {
        let bit = state_bit(&state);
        Condition::term(Kind::Peer(crate::name::intern(&peer), bit))
    }

    /// The element is in `state`, or any descendant is: `:has()`, for
    /// states. The graph keeps it as states change.
    pub fn has(state: impl Names<kind::State>) -> Condition {
        Condition::term(Kind::Has(state_bit(&state)))
    }
}

impl Condition {
    /// While the window is narrower than `width` in logical pixels.
    /// Combine with `!` for the inclusive upper range.
    pub fn window_below(width: f32) -> Condition {
        Condition::term(Kind::WindowBelow(width))
    }

    /// A preference is on (`env::set(env::Pref(key), on)`).
    pub fn pref(key: impl Names<kind::Pref>) -> Condition {
        Condition::term(Kind::Pref(pref_signal(&key).0))
    }

    /// Whether it holds for `el`, whose own state signal reads `own`.
    /// Tracked: the style follows what it read.
    pub(crate) fn holds(&self, el: crate::graph::El, own: u64) -> bool { self.0.holds(el, own) }

    /// How the inspector names it.
    pub(crate) fn describe(&self) -> String { self.0.describe() }
}

impl Expr {
    fn holds(&self, el: crate::graph::El, own: u64) -> bool {
        match self {
            Expr::Term(kind) => kind.holds(el, own),
            Expr::And(pair) => pair.0.holds(el, own) && pair.1.holds(el, own),
            Expr::Or(pair) => pair.0.holds(el, own) || pair.1.holds(el, own),
            Expr::Not(inner) => !inner.holds(el, own),
        }
    }

    fn describe(&self) -> String {
        match self {
            Expr::Term(kind) => kind.describe(),
            Expr::And(pair) => alloc::format!("({} and {})", pair.0.describe(), pair.1.describe()),
            Expr::Or(pair) => alloc::format!("({} or {})", pair.0.describe(), pair.1.describe()),
            Expr::Not(inner) => alloc::format!("not {}", inner.describe()),
        }
    }
}

impl Kind {
    fn holds(&self, el: crate::graph::El, own: u64) -> bool {
        use crate::graph;
        use crate::rx::layout::{note, Read};
        let slot = |el: crate::graph::El| el.slot_index() as u32;
        // What each term reads is noted (`note`): the output's rule reads
        // those members, so it runs again when one of them is touched.
        let state_of = |el: Option<crate::graph::El>| {
            if let Some(el) = el { note(Read::State(slot(el))); }
            el.and_then(|el| graph::with(|graph| graph.state_word(el))).unwrap_or(0)
        };
        match *self {
            Kind::Own(bit) => own as u32 & bit != 0,
            Kind::Has(bit) => (own >> 32) as u32 & bit != 0,
            Kind::Group(name, bit) => { note(Read::Chain(slot(el))); state_of(graph::with(|graph| graph.group_of(el, name)).flatten()) as u32 & bit != 0 }
            Kind::Peer(name, bit) => { note(Read::Peers(slot(el))); state_of(graph::with(|graph| graph.peer_of(el, name)).flatten()) as u32 & bit != 0 }
            Kind::WindowBelow(width) => graph::window_size().x < width,
            Kind::Fact(fact) => {
                note(Read::Chain(slot(el)));
                note(Read::Subtree(slot(el)));
                let word = graph::with(|graph| graph.facts_word(el)).unwrap_or(0);
                let bit = |at: u32| word >> at & 1 == 1;
                let line = (word >> 32) as u32;
                match fact {
                    Fact::Overflowing(across) => bit(if across { 0 } else { 1 }),
                    Fact::Wrapped => bit(4) && line > 0,
                    Fact::FirstInLine => bit(2),
                    Fact::LastInLine => bit(3),
                    Fact::Line(n) => bit(4) && line == n,
                }
            }
            Kind::Pref(name) => { note(Read::Prefs); PREFS.with(|prefs| prefs.borrow().iter().find(|pref| pref.name == name).is_some_and(|pref| pref.on.get())) }
            Kind::Container { name, horizontal, below, px } => {
                note(Read::Chain(slot(el)));
                let container = graph::with(|graph| graph.container_of(el, name)).flatten();
                let bounds = container.and_then(|c| graph::with(|graph| graph.bounds(c)).flatten());
                bounds.is_some_and(|bounds| {
                    let size = if horizontal { bounds.width } else { bounds.height };
                    if below { size < px } else { size >= px }
                })
            }
        }
    }


    fn describe(&self) -> String {
        match *self {
            Kind::Own(bit) => state_name(bit),
            Kind::Has(bit) => alloc::format!("has {}", state_name(bit)),
            Kind::Group(name, bit) => alloc::format!("group {} {}", crate::name::name_text(name), state_name(bit)),
            Kind::Peer(name, bit) => alloc::format!("peer {} {}", crate::name::name_text(name), state_name(bit)),
            Kind::Pref(name) => alloc::format!("pref {}", crate::name::name_text(name)),
            Kind::WindowBelow(width) => alloc::format!("window width < {width}"),
            Kind::Fact(fact) => alloc::format!("fact {fact:?}"),
            Kind::Container { name, horizontal, below, px } => alloc::format!(
                "container {} {} {} {px}",
                name.map_or_else(|| String::from("(any)"), crate::name::name_text),
                if horizontal { "width" } else { "height" },
                if below { "<" } else { ">=" },
            ),
        }
    }
}

/// The bit of a state: the kit's are fixed; an app's get one of the bits
/// above them the first time they are used.
pub(crate) fn state_bit<K: Names<kind::State>>(key: &K) -> u32 {
    if let Some(state) = (key as &dyn core::any::Any).downcast_ref::<State>() {
        return state.bit();
    }
    let name = crate::name::intern(key);
    APP_STATES.with(|states| {
        let mut states = states.borrow_mut();
        let index = match states.iter().position(|&known| known == name) {
            Some(index) => index,
            None => {
                states.push(name);
                states.len() - 1
            }
        };
        let bit = crate::graph::FIRST_APP_STATE as usize + index;
        if bit >= 32 {
            crate::log::warn(alloc::format!("more than {} app states: {key:?} never matches", 32 - crate::graph::FIRST_APP_STATE));
            0
        } else {
            1 << bit
        }
    })
}

/// A state's name, for the inspector.
fn state_name(bit: u32) -> String {
    let kit = [
        State::Checked, State::Selected, State::Expanded, State::Disabled, State::Hover, State::Pressed, State::Focus, State::FocusVisible, State::FocusWithin,
        State::Indeterminate, State::Open, State::Invalid, State::Placeholder, State::Dragging, State::ReadOnly, State::Required,
        State::Multiline, State::ActiveDescendant, State::Busy, State::ArrowsOnly,
    ];
    if let Some(state) = kit.into_iter().find(|state| state.bit() == bit) {
        return alloc::format!("{state:?}");
    }
    let index = bit.trailing_zeros().saturating_sub(crate::graph::FIRST_APP_STATE) as usize;
    APP_STATES.with(|states| states.borrow().get(index).map_or_else(|| alloc::format!("state bit {bit}"), |&name| crate::name::name_text(name)))
}

crate::local::app_local! {
    /// Bumped when a preference changes: pref conditions check again.
    static PREF_EPOCH: core::cell::Cell<u64> = core::cell::Cell::new(0);
    static RECORD_LAYERS: core::cell::Cell<bool> = core::cell::Cell::new(cfg!(debug_assertions));
    static APP_STATES: RefCell<Vec<NameId>> = RefCell::new(Vec::new());
    static PREFS: RefCell<Vec<PrefSlot>> = RefCell::new(Vec::new());
}

struct PrefSlot {
    name: NameId,
    on: Rc<core::cell::Cell<bool>>,
}

/// The kit's preferences, set by the host (on the web, from media
/// queries): conditions for `.when(env::Pref(key), ..)`.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pref {
    /// The user prefers a dark color scheme.
    Dark,
    /// The user asked for less motion.
    ReducedMotion,
    /// The user asked for more contrast.
    HighContrast,
    /// The pointer is a finger, not a mouse.
    CoarsePointer,
    /// The page is being printed.
    Print,
}

impl Names<kind::Pref> for Pref {}

/// Preference `key`'s slot, made the first time it is used.
fn pref_signal<K: Names<kind::Pref>>(key: &K) -> (NameId, Rc<core::cell::Cell<bool>>) {
    let name = crate::name::intern(key);
    PREFS.with(|prefs| {
        let mut prefs = prefs.borrow_mut();
        if let Some(slot) = prefs.iter().find(|slot| slot.name == name) {
            return (name, slot.on.clone());
        }
        let on = Rc::new(core::cell::Cell::new(false));
        prefs.push(PrefSlot { name, on: on.clone() });
        (name, on)
    })
}

/// A subtree's own slot for a preference (`env::provide(env::Pref(key), ..)`),
/// under a name of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct SubtreePref(u64);

crate::local::ui_local! {
    static NEXT_SUBTREE_PREF: core::cell::Cell<u64> = core::cell::Cell::new(0);
}

/// The preferences a subtree being built has values of its own for: each
/// preference's name and its subtree slot's.
#[derive(Clone, Default)]
pub(crate) struct PrefOverrides(pub(crate) Vec<(NameId, NameId)>);

/// A new slot for `key` in a subtree: the key's name, the slot's name,
/// and the slot.
pub(crate) fn subtree_slot<K: Names<kind::Pref>>(key: &K) -> (NameId, NameId, Rc<core::cell::Cell<bool>>) {
    let n = NEXT_SUBTREE_PREF.with(|c| { let n = c.get(); c.set(n + 1); n });
    let (name, on) = pref_signal(&SubtreePref(n));
    (crate::name::intern(key), name, on)
}

impl Names<kind::Pref> for SubtreePref {}

/// Drops a subtree's slot (its scope ended).
pub(crate) fn drop_slot(name: NameId) {
    PREFS.with(|prefs| prefs.borrow_mut().retain(|slot| slot.name != name));
}

/// Sets a subtree's slot, as `set_pref` a window's.
pub(crate) fn set_slot(slot: &core::cell::Cell<bool>, on: bool) {
    if slot.get() != on {
        slot.set(on);
        PREF_EPOCH.with(|e| e.set(e.get() + 1));
        crate::rx::env::changed(crate::rx::env::Env::Prefs);
    }
}

/// The slot preference `name` reads in the subtree being built: its
/// nearest subtree's, else the window's own (`name`).
fn resolve(name: NameId) -> NameId {
    crate::rx::with_context::<PrefOverrides, _>(|o| o.0.iter().rev().find(|(n, _)| *n == name).map(|(_, slot)| *slot)).flatten().unwrap_or(name)
}

/// The value of a preference in the subtree being built, when a subtree
/// above has one of its own.
pub(crate) fn subtree_pref<K: Names<kind::Pref>>(key: &K) -> Option<bool> {
    let name = crate::name::intern(key);
    let slot = resolve(name);
    (slot != name).then(|| PREFS.with(|prefs| prefs.borrow().iter().find(|p| p.name == slot).is_some_and(|p| p.on.get())))
}

impl Expr {
    /// With each preference read where it is being built: a subtree's own
    /// slot, when one above has one.
    fn in_subtree(&self) -> Expr {
        match self {
            Expr::Term(Kind::Pref(name)) => Expr::Term(Kind::Pref(resolve(*name))),
            Expr::Term(kind) => Expr::Term(*kind),
            Expr::And(pair) => Expr::And(Rc::new((pair.0.in_subtree(), pair.1.in_subtree()))),
            Expr::Or(pair) => Expr::Or(Rc::new((pair.0.in_subtree(), pair.1.in_subtree()))),
            Expr::Not(inner) => Expr::Not(Rc::new(inner.in_subtree())),
        }
    }
}

impl Condition {
    /// As it holds where it is being mounted: its preferences read from
    /// the nearest subtree that has its own ([`env::Pref`](crate::env::Pref)).
    pub(crate) fn in_subtree(&self) -> Condition { Condition(self.0.in_subtree()) }
}

/// Turn preference `key` on or off.
pub(crate) fn set_pref(key: impl Names<kind::Pref>, on: bool) {
    let (_, slot) = pref_signal(&key);
    if slot.get() != on {
        slot.set(on);
        { PREF_EPOCH.with(|e| e.set(e.get() + 1)); crate::rx::env::changed(crate::rx::env::Env::Prefs); }
    }
}

/// Whether preference `key` is on (`rx::pref` follows it).
pub fn pref(key: impl Names<kind::Pref>) -> bool {
    pref_signal(&key).1.get()
}

/// A size condition on a container: built from a [`Names<kind::Container>`]
/// (`Pane::Sidebar.width_below(240.0)`) or [`AnyContainer`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContainerQuery {
    name: Option<NameId>,
    horizontal: bool,
    below: bool,
    px: f32,
}

/// Size conditions on the nearest container named by this key.
pub trait ContainerQueries: Names<kind::Container> {
    /// Holds while the container is narrower than `px` logical pixels.
    fn width_below(&self, px: f32) -> ContainerQuery {
        ContainerQuery { name: Some(crate::name::intern(self)), horizontal: true, below: true, px }
    }

    /// Holds while the container is at least `px` logical pixels wide.
    fn width_at_least(&self, px: f32) -> ContainerQuery {
        ContainerQuery { name: Some(crate::name::intern(self)), horizontal: true, below: false, px }
    }

    /// Holds while the container is shorter than `px` logical pixels.
    fn height_below(&self, px: f32) -> ContainerQuery {
        ContainerQuery { name: Some(crate::name::intern(self)), horizontal: false, below: true, px }
    }

    /// Holds while the container is at least `px` logical pixels tall.
    fn height_at_least(&self, px: f32) -> ContainerQuery {
        ContainerQuery { name: Some(crate::name::intern(self)), horizontal: false, below: false, px }
    }
}

impl<K: Names<kind::Container>> ContainerQueries for K {}

/// The nearest container of any name.
#[derive(Clone, Copy, Debug)]
pub struct AnyContainer;

impl AnyContainer {
    /// Holds while the container is narrower than `px` logical pixels.
    pub fn width_below(self, px: f32) -> ContainerQuery {
        ContainerQuery { name: None, horizontal: true, below: true, px }
    }

    /// Holds while the container is at least `px` logical pixels wide.
    pub fn width_at_least(self, px: f32) -> ContainerQuery {
        ContainerQuery { name: None, horizontal: true, below: false, px }
    }

    /// Holds while the container is shorter than `px` logical pixels.
    pub fn height_below(self, px: f32) -> ContainerQuery {
        ContainerQuery { name: None, horizontal: false, below: true, px }
    }

    /// Holds while the container is at least `px` logical pixels tall.
    pub fn height_at_least(self, px: f32) -> ContainerQuery {
        ContainerQuery { name: None, horizontal: false, below: false, px }
    }
}

/// Record each element's style layers for the inspector (on by default in
/// debug builds): what each layer sets, in resolution order.
pub(crate) fn set_record_layers(on: bool) {
    RECORD_LAYERS.with(|cell| cell.set(on));
}

pub(crate) fn recording_layers() -> bool {
    RECORD_LAYERS.with(core::cell::Cell::get)
}

/// Bumped whenever a preference changes (`env::set(env::Pref(..), ..)`).
pub(crate) fn pref_epoch() -> u64 {
    PREF_EPOCH.with(core::cell::Cell::get)
}

/// What `.when` takes: a [`Condition`] (states, preferences, containers,
/// layout facts, combined), a `bool` (applied while the element is built),
/// or a [`rule`] over cells (run as the element's own rule).
pub trait When<'b> {
    #[doc(hidden)]
    fn apply(self, element: crate::rx::Element<'b>, style: crate::style::StyleRefinement) -> crate::rx::Element<'b>;
}

impl<'b, C: Into<Condition>> When<'b> for C {
    fn apply(self, element: crate::rx::Element<'b>, style: crate::style::StyleRefinement) -> crate::rx::Element<'b> { element.add_condition(self.into(), style) }
}

impl<'b> When<'b> for bool {
    /// Applied now when `true`, as part of the element's own style.
    fn apply(self, mut element: crate::rx::Element<'b>, style: crate::style::StyleRefinement) -> crate::rx::Element<'b> {
        if self { element.style.refine(&style); }
        element
    }
}

/// What a style's `.when` takes (a component's, a look's, a plain
/// style's): a [`Condition`], or a `bool` applied now. A rule over cells
/// is an element's (`Element::when`): give the component's root a
/// condition, or style an element around it.
#[diagnostic::on_unimplemented(message = "a component's or a style's `.when` takes a `Condition` (a state, a group's state, a preference, a container) or a `bool`", label = "a rule over cells goes on an element's `.when`")]
pub trait StyleWhen {
    #[doc(hidden)]
    fn layer(self, target: &mut crate::style::StyleRefinement, style: crate::style::StyleRefinement);
}

impl<C: Into<Condition>> StyleWhen for C {
    fn layer(self, target: &mut crate::style::StyleRefinement, style: crate::style::StyleRefinement) { target.add_layer(self.into(), style) }
}

impl StyleWhen for bool {
    fn layer(self, target: &mut crate::style::StyleRefinement, style: crate::style::StyleRefinement) { if self { target.refine(&style) } }
}

/// A condition over cells, for `.when`: `rule(move |cx| cx[selected] == id)`.
/// It runs as the element's own rule; the graph's states are cheaper where
/// one says it (`State::Selected`).
pub struct Rule<F>(F);

/// A condition over cells ([`Rule`]).
pub fn rule<'b, F: Fn(&crate::rx::Ctx<'b>) -> bool>(f: F) -> Rule<F> { Rule(f) }

impl<'b, F: Fn(&crate::rx::Ctx<'b>) -> bool + 'b> When<'b> for Rule<F> {
    fn apply(self, element: crate::rx::Element<'b>, style: crate::style::StyleRefinement) -> crate::rx::Element<'b> {
        let holds = self.0;
        element.style_with(move |cx, mut s| { if holds(cx) { s.refine(&style); } s })
    }
}
