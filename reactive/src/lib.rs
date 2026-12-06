//! Lazy, synchronous, borrow-checked fine-grained reactivity.
//!
//! The implementation of `ComptuationEngineDesignDoc.md` §1.1. Nine
//! things to learn, and one combining rule, *a cell is a rule over other
//! cells*:
//!
//! | | |
//! | --- | --- |
//! | [`Cx::input`] | a cell you write: `cx[h] = v`, `cx[h] += 1`, [`Cx::set`] |
//! | [`Cx::derive`] | a cell computed from others, lazily, with equality cutoff |
//! | [`Cx::effect`] | `compute` reads like a derive; `apply` gets the result with `&mut Cx` |
//! | [`Cx::keyed`] | a collection you write, a cell per key |
//! | [`Keyed::iter`], [`Chain`] | a chain over a collection, as `Iterator`: `map`, `filter`, `filter_map`, then `collect` (a collection mapped entry by entry; a change re-runs only its entry), `sum`, `count`, `max`, `min`; returnable, extendable, cloneable into several consumers |
//! | [`Cx::project`] | a derived collection whose rule edits its previous output: selections, groupings |
//! | [`Cx::family`] | a derived cell per key, made on first read, collected when unread |
//! | [`Chain::sort_by`], [`Chain::unordered`] | the chain's order: sorted (O(log n) a change; `first`, `last`, `nth`, `position`, `take(n).collect`), or none (`collect` makes a bag) |
//! | [`Cx::task`] | a future whose output arrives in a transaction, via [`Cx::poll`] |
//!
//! Built on those: [`Cx::writable`] (a derive you may also write, reset
//! when its sources change), [`Cx::on_cleanup`] (undo what an effect's
//! `apply` started), [`Cx::resource`] (the latest output of a future
//! restarted when its source changes, with [`Cx::is_pending`]), and
//! [`Cx::action`] with [`Cx::optimistic`] (a mutation whose optimistic
//! writes show until it and the reloads it asked for have landed).
//!
//! [`root`] runs a graph once; [`App`] keeps one across events. [`Model`](derive@Model)
//! gives each field of a struct its own change tracking, so
//! `cx[app.title()]` re-runs only when the title changes.
//!
//! A primitive is added only when a compiling counterexample shows the
//! others cannot replace it (`tests/counterexamples.rs`). Verus users can
//! prove a program has no cycles (`verus/spec.rs`).
//!
//! ```
//! use craft_reactive::root;
//! root(|cx| {
//!     let count = cx.input(0);
//!     let doubled = cx.derive(|cx| cx[count] * 2);
//!     cx[count] += 1;
//!     assert_eq!(cx[doubled], 2);
//! });
//! ```
//!
//! # What you can rely on
//!
//! Four rules. Each is proved with Verus over a model of the engine's
//! algorithms (`verus/`, run by `verus/check.sh`):
//!
//! 1. **Reads are consistent.** `cx[h]` returns what recomputing every rule
//!    from the current inputs would return. This holds whatever each rule
//!    happened to read, including when what it reads depends on values
//!    (`if cx[flag] { cx[a] } else { cx[b] }`). There are no glitches, and
//!    no stale or half-updated values (`semantics.rs`: `read`,
//!    `clean_is_from_scratch`).
//! 2. **Rules run only when needed.** A rule runs when its cell is first
//!    read. After that it runs only if something it read last time was
//!    written, or recomputed to a different value. A rule whose inputs
//!    recomputed to equal values does not run (`semantics.rs`: `run`'s
//!    precondition). `cx[h] = v` always counts as a write; `cx.set(h, v)`
//!    skips an equal value.
//! 3. **Nothing is missed.** An entry of a `filter_map` whose inputs changed
//!    always re-runs before its value is read (`queue.rs`). Effects are
//!    queued by the same mechanism, and run at the end of the transaction.
//! 4. **Async changes reveal together.** Changes held by one transition
//!    appear at once, and only when every fetch in it has landed, even
//!    when several holds have merged (`holds.rs`).
//!
//! The models leave out per-field aspects, which only narrow what counts
//! as read, and the subscriber index the engine keeps for speed. They also
//! prove the algorithms, not this Rust code. The code is checked on its
//! own with randomized tests against from-scratch references, which also
//! check rule 2 on the engine (`tests/fuzz_*.rs`; `FUZZ_SCALE=50` soaks),
//! and with Miri.
//!
//! # Rules
//!
//! - `cx[h]` reads and returns `&T`. Inside a derive it also records a
//!   dependency.
//! - `cx[h] = v`, `cx[h] += 1` and `cx[h].push(x)` write in place and always
//!   count as a change. `cx.set(h, v)` skips an equal value.
//! - A derived cell is computed once when created, then again only when read
//!   after something it read changed. An equal result does not count as a
//!   change.
//! - `cx.effect(compute, apply)` runs `apply` once, then at the end of
//!   every transaction in which `compute` re-ran to a different result
//!   (an equal one applies nothing). `apply` may write; its writes form the
//!   next round.
//! - A model's field (`#[derive(Model)]`, `cx[app.title]`) is tracked alone: a rule
//!   reading it skips writes to the other fields made through theirs.
//!
//! # Soundness
//!
//! Handles are shared references into the root's storage, `&'s Input<'s, T>`
//! and `&'s Derived<'s, T>`. The cell types carry the root's invariant
//! lifetime `'s`, which cannot escape [`root`]:
//!
//! ```compile_fail
//! let escaped = craft_reactive::root(|cx| cx.input(0));
//! ```
//!
//! A handle of one root cannot be used with another root's context. The
//! brand on the cell type is what stops this: the reference alone is not
//! enough, because the inner root's `'env` may be the outer root's `'s`, and
//! a reference can be shortened:
//!
//! ```compile_fail
//! craft_reactive::root(|a| {
//!     let x = a.input(1);
//!     craft_reactive::root(|b| { let _ = b[x]; });
//! });
//! ```
//!
//! Writes need `&mut Cx`, so a live read blocks them, through any alias:
//!
//! ```compile_fail
//! craft_reactive::root(|cx| {
//!     let tasks = cx.input(vec![1, 2]);
//!     let alias = tasks;
//!     let first = &cx[tasks][0];
//!     cx[alias].clear();
//!     let _ = first;
//! });
//! ```
//!
//! A derived cell receives `&Cx`, so it can neither write nor create:
//!
//! ```compile_fail
//! craft_reactive::root(|cx| {
//!     let count = cx.input(0);
//!     let bad = cx.derive(|cx| { cx[count] += 1; 0 });
//! });
//! ```
//!
//! ```compile_fail
//! craft_reactive::root(|cx| {
//!     let bad = cx.derive(|cx| { cx.input(1); 0 });
//! });
//! ```
//!
//! A value read from a collection blocks writes to it:
//!
//! ```compile_fail
//! craft_reactive::root(|cx| {
//!     let tasks = cx.keyed::<u32, i32>();
//!     cx.insert(tasks, 1, 1);
//!     let first = cx.get(tasks, &1).unwrap();
//!     cx.insert(tasks, 2, 2);
//!     let _ = first;
//! });
//! ```
//!
//! Memos are not writable:
//!
//! ```compile_fail
//! craft_reactive::root(|cx| {
//!     let count = cx.input(0);
//!     let doubled = cx.derive(|cx| cx[count] * 2);
//!     cx[doubled] = 3;
//! });
//! ```
//!
//! The one invariant the `unsafe` code relies on (S4 in the design): a
//! derived cell's value is written only while the derived cell is not clean, and a derived cell
//! leaves the clean state only during a write, which holds `&mut Cx`. Every
//! shared reference to a value is derived from a shared borrow of the
//! context, so none is alive while a derived cell is not clean.

#![no_std]
#![deny(unsafe_op_in_unsafe_fn)]
#![warn(missing_docs)]

// `#[derive(Model)]` names this crate as `::craft_reactive`, here too.
extern crate self as craft_reactive;

extern crate alloc;

mod arena;
mod cell;
mod bindings;
mod chain;
mod measured;
mod edges;
mod scope;
mod table;

use arena::Arena;
pub use scope::{Child, HandlerId, Scope, Scoped};
pub use bindings::{Binding, Bindings};
pub use chain::{Build, ByKey, BySlot, Chain, Collects, Filter, FilterMap, Iter, KeyOrder, Listener, Map, NoOrder, Order, Pipeline, Positional, SortBy, SortedBy, SortedWith, SortWith, Summable, Take, Ties, Unordered, Inspect, Positioned, Multipliable};

/// Declares a struct as a model: `cx.model(value)` makes a cell of it
/// whose fields are handles of their own: `cx[app.title]` reads the title
/// and tracks it alone, `cx[app.count] += 1` marks only `count`, and
/// `cx[app]` is the whole value. A field marked `#[model]` is a model in
/// turn, its fields handles too (`cx[app.editor.wrap]`): writing
/// `app.editor` reaches the readers of each of its fields, writing
/// `app.editor.wrap` only that field's.
///
/// ```
/// use craft_reactive::Model;
///
/// #[derive(PartialEq, Model)]
/// pub struct Editor { pub wrap: bool, pub size: u32 }
///
/// #[derive(PartialEq, Model)]
/// pub struct App { pub title: String, pub count: u32, #[model] pub editor: Editor }
///
/// craft_reactive::root(|cx| {
///     let app = cx.model(App { title: "Tasks".into(), count: 0, editor: Editor { wrap: true, size: 14 } });
///     let title_len = cx.derive(|cx| cx[app.title].len());
///     cx[app.count] += 1;               // marks only `count`
///     cx[app.editor.size] = 16;         // only `editor.size`
///     assert_eq!(cx[title_len], 5);
///     assert_eq!(cx[app].count, 1);     // the whole value
///     assert!(cx[app.editor].wrap);     // a nested model's whole value
/// });
/// ```
///
/// It makes `AppCells` (the handles `cx.model` returns) and `AppMut` (its
/// fields borrowed mutably at once, [`Cx::fields`]). Fields must not be
/// zero-sized (each is named by its offset). Each field is a range of the
/// model's leaves (a nested model's fields counted one each), exact for
/// any number of fields. A model is a struct with named fields and no
/// generics:
///
/// ```compile_fail
/// #[derive(craft_reactive::Model)]
/// pub struct Pair<T> { pub a: T, pub b: T }
/// ```
pub use craft_macros::Model;


use alloc::boxed::Box;
use core::future::Future;
use core::task::{Context, Poll};
use alloc::collections::{btree_map, BTreeMap};
use alloc::vec::Vec;
use core::cell::{RefCell, UnsafeCell};
use core::marker::PhantomData;
use core::ops::{Index, IndexMut};

/// The round limit for sinks writing each other (§11.2).
pub const ROUND_LIMIT: u32 = 64;

type Invariant<'s> = PhantomData<fn(&'s ()) -> &'s ()>;

/// Which part of a value changed or was read (§14): a range of its
/// leaves, `start..end`. A model's field is the range of its leaves (one
/// for a plain field, its own fields' for a nested model), counted from
/// the model's first; a whole value is every leaf. Ranges are exact for
/// any model size: a write reaches the readers whose ranges meet its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Aspects { start: u32, end: u32 }

/// Every aspect: the whole value.
pub const ALL: Aspects = Aspects { start: 0, end: u32::MAX };

impl Aspects {
    /// No aspect: nothing changed.
    pub const NONE: Aspects = Aspects { start: 0, end: 0 };

    /// Leaves `start..end`.
    #[inline]
    pub const fn range(start: u32, end: u32) -> Aspects { Aspects { start, end } }

    /// Whether it holds no leaf.
    #[inline]
    pub const fn is_empty(self) -> bool { self.start >= self.end }

    /// Whether the two share a leaf.
    #[inline]
    pub const fn meets(self, other: Aspects) -> bool {
        self.start < other.end && other.start < self.end && !self.is_empty() && !other.is_empty()
    }

    /// The leaves of both.
    #[inline]
    pub const fn within(self, other: Aspects) -> Aspects {
        let start = if self.start > other.start { self.start } else { other.start };
        let end = if self.end < other.end { self.end } else { other.end };
        Aspects { start, end }
    }

    /// The range covering both, if no leaf lies between them (they meet
    /// or touch): a read of both is then exactly this range.
    #[inline]
    const fn join(self, other: Aspects) -> Option<Aspects> {
        if self.is_empty() { return Some(other); }
        if other.is_empty() { return Some(self); }
        if self.start > other.end || other.start > self.end { return None; }
        let start = if self.start < other.start { self.start } else { other.start };
        let end = if self.end > other.end { self.end } else { other.end };
        Some(Aspects { start, end })
    }
}

/// Runs `f` with a new root context. Outputs still pending when `f`
/// returns are delivered before `root` returns.
///
/// As with `std::thread::scope`, rules and sinks may borrow anything that
/// outlives the call (`'env: 's`), not only `'static` data.
pub fn root<'env, R>(f: impl for<'s> FnOnce(&mut Cx<'s, 'env>) -> R) -> R {
    let mut cx = Cx::new();
    let out = f(&mut cx);
    cx.flush();
    cx.teardown();
    out
}

/// An app's event handler.
type Handler<'s, 'env, E> = Box<dyn FnMut(&mut Cx<'s, 'env>, E) + 's>;

/// A root that lives across events: the host's side of an application.
///
/// `setup` builds the graph and returns the event handler; the app owns
/// both. Each [`App::send`] runs the handler with `&mut Cx` in a
/// transaction. The handles live inside the handler, so they keep the
/// brand: `setup` is generic over it, as in [`root`], and no handle leaves:
///
/// ```compile_fail
/// use craft_reactive::{App, Cx, Input};
/// let leak: std::cell::Cell<Option<&Input<i32>>> = std::cell::Cell::new(None);
/// let app = App::<()>::new(|cx| {
///     leak.set(Some(cx.input(0)));
///     Box::new(|_: &mut Cx<'_, '_>, ()| {})
/// });
/// ```
pub struct App<'env, E> {
    // Dropped before the context that owns its handles' storage.
    handler: Option<Handler<'env, 'env, E>>,
    cx: Cx<'env, 'env>,
}

impl<'env, E> App<'env, E> {
    /// Builds the graph and the event handler.
    pub fn new(setup: impl for<'s> FnOnce(&mut Cx<'s, 'env>) -> Box<dyn FnMut(&mut Cx<'s, 'env>, E) + 's>) -> Self {
        let mut cx = Cx::new();
        // The brand is `'env` inside the app. `setup` is generic over it, so
        // no handle can be stored anywhere whose type names it, or used with
        // another context.
        let handler = cx.transaction(|cx| setup(cx));
        App { handler: Some(handler), cx }
    }

    /// Handles an event in a transaction; outputs are delivered at its end.
    pub fn send(&mut self, event: E) {
        let mut handler = self.handler.take().expect("`send` is not re-entered");
        self.cx.transaction(|cx| handler(cx, event));
        self.handler = Some(handler);
    }

    /// Polls the app's tasks ([`Cx::poll`]); whether any remain.
    pub fn poll(&mut self, waker: &mut Context<'_>) -> bool {
        self.cx.poll(waker)
    }

    /// Takes the diagnostics reported so far.
    pub fn take_diagnostics(&mut self) -> Vec<Diagnostic> {
        self.cx.take_diagnostics()
    }
}

impl<'env, E> Drop for App<'env, E> {
    fn drop(&mut self) {
        // Cleanups run while the handler, and what it owns, still exists.
        self.cx.teardown();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mark {
    Clean,
    Check,
    Dirty,
    Computing,
}

#[derive(Clone, Copy)]
enum Kind<'s, 'env> {
    Input,
    Derived(*const (dyn Recompute<'s, 'env> + 's)),
    Output(usize),
    /// Freed; on the free list.
    Free,
}

/// A node's kind, as [`Kind`] says it, in 16 bytes: its tag lives in
/// the node beside the mark, the payload here (a derived cell's rule, an
/// output's index).
#[derive(Clone, Copy)]
union KindPayload<'s, 'env> {
    rule: *const (dyn Recompute<'s, 'env> + 's),
    index: usize,
    none: (),
}

const KIND_INPUT: u8 = 0;
const KIND_DERIVED: u8 = 1;
const KIND_OUTPUT: u8 = 2;
const KIND_FREE: u8 = 3;

/// Two to a cache line, never across two.
#[repr(align(32))]
struct Node {
    mark: Mark,
    /// Which [`Kind`] (`KIND_*`): read and set through `Graph::kind` and
    /// `Graph::set_kind`.
    tag: u8,
    /// Its [`Rule`] in `Graph::rules`, once it has run (a derived cell or
    /// an output); `NO_RULE` for a plain cell, which never does.
    rule: u32,
    /// Transition state: `PENDING`, `LOADING`, `WAITING` (see [`Hold`]),
    /// from what the last run read.
    hold: u8,
    /// `FINAL`: the value has been final once, so a pending run that
    /// overwrites it keeps a copy first (a cell loading since its creation
    /// has nothing to keep). `MAPPED`: a [`Chain::collect`] entry, whose
    /// projection is its rule part's `owner`.
    bits: u8,
    /// Readers (two in the node, more on the heap).
    subscribers: edges::Edges<u32, 2>,
    /// The last run that read this node: its number, and where the read
    /// is in the reader's sources. Makes repeated reads O(1). A run's
    /// number names it (a nested run has a later one), so the reader is
    /// not kept; a hit is checked against that source.
    stamp: (u32, u32),
}

const FINAL: u8 = 1;
const MAPPED: u8 = 2;

impl Node {
    /// Whether it is a derived cell (one that may need a refresh).
    #[inline]
    fn is_derived(&self) -> bool { self.tag == KIND_DERIVED }
}

/// What a node that runs (a derived cell, an output) has beyond a plain
/// cell: what it read last run, in order, with the aspects of each (one
/// in place), and its rule or output index. Kept apart so a plain cell,
/// most of a graph's nodes, does not carry them.
struct Rule<'s, 'env> {
    sources: edges::Edges<(u32, Aspects), 1>,
    payload: KindPayload<'s, 'env>,
    /// For a [`Chain::collect`] entry (`MAPPED`), its projection's index in
    /// `Graph::maps`: marking the entry queues it there. Else `NO_OWNER`.
    owner: u32,
    /// For such an entry, its source slot: its rule is the projection's,
    /// shared by every entry ([`MapEntries`]).
    slot: u32,
}

const NO_RULE: u32 = u32::MAX;

/// A run's reader while its entry has no node yet ([`Cx::run_lazy`]): the
/// entry gets one at its first read of a cell ([`Graph::materialize`]).
const LAZY: u32 = u32::MAX - 1;

/// A rule part with no sources that no node owns: a lazy run's until it
/// reads (`Graph::rules[0]`, made with the graph).
const EMPTY_RULE: u32 = 0;

trait Recompute<'s, 'env> {
    /// Runs the derived cell's function and stores its result; the aspects
    /// that changed (none if equal).
    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects;

    /// Unlinks this cell if it is collectable (a family member) and returns
    /// its allocations, which the caller frees once this call has returned:
    /// freeing them inside it would free `self` under a live `&self`.
    ///
    /// # Safety
    /// Called only through `&mut Cx`, for a node nothing reads.
    unsafe fn dispose(&self) -> Option<[Owned; 2]> { None }

    /// Its concrete type's name: which code made it ([`Cx::__census`]).
    fn site(&self) -> &'static str { core::any::type_name::<Self>() }

    /// Whether what node `node` holds equals its rule recomputed from the
    /// current values, with no run and no write ([`Cx::__audit`]); `None`
    /// for a rule that cannot say (one whose output is not a value it
    /// keeps).
    fn audit(&self, _cx: &Cx<'s, 'env>, _node: u32) -> Option<bool> { None }
}

/// A rule whose value differs from its recomputation ([`Cx::__audit`]):
/// it read something untracked, or is not deterministic.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct Mismatch {
    /// The rule's type: which code made it.
    pub site: &'static str,
}

/// What a computation read ([`Cx::trace`], [`Cx::dependencies`]): the
/// cells, in the order first read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trace { nodes: Vec<u32> }

impl Trace {
    /// Whether it read `cell`.
    pub fn reads<'s, H: Read<'s> + ?Sized>(&self, cell: &H) -> bool { self.nodes.contains(&cell.node()) }
    /// How many cells it read.
    pub fn len(&self) -> usize { self.nodes.len() }
    /// Whether it read none.
    pub fn is_empty(&self) -> bool { self.nodes.is_empty() }
}

/// The graph's live nodes by kind, and its derived cells grouped by the
/// type of their rule: cells whose rules share a type run the same code,
/// the candidates for a column family (FAMILIES.md, step 0).
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct Census {
    /// Plain cells: inputs and collection entries read by a rule.
    pub inputs: usize,
    pub outputs: usize,
    pub derived: Vec<(&'static str, usize)>,
}

type Sink<'s, 'env> = Box<dyn FnMut(&mut Cx<'s, 'env>) + 's>;
type PollFn<'s, 'env> = Box<dyn FnMut(&mut Context<'_>) -> Poll<Deliver<'s, 'env>> + 's>;

struct OutputNode<'s, 'env> {
    node: u32,
    sources: Vec<u32>,
    run: Option<Sink<'s, 'env>>,
    removed: bool,
    /// Registered by the last `apply` ([`Cx::on_cleanup`]); run before the
    /// next, on dispose, and at teardown.
    cleanups: Vec<Cleanup<'s, 'env>>,
    /// A resource's fetcher: delivered first in each round, so that the
    /// holds it starts are in place before other effects look.
    first: bool,
    /// The compute's allocation, freed on dispose.
    compute: Option<Owned>,
    /// How many effects this slot has held: a stale [`Effect`] does not
    /// dispose the slot's next effect.
    generation: u32,
    /// When it was made, counting effects: a round delivers in this order,
    /// so an effect runs before those made in the scopes its `apply` makes
    /// (an owner before what it may dispose). Slots are reused, so the
    /// slot's index does not give this order.
    made: u64,
}

type Cleanup<'s, 'env> = Box<dyn FnOnce(&mut Cx<'s, 'env>) + 's>;

/// An effect, to stop with [`Cx::dispose`].
#[derive(Clone, Copy)]
pub struct Effect<'s> {
    index: usize,
    generation: u32,
    _brand: Invariant<'s>,
}

/// Async work that keeps an action open ([`Cx::join_action`]): plain data,
/// to hand back to [`Cx::leave_action`] once.
#[derive(Debug)]
pub struct Joined(u32);

/// An action started by [`Cx::action`], to stop with [`Cx::cancel_action`].
#[derive(Clone, Copy)]
pub struct Action<'s> {
    task: Task<'s>,
    group: u32,
}

/// Work started by [`Cx::task`], to stop with [`Cx::cancel`].
#[derive(Clone, Copy)]
pub struct Task<'s> {
    index: usize,
    generation: u32,
    _brand: Invariant<'s>,
}

type Deliver<'s, 'env> = Box<dyn FnOnce(&mut Cx<'s, 'env>) + 's>;

/// A future or a re-arming source; ready, it hands back what to run with
/// `&mut Cx`.
struct TaskSlot<'s, 'env> {
    poll: PollFn<'s, 'env>,
    once: bool,
}

/// A run's progress through its cell's previous sources. Reads usually
/// repeat in the same order: while they do, the run only advances `cursor`
/// over the source list, kept in place. At the first read that differs, the
/// unread rest moves to `tail`, and new reads are appended and checked
/// against it.
struct Run {
    /// The running cell, and this run's number (`Graph::epoch` when it
    /// began): a read stamps the read cell with it.
    reader: u32,
    epoch: u32,
    /// The running cell's rule part in `Graph::rules`, where its reads go.
    rule: u32,
    cursor: u32,
    tail: Option<Vec<(u32, Aspects)>>,
    /// The transition state of what was read so far, and its hold group.
    hold: u8,
    group: u32,
}

/// Adds a read of `aspects` to a source's range: joined when no leaf lies
/// between them, else kept beside it in the rule's extra ranges.
#[inline]
fn join_read(extra: &mut BTreeMap<u32, Vec<(u32, Aspects)>>, rule: u32, source: &mut (u32, Aspects), aspects: Aspects) {
    match source.1.join(aspects) {
        Some(joined) => source.1 = joined,
        None => join_extra(extra, rule, source.0, aspects),
    }
}

#[cold]
fn join_extra(extra: &mut BTreeMap<u32, Vec<(u32, Aspects)>>, rule: u32, id: u32, aspects: Aspects) {
    let ranges = extra.entry(rule).or_default();
    for range in ranges.iter_mut().filter(|r| r.0 == id) {
        if let Some(joined) = range.1.join(aspects) { range.1 = joined; return; }
    }
    ranges.push((id, aspects));
}

/// Transition state bits. As in Solid 2.0:
/// - `PENDING`: the value is the committed answer to an old question; a new
///   one is in a hold that has not committed ([`Cx::is_pending`]).
/// - `LOADING`: there is no committed answer yet (Solid's "not ready").
/// - `WAITING`: a question is in flight, unanswered: a fetch that reads it
///   waits rather than ask with a stale key.
struct Hold;
impl Hold {
    const PENDING: u8 = 1;
    const LOADING: u8 = 2;
    const WAITING: u8 = 4;
}

/// A hold: the changes that reveal together. Merged (union-find) when one
/// run reads two; committed when no fetch in it is in flight.
struct HoldGroup {
    parent: u32,
    in_flight: u32,
    /// Inputs whose writes started it: held, their readers pending.
    inputs: Vec<u32>,
    /// Resource signal nodes, written at commit.
    resources: Vec<u32>,
    done: bool,
}

/// Something the engine reports instead of panicking or looping.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Diagnostic {
    /// Sinks kept writing each other's sources for [`ROUND_LIMIT`]
    /// rounds; the remaining deliveries were dropped.
    RoundLimit {
        /// Outputs still pending when the limit was reached.
        outputs: Vec<u32>,
    },
}

struct Graph<'s, 'env> {
    nodes: table::Table<Node>,
    /// The running cell and its run's epoch.
    /// The last run's number. The running cell is the top of `runs`.
    epoch: u32,
    /// Per running cell (innermost last), how far its reads have matched
    /// its previous sources, in order; and spare buffers.
    runs: Vec<Run>,
    pool: Vec<Vec<(u32, Aspects)>>,
    pending: Vec<usize>,
    /// Reused by `write`, so steady-state writes do not allocate.
    work: Vec<u32>,
    /// The cells being checked, depth first, and how far through each
    /// one's sources ([`Cx::refresh_stale`]); nested refreshes stack above.
    checks: Vec<(u32, u32)>,
    /// Freed node ids, reused.
    free: Vec<u32>,
    /// Where each derived cell and effect was made, by node id: named in a
    /// cycle's panic. Debug builds only.
    #[cfg(debug_assertions)]
    made: Vec<Option<&'static core::panic::Location<'static>>>,
    /// The cells being brought up to date, outermost first: checked or
    /// running. A cycle's panic names the loop from it. Debug builds only.
    #[cfg(debug_assertions)]
    path: Vec<u32>,
    /// The rule parts of nodes that run ([`Rule`]), and freed ones to reuse.
    rules: table::Table<Rule<'s, 'env>>,
    /// Per lazy run (innermost last), what its entry's node is made of if
    /// it reads: the rule computing it, its projection's slot in `maps`,
    /// and its source slot.
    lazies: Vec<(*const (dyn Recompute<'s, 'env> + 's), u32, u32)>,
    free_rules: Vec<u32>,
    /// Per rule, the ranges it read this run beyond each source's own
    /// range, where no leaf lies between them would join them (a rule
    /// that read `app.title` and `app.count` with `app.tags` between):
    /// one edge per source stays, and these keep the read exact. Most
    /// rules read one range of a cell and are never here.
    extra: BTreeMap<u32, Vec<(u32, Aspects)>>,
    /// Cells that may have lost their last reader: collected at the end of
    /// the outermost transaction if they are family members.
    orphans: Vec<u32>,
    diagnostics: Vec<Diagnostic>,
    /// Per [`Chain::collect`] projection, its driver and the entries marked
    /// since it last ran: the driver re-runs those, not every entry.
    maps: Vec<(u32, Vec<u32>)>,
    /// Slots of `maps` whose projection a scope freed, to reuse.
    free_maps: Vec<u32>,
    /// Transitions: per pending node whose value a pending run replaced,
    /// its last final value, which reads outside rules see until the node
    /// is final again. For a collection key, the key's `Option<V>`.
    held: BTreeMap<u32, Owned>,
    /// Hold groups (index 0 unused: "none").
    groups: Vec<HoldGroup>,
    /// The group of each pending or loading node.
    node_group: BTreeMap<u32, u32>,
    /// Groups whose last fetch landed, to commit at the end of the flush.
    ready: Vec<u32>,
    /// Inputs written since the last flush, once any resource exists: a new
    /// question holds the ones it depends on.
    written: Vec<u32>,
    log_writes: bool,
    /// While [`Cx::trace`] runs: the cells read outside any rule.
    probe: Option<Vec<u32>>,
}

const NO_OWNER: u32 = u32::MAX;

/// A collection entry with no graph node yet ([`Slot::node`]).
const NO_NODE: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Owned {
    ptr: *mut u8,
    drop: unsafe fn(*mut u8),
}

/// The `Owned` of a boxed `X`, for a type that cannot be named.
fn owned_box<X>(ptr: *mut X) -> Owned { Owned { ptr: ptr as *mut u8, drop: drop_box::<X> } }

unsafe fn drop_box<X>(ptr: *mut u8) {
    // SAFETY: `ptr` came from `Box::<X>::into_raw` in `Cx::alloc`, and is
    // dropped exactly once, by `Cx::drop`.
    drop(unsafe { Box::from_raw(ptr as *mut X) });
}

/// The permission to read and write a root's values.
///
/// `&mut Cx` writes and creates, and its reads are untracked: setup, event
/// handlers, sinks. `&Cx` only reads; inside a derived cell, its reads are
/// tracked.
pub struct Cx<'s, 'env: 's> {
    graph: cell::GraphCell<Graph<'s, 'env>>,
    /// A `RefCell` because a resource replaces its future while refreshing.
    tasks: RefCell<Vec<Option<TaskSlot<'s, 'env>>>>,
    outputs: Vec<OutputNode<'s, 'env>>,
    owned: Arena,
    /// The other half of `Graph::pending` during delivery.
    spare: Vec<usize>,
    depth: u32,
    flushing: bool,
    /// The effect whose `apply` is running, which `on_cleanup` attaches to.
    applying: Option<usize>,
    /// Cleanups registered outside any `apply`: run at teardown.
    root_cleanups: Vec<Cleanup<'s, 'env>>,
    /// Per task slot, how many tasks it has held: a stale [`Task`] does not
    /// cancel the slot's next task.
    generations: Vec<u32>,
    /// Disposed effects' slots, reused.
    free_outputs: Vec<usize>,
    /// Effects made so far: the next one's [`OutputNode::made`].
    effects_made: u64,
    /// Binding families ([`Cx::bindings`]): their queued slots are
    /// delivered once the effects have settled ([`Cx::flush`]).
    families: Vec<*const (dyn bindings::Flush<'s, 'env> + 's)>,
    /// Each resource's node and reload counter, for `reset`.
    resources: Vec<(u32, &'s Input<'s, u64>)>,
    /// Child scopes ([`Cx::scope`]), the free ones' indices, the ones that
    /// ended and wait to be freed, and the ones being built, innermost last.
    scopes: Vec<scope::ScopeRec<'s, 'env>>,
    free_scopes: Vec<u32>,
    doomed: Vec<u32>,
    building: Vec<u32>,
    /// Handlers ([`Scoped::handler`]): slots by index, the free ones.
    handlers: Vec<scope::HandlerSlot<'s, 'env>>,
    free_handlers: Vec<u32>,
    /// The hold of the action whose `start` or `done` is running (0: none):
    /// optimistic writes and reloads made there join it ([`Cx::action`]).
    action: u32,
    /// Optimistic writes, each undone when its action's hold commits: the
    /// hold, the cell's node, and the undo.
    overlays: Vec<(u32, u32, Revert<'s, 'env>)>,
    /// Optimistic writes made outside any action: undone when their
    /// transaction ends.
    reverts: Vec<(u32, Revert<'s, 'env>)>,
    _brand: Invariant<'s>,
    _env: PhantomData<&'env ()>,
}

/// Undoes one optimistic write.
type Revert<'s, 'env> = Box<dyn FnOnce(&mut Cx<'s, 'env>) + 's>;

/// A cell that shows its source, or what an action wrote to it while the
/// action runs, as Solid 2.0's `createOptimistic` ([`Cx::optimistic`]).
/// Handed out as `&'s Optimistic<T>`; read it like any cell, write it with
/// [`Cx::set_optimistic`].
pub struct Optimistic<'s, T> {
    overlay: &'s Input<'s, Option<T>>,
    view: &'s Derived<'s, T>,
    /// The action whose write it shows (0 for one made outside actions):
    /// only that action's end undoes it.
    by: core::cell::Cell<u32>,
}

impl<'s, T> Read<'s> for Optimistic<'s, T> {
    type Value = T;
    fn node(&self) -> u32 { self.view.id }
    fn value_ptr(&self) -> *const T { self.view.value.get() }
    fn held_ptr(&self, held: *const u8) -> *const T { held as *const T }
}

/// A cell you write. Handed out as `&'s Input<T>`.
pub struct Input<'s, T> {
    id: u32,
    value: UnsafeCell<T>,
    _brand: Invariant<'s>,
}

/// A cached value computed from other cells. Handed out as `&'s Derived<T>`.
pub struct Derived<'s, T> {
    id: u32,
    value: UnsafeCell<T>,
    _brand: Invariant<'s>,
}

/// A derived cell you may also write, as Solid's writable memo: a write
/// holds until something the rule read changes, and then the rule's result
/// replaces it. Handed out as `&'s Writable<T>`. For a value seeded from
/// another and edited locally, reset when the other changes: an edit field
/// showing a prop.
#[repr(transparent)]
pub struct Writable<'s, T>(Derived<'s, T>);

/// A derived cell and its rule, in one allocation: the handle points at
/// `cell`, the graph's node at the whole.
struct Compute<'s, T, F> {
    cell: Derived<'s, T>,
    f: F,
}

impl<'s, 'env, T: PartialEq, F: Fn(&Cx<'s, 'env>) -> T> Recompute<'s, 'env> for Compute<'s, T, F> {
    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects {
        let new = (self.f)(cx);
        // SAFETY: the derived cell is computing, so it is not clean, and by
        // S4 no shared reference to its value is alive: a read of a computing
        // cell (a cycle) panics instead of handing one out.
        let value = unsafe { &mut *self.cell.value.get() };
        if *value == new { Aspects::NONE } else { cx.store(value, new); ALL }
    }

    fn audit(&self, cx: &Cx<'s, 'env>, _: u32) -> Option<bool> {
        let new = (self.f)(cx);
        // SAFETY: audited only while clean: no mutable reference is alive.
        Some(new == *unsafe { &*self.cell.value.get() })
    }
}

/// A derived cell whose rule edits its value in place and says whether it
/// changed ([`Cx::derive_in_place`]).
struct ComputeInPlace<'s, T, F> {
    cell: Derived<'s, T>,
    f: F,
}

impl<'s, 'env, T: Clone, F: Fn(&Cx<'s, 'env>, &mut T) -> bool> Recompute<'s, 'env> for ComputeInPlace<'s, T, F> {
    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects {
        // SAFETY: as in `Compute::recompute`: the cell is computing, so no
        // shared reference to its value is alive (S4).
        let value = unsafe { &mut *self.cell.value.get() };
        let pending = cx.graph.borrow().runs.last().is_some_and(|run| run.hold & Hold::PENDING != 0);
        if !pending { return if (self.f)(cx, value) { ALL } else { Aspects::NONE }; }
        // A pending run edits a copy, which `store` swaps in, keeping the
        // final value for reads outside rules.
        let mut next = value.clone();
        if (self.f)(cx, &mut next) { cx.store(value, next); ALL } else { Aspects::NONE }
    }

    fn audit(&self, cx: &Cx<'s, 'env>, _: u32) -> Option<bool> {
        // An in-place rule says whether it changed its value: on a copy of a
        // consistent one, it changes nothing.
        // SAFETY: as in `Compute::audit`.
        let mut copy = unsafe { &*self.cell.value.get() }.clone();
        Some(!(self.f)(cx, &mut copy))
    }
}

/// An effect's compute: always counts as changed, and leaves its result
/// for the effect's `apply`.
/// Pops a cell off the debug path (`Graph::path`) as its refresh ends,
/// panicking or not.
#[cfg(debug_assertions)]
struct PathEntry<'a, 's, 'env>(&'a cell::GraphCell<Graph<'s, 'env>>);

#[cfg(debug_assertions)]
impl Drop for PathEntry<'_, '_, '_> {
    fn drop(&mut self) {
        if let Ok(mut graph) = self.0.try_borrow_mut() { graph.path.pop(); }
    }
}

/// A check's part of `Graph::checks` (and in a debug build of
/// `Graph::path`), cut back when the check ends: by a rule's panic, the
/// entries it pushed are left for an outer check to step over.
struct CheckStack<'a, 's, 'env> { graph: &'a cell::GraphCell<Graph<'s, 'env>>, base: usize }

impl Drop for CheckStack<'_, '_, '_> {
    #[inline]
    fn drop(&mut self) {
        if let Ok(mut graph) = self.graph.try_borrow_mut() && graph.checks.len() > self.base {
            #[cfg(debug_assertions)]
            { let extra = graph.checks.len() - self.base; let keep = graph.path.len().saturating_sub(extra); graph.path.truncate(keep); }
            graph.checks.truncate(self.base);
        }
    }
}

/// A run's guard: if its rule panics, the cell keeps its previous value
/// and is left dirty, so the next read runs it again (§18).
struct Unwind<'a, 's, 'env> { graph: &'a cell::GraphCell<Graph<'s, 'env>>, id: u32, done: bool }

impl Drop for Unwind<'_, '_, '_> {
    fn drop(&mut self) {
        if self.done { return; }
        if let Ok(mut graph) = self.graph.try_borrow_mut() {
            let state = graph.end_run(self.id);
            graph.settle(self.id, state);
            graph.nodes[self.id as usize].mark = Mark::Dirty;
        }
    }
}

struct EffectCompute<T, F> {
    /// The result waiting for `apply`.
    value: UnsafeCell<Option<T>>,
    /// The last result computed: an equal one is no change, and `apply`
    /// does not run for it.
    last: UnsafeCell<Option<T>>,
    compute: F,
}

impl<'s, 'env, T: PartialEq + Clone, F: Fn(&Cx<'s, 'env>) -> T> Recompute<'s, 'env> for EffectCompute<T, F> {
    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects {
        let value = (self.compute)(cx);
        // SAFETY: only `apply`, under `&mut Cx`, otherwise touches the
        // slots, and never while this runs.
        let last = unsafe { &mut *self.last.get() };
        if last.as_ref() == Some(&value) { return Aspects::NONE; }
        *last = Some(value.clone());
        unsafe { *self.value.get() = Some(value) };
        ALL
    }

    fn audit(&self, cx: &Cx<'s, 'env>, _: u32) -> Option<bool> {
        let value = (self.compute)(cx);
        // SAFETY: only a run or `apply` (under `&mut Cx`) writes `last`.
        Some(unsafe { &*self.last.get() }.as_ref() == Some(&value))
    }
}

/// A cell that can be read: [`Input`] or [`Derived`].
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a reactive handle (as `cx[..]`'s index, it must be one)",
    label = "not a cell, a model field or an entry",
    note = "an index is a handle made by `cx.input`, `cx.derive`, `cx.writable`, `cx.model` (or one of its fields) or `cx.entry`"
)]
pub trait Read<'s> {
    /// The value read.
    type Value: ?Sized;
    #[doc(hidden)]
    fn node(&self) -> u32;
    #[doc(hidden)]
    fn value_ptr(&self) -> *const Self::Value;
    /// This handle's view of a held copy of its cell's value.
    #[doc(hidden)]
    fn held_ptr(&self, held: *const u8) -> *const Self::Value { let _ = held; self.value_ptr() }
    /// What a read outside rules sees while the cell is in a transition, if
    /// the handle keeps its committed value itself.
    #[doc(hidden)]
    fn outside_ptr(&self) -> Option<*const Self::Value> { None }
    /// The aspects this handle reads and writes: every aspect, or one
    /// field's.
    #[doc(hidden)]
    fn aspects(&self) -> Aspects { ALL }
    /// Where this handle's value's own leaves start: 0 for a cell, a
    /// field's first bit for a field (a nested model's fields number from
    /// there).
    #[doc(hidden)]
    fn aspect_base(&self) -> u32 { 0 }
}

/// One field of a model: which field, its type, and its leaves.
/// Implemented by `#[derive(Model)]`.
pub trait FieldOf<M> {
    /// The field's type.
    type Value;
    /// The field's first leaf, counted from its model's first.
    const START: u32;
    /// How many bits it spans: 1, or a nested model's [`Model::LEAVES`].
    const WIDTH: u32;
    /// A pointer to the field of the model behind `model`.
    ///
    /// # Safety
    /// `model` must point to a live `M`.
    unsafe fn project(model: *mut M) -> *mut Self::Value;
}

/// The leaves `start..start + width`.
#[doc(hidden)]
pub const fn __aspect_range(start: u32, width: u32) -> Aspects {
    Aspects::range(start, start.saturating_add(width))
}

/// A field projection of a cell, `&'s Field<Input<App>, Title>`: reads and
/// writes one field, and tracks only its aspects. Made by `#[derive(Model)]`'s
/// cells (`cx.model(value)`) or [`field_of`].
#[repr(transparent)]
pub struct Field<C, F> {
    cell: C,
    _field: PhantomData<fn() -> F>,
}

impl<'s, T, C: Read<'s, Value = T>, F: FieldOf<T>> Read<'s> for Field<C, F> {
    type Value = F::Value;
    fn node(&self) -> u32 { self.cell.node() }
    fn value_ptr(&self) -> *const F::Value {
        // SAFETY: the cell's value is live as long as the cell.
        unsafe { F::project(self.cell.value_ptr() as *mut T) }
    }
    fn held_ptr(&self, held: *const u8) -> *const F::Value {
        // SAFETY: a held copy of the cell's value is live while it is held.
        unsafe { F::project(self.cell.held_ptr(held) as *mut T) }
    }
    fn aspects(&self) -> Aspects { __aspect_range(Read::aspect_base(self), F::WIDTH) }
    fn aspect_base(&self) -> u32 { Read::aspect_base(&self.cell) + F::START }
}

impl<'s, T, C: Write<'s, Value = T>, F: FieldOf<T>> Write<'s> for Field<C, F> {
    const DERIVED: bool = C::DERIVED;
    fn value_mut(&self) -> *mut F::Value {
        // SAFETY: as in `value_ptr`.
        unsafe { F::project(self.cell.value_mut()) }
    }
}

/// `cell`'s field `F`: a projection reading and writing that field alone.
pub fn field_of<C, F>(cell: &C) -> &Field<C, F> {
    // SAFETY: `Field` is `repr(transparent)` over the cell.
    unsafe { &*(cell as *const C as *const Field<C, F>) }
}

impl<'s, T> Input<'s, T> {
    /// A projection reading and writing one field.
    pub fn field<F: FieldOf<T>>(&self) -> &Field<Self, F> { field_of(self) }
}

/// A field of a place that is not a cell, as a place: a collection entry's
/// field (`note.title` of `cx.entry(notes, id)`). Reads track, and writes
/// mark, that field's aspects of the entry alone.
#[repr(transparent)]
pub struct Part<P, F> {
    place: P,
    _field: PhantomData<fn() -> F>,
}


impl<'s, T: 's, P: Place<'s, Value = T>, F: FieldOf<T>> Place<'s> for Part<P, F> {
    type Value = F::Value;
    fn read_in<'a, 'env>(&self, cx: &'a Cx<'s, 'env>) -> &'a F::Value { self.read_aspects(cx, __aspect_range(Place::aspect_base(self), F::WIDTH)) }
    fn read_aspects<'a, 'env>(&self, cx: &'a Cx<'s, 'env>, aspects: Aspects) -> &'a F::Value {
        let whole: *const T = self.place.read_aspects(cx, aspects);
        // SAFETY: `whole` is a live `T` for `'a` (as the place's read).
        unsafe { &*F::project(whole as *mut T) }
    }
    fn aspect_base(&self) -> u32 { Place::aspect_base(&self.place) + F::START }
}

impl<'s, T: 's, P: PlaceMut<'s, Value = T>, F: FieldOf<T>> PlaceMut<'s> for Part<P, F> {
    fn write_in<'a, 'env>(&self, cx: &'a mut Cx<'s, 'env>) -> &'a mut F::Value { self.write_aspects(cx, __aspect_range(Place::aspect_base(self), F::WIDTH)) }
    fn write_aspects<'a, 'env>(&self, cx: &'a mut Cx<'s, 'env>, aspects: Aspects) -> &'a mut F::Value {
        let whole: *mut T = self.place.write_aspects(cx, aspects);
        // SAFETY: as in `read_aspects`, borrowed exclusively.
        unsafe { &mut *F::project(whole) }
    }
}

/// A handle whose fields can be projected: a cell's into [`Field`]s, a
/// place's (a collection entry) into [`Part`]s. Each projection is the
/// handle itself seen as its field (both are `repr(transparent)`), so it
/// costs nothing and needs no storage. `#[derive(Model)]`'s cells are built over
/// either.
pub trait Project {
    /// This handle's field `F`.
    type Proj<F>: Project;
    /// Its field `F`.
    fn project<F>(&self) -> &Self::Proj<F>;
}

impl<'s, T> Project for Input<'s, T> {
    type Proj<F> = Field<Self, F>;
    fn project<F>(&self) -> &Field<Self, F> { field_of(self) }
}

impl<C, G> Project for Field<C, G> {
    type Proj<F> = Field<Self, F>;
    fn project<F>(&self) -> &Field<Self, F> { field_of(self) }
}

impl<'h, 's, K, V> Project for Entry<'h, 's, K, V> {
    type Proj<F> = Part<Self, F>;
    fn project<F>(&self) -> &Part<Self, F> {
        // SAFETY: `Part` is `repr(transparent)` over the place.
        unsafe { &*(self as *const Self as *const Part<Self, F>) }
    }
}

impl<P, G> Project for Part<P, G> {
    type Proj<F> = Part<Self, F>;
    fn project<F>(&self) -> &Part<Self, F> {
        // SAFETY: as above.
        unsafe { &*(self as *const Self as *const Part<Self, F>) }
    }
}

/// Marks a model's field: `FieldAt<App, OFFSET>`, the field at `OFFSET`.
pub struct FieldAt<M, const OFFSET: usize>(PhantomData<fn() -> M>);

/// The first leaf of the field at `offset`: the widths of the fields
/// declared before it.
#[doc(hidden)]
pub const fn __start_of(offsets: &[usize], widths: &[u32], offset: usize) -> u32 {
    let (mut i, mut start) = (0, 0);
    while i < offsets.len() {
        if offsets[i] == offset { return start; }
        start += widths[i];
        i += 1;
    }
    panic!("not a field")
}

#[doc(hidden)]
pub const fn __sum(widths: &[u32]) -> u32 {
    let (mut i, mut sum) = (0, 0);
    while i < widths.len() { sum += widths[i]; i += 1; }
    sum
}

/// Which key is chosen, as Solid's `createSelector`: `selected.is(cx, &id)`
/// in each of a list's rows, and when the choice moves only the rows of
/// the old and the new key run again, not every row. Made with
/// [`Cx::which`] or [`Scoped::which`](crate::Scoped::which).
///
/// A row reading `is(key)` reads a node of its key's own, made the first
/// time a rule asks about that key (by its 32-bit hash: only keys whose
/// hashes collide wake each other, and compare again to find nothing
/// changed). A new choice marks two keys' nodes, so it costs the same
/// with ten rows or ten thousand.
pub struct Which<'h, 's, K> { chosen: &'h Input<'s, K>, keys: &'h WhichKeys }

/// A [`Which`]'s per-key nodes, by key hash.
pub(crate) struct WhichKeys { nodes: RefCell<BTreeMap<u32, u32>> }

impl WhichKeys {
    pub(crate) fn new() -> Self { WhichKeys { nodes: RefCell::new(BTreeMap::new()) } }

    /// The node of the key with hash `hash`, made the first time.
    fn node(&self, cx: &Cx<'_, '_>, hash: u32) -> u32 {
        if let Some(&node) = self.nodes.borrow().get(&hash) { return node; }
        let node = cx.new_node();
        self.nodes.borrow_mut().insert(hash, node);
        node
    }
}

impl OwnedNodes for WhichKeys {
    fn owned_nodes(&self) -> Vec<u32> { self.nodes.borrow().values().copied().collect() }
}

impl<K> Clone for Which<'_, '_, K> { fn clone(&self) -> Self { *self } }
impl<K> Copy for Which<'_, '_, K> {}

impl<'h, 's, K: PartialEq + core::hash::Hash> Which<'h, 's, K> {
    /// Whether `key` is the one chosen; in a rule, it runs again when
    /// `key` becomes or stops being chosen.
    pub fn is(&self, cx: &Cx<'s, '_>, key: &K) -> bool {
        // In a rule: the key's node, and the choice's transition state
        // without an edge (an edge would put every row in one list).
        if !cx.graph.borrow().runs.is_empty() {
            let node = self.keys.node(cx, key_hash(key));
            cx.track(node, ALL);
            cx.track_hold_of(self.chosen.node());
        }
        cx.read(self.chosen, false) == key
    }
    /// The chosen key; in a rule, it runs again whenever the choice moves.
    pub fn get<'a>(&self, cx: &'a Cx<'s, '_>) -> &'a K { cx.read(self.chosen, true) }
}

/// A [`Which`] key's 32-bit hash: two keys share a node only if these
/// collide.
fn key_hash<K: core::hash::Hash + ?Sized>(key: &K) -> u32 {
    // FNV-1a: small, and spreads small integer keys over the bits.
    struct Fnv(u64);
    impl core::hash::Hasher for Fnv {
        fn finish(&self) -> u64 { self.0 }
        fn write(&mut self, bytes: &[u8]) { for b in bytes { self.0 = (self.0 ^ *b as u64).wrapping_mul(0x100_0000_01b3); } }
    }
    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    key.hash(&mut h);
    let h = core::hash::Hasher::finish(&h);
    (h ^ (h >> 32)) as u32
}

/// The effect a [`Which`] runs: the new choice, marking the old key's
/// node and the new key's.
fn choose<'s, K: PartialEq + core::hash::Hash>(cx: &mut Cx<'s, '_>, chosen: &Input<'s, K>, keys: &WhichKeys, new: K) {
    let old = cx.read(chosen, false);
    if *old == new { return; }
    // The two keys' nodes, as writes (logged in a transition as the
    // choice's own write is), then the choice, whose readers are `get`'s.
    let nodes = keys.nodes.borrow();
    let (was, now) = (nodes.get(&key_hash(old)).copied(), nodes.get(&key_hash(&new)).copied());
    drop(nodes);
    let graph = cx.graph.get_mut();
    for node in [was, now].into_iter().flatten() { graph.write(node, ALL); }
    *PlaceMut::write_in(chosen, cx) = new;
}

/// What `#[derive(Model)]` makes of a struct (the struct itself is the
/// user's): its field table, its handles (`NameCells`), and the `Model`
/// and `Place` impls.
/// An implementation detail of the derive; see [`Model`](derive@Model).
#[doc(hidden)]
#[macro_export]
macro_rules! __model_impl {
    ($vis:vis $name:ident : $cells:ident, $muts:ident { $($(#[$kind:ident])? $fvis:vis $field:ident : $ty:ty),* $(,)? }) => {
        /// The model's fields borrowed mutably at once ([`Cx::fields`]):
        /// destructure it as the model, each field a `Mut` of its own.
        $vis struct $muts<'a> {
            $(
                /// This field, lent.
                $fvis $field: $crate::__model_mut_ty!([$($kind)?] 'a, $ty),
            )*
        }

        impl $name {
            #[doc(hidden)]
            pub const __FIELD_OFFSETS: &'static [usize] = &[$(::core::mem::offset_of!($name, $field)),*];
            #[doc(hidden)]
            pub const __FIELD_WIDTHS: &'static [u32] = &[$($crate::__model_width!([$($kind)?] $ty)),*];
        }

        $(
            impl $crate::FieldOf<$name> for $crate::FieldAt<$name, { ::core::mem::offset_of!($name, $field) }> {
                type Value = $ty;
                const START: u32 = $crate::__start_of($name::__FIELD_OFFSETS, $name::__FIELD_WIDTHS, ::core::mem::offset_of!($name, $field));
                const WIDTH: u32 = $crate::__model_width!([$($kind)?] $ty);
                unsafe fn project(model: *mut $name) -> *mut $ty {
                    // SAFETY: the caller passes a live model.
                    unsafe { ::core::ptr::addr_of_mut!((*model).$field) }
                }
            }
        )*

        const _: () = {
            $(assert!(::core::mem::size_of::<$ty>() > 0, "model fields must not be zero-sized");)*
        };

        /// A model's cell (`cx.model(value)`): each field a handle that reads
        /// and writes that field alone; the whole a handle of the value.
        $vis struct $cells<'h, C: $crate::Project + 'h> {
            $(
                /// This field's handle.
                $fvis $field: $crate::__model_cell!([$($kind)?] 'h, C, $name, $ty, $field),
            )*
            #[doc(hidden)]
            pub __whole: &'h C,
        }

        impl<'h, C: $crate::Project + 'h> ::core::clone::Clone for $cells<'h, C> { fn clone(&self) -> Self { *self } }
        impl<'h, C: $crate::Project + 'h> ::core::marker::Copy for $cells<'h, C> {}

        impl $crate::Model for $name {
            const LEAVES: u32 = $crate::__sum($name::__FIELD_WIDTHS);
            type Cells<'h, C: $crate::Project + 'h> = $cells<'h, C> where Self: 'h;
            fn cells<'h, C: $crate::Project + 'h>(whole: &'h C, store: &mut $crate::Store<'_, 'h>) -> $cells<'h, C> where Self: 'h {
                let _ = &store;
                $cells { $($field: $crate::__model_make!([$($kind)?] whole, store, $name, $ty, $field),)* __whole: whole }
            }
            type Mut<'a> = $muts<'a> where Self: 'a;
            fn split<'a>(value: &'a mut Self, base: u32, marker: $crate::Marker<'a>) -> $muts<'a> {
                // Safe destructuring: the compiler splits the borrow.
                let $name { $($field),* } = value;
                $muts { $($field: $crate::__model_mut_make!([$($kind)?] $field, base + <$crate::FieldAt<$name, { ::core::mem::offset_of!($name, $field) }> as $crate::FieldOf<$name>>::START, $ty, marker),)* }
            }
        }

        impl<'h, 's, C: $crate::Project + $crate::Place<'s, Value = $name> + 'h> $crate::Place<'s> for $cells<'h, C> {
            type Value = $name;
            fn read_in<'a, 'env>(&self, cx: &'a $crate::Cx<'s, 'env>) -> &'a $name { $crate::Place::read_in(self.__whole, cx) }
            fn read_aspects<'a, 'env>(&self, cx: &'a $crate::Cx<'s, 'env>, aspects: $crate::Aspects) -> &'a $name { $crate::Place::read_aspects(self.__whole, cx, aspects) }
            fn aspect_base(&self) -> u32 { $crate::Place::aspect_base(self.__whole) }
        }

        impl<'h, 's, C: $crate::Project + $crate::PlaceMut<'s, Value = $name> + 'h> $crate::PlaceMut<'s> for $cells<'h, C> {
            fn write_in<'a, 'env>(&self, cx: &'a mut $crate::Cx<'s, 'env>) -> &'a mut $name { $crate::PlaceMut::write_in(self.__whole, cx) }
            fn write_aspects<'a, 'env>(&self, cx: &'a mut $crate::Cx<'s, 'env>, aspects: $crate::Aspects) -> &'a mut $name { $crate::PlaceMut::write_aspects(self.__whole, cx, aspects) }
        }

        impl<'h, 's, C: $crate::Project + $crate::Lend<'s> + $crate::PlaceMut<'s, Value = $name> + 'h> $crate::Lend<'s> for $cells<'h, C> {
            fn marker<'a, 'env>(&self, cx: &'a $crate::Cx<'s, 'env>) -> $crate::Marker<'a> { $crate::Lend::marker(self.__whole, cx) }
        }

    };
}

/// A lent field's type: a plain field's [`Mut`], a nested model's own
/// `…Mut` struct.
#[doc(hidden)]
#[macro_export]
macro_rules! __model_mut_ty {
    ([] $a:lifetime, $ty:ty) => { $crate::Mut<$a, $ty> };
    ([model] $a:lifetime, $ty:ty) => { <$ty as $crate::Model>::Mut<$a> };
}

/// A lent field: a plain field's [`Mut`] over its one leaf, a nested
/// model's fields from its first leaf.
#[doc(hidden)]
#[macro_export]
macro_rules! __model_mut_make {
    ([] $value:expr, $start:expr, $ty:ty, $marker:expr) => { $crate::Mut::new($value, $crate::__aspect_range($start, 1), $marker) };
    ([model] $value:expr, $start:expr, $ty:ty, $marker:expr) => { <$ty as $crate::Model>::split($value, $start, $marker) };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __model_width {
    ([] $ty:ty) => { 1 };
    ([model] $ty:ty) => { <$ty as $crate::Model>::LEAVES };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __model_cell {
    ([] $h:lifetime, $c:ident, $name:ident, $ty:ty, $field:ident) => {
        &$h <$c as $crate::Project>::Proj<$crate::FieldAt<$name, { ::core::mem::offset_of!($name, $field) }>>
    };
    ([model] $h:lifetime, $c:ident, $name:ident, $ty:ty, $field:ident) => {
        &$h <$ty as $crate::Model>::Cells<$h, <$c as $crate::Project>::Proj<$crate::FieldAt<$name, { ::core::mem::offset_of!($name, $field) }>>>
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __model_make {
    ([] $whole:ident, $store:ident, $name:ident, $ty:ty, $field:ident) => {
        $crate::Project::project::<$crate::FieldAt<$name, { ::core::mem::offset_of!($name, $field) }>>($whole)
    };
    ([model] $whole:ident, $store:ident, $name:ident, $ty:ty, $field:ident) => {{
        let inner = <$ty as $crate::Model>::cells($crate::Project::project::<$crate::FieldAt<$name, { ::core::mem::offset_of!($name, $field) }>>($whole), $store);
        $store.keep(inner)
    }};
}

/// A struct with `#[derive(Model)]`: its cell's handles, a field each.
pub trait Model: Sized {
    /// Its fields, nested models' counted one each: the leaves it
    /// spans.
    const LEAVES: u32;
    /// The handles: one per field (a nested model's, its cells), and the
    /// whole, over a cell or field `C` of the model.
    type Cells<'h, C: Project + 'h>: Copy where Self: 'h;
    /// The handles of `whole`: a reference to each field's handle (which
    /// is `whole` itself seen as that field), nested models' cells kept in
    /// `store` with their parent's.
    fn cells<'h, C: Project + 'h>(whole: &'h C, store: &mut Store<'_, 'h>) -> Self::Cells<'h, C> where Self: 'h;
    /// Its fields borrowed mutably at once ([`Cx::fields`]): one [`Mut`]
    /// per field, a nested model's own `Mut` struct for a nested model.
    type Mut<'a> where Self: 'a;
    /// The fields of `value`, its leaves starting at `base`, each marking
    /// through `marker` when first written.
    #[doc(hidden)]
    fn split<'a>(value: &'a mut Self, base: u32, marker: Marker<'a>) -> Self::Mut<'a>;
}

/// What a field lent by [`Cx::fields`] marks when first written: its
/// place's node (and, for a collection's entry, the collection), captured
/// before the fields are lent so that marking reads nothing they cover.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Marker<'a> {
    place: MarkedPlace,
    mark: unsafe fn(MarkedPlace, Aspects),
    _borrow: PhantomData<&'a ()>,
}

/// The place a [`Marker`] marks: its context, node, and collection and
/// slot for an entry.
#[derive(Clone, Copy)]
struct MarkedPlace {
    cx: *const (),
    node: u32,
    keyed: *const (),
    slot: u32,
}

impl Marker<'_> {
    /// The same marker, tied to a longer borrow of its context: the caller
    /// keeps that borrow (`Cx::fields`, whose result holds `&'a mut Cx`).
    fn outlive<'b>(self) -> Marker<'b> {
        Marker { place: self.place, mark: self.mark, _borrow: PhantomData }
    }
}

/// One field of a model, borrowed mutably beside its siblings
/// ([`Cx::fields`]). It dereferences to the field: reading marks nothing,
/// and the first write through it marks its field changed, before the
/// reference is handed out, so only that field's readers run again.
pub struct Mut<'a, T> {
    value: &'a mut T,
    aspects: Aspects,
    marker: Marker<'a>,
    marked: bool,
}

impl<'a, T> Mut<'a, T> {
    #[doc(hidden)]
    pub fn new(value: &'a mut T, aspects: Aspects, marker: Marker<'a>) -> Self { Mut { value, aspects, marker, marked: false } }
}

impl<T> core::ops::Deref for Mut<'_, T> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T { self.value }
}

impl<T> core::ops::DerefMut for Mut<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        if !self.marked {
            self.marked = true;
            // SAFETY: the marker's context is borrowed (exclusively, by
            // `Cx::fields`) for as long as this field; marking touches the
            // graph and the collection's bookkeeping, nothing a field covers.
            unsafe { (self.marker.mark)(self.marker.place, self.aspects) };
        }
        self.value
    }
}

impl<T: core::fmt::Debug> core::fmt::Debug for Mut<'_, T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { self.value.fmt(f) }
}

/// A place whose model's fields [`Cx::fields`] can lend: a cell, a model
/// field, a collection's entry or an entry's field. Not a [`lens`] (its
/// value's fields are not leaves of the cell it reads).
pub trait Lend<'s>: PlaceMut<'s> {
    #[doc(hidden)]
    fn marker<'a, 'env>(&self, cx: &'a Cx<'s, 'env>) -> Marker<'a>;
}

/// Marks `aspects` of a cell's node.
unsafe fn mark_cell<'s, 'env: 's>(marker: MarkedPlace, aspects: Aspects) {
    // SAFETY: `marker.cx` is the `Cx<'s, 'env>` the marker was made from,
    // borrowed for the marker's life.
    let cx = unsafe { &*(marker.cx as *const Cx<'s, 'env>) };
    cx.graph.borrow_mut().write(marker.node, aspects);
}

/// Marks `aspects` of a collection's entry, as `Cx::keyed_write_aspects`
/// does, without reaching the entries.
unsafe fn mark_entry<'s, 'env: 's, K, V>(marker: MarkedPlace, aspects: Aspects) {
    // SAFETY: as in `mark_cell`; `marker.keyed` is the entry's collection.
    let (cx, keyed) = unsafe { (&*(marker.cx as *const Cx<'s, 'env>), &*(marker.keyed as *const Keyed<'s, K, V>)) };
    let mut graph = cx.graph.borrow_mut();
    if marker.node != NO_NODE { graph.write(marker.node, aspects); }
    graph.write(keyed.changes, ALL);
    drop(graph);
    // SAFETY: the folds list only, not the entries (one may be lent); folds
    // are owned by the context and outlive the collection's use.
    let folds = unsafe { &*core::ptr::addr_of!((*keyed.inner.get()).folds) };
    for &fold in folds { unsafe { (*fold).touch(marker.slot) }; }
    ChangeLog::note(&keyed.log, marker.slot);
}

impl<'s, H: Write<'s> + ?Sized> Lend<'s> for H {
    fn marker<'a, 'env>(&self, cx: &'a Cx<'s, 'env>) -> Marker<'a> {
        let place = MarkedPlace { cx: cx as *const Cx<'s, 'env> as *const (), node: self.node(), keyed: core::ptr::null(), slot: 0 };
        Marker { place, mark: mark_cell::<'s, 'env>, _borrow: PhantomData }
    }
}

impl<'s, T: 's, P: Lend<'s> + PlaceMut<'s, Value = T>, F: FieldOf<T>> Lend<'s> for Part<P, F> {
    fn marker<'a, 'env>(&self, cx: &'a Cx<'s, 'env>) -> Marker<'a> { self.place.marker(cx) }
}

/// Where a model's cells are kept: with the cell's scope ([`Cx::model`]),
/// or with a collection's place for the key ([`Cx::entry`]).
#[doc(hidden)]
pub struct Store<'a, 'h> {
    owned: &'a mut Arena,
    _h: PhantomData<&'h ()>,
}

impl<'a, 'h> Store<'a, 'h> {
    pub(crate) fn new(owned: &'a mut Arena) -> Self { Store { owned, _h: PhantomData } }
    /// `value`, kept as long as `'h`.
    pub fn keep<X: 'h>(&mut self, value: X) -> &'h X {
        let ptr = self.owned.alloc(value);
        // SAFETY: freed with the scope or place that owns `owned`, which
        // outlives `'h`.
        unsafe { &*ptr }
    }
}

/// A handle that can be written: [`Input`], [`Writable`], and their
/// fields. (A [`Resource`] is written only by its task.)
#[diagnostic::on_unimplemented(
    message = "`{Self}` is read-only, so it cannot be written",
    label = "this handle cannot be written",
    note = "a derived value is computed by its rule: write the inputs it reads, or make it with `cx.writable` to allow overrides"
)]
pub trait Write<'s>: Read<'s> {
    /// Whether the cell is derived, and so is brought up to date before a
    /// write.
    #[doc(hidden)]
    const DERIVED: bool = false;
    #[doc(hidden)]
    fn value_mut(&self) -> *mut Self::Value;
}

impl<'s, T> Read<'s> for Input<'s, T> {
    type Value = T;
    fn node(&self) -> u32 { self.id }
    fn value_ptr(&self) -> *const T { self.value.get() }
}

impl<'s, T> Write<'s> for Input<'s, T> {
    fn value_mut(&self) -> *mut T { self.value.get() }
}

impl<'s, T> Read<'s> for Derived<'s, T> {
    type Value = T;
    fn node(&self) -> u32 { self.id }
    fn value_ptr(&self) -> *const T { self.value.get() }
    fn held_ptr(&self, held: *const u8) -> *const T { held as *const T }
}

impl<'s, T> Read<'s> for Writable<'s, T> {
    type Value = T;
    fn node(&self) -> u32 { self.0.id }
    fn value_ptr(&self) -> *const T { self.0.value.get() }
    fn held_ptr(&self, held: *const u8) -> *const T { held as *const T }
}

impl<'s, T> Write<'s> for Writable<'s, T> {
    const DERIVED: bool = true;
    fn value_mut(&self) -> *mut T { self.0.value.get() }
}

impl<'s, T> Writable<'s, T> {
    /// One field of the value, to read or write alone.
    pub fn field<F: FieldOf<T>>(&self) -> &Field<Self, F> {
        // SAFETY: `Field` is a `repr(transparent)` wrapper.
        unsafe { &*(self as *const Self as *const Field<Self, F>) }
    }
}

/// An async value, as Solid 2.0's async memo ([`Cx::resource`]): the
/// answer of a future to the question its source asks. Read it like a cell:
/// `cx[res]` is `None` until the first answer commits (Solid's "not
/// ready"), then the committed answer. Only its task writes it:
///
/// ```compile_fail
/// craft_reactive::root(|cx| {
///     let res = cx.resource(|_| (), |()| async { 1 });
///     cx[res] = Some(2);
/// });
/// ```
pub struct Resource<'s, T> {
    node: u32,
    /// The committed answer: what reads outside rules see ("not ready"
    /// while `None`).
    committed: UnsafeCell<Option<T>>,
    /// An answer landed in a hold that has not committed: what rules and
    /// [`Cx::latest`] see.
    staged: UnsafeCell<Option<T>>,
    staged_group: core::cell::Cell<u32>,
    /// Written to make the node run: a landing, a new question, a commit.
    signal: &'s Input<'s, u64>,
    reloads: &'s Input<'s, u64>,
    /// The hold of the current question, if it has not committed.
    group: core::cell::Cell<u32>,
    /// A new question's answer has not landed.
    in_flight: core::cell::Cell<bool>,
    /// Counted in its group's flights.
    counted: core::cell::Cell<bool>,
    /// Answers delivered since the node last ran.
    landings: core::cell::Cell<u32>,
}

impl<'s, T> Read<'s> for Resource<'s, T> {
    type Value = Option<T>;
    fn node(&self) -> u32 { self.node }
    fn value_ptr(&self) -> *const Option<T> {
        // SAFETY: both slots change only while the node runs (S4).
        if unsafe { &*self.staged.get() }.is_some() { self.staged.get() } else { self.committed.get() }
    }
    fn outside_ptr(&self) -> Option<*const Option<T>> { Some(self.committed.get()) }
}

/// A resource's node: takes landed answers, commits staged ones, and states
/// its transition.
struct ResourceState<'s, S, T> {
    resource: *const Resource<'s, T>,
    key: &'s Derived<'s, S>,
}

impl<'s, 'env, S: PartialEq, T: 's> Recompute<'s, 'env> for ResourceState<'s, S, T> {
    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects {
        // SAFETY: the resource lives as long as the context.
        let res: &'s Resource<'s, T> = unsafe { &*self.resource };
        let _ = cx[res.signal];
        // Read so that the key's own transition state flows in.
        let _ = &cx[self.key];
        // SAFETY: the slots are written here, while the node runs, and by
        // deliveries, which hold `&mut Cx` (S4).
        let (committed, staged) = unsafe { (&mut *res.committed.get(), &mut *res.staged.get()) };
        let mut graph = cx.graph.borrow_mut();
        let mut changed = Aspects::NONE;
        if res.staged_group.get() != 0 && !graph.open(res.staged_group.get()) {
            if let Some(answer) = staged.take() { *committed = Some(answer); }
            res.staged_group.set(0);
            changed = ALL;
        }
        let group = res.group.get();
        let open = graph.open(group);
        if !open { res.group.set(0); }
        drop(graph);
        // A landing or commit since the last run is a change.
        if res.landings.replace(0) != 0 { changed = ALL; }
        if open { cx.mark(if committed.is_some() { Hold::PENDING } else { Hold::LOADING }, group); }
        if res.in_flight.get() { cx.mark(Hold::WAITING, 0); }
        changed
    }
}

struct Loading<'s, T, F> {
    cell: *const Derived<'s, T>,
    step: F,
}

impl<'s, 'env, T: PartialEq, F: Fn(&Cx<'s, 'env>) -> T> Recompute<'s, 'env> for Loading<'s, T, F> {
    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects {
        let new = (self.step)(cx);
        // SAFETY: as in `Compute::recompute`.
        let value = unsafe { &mut *(*self.cell).value.get() };
        if *value == new { Aspects::NONE } else { cx.store(value, new); ALL }
    }
}

/// A collection: a cell per key, which you write. Handed out as
/// `&'s Keyed<K, V>`.
///
/// A reader of one key re-runs only when that key's entry changes (or, for
/// an absent key, when a key is inserted or removed). Iteration is in key
/// order.
pub struct Keyed<'s, K, V> {
    /// Written when a key is inserted or removed.
    structure: u32,
    /// Written on every change, for iteration and folds.
    changes: u32,
    inner: UnsafeCell<KeyedInner<'s, K, V>>,
    /// For a projection, the cell whose rule produces the entries; its
    /// nodes are then flags that read it.
    driver: Option<u32>,
    /// A projection's flags, freed with it.
    flags: UnsafeCell<Vec<*mut Flag>>,
    /// Cells for absent keys someone read: the key's slot adopts the cell
    /// when the key arrives, so such a reader re-runs only for its key.
    absent: RefCell<BTreeMap<K, u32>>,
    /// Which slots changed when, kept once someone asks
    /// ([`Cx::changed_since`]).
    log: RefCell<Option<ChangeLog>>,
    /// The places handed out for keys ([`Keyed::entry`]): one per key,
    /// in `kept`, so each stays where it is until the collection drops.
    places: RefCell<BTreeMap<K, *const EntryPlace<K>>>,
    /// The places and their keys' model cells, freed with the collection
    /// (a place is never removed before).
    kept: RefCell<Arena>,
    _brand: Invariant<'s>,
}

/// A collection's change log: each slot's latest change, by its count.
/// Its size is the number of slots, whatever the number of writes.
struct ChangeLog {
    count: u64,
    by_count: BTreeMap<u64, u32>,
    at: Vec<u64>,
}

impl ChangeLog {
    fn note(log: &RefCell<Option<ChangeLog>>, slot: u32) {
        let mut log = log.borrow_mut();
        let Some(log) = log.as_mut() else { return };
        log.count += 1;
        let slot_at = slot as usize;
        if log.at.len() <= slot_at { log.at.resize(slot_at + 1, 0); }
        if log.at[slot_at] != 0 { log.by_count.remove(&log.at[slot_at]); }
        log.at[slot_at] = log.count;
        log.by_count.insert(log.count, slot);
    }
}

/// What a scope-owned collection made in the graph, so the scope frees it
/// all when it ends (`scope::free_ended`).
pub(crate) trait OwnedNodes {
    fn owned_nodes(&self) -> Vec<u32>;
    /// Its slot in `Graph::maps` (a projection's rule), freed with it.
    fn map_slot(&self) -> Option<u32> { None }
    /// Unhooks it from what outlives it (a fold from its source), when its
    /// scope's memory is about to go.
    fn detach(&self) {}
}

impl<'s, 'env, K: Ord + Clone + 's, V, W: PartialEq + 's, F, O: EntryOut<'s, 'env, K, W>> OwnedNodes for MapRule<'s, 'env, K, V, W, F, O> {
    fn owned_nodes(&self) -> Vec<u32> { self.out.owned_nodes() }
    fn map_slot(&self) -> Option<u32> { Some(self.owner) }
}

impl<'s, K, V> Keyed<'s, K, V> {
    fn empty(structure: u32, changes: u32) -> Self {
        let inner = KeyedInner { index: BTreeMap::new(), slots: Vec::new(), folds: Vec::new(), live: 0 };
        Keyed { structure, changes, inner: UnsafeCell::new(inner), driver: None, flags: UnsafeCell::new(Vec::new()), absent: RefCell::new(BTreeMap::new()), log: RefCell::new(None), places: RefCell::new(BTreeMap::new()), kept: RefCell::new(Arena::new(1024)), _brand: PhantomData }
    }
}

impl<'s, K, V> OwnedNodes for Keyed<'s, K, V> {
    fn owned_nodes(&self) -> Vec<u32> {
        // SAFETY: read when the owning scope is freed: nothing else runs.
        let inner = unsafe { &*self.inner.get() };
        let mut nodes = alloc::vec![self.structure, self.changes];
        nodes.extend(inner.slots.iter().map(|slot| slot.node.get()).filter(|&node| node != NO_NODE));
        nodes.extend(self.absent.borrow().values().copied());
        nodes.extend(self.driver);
        nodes
    }
}

impl<'s, K: Ord + Clone, V> Keyed<'s, K, V> {
    /// Entry `key` as a place that stays put: the same one each time it is
    /// asked for, so its model's cells ([`Cx::entry`]) are references to it
    /// and need nothing kept for them. One per key asked for, freed with
    /// the collection (a key removed keeps its place, which then panics
    /// when read, as any entry of an absent key does).
    pub fn entry<'h>(&'h self, key: K) -> &'h Entry<'h, 's, K, V> {
        let place = self.place(key);
        // SAFETY: an `EntryPlace` has an `Entry`'s layout (both `repr(C)`,
        // a pointer where the reference is), and its pointer is this
        // collection. It is in the collection's arena and never removed or
        // moved until the collection drops, which `'h` ends before.
        unsafe { &*(place as *const Entry<'h, 's, K, V>) }
    }
}

impl<'s, K: Ord + Clone, V> Keyed<'s, K, V> {
    /// Key `key`'s place, made the first time: a pointer to all of it
    /// (an `&Entry` reaches only the entry's part).
    fn place(&self, key: K) -> *const EntryPlace<K> {
        let mut places = self.places.borrow_mut();
        *places.entry(key.clone()).or_insert_with(|| self.kept.borrow_mut().alloc(EntryPlace { keyed: self as *const Self as *const u8, key, cells: core::cell::Cell::new(core::ptr::null()) }))
    }
}

impl<'s, K: Ord + Clone, V: Model> Keyed<'s, K, V> {
    /// Entry `key`'s model cells, made the first time and kept with its
    /// place ([`Cx::entry`]).
    pub(crate) fn cells<'h>(&'h self, key: K) -> &'h V::Cells<'h, Entry<'h, 's, K, V>> where V: 'h {
        let place = self.place(key);
        // SAFETY: in the collection's arena until it drops, which `'h` ends
        // before; it has an `Entry`'s layout at its start (`Keyed::entry`).
        let (place, entry) = unsafe { (&*place, &*(place as *const Entry<'h, 's, K, V>)) };
        if place.cells.get().is_null() {
            let mut kept = self.kept.borrow_mut();
            let mut store = Store::new(&mut kept);
            let cells = V::cells(entry, &mut store);
            let kept: *const V::Cells<'h, Entry<'h, 's, K, V>> = store.keep(cells);
            place.cells.set(kept as *const u8);
        }
        // SAFETY: made for this key's place with this `V` (a collection has
        // one), kept until the collection drops, which `'h` ends before.
        unsafe { &*(place.cells.get() as *const V::Cells<'h, Entry<'h, 's, K, V>>) }
    }
}

impl<'s, K, V> Drop for Keyed<'s, K, V> {
    fn drop(&mut self) {
        // SAFETY: each flag was allocated by `Cx::new_flag` and is freed once.
        for &flag in self.flags.get_mut().iter() { drop(unsafe { Box::from_raw(flag) }); }
    }
}

/// A derived collection: a rule's `(key, value)` pairs, reconciled by key
/// into a cell per key ([`Cx::project`]). Read it like a [`Keyed`]; a reader
/// of one key re-runs only when that key's value changes.
#[repr(transparent)]
pub struct Projection<'s, K, V>(Keyed<'s, K, V>);

/// A collection that can be read: [`Keyed`] or [`Projection`]. Methods
/// take `&'s C` (a handle), like indexing, so closures that pass a handle
/// need no `move`.
pub trait Collection<'s, K, V> {
    #[doc(hidden)]
    fn keyed(&self) -> &Keyed<'s, K, V>;
}

impl<'s, K, V> Collection<'s, K, V> for Keyed<'s, K, V> {
    fn keyed(&self) -> &Keyed<'s, K, V> { self }
}

impl<'s, K, V> Collection<'s, K, V> for Projection<'s, K, V> {
    fn keyed(&self) -> &Keyed<'s, K, V> { &self.0 }
}

/// A projection's previous output, which its rule edits in place
/// ([`Cx::project`]), as in Solid's `createProjection`. Only the keys an
/// edit changes notify their readers; an equal value is no change.
///
/// Edits are kept: a rule that inserts without removing accumulates. To
/// replace the whole output, [`Draft::reconcile`] it with the new pairs.
pub struct Draft<'a, K, V> {
    index: &'a mut BTreeMap<K, u32>,
    slots: &'a mut Vec<Slot<K, V>>,
    live: &'a mut usize,
    folds: &'a [*const (dyn Touch + 'a)],
    log: &'a RefCell<Option<ChangeLog>>,
    ops: &'a dyn DraftOps<K, V>,
    any: bool,
    structural: bool,
}

/// What a draft needs from the context: nodes for new keys, and flags.
trait DraftOps<K, V> {
    /// The node for a key new to the projection.
    fn node_for(&self, key: &K) -> u32;
    /// Marks a key's flag changed.
    fn changed(&self, node: u32);
    /// Writes a key's value, holding the old one if the run is pending.
    fn store(&self, node: u32, slot: &mut Option<V>, value: Option<V>);
}

impl<'a, K: Ord + Clone, V: PartialEq> Draft<'a, K, V> {
    /// A key's value.
    pub fn get(&self, key: &K) -> Option<&V> {
        self.index.get(key).and_then(|&slot| self.slots[slot as usize].value.as_ref())
    }

    /// Every entry in key order.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.index.iter().filter_map(|(k, &slot)| self.slots[slot as usize].value.as_ref().map(|v| (k, v)))
    }

    /// Sets a key's value; an equal value is no change.
    pub fn insert(&mut self, key: K, value: V) {
        let slot = match self.index.get(&key) {
            Some(&slot) => slot,
            None => {
                let node = self.ops.node_for(&key);
                let slot = self.slots.len() as u32;
                self.slots.push(Slot { node: core::cell::Cell::new(node), key: key.clone(), value: None });
                self.index.insert(key, slot);
                slot
            }
        };
        if self.slots[slot as usize].value.as_ref() == Some(&value) { return; }
        self.set(slot, Some(value));
    }

    /// Removes a key.
    pub fn remove(&mut self, key: &K) {
        let Some(&slot) = self.index.get(key) else { return };
        if self.slots[slot as usize].value.is_none() { return; }
        self.set(slot, None);
    }

    /// Removes every key.
    pub fn clear(&mut self) {
        for slot in 0..self.slots.len() as u32 {
            if self.slots[slot as usize].value.is_some() { self.set(slot, None); }
        }
    }

    /// Makes the output exactly `pairs`, diffed by key: only keys whose
    /// value changed, appeared or disappeared notify. A key given twice
    /// keeps the last value. Costs a pass over the output.
    pub fn reconcile(&mut self, pairs: impl IntoIterator<Item = (K, V)>) {
        let mut next: BTreeMap<K, V> = pairs.into_iter().collect();
        for slot in 0..self.slots.len() as u32 {
            let new = next.remove(&self.slots[slot as usize].key);
            if new.is_none() && self.slots[slot as usize].value.is_none() { continue; }
            if new.is_some() && new == self.slots[slot as usize].value { continue; }
            self.set(slot, new);
        }
        for (key, value) in next { self.insert(key, value); }
    }

    fn set(&mut self, slot: u32, value: Option<V>) {
        let structural = value.is_none() != self.slots[slot as usize].value.is_none();
        if structural { if value.is_some() { *self.live += 1 } else { *self.live -= 1 } }
        self.touch(slot, structural);
        let entry = &mut self.slots[slot as usize];
        self.ops.store(entry.node.get(), &mut entry.value, value);
    }

    fn touch(&mut self, slot: u32, structural: bool) {
        self.ops.changed(self.slots[slot as usize].node.get());
        self.any = true;
        self.structural |= structural;
        // SAFETY: folds are owned by the context and outlive the collection's use.
        for &fold in self.folds { unsafe { (*fold).touch(slot) }; }
        ChangeLog::note(self.log, slot);
    }
}

/// A flag node of a projection, by its id.
fn flag_of<'s, 'env>(cx: &Cx<'s, 'env>, node: u32) -> &'s Flag {
    // SAFETY: callers pass one of a projection's flag nodes, whose `Flag`
    // the projection owns.
    let Kind::Derived(f) = cx.graph.borrow().kind(node) else { unreachable!() };
    unsafe { &*(f as *const Flag) }
}

struct Ops<'c, 's, 'env, K, V> {
    cx: &'c Cx<'s, 'env>,
    keyed: &'s Keyed<'s, K, V>,
    /// The flag nodes holding a value, released when the rule is final.
    held: &'c UnsafeCell<Vec<u32>>,
}

impl<'c, 's, 'env, K: Ord + Clone, V: 's> DraftOps<K, V> for Ops<'c, 's, 'env, K, V> {
    fn store(&self, node: u32, slot: &mut Option<V>, value: Option<V>) {
        if self.cx.store_at(node, slot, value) {
            // SAFETY: only the driver's run touches the list.
            unsafe { &mut *self.held.get() }.push(node);
        }
    }
    fn node_for(&self, key: &K) -> u32 {
        let adopted = self.keyed.absent.borrow_mut().remove(key);
        adopted.unwrap_or_else(|| self.cx.new_node())
    }
    fn changed(&self, node: u32) { self.cx.key_changed(node); }
}

/// Reports a projection run's changes through its collection-wide flags.
fn report<K, V>(cx: &Cx<'_, '_>, keyed: &Keyed<'_, K, V>, any: bool, structural: bool) -> Aspects {
    if any { flag_of(cx, keyed.changes).changed.set(true); }
    if structural { flag_of(cx, keyed.structure).changed.set(true); }
    if any { DRIVER_CHANGED } else { Aspects::NONE }
}

/// What a projection's driver reports changed: the leaf its two
/// collection-wide flags read. A key's readers read the driver with no
/// leaves, so its run marks them only to be checked; the run marks the
/// keys it changed itself ([`Cx::key_changed`]).
const DRIVER_CHANGED: Aspects = Aspects::range(0, 1);

struct ProjectRule<'s, K, V, F> {
    keyed: &'s Keyed<'s, K, V>,
    rule: F,
    held: UnsafeCell<Vec<u32>>,
}

impl<'s, 'env, K: Ord + Clone + 's, V: PartialEq + 's, F: Fn(&Cx<'s, 'env>, &mut Draft<'_, K, V>)> Recompute<'s, 'env> for ProjectRule<'s, K, V, F> {
    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects {
        let keyed = self.keyed;
        // SAFETY: the projection is computing, so no reference into its
        // entries is alive: every read of one refreshes this cell first (S4),
        // and a read from inside the rule is a cycle, which panics first.
        let KeyedInner { index, slots, folds, live } = unsafe { &mut *keyed.inner.get() };
        let ops = Ops { cx, keyed, held: &self.held };
        let mut draft = Draft { index, slots, live, folds, log: &keyed.log, ops: &ops, any: false, structural: false };
        (self.rule)(cx, &mut draft);
        let (any, structural) = (draft.any, draft.structural);
        // Final: what the keys held is the past.
        if !cx.run_pending() {
            // SAFETY: only the driver's run touches the list.
            for node in unsafe { &mut *self.held.get() }.drain(..) { cx.release(node); }
        }
        report(cx, keyed, any, structural)
    }
}

/// A [`Chain::collect`] projection: an entry cell per source slot, run by
/// the driver when queued. Output slot `i` belongs to source slot `i`, and
/// its node is the entry cell, so a key's readers depend on that entry
/// alone: a change elsewhere marks nothing of theirs.
struct MapRule<'s, 'env, K, V, W, F, O> {
    source: &'s Keyed<'s, K, V>,
    /// Where the entries' outputs go: a collection, or a sink.
    out: O,
    map: F,
    /// This projection's index in `Graph::maps`.
    owner: u32,
    /// How many entries it has made (one per source slot so far): each is
    /// a graph node computed by this rule ([`MapEntries`]), its slot kept
    /// in its rule part, with nothing allocated for it.
    entries: core::cell::Cell<u32>,
    _env: PhantomData<fn(&'env ()) -> W>,
    /// For a lazy output (`EntryOut::LAZY`): the source slots changed since
    /// the last run, and each entry's node, made when it first read a cell.
    lazy: UnsafeCell<LazyEntries>,
    /// How many entries are pending, loading and waiting, and their hold:
    /// while any is, so is the driver, and with it `iter`, `len` and folds
    /// over the output.
    holds: core::cell::Cell<[u32; 3]>,
    group: core::cell::Cell<u32>,
}

/// A lazy [`MapRule`]'s bookkeeping: the slots its source reported
/// changed, which are queued, and each entry's node (`NO_NODE` until its
/// run reads a cell).
#[derive(Default)]
pub(crate) struct LazyEntries {
    pub(crate) pending: Vec<u32>,
    pub(crate) queued: Vec<bool>,
    pub(crate) nodes: Vec<u32>,
}

impl LazyEntries {
    /// Source slot `slot` changed.
    pub(crate) fn touch(&mut self, slot: u32) {
        if self.queued.len() <= slot as usize { self.queued.resize(slot as usize + 1, false); }
        if !self.queued[slot as usize] { self.queued[slot as usize] = true; self.pending.push(slot); }
    }
}

/// Where a [`MapRule`]'s entries' outputs go: a collection ([`Collected`],
/// `collect`) or a sink (`chain::Reduced`, `sum`, `max`, ...).
pub(crate) trait EntryOut<'s, 'env, K, W> {
    /// Entries get a node only when they read a cell, and hear of source
    /// changes from the source's slot notices (`Touch`), not by reading
    /// their source entries: for outputs no one reads by key (a sink, a
    /// bag). A collection's keys are read through their entries' nodes, so
    /// its entries have nodes from the start.
    const LAZY: bool = false;
    /// Source slot `slot`, key `key`, has an entry now, whose node is `node`
    /// (`NO_NODE` while lazy).
    fn grow(&self, key: &K, slot: u32, node: u32);
    /// Entry `slot`'s output is `new`; whether that changed it.
    fn put(&self, cx: &Cx<'s, 'env>, slot: u32, new: Option<W>) -> bool;
    /// The driver's run ends, its entries run: what of it changed.
    fn report(&self, cx: &Cx<'s, 'env>) -> Aspects;
    /// Nodes it made, freed with its scope.
    fn owned_nodes(&self) -> Vec<u32>;
}

/// The outputs as a collection by key ([`Chain::collect`]).
pub(crate) struct Collected<'s, K, W> {
    /// The collection itself, in the pipeline: its address is the
    /// projection handle readers hold.
    pub(crate) out: Keyed<'s, K, W>,
    any: core::cell::Cell<bool>,
    structural: core::cell::Cell<bool>,
    /// Per output slot, the flag its readers read while the key was absent
    /// from the source: notified when the entry's output first changes, so
    /// a key that arrives filtered out re-runs nobody.
    adopted: RefCell<BTreeMap<u32, u32>>,
}

impl<'s, K, W> Collected<'s, K, W> {
    /// Its nodes are given when its pipeline attaches.
    pub(crate) fn new() -> Self {
        Collected { out: Keyed::empty(0, 0), any: core::cell::Cell::new(false), structural: core::cell::Cell::new(false), adopted: RefCell::new(BTreeMap::new()) }
    }
}

impl<'s, 'env, K: Ord + Clone + 's, W: PartialEq + 's> EntryOut<'s, 'env, K, W> for Collected<'s, K, W> {
    fn grow(&self, key: &K, slot: u32, node: u32) {
        // A reader of the key while it was absent read a flag: it re-runs
        // when the entry's output changes (from absent), and then reads
        // the entry.
        if let Some(absent) = self.out.absent.borrow_mut().remove(key) {
            self.adopted.borrow_mut().insert(slot, absent);
        }
        // SAFETY: only the driver's run grows the output, and no reference
        // into it is alive while the driver is not clean (S4).
        let out = unsafe { &mut *self.out.inner.get() };
        out.slots.push(Slot { node: core::cell::Cell::new(node), key: key.clone(), value: None });
        out.index.insert(key.clone(), slot);
    }

    fn put(&self, cx: &Cx<'s, 'env>, slot: u32, new: Option<W>) -> bool {
        // SAFETY: an entry runs only inside its driver's run: it is queued
        // whenever it leaves the clean state, and every read of the output
        // runs the driver first. So the output is not clean and no reference
        // into it is alive (S4); the driver holds none across this call.
        let out = unsafe { &mut *self.out.inner.get() };
        let old = &mut out.slots[slot as usize].value;
        if new.is_none() && old.is_none() { return false; }
        if new.is_some() && new == *old { return false; }
        if new.is_none() != old.is_none() {
            self.structural.set(true);
            if new.is_some() { out.live += 1 } else { out.live -= 1 }
        }
        let old = &mut out.slots[slot as usize].value;
        cx.store(old, new);
        self.any.set(true);
        // Readers that read the key while it was absent read its flag.
        if let Some(node) = self.adopted.borrow_mut().remove(&slot) { cx.key_changed(node); }
        // SAFETY: as in `keyed_write`.
        for &fold in &out.folds { unsafe { (*fold).touch(slot) }; }
        ChangeLog::note(&self.out.log, slot);
        true
    }

    fn report(&self, cx: &Cx<'s, 'env>) -> Aspects { report(cx, &self.out, self.any.replace(false), self.structural.replace(false)) }

    fn owned_nodes(&self) -> Vec<u32> {
        // Flags it adopted from readers of absent keys; the output collection
        // reports the rest (driver, entries, absent flags).
        self.adopted.borrow().values().copied().collect()
    }
}

/// A [`MapRule`] seen as its entries' rule: every entry's node computes
/// through this one pointer, the rule's own (the closure is the
/// collection's, not each entry's), and finds which entry it is from its
/// running rule part's `slot`.
#[repr(transparent)]
struct MapEntries<R>(R);

impl<'s, 'env, K: Ord + Clone + 's, V: 's, W: PartialEq + 's, F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W>, O: EntryOut<'s, 'env, K, W>> Recompute<'s, 'env> for MapEntries<MapRule<'s, 'env, K, V, W, F, O>> {
    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects {
        let slot = { let graph = cx.graph.borrow(); graph.rules[graph.runs.last().expect("an entry is running").rule as usize].slot };
        if self.0.run(cx, slot) { ALL } else { Aspects::NONE }
    }
}

impl<'s, 'env, K: Ord + Clone + 's, V: 's, W: PartialEq + 's, F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W>, O: EntryOut<'s, 'env, K, W>> MapRule<'s, 'env, K, V, W, F, O> {
    /// A lazy rule's changed source slots: an entry with a node is marked
    /// dirty (and so queued, `MAPPED`), one without runs here, lazily
    /// (`Cx::run_lazy`), keeping the node its run makes if it reads a cell.
    /// If a `map` panics, the slots not yet run are pending again.
    fn run_changed(&self, cx: &Cx<'s, 'env>) {
        // SAFETY: only the driver's run touches the bookkeeping; a slot
        // notice comes only from a write (under `&mut Cx`) or a source
        // projection's run, which finished reading `changes` above.
        let pending = core::mem::take(&mut unsafe { &mut *self.lazy.get() }.pending);
        struct Back<'a> { lazy: &'a UnsafeCell<LazyEntries>, pending: Vec<u32>, done: usize }
        impl Drop for Back<'_> {
            fn drop(&mut self) {
                // SAFETY: as above.
                let lazy = unsafe { &mut *self.lazy.get() };
                for &slot in &self.pending[self.done..] { lazy.queued[slot as usize] = false; lazy.touch(slot); }
            }
        }
        let mut back = Back { lazy: &self.lazy, pending, done: 0 };
        // `MapEntries` is `repr(transparent)` over the rule.
        let entries: *const (dyn Recompute<'s, 'env> + '_) = self as *const Self as *const MapEntries<Self>;
        // SAFETY: as in `recompute`.
        let compute: *const (dyn Recompute<'s, 'env> + 's) = unsafe { core::mem::transmute(entries) };
        while back.done < back.pending.len() {
            let slot = back.pending[back.done];
            // SAFETY: as above.
            let lazy = unsafe { &mut *self.lazy.get() };
            lazy.queued[slot as usize] = false;
            let node = lazy.nodes[slot as usize];
            if node != NO_NODE {
                cx.graph.borrow_mut().raise(node, Mark::Dirty);
            } else {
                let (_, made) = cx.run_lazy(compute, self.owner, slot, || self.run(cx, slot));
                if let Some(node) = made {
                    unsafe { &mut *self.lazy.get() }.nodes[slot as usize] = node;
                    let hold = cx.graph.borrow().nodes[node as usize].hold;
                    if hold != 0 {
                        let mut counts = self.holds.get();
                        for (bit, count) in counts.iter_mut().enumerate() { if hold & (1u8 << bit) != 0 { *count += 1; } }
                        self.holds.set(counts);
                    }
                }
            }
            back.done += 1;
        }
    }

    /// Runs entry `slot`'s map; whether its output changed.
    fn run(&self, cx: &Cx<'s, 'env>, slot: u32) -> bool {
        let source = cx.keyed_read(self.source);
        let entry = &source.slots[slot as usize];
        if !O::LAZY {
            cx.read_key(self.source.driver, cx.entry_node(entry), ALL);
        } else {
            // The source's slot notices bring changes; a source entry in a
            // transition is read, so the entry takes its hold.
            let node = entry.node.get();
            if node != NO_NODE && cx.graph.borrow().nodes[node as usize].hold != 0 { cx.read_key(self.source.driver, node, ALL); }
        }
        let new = entry.value.as_ref().and_then(|value| (self.map)(cx, &entry.key, value));
        self.out.put(cx, slot, new)
    }
}

impl<'s, 'env, K: Ord + Clone + 's, V: 's, W: PartialEq + 's, F: Fn(&Cx<'s, 'env>, &K, &V) -> Option<W>, O: EntryOut<'s, 'env, K, W>> Recompute<'s, 'env> for MapRule<'s, 'env, K, V, W, F, O> {
    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects {
        // New source keys: an output slot and an entry each, queued (a
        // lazy rule reads every change; its slots come with the notices).
        cx.read_node(if O::LAZY { self.source.changes } else { self.source.structure });
        let len = cx.keyed_read(self.source).slots.len();
        while (self.entries.get() as usize) < len {
            let slot = self.entries.get();
            self.entries.set(slot + 1);
            let key = cx.keyed_read(self.source).slots[slot as usize].key.clone();
            // `MapEntries` is `repr(transparent)` over the rule.
            let entries: *const (dyn Recompute<'s, 'env> + '_) = self as *const Self as *const MapEntries<Self>;
            // SAFETY: the entries' nodes go with the rule (its scope frees
            // both), so the pointer never outlives what it points to.
            let compute: *const (dyn Recompute<'s, 'env> + 's) = unsafe { core::mem::transmute(entries) };
            if O::LAZY {
                // SAFETY: only the driver's run touches the bookkeeping.
                unsafe { &mut *self.lazy.get() }.nodes.push(NO_NODE);
                self.out.grow(&key, slot, NO_NODE);
                continue;
            }
            let node = {
                let mut graph = cx.graph.borrow_mut();
                let id = graph.add(Kind::Derived(compute));
                let rule = graph.rule_of(id);
                graph.rules[rule as usize].owner = self.owner;
                graph.rules[rule as usize].slot = slot;
                graph.nodes[id as usize].bits |= MAPPED;
                graph.nodes[id as usize].mark = Mark::Dirty;
                graph.maps[self.owner as usize].1.push(id);
                id
            };
            self.out.grow(&key, slot, node);
        }
        if O::LAZY { self.run_changed(cx); }
        // Run the queued entries; a check-marked one may turn out clean.
        // If a `map` panics, the entries not yet run go back on the queue:
        // an entry is queued only when it leaves the clean state, so one
        // left dirty and unqueued would never run again.
        struct Requeue<'a, 's, 'env> { graph: &'a cell::GraphCell<Graph<'s, 'env>>, owner: u32, queue: Vec<u32>, done: usize }
        impl Drop for Requeue<'_, '_, '_> {
            fn drop(&mut self) {
                if self.done == self.queue.len() { return; }
                if let Ok(mut graph) = self.graph.try_borrow_mut() {
                    graph.maps[self.owner as usize].1.extend_from_slice(&self.queue[self.done..]);
                }
            }
        }
        loop {
            let queue = core::mem::take(&mut cx.graph.borrow_mut().maps[self.owner as usize].1);
            if queue.is_empty() { break; }
            let mut guard = Requeue { graph: &cx.graph, owner: self.owner, queue, done: 0 };
            while guard.done < guard.queue.len() {
                let entry = guard.queue[guard.done];
                let before = cx.graph.borrow().nodes[entry as usize].hold;
                cx.refresh(entry);
                let mut graph = cx.graph.borrow_mut();
                let after = graph.nodes[entry as usize].hold;
                if after != before {
                    let mut counts = self.holds.get();
                    for (bit, count) in counts.iter_mut().enumerate() {
                        let mask = 1u8 << bit;
                        if before & mask != 0 { *count -= 1; }
                        if after & mask != 0 { *count += 1; }
                    }
                    self.holds.set(counts);
                }
                if let Some(&group) = graph.node_group.get(&entry) {
                    let joined = graph.union(self.group.get(), group);
                    self.group.set(joined);
                }
                guard.done += 1;
            }
            let mut queue = core::mem::take(&mut guard.queue);
            guard.done = 0;
            queue.clear();
            let mut graph = cx.graph.borrow_mut();
            let slot = &mut graph.maps[self.owner as usize].1;
            if slot.is_empty() { *slot = queue; }
        }
        let counts = self.holds.get();
        let hold = (0..3).filter(|&bit| counts[bit] > 0).fold(0u8, |hold, bit| hold | 1 << bit);
        if hold == 0 { self.group.set(0); } else { cx.mark(hold, self.group.get()); }
        self.out.report(cx)
    }
}

struct KeyedInner<'s, K, V> {
    index: BTreeMap<K, u32>,
    slots: Vec<Slot<K, V>>,
    folds: Vec<*const (dyn Touch + 's)>,
    /// How many slots hold a value: `len` outside a transition.
    live: usize,
}

/// One key's entry. A removed key keeps its slot (and node), reused if the
/// key returns.
struct Slot<K, V> {
    /// The entry's graph node: in an app's collection, made when a rule
    /// first reads this key (`NO_NODE` until then, so an entry read only
    /// by iteration, a count or a selection has none); in a projection's,
    /// made with the entry.
    node: core::cell::Cell<u32>,
    key: K,
    value: Option<V>,
}

/// A collector's notice that a source slot is new.
trait Touch {
    fn touch(&self, slot: u32);
}

/// A derived cell per key, created on first read. Handed out as
/// `&'s Family<K, V>`.
pub struct Family<'s, K, V> {
    /// `None` while the key's cell is being created (a read then is a cycle).
    members: RefCell<BTreeMap<K, Option<Member<'s, V>>>>,
    rule: *const (dyn MemberRule<'s, K, V> + 's),
    rule_owned: Owned,
    _brand: Invariant<'s>,
}

/// A family's rule with the context's `'env` erased, so that handles need
/// not name it. `cx` must be the `Cx<'s, 'env>` the rule was made for: `'s`
/// is unique to one root, and a root's `'env` is fixed (`Cx` is invariant
/// in it).
trait MemberRule<'s, K, V> {
    unsafe fn compute(&self, cx: *const (), family: &'s Family<'s, K, V>, key: &K) -> V;
}

struct RuleFor<'env, F>(F, PhantomData<fn(&'env ()) -> &'env ()>);

impl<'s, 'env: 's, K, V, F: Fn(&Cx<'s, 'env>, &'s Family<'s, K, V>, &K) -> V> MemberRule<'s, K, V> for RuleFor<'env, F> {
    unsafe fn compute(&self, cx: *const (), family: &'s Family<'s, K, V>, key: &K) -> V {
        // SAFETY: by the trait's contract, `cx` is a live `Cx<'s, 'env>`.
        (self.0)(unsafe { &*(cx as *const Cx<'s, 'env>) }, family, key)
    }
}

struct MemberCompute<'s, K, V> {
    cell: *const Derived<'s, V>,
    key: K,
    family: &'s Family<'s, K, V>,
}

impl<'s, 'env, K: Ord, V: PartialEq> Recompute<'s, 'env> for MemberCompute<'s, K, V> {
    unsafe fn dispose(&self) -> Option<[Owned; 2]> {
        let member = self.family.members.borrow_mut().remove(&self.key);
        member.flatten().map(|member| member.owned)
    }

    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects {
        // SAFETY: the rule is owned by the family, which outlives its members;
        // `cx` is the context the family was made in (one per brand `'s`).
        let new = unsafe { (*self.family.rule).compute(cx as *const Cx<'s, 'env> as *const (), self.family, &self.key) };
        // SAFETY: as in `Compute::recompute`.
        let value = unsafe { &mut *(*self.cell).value.get() };
        if *value == new { Aspects::NONE } else { cx.store(value, new); ALL }
    }
}

/// A family member's cell and its function, freed together.
struct Member<'s, V> {
    cell: *const Derived<'s, V>,
    /// The function first, then the cell.
    owned: [Owned; 2],
}

impl<'s, V> Clone for Member<'s, V> {
    fn clone(&self) -> Self { *self }
}
impl<'s, V> Copy for Member<'s, V> {}

impl<'s, V> Member<'s, V> {
    /// # Safety
    /// Once, when nothing points to the member any more.
    unsafe fn free(self) {
        // SAFETY: by the contract.
        for owned in self.owned { unsafe { (owned.drop)(owned.ptr) }; }
    }
}

impl<'s, K, V> OwnedNodes for Family<'s, K, V> {
    fn owned_nodes(&self) -> Vec<u32> {
        // SAFETY: a member's cell lives until the family drops it.
        self.members.borrow().values().flatten().map(|member| unsafe { (*member.cell).id }).collect()
    }
}

impl<'s, K, V> Drop for Family<'s, K, V> {
    fn drop(&mut self) {
        for (_, member) in core::mem::take(self.members.get_mut()) {
            // SAFETY: the family is dropped with the context; nothing reads
            // its members any more.
            if let Some(member) = member { unsafe { member.free() }; }
        }
        // SAFETY: the rule was allocated by `Cx::family` and is dropped once,
        // after every member that points to it.
        unsafe { (self.rule_owned.drop)(self.rule_owned.ptr) };
    }
}


/// A projection's key cell: it changes when the projection's last run says
/// so.
struct Flag {
    driver: u32,
    changed: core::cell::Cell<bool>,
}

impl<'s, 'env> Recompute<'s, 'env> for Flag {
    fn recompute(&self, cx: &Cx<'s, 'env>) -> Aspects {
        // Read the driver like a rule reads its source: a flag that is dirty
        // skips the check phase, so the driver must be refreshed here.
        cx.refresh(self.driver);
        cx.track(self.driver, ALL);
        if self.changed.replace(false) { ALL } else { Aspects::NONE }
    }
}

impl<'s, 'env> Cx<'s, 'env> {
    fn new() -> Self {
        Cx {
            graph: cell::GraphCell::new(Graph { nodes: table::Table::with_capacity(16), epoch: 0, runs: Vec::with_capacity(4), pool: Vec::new(), pending: Vec::new(), work: Vec::with_capacity(4), checks: Vec::with_capacity(4), free: Vec::new(), #[cfg(debug_assertions)] made: Vec::new(), #[cfg(debug_assertions)] path: Vec::new(), rules: { let mut rules = table::Table::with_capacity(16); rules.push(Rule { sources: Default::default(), payload: KindPayload { none: () }, owner: NO_OWNER, slot: 0 }); rules }, lazies: Vec::new(), free_rules: Vec::new(), extra: BTreeMap::new(), orphans: Vec::new(), diagnostics: Vec::new(), maps: Vec::new(), free_maps: Vec::new(), held: BTreeMap::new(), groups: alloc::vec![HoldGroup { parent: 0, in_flight: 0, inputs: Vec::new(), resources: Vec::new(), done: true }], node_group: BTreeMap::new(), ready: Vec::new(), written: Vec::new(), log_writes: false, probe: None }),
            tasks: RefCell::new(Vec::new()),
            outputs: Vec::new(),
            owned: Arena::new(4096),
            spare: Vec::new(),
            depth: 0,
            flushing: false,
            applying: None,
            root_cleanups: Vec::new(),
            generations: Vec::new(),
            resources: Vec::new(),
            free_outputs: Vec::new(),
            effects_made: 0,
            families: Vec::new(),
            scopes: Vec::new(),
            free_scopes: Vec::new(),
            doomed: Vec::new(),
            building: Vec::new(),
            handlers: Vec::new(),
            free_handlers: Vec::new(),
            action: 0,
            overlays: Vec::new(),
            reverts: Vec::new(),
            _brand: PhantomData,
            _env: PhantomData,
        }
    }

    /// A root for a host that keeps it in its own storage (a UI runtime's
    /// thread-local), with the brand it chooses: `'static` for a runtime
    /// that never hands out handles of the root itself, only of scopes
    /// ([`Cx::scope`]), whose handles cannot leave them. End it with
    /// [`Cx::end`] before dropping it.
    ///
    /// # Safety
    ///
    /// Handles made on the root itself (`input`, `derive`, ... on this
    /// `Cx`) carry `'s`: the caller must not let one outlive this context,
    /// nor let two contexts of the same brand meet (a handle of one read
    /// with the other). `root` and `App` rule both out by a fresh brand;
    /// here the caller does.
    pub unsafe fn new_unbranded() -> Self { Self::new() }

    /// Ends a root made with [`Cx::new_unbranded`]: delivers what is
    /// pending, ends its scopes and effects, and runs every cleanup. Its
    /// memory is freed when it is dropped.
    pub fn end(&mut self) {
        self.flush_rounds();
        self.teardown();
    }

    fn alloc<X: 's>(&mut self, value: X) -> *mut X {
        self.owned.alloc(value)
    }

    fn add_node(&mut self, kind: Kind<'s, 'env>) -> u32 {
        self.graph.get_mut().add(kind)
    }

    /// Creates a state.
    pub fn input<T: 's>(&mut self, value: T) -> &'s Input<'s, T> {
        let id = self.add_node(Kind::Input);
        let ptr = self.alloc(Input { id, value: UnsafeCell::new(value), _brand: PhantomData });
        // SAFETY: the allocation lives until the context is dropped, which
        // happens after every `'s` handle is gone (`root`).
        unsafe { &*ptr }
    }

    /// Creates a cell of a `#[derive(Model)]` struct, its fields handles of their
    /// own: `cx[app.title]` tracks the title alone; `cx[app]` is the whole.
    pub fn model<T: Model + 's>(&mut self, value: T) -> &'s T::Cells<'s, Input<'s, T>> {
        let whole = self.input(value);
        let mut store = Store::new(&mut self.owned);
        let cells = T::cells(whole, &mut store);
        store.keep(cells)
    }

    /// Entry `key` of `keyed`, whose values are a `#[derive(Model)]` struct, as
    /// that model's cells: `cx[note.title]` reads that note's title and
    /// tracks it alone; `cx[note.title] = ..` marks it alone. Indexing it
    /// with the key absent panics, as an [`Entry`].
    ///
    /// Asked for anywhere (a rule, a handler, a row): the collection makes
    /// a key's cells once, the first time, and keeps them with that key's
    /// place ([`Keyed::entry`]), so asking again costs a lookup.
    pub fn entry<'h, K: Ord + Clone + 's, V: Model + 's>(&self, keyed: &'h Keyed<'s, K, V>, key: K) -> &'h V::Cells<'h, Entry<'h, 's, K, V>> {
        keyed.cells(key)
    }

    /// The key `source` chooses, read per key ([`Which`]): a list's
    /// rows ask `is(cx, &id)`, and a new choice runs two rows, not all.
    pub fn which<K: PartialEq + Clone + core::hash::Hash + 's>(&mut self, source: impl Fn(&Cx<'s, 'env>) -> K + 's) -> Which<'s, 's, K> {
        let chosen = self.input(source(self));
        // SAFETY: the allocation lives until the context is dropped.
        let keys: &'s WhichKeys = unsafe { &*self.alloc(WhichKeys::new()) };
        self.effect(source, move |cx, new| choose(cx, chosen, keys, new));
        Which { chosen, keys }
    }

    /// Creates a derived cell and computes it once.
    #[track_caller]
    pub fn derive<T: PartialEq + 's>(&mut self, f: impl Fn(&Cx<'s, 'env>) -> T + 's) -> &'s Derived<'s, T> {
        let id = self.add_node(Kind::Input);
        self.graph.get_mut().note_made(id, core::panic::Location::caller());
        let value = self.run_tracked(id, || f(self));
        let compute = self.alloc(Compute { cell: Derived { id, value: UnsafeCell::new(value), _brand: PhantomData }, f });
        let rule: *const (dyn Recompute<'s, 'env> + 's) = compute;
        self.graph.get_mut().set_kind(id, Kind::Derived(rule));
        // SAFETY: as in `state`; the cell lives inside its rule's allocation.
        unsafe { &(*compute).cell }
    }

    /// A derived cell whose rule edits its value in place, starting from
    /// `init`, and returns whether it changed: a reader re-runs only then.
    /// For a value worth keeping between runs (a string rewritten into its
    /// own buffer, a list updated where it differs) instead of built anew
    /// and compared.
    #[track_caller]
    pub fn derive_in_place<T: Clone + 's>(&mut self, init: T, f: impl Fn(&Cx<'s, 'env>, &mut T) -> bool + 's) -> &'s Derived<'s, T> {
        let id = self.add_node(Kind::Input);
        self.graph.get_mut().note_made(id, core::panic::Location::caller());
        let mut value = init;
        self.run_tracked(id, || f(self, &mut value));
        let compute = self.alloc(ComputeInPlace { cell: Derived { id, value: UnsafeCell::new(value), _brand: PhantomData }, f });
        let rule: *const (dyn Recompute<'s, 'env> + 's) = compute;
        self.graph.get_mut().set_kind(id, Kind::Derived(rule));
        // SAFETY: as in `derive`.
        unsafe { &(*compute).cell }
    }

    /// A derived cell you may also write ([`Writable`]): a write holds
    /// until something `f` read changes, and then `f`'s result replaces it.
    ///
    /// ```
    /// craft_reactive::root(|cx| {
    ///     let name = cx.input(String::from("Ada"));
    ///     let draft = cx.writable(|cx| cx[name].clone());
    ///     cx[draft].push('!');            // a local edit
    ///     assert_eq!(cx[draft], "Ada!");
    ///     cx[name] = "Grace".into();      // the source changed: reset
    ///     assert_eq!(cx[draft], "Grace");
    /// });
    /// ```
    #[track_caller]
    pub fn writable<T: PartialEq + 's>(&mut self, f: impl Fn(&Cx<'s, 'env>) -> T + 's) -> &'s Writable<'s, T> {
        let cell = self.derive(f);
        // SAFETY: `Writable` is a `repr(transparent)` wrapper of `Derived`.
        unsafe { &*(cell as *const Derived<'s, T> as *const Writable<'s, T>) }
    }

    /// An async value, as Solid 2.0's async memo: the answer of
    /// `fetch(question)` to the question `source` asks.
    ///
    /// - Before the first answer commits it is loading: `cx[res]` is `None`
    ///   outside rules, effects that read it hold, and [`Cx::loading`]
    ///   shows its fallback. `is_pending` is false: there is no verdict yet.
    /// - A new question (a different source value) starts a hold: the
    ///   resource is pending, reads outside rules keep the committed answer,
    ///   the input writes that asked are held with it, and effects that read
    ///   any of it hold. Holds that a run reads together merge, and reveal
    ///   together when their last fetch lands.
    /// - [`Cx::reload`] asks the same question again, quietly: not pending,
    ///   nothing held, and the fresh answer reveals when it lands.
    /// - A newer question cancels the older fetch. A question that depends
    ///   on another still in flight waits for it, then joins its hold.
    pub fn resource<S: PartialEq + Clone + 's, T: 's, Fut: Future<Output = T> + 's>(&mut self, source: impl Fn(&Cx<'s, 'env>) -> S + 's, fetch: impl FnMut(S) -> Fut + 's) -> &'s Resource<'s, T> {
        self.graph.get_mut().log_writes = true;
        let key = self.derive(source);
        let question = self.derive(move |cx| cx[key].clone());
        let signal = self.input(0u64);
        let reloads = self.input(0u64);
        let node = self.add_node(Kind::Input);
        let ptr = self.alloc(Resource {
            node, committed: UnsafeCell::new(None), staged: UnsafeCell::new(None), staged_group: core::cell::Cell::new(0), signal, reloads,
            group: core::cell::Cell::new(0), in_flight: core::cell::Cell::new(false), counted: core::cell::Cell::new(false), landings: core::cell::Cell::new(0),
        });
        // SAFETY: as in `input`.
        let res: &'s Resource<'s, T> = unsafe { &*ptr };
        let compute: *const (dyn Recompute<'s, 'env> + 's) = self.alloc(ResourceState { resource: ptr, key });
        self.start(node, compute);
        self.resources.push((node, reloads));
        // SAFETY: as in `input`.
        let current: &'s core::cell::Cell<Option<Task<'s>>> = unsafe { &*self.alloc(core::cell::Cell::new(None)) };
        self.wire_resource(res, key, question, current, fetch);
        res
    }

    /// A resource's fetching: an effect over its question and reloads that
    /// opens the hold, starts the fetch (cancelling the one in flight,
    /// kept in `current`) and lands its answer.
    pub(crate) fn wire_resource<S: PartialEq + Clone + 's, T: 's, Fut: Future<Output = T> + 's>(&mut self, res: &'s Resource<'s, T>, key: &'s Derived<'s, S>, question: &'s Derived<'s, S>, current: &'s core::cell::Cell<Option<Task<'s>>>, mut fetch: impl FnMut(S) -> Fut + 's) -> Effect<'s> {
        let (signal, reloads) = (res.signal, res.reloads);
        let key_node = key.id;
        let mut asked: Option<(S, u64)> = None;
        self.effect_with(true, move |cx| (cx[question].clone(), cx[reloads]), move |cx, (key, count)| {
            // A change of transition state re-runs the compute, not the question.
            if asked.as_ref().is_some_and(|(k, c)| *k == key && *c == count) { return; }
            let new_question = asked.as_ref().is_none_or(|(k, _)| *k != key);
            asked = Some((key.clone(), count));
            let graph = cx.graph.get_mut();
            let joined = graph.open(res.group.get());
            if new_question || joined {
                let key_group = graph.node_group.get(&key_node).copied().unwrap_or(0);
                let mut group = graph.union(if joined { res.group.get() } else { 0 }, key_group);
                if group == 0 { group = graph.new_group(); }
                if !res.counted.replace(true) {
                    graph.groups[group as usize].in_flight += 1;
                    graph.groups[group as usize].resources.push(signal.id);
                }
                if new_question { group = graph.hold_inputs(key_node, group); }
                res.group.set(group);
                res.in_flight.set(true);
            }
            graph.write(signal.id, ALL);
            if let Some(task) = current.take() { cx.cancel(task); }
            current.set(Some(cx.task(fetch(key), move |cx, answer| {
                let graph = cx.graph.get_mut();
                let group = if res.counted.get() { graph.find(res.group.get()) } else { 0 };
                // SAFETY: `&mut Cx`: no reference into the slots is alive.
                let (committed, staged) = unsafe { (&mut *res.committed.get(), &mut *res.staged.get()) };
                // A staged answer whose hold committed is final.
                if res.staged_group.get() != 0 && !graph.open(res.staged_group.get()) {
                    if let Some(old) = staged.take() { *committed = Some(old); }
                    res.staged_group.set(0);
                }
                // An answer in an open hold waits in it; any other is final.
                if graph.open(group) { *staged = Some(answer); res.staged_group.set(group); } else { *committed = Some(answer); *staged = None; res.staged_group.set(0); }
                res.in_flight.set(false);
                res.landings.set(res.landings.get() + 1);
                if res.counted.replace(false) {
                    let root = graph.find(res.group.get());
                    graph.groups[root as usize].in_flight -= 1;
                    if graph.groups[root as usize].in_flight == 0 { graph.ready.push(root); }
                }
                graph.write(signal.id, ALL);
            })));
        })
    }

    /// Ends a resource whose scope ended: its fetch is cancelled, its count
    /// in its hold released (so the hold can still commit), and it leaves
    /// the holds' and the reloads' lists.
    pub(crate) fn end_resource<T>(&mut self, res: &Resource<'s, T>, current: &core::cell::Cell<Option<Task<'s>>>) {
        if let Some(task) = current.take() { self.cancel(task); }
        let graph = self.graph.get_mut();
        if res.counted.replace(false) {
            let root = graph.find(res.group.get());
            graph.groups[root as usize].in_flight -= 1;
            if graph.groups[root as usize].in_flight == 0 { graph.ready.push(root); }
        }
        let signal = res.signal.id;
        for group in graph.groups.iter_mut() { group.resources.retain(|&r| r != signal); }
        self.resources.retain(|r| r.0 != res.node);
    }

    /// Whether a cell's value is the committed answer to an old question
    /// while a new one is in a hold, as Solid's `isPending`: false before the
    /// first answer (loading has no verdict) and during a quiet
    /// [`Cx::reload`]. Its reader re-runs when the verdict changes, and is
    /// not held by it, so a spinner shows while the content holds.
    pub fn is_pending<H: Read<'s> + ?Sized>(&self, handle: &H) -> bool {
        let id = handle.node();
        self.refresh(id);
        // A probe: its reader re-runs when the verdict changes, but is not
        // held by it (a spinner must show during the hold).
        self.graph.borrow_mut().track_quiet(id, ALL);
        self.graph.borrow().nodes[id as usize].hold & Hold::PENDING != 0
    }

    /// The newest value, as Solid's `latest`: what rules see, including
    /// answers landed in a hold that has not committed (outside rules, a
    /// plain read shows the committed value instead). It escapes the hold:
    /// a rule that reads through `latest` re-runs on changes but is not
    /// held, so it renders ahead (a selection highlight before the
    /// selected item's data arrives).
    pub fn latest<H: Read<'s> + ?Sized>(&self, handle: &H) -> &H::Value {
        let id = handle.node();
        self.refresh(id);
        self.graph.borrow_mut().track_quiet(id, handle.aspects());
        // SAFETY: as in `read`.
        unsafe { &*handle.value_ptr() }
    }

    /// Asks a resource's question again, quietly, as Solid's `refresh`.
    /// Inside an action ([`Cx::action`]) it is not quiet: the resource is
    /// pending in the action's hold, and its answer reveals with the
    /// action's end, as Solid's `refresh` of a target the action `affects`.
    pub fn reload<T>(&mut self, res: &Resource<'s, T>) {
        if self.action != 0 {
            let graph = self.graph.get_mut();
            let group = graph.union(res.group.get(), self.action);
            res.group.set(group);
        }
        self[res.reloads] += 1;
    }

    /// Whether the running cell has read anything pending so far.
    fn run_pending(&self) -> bool {
        self.graph.borrow().runs.last().is_some_and(|run| run.hold & (Hold::PENDING | Hold::LOADING) != 0)
    }

    /// Writes the running cell's value; see [`Cx::store_at`].
    #[inline]
    fn store<T>(&self, slot: &mut T, value: T) {
        let pending = self.graph.borrow().runs.last().is_some_and(|run| run.hold & Hold::PENDING != 0);
        if !pending { *slot = value; return; }
        let node = self.graph.borrow().runs.last().expect("a run is active").reader;
        self.hold(node, slot, value);
    }

    /// Writes `node`'s value. If the running cell is pending but its last
    /// run was final, and `node` holds nothing yet, the old value is held:
    /// it is the last final one, which reads outside rules keep seeing. (A
    /// cell never final has none to hold.) Returns whether it held.
    #[inline]
    fn store_at<T>(&self, node: u32, slot: &mut T, value: T) -> bool {
        let pending = self.graph.borrow().runs.last().is_some_and(|run| run.hold & Hold::PENDING != 0);
        if !pending { *slot = value; return false; }
        self.hold(node, slot, value)
    }

    #[cold]
    fn hold<T>(&self, node: u32, slot: &mut T, value: T) -> bool {
        let mut graph = self.graph.borrow_mut();
        let pending = true;
        let running = graph.runs.last().expect("a run is active").reader;
        // With no copy kept yet, the value in place is the last final one,
        // if the cell was ever final: any earlier pending overwrite kept one.
        let was_final = graph.nodes[running as usize].bits & FINAL != 0;
        if pending && was_final && !graph.held.contains_key(&node) {
            let old = Box::into_raw(Box::new(core::mem::replace(slot, value)));
            graph.held.insert(node, Owned { ptr: old as *mut u8, drop: drop_box::<T> });
            return true;
        }
        *slot = value;
        false
    }

    /// Drops what `node` holds: it is final, or was written directly.
    fn release(&self, node: u32) {
        let held = self.graph.borrow_mut().held.remove(&node);
        // SAFETY: the held value was boxed by `store_at`, and is dropped
        // once, outside the borrow (its drop cannot reach the graph). No
        // reference to it is alive: one is handed out only while the node
        // is clean, and it is released only when the node runs or is
        // written, which needs it not clean or `&mut Cx` (S4).
        if let Some(held) = held { unsafe { (held.drop)(held.ptr) }; }
    }

    /// Whether reads now see held values: outside rules, during a
    /// transition.
    #[inline]
    fn holding(&self) -> bool {
        let graph = self.graph.borrow();
        graph.runs.is_empty() && !graph.held.is_empty()
    }

    /// A collection key's value as this read sees it.
    #[inline]
    fn slot_value<'a, K, V>(&'a self, slot: &'a Slot<K, V>, holding: bool) -> Option<&'a V> {
        if holding && let Some(held) = self.graph.borrow().held.get(&slot.node.get()) {
            // SAFETY: a key's held copy is its `Option<V>`, live while held
            // (see `release`).
            return unsafe { &*(held.ptr as *const Option<V>) }.as_ref();
        }
        slot.value.as_ref()
    }

    /// Adds transition state to the running cell.
    fn mark(&self, hold: u8, group: u32) {
        let mut graph = self.graph.borrow_mut();
        let current = graph.runs.last().expect("a run is active").group;
        let joined = graph.union(current, group);
        let run = graph.runs.last_mut().expect("a run is active");
        run.hold |= hold;
        run.group = joined;
    }

    /// The running cell's transition state so far; clears it.
    fn take_hold(&self) -> (u8, u32) {
        let mut graph = self.graph.borrow_mut();
        let run = graph.runs.last_mut().expect("a run is active");
        (core::mem::take(&mut run.hold), core::mem::take(&mut run.group))
    }

    /// A loading boundary, as Solid 2.0's `Loading`: while `content` is
    /// loading (an async value it read has no committed answer), the cell
    /// shows `fallback` and is not loading itself, so effects below it apply.
    /// Once it has shown content it is disarmed: a later hold does not bring
    /// the fallback back; the content stays, pending, at its committed value.
    ///
    /// ```
    /// use std::future::pending;
    /// craft_reactive::root(|cx| {
    ///     let slow = cx.resource(|_| (), |()| pending::<u32>());
    ///     let view = cx.loading(|cx| format!("{:?}", cx[slow]), |_| "loading".into());
    ///     assert_eq!(cx[view], "loading");
    /// });
    /// ```
    pub fn loading<T: PartialEq + 's>(&mut self, content: impl Fn(&Cx<'s, 'env>) -> T + 's, fallback: impl Fn(&Cx<'s, 'env>) -> T + 's) -> &'s Derived<'s, T> {
        let armed = core::cell::Cell::new(true);
        let step = move |cx: &Cx<'s, 'env>| -> T {
            let new = content(cx);
            if !armed.get() { return new; }
            let (hold, group) = cx.take_hold();
            if hold & Hold::LOADING != 0 { return fallback(cx); }
            armed.set(false);
            cx.mark(hold, group);
            new
        };
        let id = self.add_node(Kind::Input);
        let first = self.run_tracked(id, || step(self));
        let cell = self.alloc(Derived { id, value: UnsafeCell::new(first), _brand: PhantomData });
        let compute: *const (dyn Recompute<'s, 'env> + 's) = self.alloc(Loading { cell, step });
        self.graph.get_mut().set_kind(id, Kind::Derived(compute));
        // SAFETY: as in `input`.
        unsafe { &*cell }
    }

    /// An error boundary, as Solid's, with errors as values: a cell showing
    /// `content`'s value, or `fallback(error)` when it is an error. A rule
    /// passes an error up with `?`. [`Cx::reset`] on the boundary reloads
    /// the resources it read, to try again.
    ///
    /// ```
    /// craft_reactive::root(|cx| {
    ///     let input = cx.input(String::from("12"));
    ///     let parsed = cx.derive(|cx| cx[input].parse::<i32>());
    ///     let view = cx.catch(|cx| Ok::<_, std::num::ParseIntError>((cx[parsed].clone()? * 2).to_string()), |_, e| format!("error: {e}"));
    ///     assert_eq!(cx[view], "24");
    ///     cx[input] = "x".into();
    ///     assert_eq!(cx[view], "error: invalid digit found in string");
    /// });
    /// ```
    pub fn catch<T: PartialEq + 's, E: 's>(&mut self, content: impl Fn(&Cx<'s, 'env>) -> Result<T, E> + 's, fallback: impl Fn(&Cx<'s, 'env>, &E) -> T + 's) -> &'s Derived<'s, T> {
        self.derive(move |cx| match content(cx) {
            Ok(value) => value,
            Err(error) => fallback(cx, &error),
        })
    }

    /// Reloads every resource `handle` read, directly or through other
    /// cells, as an error boundary's reset.
    pub fn reset<H: Read<'s> + ?Sized>(&mut self, handle: &H) {
        let graph = self.graph.get_mut();
        let mut seen = alloc::collections::BTreeSet::new();
        let mut stack = alloc::vec![handle.node()];
        let mut found = Vec::new();
        while let Some(id) = stack.pop() {
            if !seen.insert(id) { continue; }
            if let Some(&(_, reloads)) = self.resources.iter().find(|r| r.0 == id) { found.push(reloads); }
            stack.extend(graph.sources(id).iter().map(|s| s.0));
        }
        self.transaction(|cx| for reloads in found { cx[reloads] += 1; });
    }

    /// A cell showing `source`, which an action may override until it ends,
    /// as Solid 2.0's `createOptimistic`: a list showing an item the user
    /// just added before the server has it.
    ///
    /// [`Cx::set_optimistic`] writes it. A write made inside an action
    /// ([`Cx::action`]) shows until the action's hold commits: its future has
    /// finished, and every resource reloaded in it has landed. It is undone
    /// in the same round as those answers reveal, so the cell goes straight
    /// from the optimistic value to the server's, never back to the old one.
    /// A write made outside any action is undone when its transaction ends.
    pub fn optimistic<T: PartialEq + Clone + 's>(&mut self, source: impl Fn(&Cx<'s, 'env>) -> T + 's) -> &'s Optimistic<'s, T> {
        let overlay = self.input(None::<T>);
        let view = self.derive(move |cx| match &cx[overlay] { Some(value) => value.clone(), None => source(cx) });
        let ptr = self.alloc(Optimistic { overlay, view, by: core::cell::Cell::new(0) });
        // SAFETY: as in `input`.
        unsafe { &*ptr }
    }

    /// Shows `value` in `cell` until the running action ends, or, outside
    /// actions, until this transaction ends ([`Cx::optimistic`]).
    pub fn set_optimistic<T: PartialEq + 's>(&mut self, cell: &Optimistic<'s, T>, value: T) {
        let action = self.action;
        cell.by.set(action);
        // SAFETY: a cell of the root lives as long as the context; a scope's
        // cell drops its pending undos when the scope ends
        // (`Scoped::optimistic`), so no undo outlives its cell.
        let cell: &'s Optimistic<'s, T> = unsafe { &*(cell as *const Optimistic<'s, T>) };
        // Undone only if no later write has taken it over.
        let revert: Revert<'s, 'env> = Box::new(move |cx: &mut Cx<'s, 'env>| if cell.by.get() == action { cell.by.set(0); cx.set(cell.overlay, None); });
        let node = cell.view.id;
        if action == 0 { self.reverts.push((node, revert)); } else { self.overlays.push((action, node, revert)); }
        self.transaction(|cx| cx.set(cell.overlay, Some(value)));
    }

    /// Drops the pending undos of an optimistic cell whose scope ended.
    pub(crate) fn forget_optimistic(&mut self, node: u32) {
        self.overlays.retain(|o| o.1 != node);
        self.reverts.retain(|r| r.0 != node);
    }

    /// Keeps the running action open while other async work it started
    /// runs, as Solid's `affects`: a fetch a host library starts in an
    /// action (its own resource type) joins it here, and leaves with
    /// [`Cx::leave_action`] when it lands or is dropped. Outside actions,
    /// `None`.
    pub fn join_action(&mut self) -> Option<Joined> {
        if self.action == 0 { return None; }
        let graph = self.graph.get_mut();
        let root = graph.find(self.action);
        if graph.groups[root as usize].done { return None; }
        graph.groups[root as usize].in_flight += 1;
        Some(Joined(self.action))
    }

    /// Work that joined an action ([`Cx::join_action`]) is over.
    pub fn leave_action(&mut self, joined: Joined) {
        self.transaction(|cx| cx.end_action(joined.0));
    }

    /// A mutation, as Solid 2.0's `action`: `start` runs now, in a
    /// transaction, and returns the future that does the work (a request to
    /// the server); `done` runs with its output. Optimistic writes made in
    /// `start` or `done` show until the action ends, and resources reloaded
    /// there ([`Cx::reload`]) are pending in its hold. The action ends when
    /// its future has finished and every one of those resources has landed:
    /// then the answers reveal and the optimistic writes are undone, in one
    /// round.
    ///
    /// ```
    /// use std::future::ready;
    /// craft_reactive::root(|cx| {
    ///     let saved = cx.input(vec!["milk"]);
    ///     let shown = cx.optimistic(|cx| cx[saved].clone());
    ///     cx.action(|cx| {
    ///         let mut next = cx[shown].clone();
    ///         next.push("eggs");
    ///         cx.set_optimistic(shown, next);
    ///         assert_eq!(cx[shown], ["milk", "eggs"]);
    ///         ready(())
    ///     }, |cx, ()| cx[saved].push("eggs"));
    ///     cx.poll(&mut std::task::Context::from_waker(std::task::Waker::noop()));
    ///     assert_eq!(cx[shown], ["milk", "eggs"]);
    /// });
    /// ```
    pub fn action<T: 's, Fut: Future<Output = T> + 's>(&mut self, start: impl FnOnce(&mut Cx<'s, 'env>) -> Fut, done: impl FnOnce(&mut Cx<'s, 'env>, T) + 's) -> Action<'s> {
        let group = self.open_action();
        let outer = core::mem::replace(&mut self.action, group);
        let future = self.transaction(start);
        self.action = outer;
        let task = self.task(future, move |cx, output| {
            let outer = core::mem::replace(&mut cx.action, group);
            cx.transaction(|cx| done(cx, output));
            cx.action = outer;
            cx.end_action(group);
        });
        Action { task, group }
    }

    /// Stops an action: its future is dropped and `done` does not run; its
    /// optimistic writes are undone, and what it reloaded reveals when it
    /// lands. An action that already ended is left alone.
    pub fn cancel_action(&mut self, action: Action<'s>) {
        if self.generations[action.task.index] != action.task.generation || self.tasks.get_mut().get(action.task.index).is_none_or(|t| t.is_none()) { return; }
        self.cancel(action.task);
        self.transaction(|cx| cx.end_action(action.group));
    }

    /// A new hold for an action, open while its future runs.
    pub(crate) fn open_action(&mut self) -> u32 {
        let graph = self.graph.get_mut();
        let group = graph.new_group();
        graph.groups[group as usize].in_flight = 1;
        group
    }

    /// The action's own work is over: its hold commits once nothing else in
    /// it is in flight.
    pub(crate) fn end_action(&mut self, group: u32) {
        let graph = self.graph.get_mut();
        let root = graph.find(group);
        let entry = &mut graph.groups[root as usize];
        if entry.done { return; }
        entry.in_flight -= 1;
        if entry.in_flight == 0 { graph.ready.push(root); }
        // Committed at the end of the surrounding transaction's flush.
        self.flush();
    }

    /// A side effect: `compute` reads cells like a derive, and `apply`
    /// receives its result with `&mut Cx` (untracked, may write). `apply`
    /// runs once now, then at the end of every transaction in which
    /// `compute` re-ran to a different result (as Solid 2.0's
    /// `createEffect`): an equal result applies nothing, so an effect may
    /// read a whole model for one field of it. Its writes start the next
    /// round.
    pub fn effect<T: PartialEq + Clone + 's>(&mut self, compute: impl Fn(&Cx<'s, 'env>) -> T + 's, apply: impl FnMut(&mut Cx<'s, 'env>, T) + 's) -> Effect<'s> {
        self.effect_with(false, compute, apply)
    }

    /// An effect; a `fetcher` (a resource's) is delivered before others in
    /// each round, and holds only while its question waits on another.
    fn effect_with<T: PartialEq + Clone + 's>(&mut self, fetcher: bool, compute: impl Fn(&Cx<'s, 'env>) -> T + 's, mut apply: impl FnMut(&mut Cx<'s, 'env>, T) + 's) -> Effect<'s> {
        // A result with one value (`()`) never changes, so `apply` would run
        // once: return what `apply` depends on instead.
        const { assert!(core::mem::size_of::<T>() != 0, "an effect's compute must return the values its apply depends on (it returned a zero-sized value, which never changes)") };
        let id = self.add_node(Kind::Input);
        let first = self.run_tracked(id, || compute(self));
        // Owned by the effect's slot, not the root: a disposed effect frees it.
        let slot = Box::into_raw(Box::new(EffectCompute { value: UnsafeCell::new(Some(first.clone())), last: UnsafeCell::new(Some(first)), compute }));
        let compute_owned = owned_box(slot);
        let recompute: *const (dyn Recompute<'s, 'env> + 's) = slot;
        let index = self.free_outputs.pop().unwrap_or(self.outputs.len());
        let run = move |cx: &mut Cx<'s, 'env>| {
            // SAFETY: `&mut Cx`: the effect's compute is not running, and
            // nothing else reads its slot.
            // Held while its compute read something loading: it applies once
            // everything it read is final, so it never shows a mix.
            let held = if fetcher { Hold::WAITING } else { Hold::PENDING | Hold::LOADING };
            if cx.graph.get_mut().nodes[id as usize].hold & held != 0 { return; }
            if let Some(value) = unsafe { &mut *(*slot).value.get() }.take() {
                cx.run_cleanups(index);
                let outer = cx.applying.replace(index);
                apply(cx, value);
                cx.applying = outer;
            }
        };
        self.install_effect(id, index, recompute, compute_owned, Box::new(run), fetcher)
    }

    /// An effect's nodes and output, apart from its value's and closures'
    /// types (one copy for every effect's): `id` computes through
    /// `recompute`, output `index` runs `run`; its first value is applied
    /// now.
    #[inline(never)]
    fn install_effect(&mut self, id: u32, index: usize, recompute: *const (dyn Recompute<'s, 'env> + 's), compute_owned: Owned, run: Sink<'s, 'env>, fetcher: bool) -> Effect<'s> {
        self.graph.get_mut().set_kind(id, Kind::Derived(recompute));
        let out = self.add_node(Kind::Output(index));
        let graph = self.graph.get_mut();
        graph.nodes[id as usize].subscribers.push(out);
        graph.sources_mut(out).push((id, ALL));
        // A reused slot's next generation; slots whose generation would reach
        // `u32::MAX` are never freed for reuse (see `dispose`), so this
        // does not wrap and a stale handle never matches.
        let generation = self.outputs.get(index).map_or(0, |o| o.generation + 1);
        let output = OutputNode { node: out, sources: alloc::vec![id], run: Some(run), removed: false, cleanups: Vec::new(), first: fetcher, compute: Some(compute_owned), generation, made: self.effects_made };
        self.effects_made += 1;
        if index == self.outputs.len() { self.outputs.push(output); } else { self.outputs[index] = output; }
        self.transaction(|cx| cx.deliver_now(index));
        Effect { index, generation, _brand: PhantomData }
    }

    /// Registers `cleanup` to run before the current effect's next `apply`,
    /// when it is disposed, and when the root ends, as Solid's `onCleanup`.
    /// Outside an `apply`, it runs when the root ends. For what an `apply`
    /// starts: a task to cancel, an effect to dispose, a listener to remove.
    ///
    /// ```
    /// craft_reactive::root(|cx| {
    ///     let id = cx.input(1);
    ///     let log = cx.input(Vec::new());
    ///     cx.effect(|cx| cx[id], move |cx, id| {
    ///         cx[log].push(format!("open {id}"));
    ///         cx.on_cleanup(move |cx| cx[log].push(format!("close {id}")));
    ///     });
    ///     cx[id] = 2;
    ///     cx.flush();
    ///     assert_eq!(cx[log], ["open 1", "close 1", "open 2"]);
    /// });
    /// ```
    pub fn on_cleanup(&mut self, cleanup: impl FnOnce(&mut Cx<'s, 'env>) + 's) {
        match self.applying {
            Some(index) => self.outputs[index].cleanups.push(Box::new(cleanup)),
            None => self.root_cleanups.push(Box::new(cleanup)),
        }
    }

    /// Runs an effect's cleanups, newest first, in one transaction.
    fn run_cleanups(&mut self, index: usize) {
        if self.outputs[index].cleanups.is_empty() { return; }
        let cleanups = core::mem::take(&mut self.outputs[index].cleanups);
        self.transaction(|cx| for cleanup in cleanups.into_iter().rev() { cleanup(cx); });
    }

    /// Ends the root: stops every effect and runs all cleanups. Not on
    /// unwind; then the closures are only dropped.
    fn teardown(&mut self) {
        self.stop_scopes();
        for index in 0..self.outputs.len() {
            self.outputs[index].removed = true;
            self.outputs[index].run = None;
            self.run_cleanups(index);
        }
        while let Some(cleanup) = self.root_cleanups.pop() { self.transaction(cleanup); }
    }

    /// Runs an output's sink now, whatever its sources did.
    fn deliver_now(&mut self, w: usize) {
        if let Some(mut run) = self.outputs[w].run.take() {
            run(self);
            if !self.outputs[w].removed { self.outputs[w].run = Some(run); }
        }
    }

    /// Stops an effect: it never runs again (R6), and what it alone read
    /// may be collected.
    pub fn dispose(&mut self, effect: Effect<'s>) {
        let out = &mut self.outputs[effect.index];
        if out.removed || out.generation != effect.generation { return; }
        out.removed = true;
        out.run = None;
        self.run_cleanups(effect.index);
        let node = self.outputs[effect.index].node;
        let sources = core::mem::take(&mut self.outputs[effect.index].sources);
        let graph = self.graph.get_mut();
        for &source in &sources {
            let subs = &mut graph.nodes[source as usize].subscribers;
            subs.retain(|&s| s != node);
            // The effect's compute cell has no reader now: unlink it too.
            for (upstream, _) in graph.take_sources(source).iter().copied() {
                let subs = &mut graph.nodes[upstream as usize].subscribers;
                subs.retain(|&s| s != source);
                if subs.is_empty() { graph.orphans.push(upstream); }
            }
        }
        // Free the effect's nodes and its compute: nothing reads them, and
        // their ids are reused.
        for &id in sources.iter().chain([node].iter()) {
            graph.set_kind(id, Kind::Free);
            let n = &mut graph.nodes[id as usize];
            n.mark = Mark::Clean;
            n.hold = 0;
            n.subscribers.clear();
            graph.node_group.remove(&id);
            graph.free.push(id);
        }
        for &id in sources.iter() { self.release(id); }
        if let Some(compute) = self.outputs[effect.index].compute.take() {
            // SAFETY: the compute's node is freed above, so nothing reaches
            // it; it is dropped once. If this runs inside the effect's own
            // `apply`, that closure no longer touches the compute.
            unsafe { (compute.drop)(compute.ptr) };
        }
        // Retired at the last generation (`effect_with`).
        if self.outputs[effect.index].generation < u32::MAX - 1 { self.free_outputs.push(effect.index); }
    }

    /// Creates an empty collection.
    pub fn keyed<K: Ord + Clone + 's, V: 's>(&mut self) -> &'s Keyed<'s, K, V> {
        let structure = self.add_node(Kind::Input);
        let changes = self.add_node(Kind::Input);
        let ptr = self.alloc(Keyed::empty(structure, changes));
        // SAFETY: as in `input`.
        unsafe { &*ptr }
    }

    /// A derived collection whose rule edits its previous output in place
    /// (a [`Draft`]), as in Solid's `createProjection`. A reader of one key
    /// re-runs only when that key's value changes. The rule re-runs when what
    /// it read changes; how much it does then is up to it. For a collection
    /// mapped or filtered entry by entry, use [`Chain::collect`], which
    /// re-runs only the changed entries.
    ///
    /// ```
    /// craft_reactive::root(|cx| {
    ///     // A selection: changing it re-runs two readers, not all of them.
    ///     let selected = cx.input(Some(2u32));
    ///     let is_selected = cx.project(|cx, out| out.reconcile(cx[selected].map(|id| (id, ()))));
    ///     assert!(cx.get(is_selected, &2).is_some());
    ///     // A grouping: the rule rebuilds the groups; readers of unchanged
    ///     // groups do not re-run.
    ///     let tasks = cx.keyed::<u32, &str>();
    ///     cx.insert(tasks, 1, "home");
    ///     cx.insert(tasks, 2, "work");
    ///     let by_tag = cx.project(|cx, out| {
    ///         let mut groups = std::collections::BTreeMap::<&str, Vec<u32>>::new();
    ///         for (&id, &tag) in cx.iter(tasks) { groups.entry(tag).or_default().push(id); }
    ///         out.reconcile(groups);
    ///     });
    ///     assert_eq!(cx.get(by_tag, &"work"), Some(&vec![2]));
    /// });
    /// ```
    pub fn project<K: Ord + Clone + 's, V: PartialEq + 's>(&mut self, rule: impl Fn(&Cx<'s, 'env>, &mut Draft<'_, K, V>) + 's) -> &'s Projection<'s, K, V> {
        let (driver, keyed) = self.projection();
        let compute: *const (dyn Recompute<'s, 'env> + 's) = self.alloc(ProjectRule { keyed, rule, held: UnsafeCell::new(Vec::new()) });
        self.start(driver, compute);
        // SAFETY: `Projection` is `repr(transparent)`.
        unsafe { &*(keyed as *const Keyed<'s, K, V> as *const Projection<'s, K, V>) }
    }

    /// A slot in `Graph::maps` for a projection driven by `driver`.
    pub(crate) fn map_slot(&mut self, driver: u32) -> u32 {
        let graph = self.graph.get_mut();
        match graph.free_maps.pop() {
            Some(slot) => { graph.maps[slot as usize] = (driver, Vec::new()); slot }
            None => { graph.maps.push((driver, Vec::new())); graph.maps.len() as u32 - 1 }
        }
    }

    /// An empty projection and its driver node, not yet given a rule.
    fn projection<K: Ord + Clone + 's, V: 's>(&mut self) -> (u32, &'s Keyed<'s, K, V>) {
        let driver = self.add_node(Kind::Input);
        // The two collection-wide flags exist before the projection, which
        // is never written through its pointer after it is shared.
        let (structure, structure_flag) = self.new_flag(driver);
        let (changes, changes_flag) = self.new_flag(driver);
        let inner = KeyedInner { index: BTreeMap::new(), slots: Vec::new(), folds: Vec::new(), live: 0 };
        let flags = UnsafeCell::new(alloc::vec![structure_flag, changes_flag]);
        let ptr = self.alloc(Keyed { structure, changes, inner: UnsafeCell::new(inner), driver: Some(driver), flags, absent: RefCell::new(BTreeMap::new()), log: RefCell::new(None), places: RefCell::new(BTreeMap::new()), kept: RefCell::new(Arena::new(1024)), _brand: PhantomData });
        // SAFETY: as in `input`.
        (driver, unsafe { &*ptr })
    }

    /// Gives a projection's driver its rule and runs it.
    fn start(&mut self, driver: u32, compute: *const (dyn Recompute<'s, 'env> + 's)) {
        let graph = self.graph.get_mut();
        graph.set_kind(driver, Kind::Derived(compute));
        graph.nodes[driver as usize].mark = Mark::Dirty;
        self.refresh(driver);
    }

    /// Reads a key of a collection: its node, and for a projection's key
    /// (a plain node, which no rule computes) the projection's driver with
    /// no leaves: a change to the driver's sources marks the reader to be
    /// checked, and the driver's run marks it dirty only if it changes
    /// this key. Keys do not read the driver, so a run costs the keys it
    /// changed, not every key the projection has held.
    /// Takes on `id`'s transition state in the running rule, as a read of
    /// it would, without recording an edge.
    fn track_hold_of(&self, id: u32) {
        let mut graph = self.graph.borrow_mut();
        if graph.nodes[id as usize].hold != 0 && graph.runs.last().is_some_and(|run| run.reader != id) { graph.track_hold(id); }
    }

    #[inline]
    fn read_key(&self, driver: Option<u32>, node: u32, aspects: Aspects) {
        self.refresh(node);
        self.track(node, aspects);
        if let Some(driver) = driver && !self.graph.borrow().nodes[node as usize].is_derived() { self.track(driver, Aspects::NONE); }
    }

    /// A projection's run changed a key: its readers become dirty, as a
    /// rule's changed value makes its own readers (not a write: nothing
    /// is logged for a transition).
    fn key_changed(&self, node: u32) {
        self.graph.borrow_mut().changed(node, ALL);
    }

    /// A flag node reading `driver`, and its allocation (freed by its
    /// projection).
    fn new_flag(&self, driver: u32) -> (u32, *mut Flag) {
        let node = self.new_node();
        let flag = Box::into_raw(Box::new(Flag { driver, changed: core::cell::Cell::new(false) }));
        let erased: *const (dyn Recompute<'s, 'env> + 's) = flag;
        self.wire_flag(node, driver, erased);
        (node, flag)
    }

    /// Mutable access to a collection's storage, with the changed slot
    /// marked: its entry, `changes`, and its folds.
    fn keyed_write<'a, K, V>(&'a mut self, keyed: &Keyed<'s, K, V>, slot: u32, structural: bool) -> &'a mut KeyedInner<'s, K, V> {
        self.keyed_write_aspects(keyed, slot, structural, ALL)
    }

    /// [`keyed_write`](Self::keyed_write) of `aspects` of the entry (a
    /// field of a model entry): its readers of other fields stay clean.
    /// Readers of the whole collection (iteration, folds) count it whole.
    fn keyed_write_aspects<'a, K, V>(&'a mut self, keyed: &Keyed<'s, K, V>, slot: u32, structural: bool, aspects: Aspects) -> &'a mut KeyedInner<'s, K, V> {
        self.collect_if_many();
        let graph = self.graph.get_mut();
        // SAFETY: `&mut self` means no shared reference into any value is
        // alive; the storage lives as long as the context.
        let inner = unsafe { &mut *keyed.inner.get() };
        // No aspects: nothing changed.
        if aspects.is_empty() { return inner; }
        // An entry no rule has read has no node, and no reader to mark.
        let node = inner.slots[slot as usize].node.get();
        if node != NO_NODE { graph.write(node, aspects); }
        graph.write(keyed.changes, ALL);
        if structural { graph.write(keyed.structure, ALL); }
        // SAFETY: folds are owned by the context and outlive the collection's use.
        for &fold in &inner.folds { unsafe { (*fold).touch(slot) }; }
        ChangeLog::note(&keyed.log, slot);
        inner
    }

    /// Inserts or replaces a key's value; returns the old value.
    pub fn insert<K: Ord + Clone, V>(&mut self, keyed: &Keyed<'s, K, V>, key: K, value: V) -> Option<V> {
        // SAFETY: `&mut self`: no shared reference into the collection is alive.
        let inner = unsafe { &mut *keyed.inner.get() };
        // One search: the key's place in the index, found or made.
        let slot = match inner.index.entry(key) {
            btree_map::Entry::Occupied(entry) => *entry.get(),
            btree_map::Entry::Vacant(entry) => {
                // A node only if a rule read the key while absent; else one
                // when a rule first reads it.
                let mut absent = keyed.absent.borrow_mut();
                let node = if absent.is_empty() { NO_NODE } else { absent.remove(entry.key()).unwrap_or(NO_NODE) };
                let slot = inner.slots.len() as u32;
                inner.slots.push(Slot { node: core::cell::Cell::new(node), key: entry.key().clone(), value: None });
                entry.insert(slot);
                slot
            }
        };
        let structural = unsafe { &*keyed.inner.get() }.slots[slot as usize].value.is_none();
        let inner = self.keyed_write(keyed, slot, structural);
        if structural { inner.live += 1; }
        inner.slots[slot as usize].value.replace(value)
    }

    /// Removes a key; returns its value.
    pub fn remove<K: Ord, V>(&mut self, keyed: &Keyed<'s, K, V>, key: &K) -> Option<V> {
        // SAFETY: `&mut self`: no shared reference into the collection is alive.
        let inner = unsafe { &*keyed.inner.get() };
        let &slot = inner.index.get(key)?;
        inner.slots[slot as usize].value.as_ref()?;
        let inner = self.keyed_write(keyed, slot, true);
        inner.live -= 1;
        inner.slots[slot as usize].value.take()
    }

    /// A key's value, to change in place. The entry counts as changed.
    pub fn get_mut<'a, K: Ord, V>(&'a mut self, keyed: &'a Keyed<'s, K, V>, key: &K) -> Option<&'a mut V> {
        self.get_mut_aspects(keyed, key, ALL)
    }

    /// [`get_mut`](Self::get_mut), counting only `aspects` of the entry as
    /// changed (a model entry's field).
    fn get_mut_aspects<'a, K: Ord, V>(&'a mut self, keyed: &'a Keyed<'s, K, V>, key: &K, aspects: Aspects) -> Option<&'a mut V> {
        // SAFETY: `&mut self`: no shared reference into the collection is alive.
        let inner = unsafe { &*keyed.inner.get() };
        let &slot = inner.index.get(key)?;
        inner.slots[slot as usize].value.as_ref()?;
        self.keyed_write_aspects(keyed, slot, false, aspects).slots[slot as usize].value.as_mut()
    }

    /// The collection's storage, for reading, with a projection brought up
    /// to date first.
    #[inline]
    fn keyed_read<'a, K, V>(&'a self, keyed: &'a Keyed<'s, K, V>) -> &'a KeyedInner<'s, K, V> {
        if let Some(driver) = keyed.driver { self.refresh(driver); }
        // SAFETY: a collection's entries change only through `&mut Cx`, and
        // a projection's only while its driver is not clean, which it is now
        // and stays for this shared borrow of the context (S4).
        unsafe { &*keyed.inner.get() }
    }

    /// Reads a collection node: brings a projection's flag up to date, then
    /// tracks it.
    #[inline]
    fn read_node(&self, node: u32) {
        self.refresh(node);
        self.track(node, ALL);
    }

    /// A key's value. Tracks that key only; for an absent key, insertions
    /// and removals.
    pub fn get<'a, K: Ord + Clone + 's, V: 's, C: Collection<'s, K, V> + ?Sized>(&'a self, collection: &'a C, key: &K) -> Option<&'a V> {
        self.get_aspects(collection, key, ALL)
    }

    /// [`get`](Self::get), tracking only `aspects` of the entry (a model
    /// entry's field).
    fn get_aspects<'a, K: Ord + Clone + 's, V: 's, C: Collection<'s, K, V> + ?Sized>(&'a self, collection: &'a C, key: &K, aspects: Aspects) -> Option<&'a V> {
        let keyed = collection.keyed();
        let inner = self.keyed_read(keyed);
        match inner.index.get(key) {
            Some(&slot) => {
                let entry = &inner.slots[slot as usize];
                // Outside a rule there is nothing to track: an entry with no
                // node keeps none.
                if entry.node.get() == NO_NODE && self.graph.borrow().runs.is_empty() { return self.slot_value(entry, self.holding()); }
                // A removed key keeps its slot; reinserting writes its node.
                let node = self.entry_node(entry);
                self.read_key(keyed.driver, node, aspects);
                self.slot_value(entry, self.holding())
            }
            None => {
                let existing = keyed.absent.borrow().get(key).copied();
                let node = existing.unwrap_or_else(|| {
                    let node = self.new_node();
                    keyed.absent.borrow_mut().insert(key.clone(), node);
                    node
                });
                self.read_key(keyed.driver, node, ALL);
                None
            }
        }
    }

    /// The number of keys. Tracks insertions and removals.
    pub fn len<K: 's, V: 's, C: Collection<'s, K, V> + ?Sized>(&self, collection: &C) -> usize {
        let keyed = collection.keyed();
        let inner = self.keyed_read(keyed);
        self.read_node(keyed.structure);
        let holding = self.holding();
        // During a transition a read outside rules sees held values: count.
        if holding { return inner.slots.iter().filter(|s| self.slot_value(s, true).is_some()).count(); }
        debug_assert_eq!(inner.live, inner.slots.iter().filter(|s| s.value.is_some()).count());
        inner.live
    }

    /// The keys in order. Tracks insertions and removals, not values.
    pub fn keys<'a, K: 's, V: 's, C: Collection<'s, K, V> + ?Sized>(&'a self, collection: &'a C) -> impl Iterator<Item = &'a K> {
        let keyed = collection.keyed();
        let inner = self.keyed_read(keyed);
        self.read_node(keyed.structure);
        let holding = self.holding();
        inner.index.iter().filter(move |&(_, &slot)| self.slot_value(&inner.slots[slot as usize], holding).is_some()).map(|(k, _)| k)
    }

    /// Every entry in key order. Tracks every change.
    pub fn iter<'a, K: 's, V: 's, C: Collection<'s, K, V> + ?Sized>(&'a self, collection: &'a C) -> impl Iterator<Item = (&'a K, &'a V)> {
        let keyed = collection.keyed();
        let inner = self.keyed_read(keyed);
        self.read_node(keyed.changes);
        let holding = self.holding();
        inner.index.iter().filter_map(move |(k, &slot)| self.slot_value(&inner.slots[slot as usize], holding).map(|v| (k, v)))
    }

    /// The keys of `collection` changed since `since`, and the change count
    /// now (pass it as `since` next time). `None` when the changes since
    /// then are not known (the first call, with `since` 0): read the whole
    /// collection then. A removed key is listed too (`get` says it is gone).
    /// Tracks every change, as `iter` does, but costs what changed: for
    /// code that keeps its own index of a collection (an order, a copy).
    pub fn changed_since<K: Clone + 's, V: 's, C: Collection<'s, K, V> + ?Sized>(&self, collection: &C, since: u64) -> (Option<Vec<K>>, u64) {
        let keyed = collection.keyed();
        let inner = self.keyed_read(keyed);
        self.read_node(keyed.changes);
        let mut log = keyed.log.borrow_mut();
        let log = log.get_or_insert_with(|| ChangeLog { count: 1, by_count: BTreeMap::new(), at: Vec::new() });
        if since == 0 || since > log.count { return (None, log.count); }
        let keys = log.by_count.range(since + 1..).map(|(_, &slot)| inner.slots[slot as usize].key.clone()).collect();
        (Some(keys), log.count)
    }

    /// A derived cell per key: `rule` runs for a key on its first read
    /// ([`Cx::at`]), and again only when what it read changes. Members are
    /// created on demand, also from inside other rules.
    pub fn family<K: Ord + Clone + 's, V: PartialEq + 's>(&mut self, rule: impl Fn(&Cx<'s, 'env>, &K) -> V + 's) -> &'s Family<'s, K, V> {
        self.recursive_family(move |cx, _, key| rule(cx, key))
    }

    /// A family whose rule may read other keys of the same family, for
    /// attributes defined over a structure (a node's depth from its
    /// parent's, a folder's size from its children's). A key that reaches
    /// itself is a cycle and panics.
    pub fn recursive_family<K: Ord + Clone + 's, V: PartialEq + 's, F: Fn(&Cx<'s, 'env>, &'s Family<'s, K, V>, &K) -> V + 's>(&mut self, rule: F) -> &'s Family<'s, K, V> {
        let rule = Box::into_raw(Box::new(RuleFor::<'env, F>(rule, PhantomData)));
        let rule_owned = Owned { ptr: rule as *mut u8, drop: drop_box::<RuleFor<'env, F>> };
        let family = Family { members: RefCell::new(BTreeMap::new()), rule, rule_owned, _brand: PhantomData };
        let ptr = self.alloc(family);
        // SAFETY: as in `input`.
        unsafe { &*ptr }
    }

    /// A family's value for `key`, creating its cell on first read.
    pub fn at<'a, K: Ord + Clone + 's, V: PartialEq + 's>(&'a self, family: &'a Family<'s, K, V>, key: &K) -> &'a V {
        // SAFETY: a member keeps its family's address, and a member never
        // outlives its family: the family's drop frees its members, and a
        // scope-owned family's members leave the graph with the scope
        // (`OwnedNodes`), before its memory goes. A root family lives for
        // `'s` already.
        let family: &'s Family<'s, K, V> = unsafe { &*(family as *const Family<'s, K, V>) };
        let existing = family.members.borrow().get(key).copied();
        let cell = match existing {
            Some(Some(member)) => member.cell,
            Some(None) => panic!("cycle: a family member read while it is being created"),
            None => self.create_member(family, key),
        };
        // SAFETY: members live as long as their family, which lives as long
        // as the context.
        self.read(unsafe { &*cell }, true)
    }

    fn create_member<K: Ord + Clone, V: PartialEq>(&self, family: &'s Family<'s, K, V>, key: &K) -> *const Derived<'s, V> {
        family.members.borrow_mut().insert(key.clone(), None);
        let id = self.new_node();
        // If the rule panics (a cycle, say), the member was never made:
        // forget the placeholder, so a later read creates it afresh instead
        // of reporting a cycle forever, and free the node its partial run
        // subscribed.
        struct Abandon<'a, 's, 'env, K: Ord, V> { cx: &'a Cx<'s, 'env>, family: &'s Family<'s, K, V>, key: &'a K, id: u32, done: bool }
        impl<K: Ord, V> Drop for Abandon<'_, '_, '_, K, V> {
            fn drop(&mut self) {
                if self.done { return; }
                if let Ok(mut members) = self.family.members.try_borrow_mut() { members.remove(self.key); }
                if let Ok(mut graph) = self.cx.graph.try_borrow_mut() {
                    let id = self.id;
                    for (source, _) in graph.take_sources(id).iter().copied() {
                        graph.nodes[source as usize].subscribers.retain(|&s| s != id);
                    }
                    graph.node_group.remove(&id);
                    graph.set_kind(id, Kind::Free);
                    graph.nodes[id as usize].mark = Mark::Clean;
                    graph.free.push(id);
                }
            }
        }
        let mut abandon = Abandon { cx: self, family, key, id, done: false };
        // SAFETY: the rule lives as long as the family; `self` is the
        // context it was made in.
        let value = self.run_tracked(id, || unsafe { (*family.rule).compute(self as *const Self as *const (), family, key) });
        abandon.done = true;
        let cell = Box::into_raw(Box::new(Derived { id, value: UnsafeCell::new(value), _brand: PhantomData }));
        let compute = Box::into_raw(Box::new(MemberCompute { cell, key: key.clone(), family }));
        let owned = [
            Owned { ptr: compute as *mut u8, drop: drop_box::<MemberCompute<'s, K, V>> },
            Owned { ptr: cell as *mut u8, drop: drop_box::<Derived<'s, V>> },
        ];
        let compute: *const (dyn Recompute<'s, 'env> + 's) = compute;
        let mut graph = self.graph.borrow_mut();
        graph.set_kind(id, Kind::Derived(compute));
        // Read untracked or by nobody, it is collected after the transaction.
        graph.orphans.push(id);
        family.members.borrow_mut().insert(key.clone(), Some(Member { cell, owned }));
        cell
    }

    fn new_node(&self) -> u32 {
        self.graph.borrow_mut().add(Kind::Input)
    }

    /// A collection entry's node, made the first time a rule reads it.
    #[inline]
    fn entry_node<K, V>(&self, slot: &Slot<K, V>) -> u32 {
        let node = slot.node.get();
        if node != NO_NODE { return node; }
        let node = self.new_node();
        slot.node.set(node);
        node
    }

    /// Makes `node` a cell computed by `flag`, reading `index`.
    fn wire_flag(&self, node: u32, index: u32, flag: *const (dyn Recompute<'s, 'env> + 's)) {
        let mut graph = self.graph.borrow_mut();
        graph.set_kind(node, Kind::Derived(flag));
        graph.sources_mut(node).push((index, ALL));
        graph.nodes[index as usize].subscribers.push(node);
    }

    /// Runs `future` and delivers its output as `done(cx, output)`, in a
    /// transaction of its own, from the [`Cx::poll`] that finds it ready.
    /// Streams, timers and resources are compositions: a task whose `done`
    /// writes an input and starts the next task.
    pub fn task<T: 's>(&mut self, future: impl Future<Output = T> + 's, done: impl FnOnce(&mut Cx<'s, 'env>, T) + 's) -> Task<'s> {
        let mut future = Box::pin(future);
        let mut done = Some(done);
        self.spawn(TaskSlot {
            poll: Box::new(move |waker| match future.as_mut().poll(waker) {
                Poll::Ready(output) => {
                    let done = done.take().expect("a finished task is not polled again");
                    Poll::Ready(Box::new(move |cx: &mut Cx<'s, 'env>| done(cx, output)) as Deliver<'s, 'env>)
                }
                Poll::Pending => Poll::Pending,
            }),
            once: true,
        })
    }

    fn spawn(&mut self, slot: TaskSlot<'s, 'env>) -> Task<'s> {
        let tasks = self.tasks.get_mut();
        // A free slot whose next generation stays below `u32::MAX`; one that
        // would reach it is retired, so a stale handle never matches.
        let generations = &self.generations;
        let index = match tasks.iter().enumerate().position(|(i, t)| t.is_none() && generations[i] < u32::MAX - 1) {
            Some(i) => { tasks[i] = Some(slot); i }
            None => { tasks.push(Some(slot)); self.generations.push(0); tasks.len() - 1 }
        };
        self.generations[index] += 1;
        Task { index, generation: self.generations[index], _brand: PhantomData }
    }

    /// Stops a task: its future is dropped, which cancels it. A task that
    /// already finished is left alone, as is whatever reuses its slot.
    pub fn cancel(&mut self, task: Task<'s>) {
        if self.generations[task.index] != task.generation { return; }
        if let Some(slot) = self.tasks.get_mut().get_mut(task.index) { *slot = None; }
    }

    /// Polls every task once with the host's waker, and delivers what is
    /// ready, each in its own transaction. Returns whether tasks remain.
    pub fn poll(&mut self, waker: &mut Context<'_>) -> bool {
        self.poll_delivered(waker);
        self.tasks.get_mut().iter().any(Option::is_some)
    }

    /// [`Cx::poll`], returning how many results it delivered: for a host
    /// loop that repeats while work lands (a delivery may start more).
    pub fn poll_delivered(&mut self, waker: &mut Context<'_>) -> usize {
        let mut ready = Vec::new();
        let count = self.tasks.get_mut().len();
        for i in 0..count {
            // Polled outside any borrow of the task list: a future cannot
            // reach the context, but delivery below may add tasks.
            let Some(mut slot) = self.tasks.get_mut()[i].take() else { continue };
            let result = (slot.poll)(waker);
            let keep = !(slot.once && result.is_ready());
            if keep && self.tasks.get_mut()[i].is_none() { self.tasks.get_mut()[i] = Some(slot); }
            if let Poll::Ready(deliver) = result { ready.push(deliver); }
        }
        let delivered = ready.len();
        for deliver in ready { self.transaction(deliver); }
        delivered
    }

    /// Delivers what writes outside a transaction left pending, as a
    /// transaction's end does: effects run until nothing more changes,
    /// holds that can commit commit, binding families deliver, ended scopes
    /// are freed. Inside a transaction (or while effects run) it does
    /// nothing: the transaction delivers at its end, all of its writes at
    /// once.
    ///
    /// ```
    /// craft_reactive::root(|cx| {
    ///     let x = cx.input(1);
    ///     let seen = cx.input(0);
    ///     cx.effect(move |cx| cx[x], move |cx, v| cx[seen] = v);
    ///     cx[x] = 2;
    ///     assert_eq!(cx[seen], 1, "a write outside a transaction waits");
    ///     cx.flush();
    ///     assert_eq!(cx[seen], 2);
    /// });
    /// ```
    pub fn flush(&mut self) {
        if self.depth == 0 { self.flush_rounds(); self.free_ended(); self.revert_outside_actions(); }
    }

    /// Groups writes: outputs are delivered once, when the outermost transaction ends.
    pub fn transaction<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        self.depth += 1;
        let out = f(self);
        self.end_transaction();
        out
    }

    /// A transaction's end, apart from its closure: one copy for every
    /// transaction's (`transaction` is generic, and made once per closure).
    #[inline(never)]
    fn end_transaction(&mut self) {
        self.depth -= 1;
        if self.depth == 0 { self.flush_rounds(); self.free_ended(); self.revert_outside_actions(); }
    }

    /// Undoes the optimistic writes made outside actions, once their
    /// transaction has flushed: there is no action whose end they wait for.
    fn revert_outside_actions(&mut self) {
        while !self.reverts.is_empty() {
            let reverts = core::mem::take(&mut self.reverts);
            self.depth += 1;
            for (_, revert) in reverts { revert(self); }
            self.depth -= 1;
            self.flush_rounds();
            self.free_ended();
        }
    }

    /// A model's fields, each borrowed mutably at once: destructure the
    /// result as the model (`let AppMut { title, mut count, .. } =
    /// cx.fields(app);`) and use each field as a `&mut` of its own. The
    /// compiler checks they are different fields, as for any struct's.
    /// Reading a field marks nothing; the first write through one marks
    /// that field alone, so only its readers run again. A nested model's
    /// fields are its own `…Mut` struct, destructured in the same pattern.
    ///
    /// ```
    /// #[derive(Clone, PartialEq, craft_reactive::Model)]
    /// pub struct Settings { pub volume: u32, pub muted: bool }
    /// #[derive(Clone, PartialEq, craft_reactive::Model)]
    /// pub struct App { pub title: String, pub count: u32, #[model] pub settings: Settings }
    ///
    /// fn bump(n: &mut u32) { *n += 1; }
    ///
    /// craft_reactive::root(|cx| {
    ///     let app = cx.model(App { title: "a".into(), count: 0, settings: Settings { volume: 5, muted: false } });
    ///     let AppMut { title, mut count, settings: SettingsMut { mut volume, .. }, .. } = cx.fields(app);
    ///     *count = 7;
    ///     bump(&mut count);
    ///     *volume += title.len() as u32;
    ///     assert_eq!((cx[app.count], cx[app.settings.volume]), (8, 6));
    /// });
    /// ```
    ///
    /// The same field twice does not compile, nor does `cx` while a field
    /// is borrowed:
    ///
    /// ```compile_fail,E0499
    /// #[derive(Clone, PartialEq, craft_reactive::Model)]
    /// pub struct App { pub title: String, pub count: u32 }
    ///
    /// craft_reactive::root(|cx| {
    ///     let app = cx.model(App { title: "a".into(), count: 0 });
    ///     let AppMut { mut count, .. } = cx.fields(app);
    ///     let a = &mut *count;
    ///     let b = &mut *count;
    ///     *a += *b;
    /// });
    /// ```
    ///
    /// ```compile_fail,E0502
    /// #[derive(Clone, PartialEq, craft_reactive::Model)]
    /// pub struct App { pub title: String, pub count: u32 }
    ///
    /// craft_reactive::root(|cx| {
    ///     let app = cx.model(App { title: "a".into(), count: 0 });
    ///     let AppMut { mut count, .. } = cx.fields(app);
    ///     let title = cx[app.title].len();
    ///     *count = title as u32;
    /// });
    /// ```
    ///
    /// A [`lens`] is not lent from (its value's fields are not the cell's):
    ///
    /// ```compile_fail,E0277
    /// #[derive(Clone, PartialEq, craft_reactive::Model)]
    /// pub struct App { pub title: String, pub count: u32 }
    ///
    /// craft_reactive::root(|cx| {
    ///     let pair = cx.input((App { title: "a".into(), count: 0 }, 1u32));
    ///     let app = craft_reactive::lens(pair, |p| &p.0, |p| &mut p.0);
    ///     let AppMut { mut count, .. } = cx.fields(&app);
    ///     *count += 1;
    /// });
    /// ```
    pub fn fields<'a, H: Lend<'s, Value = T> + ?Sized, T: Model + 's>(&'a mut self, handle: &H) -> T::Mut<'a> {
        let base = Place::aspect_base(handle);
        // The value, brought up to date (a writable derive) with nothing
        // marked yet. It lives outside the context's own bytes.
        let value: *mut T = handle.write_aspects(self, Aspects::NONE);
        // Then the marker, which reads the place's bookkeeping before any
        // field is lent and keeps a pointer to the context: taken last, so
        // no later use of `self` invalidates it, and the result borrows
        // `self` for `'a`.
        let marker = handle.marker(self).outlive();
        // SAFETY: `self` stays borrowed exclusively for `'a` by the result,
        // and the value lives in its place for as long as the context.
        T::split(unsafe { &mut *value }, base, marker)
    }

    /// Writes `value` unless it equals the current one.
    pub fn set<H: Write<'s, Value = T> + ?Sized, T: PartialEq>(&mut self, place: &H, value: T) {
        if self[place] != value { self[place] = value; }
    }

    /// Writes `value` and returns the old one.
    pub fn replace<T>(&mut self, state: &'s Input<'s, T>, value: T) -> T {
        core::mem::replace(&mut self[state], value)
    }

    /// Writes `T::default()` and returns the old value.
    pub fn take<T: Default>(&mut self, state: &'s Input<'s, T>) -> T {
        core::mem::take(&mut self[state])
    }

    /// Reads without recording a dependency.
    pub fn untracked<H: Read<'s> + ?Sized>(&self, handle: &H) -> &H::Value {
        self.read(handle, false)
    }

    /// Takes the diagnostics reported so far.
    pub fn take_diagnostics(&mut self) -> Vec<Diagnostic> {
        core::mem::take(&mut self.graph.get_mut().diagnostics)
    }

    #[doc(hidden)]
    /// Graph nodes allocated, freed ones included: for tests of reuse.
    pub fn __node_count(&self) -> usize { self.graph.borrow().nodes.len() }

    /// Whether anything reads `handle` now: a rule, a derived cell or an
    /// effect subscribed to it. A host asks it of an animation clock: no
    /// reader, no frame to schedule.
    pub fn is_observed<H: Read<'s> + ?Sized>(&self, handle: &H) -> bool {
        !self.graph.borrow().nodes[handle.node() as usize].subscribers.is_empty()
    }

    /// Checks rule 1 (`Build systems à la carte`, Definition 3.6): each
    /// clean derived cell, effect compute and binding is recomputed from
    /// the current values and compared with what it holds. A mismatch is a
    /// rule that read something the graph did not track (a thread-local,
    /// the window) or that is not deterministic. A debugging aid: it runs
    /// every rule once, and a rule that reads a cell not yet up to date
    /// brings it up to date.
    #[doc(hidden)]
    pub fn __audit(&self) -> Vec<Mismatch> {
        // The clean, final rules: a dirty one would run, a held one shows a
        // value on purpose not yet its rule's.
        let audited: Vec<(u32, *const (dyn Recompute<'s, 'env> + 's))> = {
            let graph = self.graph.borrow();
            (0..graph.nodes.len() as u32).filter_map(|id| match graph.kind(id) {
                Kind::Derived(rule) if graph.nodes[id as usize].mark == Mark::Clean && graph.nodes[id as usize].hold == 0 => Some((id, rule)),
                _ => None,
            }).collect()
        };
        let mut mismatches = Vec::new();
        for (id, rule) in audited {
            // Freed by an earlier audit's reads (a family member collected)?
            if !matches!(self.graph.borrow().kind(id), Kind::Derived(_)) { continue; }
            // SAFETY: a live node's rule lives as long as it.
            let rule = unsafe { &*rule };
            if rule.audit(self, id) == Some(false) { mismatches.push(Mismatch { site: rule.site() }); }
        }
        mismatches
    }

    /// Runs `f`, and what it read: the cells, outside any rule (one it brings
    /// up to date runs as usual). Makes no node and subscribes to nothing:
    /// the dependencies a rule with `f`'s code would have, extracted by a
    /// run (`FAMILIES.md` §3.9). Inside a rule, its reads are the rule's,
    /// and the trace is empty.
    pub fn trace<T>(&self, f: impl FnOnce(&Self) -> T) -> (T, Trace) {
        let outer = self.graph.borrow_mut().probe.replace(Vec::new());
        let value = f(self);
        let nodes = core::mem::replace(&mut self.graph.borrow_mut().probe, outer).unwrap_or_default();
        (value, Trace { nodes })
    }

    /// What derived cell `cell` read in its last run (none for a plain cell).
    pub fn dependencies<H: Read<'s> + ?Sized>(&self, cell: &H) -> Trace {
        Trace { nodes: self.graph.borrow().sources(cell.node()).iter().map(|&(id, _)| id).collect() }
    }

    /// Live nodes by kind, derived cells by the type of their rule
    /// ([`Census`]).
    #[doc(hidden)]
    pub fn __census(&self) -> Census {
        let graph = self.graph.borrow();
        let mut census = Census::default();
        let mut by: BTreeMap<&'static str, usize> = BTreeMap::new();
        for id in 0..graph.nodes.len() {
            match graph.kind(id as u32) {
                Kind::Input => census.inputs += 1,
                Kind::Output(_) => census.outputs += 1,
                // SAFETY: a live derived cell's rule lives as long as it.
                Kind::Derived(rule) => *by.entry(unsafe { (*rule).site() }).or_default() += 1,
                Kind::Free => {}
            }
        }
        census.derived = by.into_iter().collect();
        census.derived.sort_by(|a, b| b.1.cmp(&a.1));
        census
    }

    /// Bytes per graph node and per edge (one subscriber entry plus one
    /// source entry), for benchmarks.
    #[doc(hidden)]
    pub fn __sizes() -> (usize, usize) {
        (core::mem::size_of::<Node>(), core::mem::size_of::<(u32, Aspects)>() + core::mem::size_of::<u32>())
    }

    #[inline]
    fn read<H: Read<'s> + ?Sized>(&self, handle: &H, track: bool) -> &H::Value {
        let id = handle.node();
        // Fast path, inline and one borrow: the cell needs no refresh (an
        // input, or a clean derived cell) and no transition shows another
        // value.
        {
            let mut graph = self.graph.borrow_mut();
            let node = &graph.nodes[id as usize];
            let current = !node.is_derived() || node.mark == Mark::Clean;
            let plain = !graph.runs.is_empty() || (node.hold == 0 && graph.held.is_empty());
            if current && plain {
                if track { graph.track(id, handle.aspects()); }
                // SAFETY: as below.
                return unsafe { &*handle.value_ptr() };
            }
            // A derived cell to bring up to date, outside a transition: one
            // call (`refresh`), then as above.
            if !current && plain {
                drop(graph);
                self.refresh(id);
                let mut graph = self.graph.borrow_mut();
                if !graph.runs.is_empty() || (graph.nodes[id as usize].hold == 0 && graph.held.is_empty()) {
                    if track { graph.track(id, handle.aspects()); }
                    // SAFETY: as below.
                    return unsafe { &*handle.value_ptr() };
                }
            }
        }
        // The rest, out of line and the same for every handle: a refresh,
        // or a read during a transition.
        let ptr = match self.read_prepare(id, handle.aspects(), track) {
            None => handle.value_ptr(),
            Some((hold, held)) => {
                // During a transition, a read outside rules sees the
                // committed value: "not ready" while loading, the committed
                // copy while held.
                match (hold != 0).then(|| handle.outside_ptr()).flatten() {
                    Some(ptr) => ptr,
                    None => match held { Some(held) => handle.held_ptr(held), None => handle.value_ptr() },
                }
            }
        };
        // SAFETY: the value (or its held copy, see `release`) lives as long
        // as the context. It is clean (a cyclic read panicked in
        // `read_prepare`), so by S4 nothing writes it while this shared
        // borrow of the context lasts.
        unsafe { &*ptr }
    }

    /// A read of node `id`, apart from where its value is: brings it up to
    /// date and tracks `aspects` of it (if `track`). `None`: read the
    /// current value; `Some((hold, held))`: a read outside rules during a
    /// transition, which sees what the handle shows while `hold`, else the
    /// held copy if any.
    #[inline(never)]
    fn read_prepare(&self, id: u32, aspects: Aspects, track: bool) -> Option<(u8, Option<*const u8>)> {
        // Fast path, one borrow: nothing queued, and the cell needs no
        // refresh (an input, or a clean derived cell).
        {
            let mut graph = self.graph.borrow_mut();
            let node = &graph.nodes[id as usize];
            let current = !node.is_derived() || node.mark == Mark::Clean;
            let hold = node.hold;
            if current {
                if track { graph.track(id, aspects); }
                if graph.runs.is_empty() && (hold != 0 || !graph.held.is_empty()) {
                    return Some((hold, graph.held.get(&id).map(|held| held.ptr as *const u8)));
                }
                return None;
            }
        }
        self.refresh(id);
        let mut graph = self.graph.borrow_mut();
        if track { graph.track(id, aspects); }
        let hold = graph.nodes[id as usize].hold;
        if graph.runs.is_empty() { return Some((hold, graph.held.get(&id).map(|held| held.ptr as *const u8))); }
        None
    }

    /// Brings a derived cell up to date. Panics if it is computing (a cycle).
    #[inline]
    fn refresh(&self, id: u32) {
        // A plain cell, or a derived one up to date: nothing to do.
        let stale = { let graph = self.graph.borrow(); let node = &graph.nodes[id as usize]; node.is_derived() && node.mark != Mark::Clean };
        if stale { self.refresh_stale(id); }
    }

    /// Brings a derived cell that is not clean up to date. Its sources are
    /// checked depth first on an explicit stack (`Graph::checks`), not by
    /// recursion: a check runs no rule, and a long chain of cells to check
    /// would otherwise take a stack frame each. Only running a rule, whose
    /// reads may refresh other cells, recurses.
    #[inline(never)]
    fn refresh_stale(&self, id: u32) {
        let mut graph = self.graph.borrow_mut();
        match graph.nodes[id as usize].mark {
            // A reference to the old value would outlive the cell's run: a
            // rule can reach a suspended outer rule's context (through a
            // scoped thread-local, say), so the reference need not end
            // inside this run, and the write after it would invalidate it.
            Mark::Computing => graph.cycle(id),
            Mark::Dirty => {
                #[cfg(debug_assertions)]
                graph.path.push(id);
                drop(graph);
                #[cfg(debug_assertions)]
                let _path = PathEntry(&self.graph);
                self.run(id);
                return;
            }
            _ => {}
        }
        // Checking: the cells on the stack are "check" or, once a source
        // changed, "dirty"; each entry is a cell and how far through its
        // sources the check has come. A cell runs once it is dirty, which
        // marks its readers dirty if its value changed; a cell whose
        // sources are all clean and unchanged is clean.
        let base = graph.checks.len();
        graph.checks.push((id, 0));
        #[cfg(debug_assertions)]
        graph.path.push(id);
        drop(graph);
        let _stack = CheckStack { graph: &self.graph, base };
        loop {
            let mut graph = self.graph.borrow_mut();
            let Graph { nodes, rules, checks, .. } = &mut *graph;
            let top = checks.len() - 1;
            let (cell, from) = checks[top];
            if nodes[cell as usize].mark == Mark::Dirty {
                drop(graph);
                self.run(cell);
                let mut graph = self.graph.borrow_mut();
                graph.checks.pop();
                #[cfg(debug_assertions)]
                graph.path.pop();
                if graph.checks.len() == base { return; }
                continue;
            }
            // Only a derived source that is not clean can change now: a
            // written cell marked its readers dirty itself. A cell's
            // sources change only when it runs, and it is not running.
            let sources = &rules[nodes[cell as usize].rule as usize].sources;
            let mut next = None;
            for (i, &(source, _)) in sources.iter().enumerate().skip(from as usize) {
                let node = &nodes[source as usize];
                if node.is_derived() && node.mark != Mark::Clean { next = Some((i as u32, source, node.mark)); break; }
            }
            match next {
                None => {
                    nodes[cell as usize].mark = Mark::Clean;
                    checks.pop();
                    #[cfg(debug_assertions)]
                    graph.path.pop();
                    if graph.checks.len() == base { return; }
                }
                Some((i, source, mark)) => {
                    checks[top].1 = i + 1;
                    if mark == Mark::Computing { graph.cycle(source) }
                    checks.push((source, 0));
                    #[cfg(debug_assertions)]
                    graph.path.push(source);
                }
            }
        }
    }

    /// Runs a dirty derived cell's rule and settles the result: the cell
    /// clean, and its readers dirty if its value changed.
    fn run(&self, id: u32) {
        let (compute, was) = {
            let graph = self.graph.borrow();
            let Kind::Derived(compute) = graph.kind(id) else { unreachable!("a derived cell") };
            (compute, graph.nodes[id as usize].hold)
        };
        self.begin_run(id);
        // If the rule panics, the cell keeps its previous value and is left
        // dirty, so the next read runs it again (§18).
        let mut unwind = Unwind { graph: &self.graph, id, done: false };
        // SAFETY: `compute` points into storage owned by the context.
        let changed = unsafe { (*compute).recompute(self) };
        unwind.done = true;
        // The run's end, its state and its readers' marks in one borrow.
        let mut graph = self.graph.borrow_mut();
        let state = graph.end_run(id);
        graph.settle(id, state);
        graph.nodes[id as usize].mark = Mark::Clean;
        if state.0 == was {
            if !changed.is_empty() { graph.changed(id, changed); }
            return;
        }
        drop(graph);
        self.transition_changed(id, state.0);
    }

    /// A refreshed cell whose transition state changed: its readers re-run
    /// to learn it, even if the value is equal.
    #[cold]
    fn transition_changed(&self, id: u32, hold: u8) {
        if hold & (Hold::PENDING | Hold::LOADING) == 0 { self.release(id); }
        self.graph.borrow_mut().changed(id, ALL);
    }

    /// Runs a derived cell's function, recording its reads as its new
    /// sources. The previous sources are kept and diffed at the end, so a
    /// source read again keeps its subscription: re-running a reader of a
    /// widely read cell costs nothing in that cell's subscriber list.
    fn run_tracked<T>(&self, id: u32, f: impl FnOnce() -> T) -> T {
        self.run_tracked_pending(id, f).0
    }

    /// [`Cx::run_tracked`], also returning whether the run is pending.
    #[inline]
    fn run_tracked_pending<T>(&self, id: u32, f: impl FnOnce() -> T) -> (T, u8) {
        self.begin_run(id);
        // If the rule panics, the cell keeps its previous value and is left
        // dirty, so the next read runs it again (§18).
        let mut unwind = Unwind { graph: &self.graph, id, done: false };
        let out = f();
        unwind.done = true;
        (out, self.finish_run(id))
    }

    /// Runs `f` as the run of a projection's entry that has no node: `slot`
    /// of the projection at `owner`, computed by `compute`. If `f` reads a
    /// cell the entry gets a node then (`Graph::materialize`), returned
    /// here, clean, subscribed to what it read; else nothing is made.
    pub(crate) fn run_lazy<R>(&self, compute: *const (dyn Recompute<'s, 'env> + 's), owner: u32, slot: u32, f: impl FnOnce() -> R) -> (R, Option<u32>) {
        {
            let mut graph = self.graph.borrow_mut();
            if graph.epoch == u32::MAX { graph.renumber(); }
            graph.epoch += 1;
            let epoch = graph.epoch;
            graph.lazies.push((compute, owner, slot));
            graph.runs.push(Run { reader: LAZY, epoch, rule: EMPTY_RULE, cursor: 0, tail: None, hold: 0, group: 0 });
        }
        // If `f` panics: the run ends, a node made is left dirty (to run
        // again when next queued), and the caller queues the slot again.
        struct Guard<'a, 's, 'env> { graph: &'a cell::GraphCell<Graph<'s, 'env>>, done: bool }
        impl Drop for Guard<'_, '_, '_> {
            fn drop(&mut self) {
                if self.done { return; }
                if let Ok(mut graph) = self.graph.try_borrow_mut() {
                    let reader = graph.runs.last().map_or(LAZY, |run| run.reader);
                    if reader == LAZY { graph.runs.pop(); graph.lazies.pop(); return; }
                    let state = graph.end_run(reader);
                    graph.settle(reader, state);
                    graph.nodes[reader as usize].mark = Mark::Dirty;
                }
            }
        }
        let mut guard = Guard { graph: &self.graph, done: false };
        let out = f();
        guard.done = true;
        let mut graph = self.graph.borrow_mut();
        let reader = graph.runs.last().expect("the lazy run").reader;
        if reader == LAZY {
            graph.runs.pop();
            graph.lazies.pop();
            return (out, None);
        }
        let state = graph.end_run(reader);
        graph.settle(reader, state);
        graph.nodes[reader as usize].mark = Mark::Clean;
        (out, Some(reader))
    }

    /// A run's start, apart from its rule.
    #[inline]
    fn begin_run(&self, id: u32) {
        let mut graph = self.graph.borrow_mut();
        let rule = graph.rule_of(id);
        if graph.epoch == u32::MAX { graph.renumber(); }
        graph.epoch += 1;
        let epoch = graph.epoch;
        // This run's reads replace the last run's extra ranges.
        if !graph.extra.is_empty() { graph.extra.remove(&rule); }
        graph.runs.push(Run { reader: id, epoch, rule, cursor: 0, tail: None, hold: 0, group: 0 });
        graph.nodes[id as usize].mark = Mark::Computing;
    }

    /// A run's end after its rule returned: its sources settled, the cell
    /// clean; whether it is pending.
    #[inline]
    fn finish_run(&self, id: u32) -> u8 {
        let mut graph = self.graph.borrow_mut();
        let state = graph.end_run(id);
        graph.settle(id, state);
        graph.nodes[id as usize].mark = Mark::Clean;
        state.0
    }

    #[inline]
    fn track(&self, id: u32, aspects: Aspects) {
        self.graph.borrow_mut().track(id, aspects);
    }

    fn flush_rounds(&mut self) {
        if self.flushing { return; }
        self.flushing = true;
        let mut round = 0;
        loop {
            // Swapped with a spare, so delivery does not allocate.
            let mut pending = core::mem::take(&mut self.spare);
            core::mem::swap(&mut pending, &mut self.graph.get_mut().pending);
            if pending.is_empty() {
                self.spare = pending;
                // Holds whose last fetch landed commit once nothing else is
                // to run, so that a fetch a landing starts can still join.
                if self.commit_ready() { continue; }
                // Then the projection (FAMILIES.md §3.7): with the state
                // settled (every effect run, every hold that can commit
                // committed), binding families deliver what changed, in any
                // order: their writes are to distinct targets, idempotent,
                // and nothing in the effects' phase reads them. A delivery
                // that writes cells starts another round.
                if self.slots_queued() { self.deliver_bindings(); continue; }
                break;
            }
            if round == ROUND_LIMIT {
                pending.sort_unstable();
                pending.dedup();
                let outputs: Vec<u32> = pending.iter().map(|&w| self.outputs[w].node).collect();
                // Dropped, but brought up to date: a clean output must not
                // read a cell that is not clean, or later writes would stop
                // marking at that cell and never reach it again.
                for &w in &pending {
                    for i in 0..self.outputs[w].sources.len() {
                        let source = self.outputs[w].sources[i];
                        self.refresh(source);
                    }
                }
                let graph = self.graph.get_mut();
                for &node in &outputs { graph.nodes[node as usize].mark = Mark::Clean; }
                graph.diagnostics.push(Diagnostic::RoundLimit { outputs });
                // The projection still runs: what bindings show is the state
                // as the effects left it, and a delivery writes no cells
                // (`bindings.rs`), so it cannot feed the loop.
                self.deliver_bindings();
                break;
            }
            round += 1;
            let outputs = &self.outputs;
            pending.sort_unstable_by_key(|&w| (!outputs[w].first, outputs[w].made));
            pending.dedup();
            for &w in &pending {
                self.deliver(w);
            }
            pending.clear();
            self.spare = pending;
        }
        self.graph.get_mut().written.clear();
        self.collect_garbage();
        self.flushing = false;
    }

    /// Commits the holds with no fetch in flight: their inputs are released
    /// and their resources take their answers. Whether any committed.
    fn commit_ready(&mut self) -> bool {
        let graph = self.graph.get_mut();
        if graph.ready.is_empty() { return false; }
        let mut any = false;
        for group in core::mem::take(&mut graph.ready) {
            let root = graph.find(group);
            let entry = &mut graph.groups[root as usize];
            if entry.done || entry.in_flight != 0 { continue; }
            entry.done = true;
            let (inputs, resources) = (core::mem::take(&mut entry.inputs), core::mem::take(&mut entry.resources));
            for input in inputs {
                graph.nodes[input as usize].hold &= !Hold::PENDING;
                graph.node_group.remove(&input);
                graph.write(input, ALL);
            }
            for signal in resources { graph.write(signal, ALL); }
            any = true;
        }
        // Optimistic writes whose action committed are undone in the same
        // round as its answers reveal.
        let mut due = Vec::new();
        let mut i = 0;
        while i < self.overlays.len() {
            if graph.open(self.overlays[i].0) { i += 1; } else { due.push(self.overlays.swap_remove(i).2); }
        }
        for revert in due { revert(self); }
        any
    }

    /// Collects early when writes outside transactions let orphans pile up.
    #[inline]
    fn collect_if_many(&mut self) {
        if self.graph.get_mut().orphans.len() > 1024 && !self.flushing { self.collect_garbage(); }
    }

    /// Frees family members that nothing reads, and what only they read.
    fn collect_garbage(&mut self) {
        while let Some(id) = self.graph.get_mut().orphans.pop() {
            let graph = self.graph.get_mut();
            let Kind::Derived(compute) = graph.kind(id) else { continue };
            let node = &graph.nodes[id as usize];
            if !node.subscribers.is_empty() || node.mark == Mark::Computing { continue; }
            // SAFETY: `&mut self`, and nothing reads this node.
            let Some(owned) = (unsafe { (*compute).dispose() }) else { continue };
            // SAFETY: unlinked from its family above; nothing points to it.
            for owned in owned { unsafe { (owned.drop)(owned.ptr) }; }
            let graph = self.graph.get_mut();
            for (source, _) in graph.take_sources(id).iter().copied() {
                let subs = &mut graph.nodes[source as usize].subscribers;
                subs.retain(|&s| s != id);
                if subs.is_empty() { graph.orphans.push(source); }
            }
            graph.set_kind(id, Kind::Free);
            graph.free.push(id);
            // A reused id must not find this node's held value.
            self.release(id);
        }
    }

    fn deliver(&mut self, w: usize) {
        if self.outputs[w].removed { return; }
        for i in 0..self.outputs[w].sources.len() { self.refresh(self.outputs[w].sources[i]); }
        let graph = self.graph.get_mut();
        // A source that changed raised the output to dirty (`changed`); one
        // whose recompute came out equal left it at check.
        let node = &mut graph.nodes[self.outputs[w].node as usize];
        let changed = node.mark == Mark::Dirty;
        node.mark = Mark::Clean;
        if !changed || self.outputs[w].removed { return; }
        if let Some(mut run) = self.outputs[w].run.take() {
            run(self);
            // A sink may remove itself.
            if !self.outputs[w].removed { self.outputs[w].run = Some(run); }
        }
    }
}

impl<'s, 'env> Graph<'s, 'env> {
    /// Whether `id` is in the running cell's new sources (`reader`, `epoch`).
    /// Whether `id` is among the sources the running cell (`reader`,
    /// `epoch`) has read so far, `confirmed` of them; its index if so.
    #[inline]
    fn tracked_now(&self, id: u32, reader: u32, epoch: u32, confirmed: usize) -> Option<usize> {
        let (e, index) = self.nodes[id as usize].stamp;
        if e == epoch && self.sources(reader).get(index as usize).is_some_and(|s| s.0 == id) { return Some(index as usize); }
        // A nested run since this one started overwrote the stamp: look.
        if e > epoch { return self.sources(reader)[..confirmed].iter().position(|s| s.0 == id); }
        None
    }

    /// Records that the running cell read `aspects` of `id`.
    #[inline(always)]
    fn track(&mut self, id: u32, aspects: Aspects) {
        // Outside a rule: nothing to record, unless a trace is probing.
        let Some(run) = self.runs.last_mut() else {
            if let Some(probe) = &mut self.probe && !probe.contains(&id) { probe.push(id); }
            return;
        };
        // The usual read, inline: the same source as last run, in the same
        // place, in no transition. A source is in a rule's list once, so
        // one at the cursor was not read earlier in this run.
        if run.tail.is_none() {
            let sources = &mut self.rules[run.rule as usize].sources;
            let cursor = run.cursor as usize;
            let node = &mut self.nodes[id as usize];
            if node.hold == 0 && let Some(source) = sources.get_mut(cursor) && source.0 == id {
                source.1 = aspects;
                run.cursor += 1;
                node.stamp = (run.epoch, cursor as u32);
                return;
            }
        }
        self.track_any(id, aspects);
    }

    #[inline(never)]
    fn track_any(&mut self, id: u32, aspects: Aspects) {
        if self.runs.last().is_some_and(|run| run.reader == LAZY) { self.materialize(); }
        if self.nodes[id as usize].hold != 0 && self.runs.last().is_some_and(|run| run.reader != id) { self.track_hold(id); }
        self.track_quiet(id, aspects);
    }

    /// Records the read without taking on `id`'s transition state: a probe
    /// such as `is_pending` re-runs on a change but is not itself held.
    #[inline]
    fn track_quiet(&mut self, id: u32, aspects: Aspects) {
        if self.runs.last().is_some_and(|run| run.reader == LAZY) { self.materialize(); }
        // The fields apart, so the run, its sources and the read node are
        // borrowed together.
        let Graph { nodes, rules, runs, pool, extra, .. } = self;
        let Some(run) = runs.last_mut() else { return };
        let (reader, epoch, rule) = (run.reader, run.epoch, run.rule);
        if reader == id { return; }
        let sources = &mut rules[rule as usize].sources;
        let (e, at) = nodes[id as usize].stamp;
        // Read before in this run: its aspects join the earlier read's.
        if e == epoch && let Some(s) = sources.get_mut(at as usize) && s.0 == id { join_read(extra, rule, s, aspects); return; }
        if e > epoch {
            // A nested run since this one started overwrote the stamp: look.
            let confirmed = if run.tail.is_none() { run.cursor as usize } else { sources.len() };
            if let Some(index) = sources[..confirmed].iter().position(|s| s.0 == id) {
                join_read(extra, rule, &mut sources[index], aspects);
                nodes[id as usize].stamp = (epoch, index as u32);
                return;
            }
        }
        if run.tail.is_none() {
            let cursor = run.cursor as usize;
            if cursor < sources.len() && sources[cursor].0 == id {
                // The same read as last run, in the same place.
                sources[cursor].1 = aspects;
                run.cursor += 1;
                nodes[id as usize].stamp = (epoch, cursor as u32);
                return;
            }
            if cursor == sources.len() {
                // Past the previous reads: a new source.
                sources.push((id, aspects));
                run.cursor += 1;
                nodes[id as usize].stamp = (epoch, cursor as u32);
                nodes[id as usize].subscribers.push(reader);
                return;
            }
            // The reads diverge: set the unread rest aside.
            let mut tail = pool.pop().unwrap_or_default();
            sources.move_tail(cursor, &mut tail);
            run.tail = Some(tail);
        }
        let index = sources.len();
        sources.push((id, aspects));
        nodes[id as usize].stamp = (epoch, index as u32);
        // Already subscribed if the previous run read it.
        let known = run.tail.as_ref().is_some_and(|tail| tail.iter().any(|s| s.0 == id));
        if !known { nodes[id as usize].subscribers.push(reader); }
    }

    /// Ends a run: unsubscribes from the sources it no longer read.
    /// Returns the run's transition state and hold group.
    #[inline(always)]
    fn end_run(&mut self, id: u32) -> (u8, u32) {
        // The usual run, inline: the same sources as last time, in order.
        if let Some(run) = self.runs.last() && run.tail.is_none() && self.rules[run.rule as usize].sources.len() == run.cursor as usize {
            let pending = (run.hold, run.group);
            // SAFETY: `last` just found it; a `Run` without a tail owns nothing.
            unsafe { self.runs.set_len(self.runs.len() - 1) };
            return pending;
        }
        self.end_run_changed(id)
    }

    #[inline(never)]
    fn end_run_changed(&mut self, id: u32) -> (u8, u32) {
        let run = self.runs.pop().expect("a run is active");
        let epoch = run.epoch;
        let pending = (run.hold, run.group);
        match run.tail {
            None => {
                // Reads matched in order; any previous source past the
                // cursor was not read.
                let cursor = run.cursor as usize;
                while self.rules[run.rule as usize].sources.len() > cursor {
                    let (source, _) = self.rules[run.rule as usize].sources.pop().expect("longer than the cursor");
                    self.unsubscribe(source, id);
                }
            }
            Some(mut tail) => {
                let confirmed = self.sources(id).len();
                for &(source, _) in &tail {
                    if self.tracked_now(source, id, epoch, confirmed).is_none() { self.unsubscribe(source, id); }
                }
                tail.clear();
                self.pool.push(tail);
            }
        }
        pending
    }

    /// A lazy run's first read: its entry gets a node, computed by the
    /// projection's rule and marked as its entry (`MAPPED`), and the run
    /// becomes that node's run, reading into its rule part from here on.
    #[cold]
    fn materialize(&mut self) {
        let (compute, owner, slot) = self.lazies.pop().expect("a lazy run has its entry");
        let id = self.add(Kind::Derived(compute));
        let rule = self.rule_of(id);
        self.rules[rule as usize].owner = owner;
        self.rules[rule as usize].slot = slot;
        self.nodes[id as usize].bits |= MAPPED;
        self.nodes[id as usize].mark = Mark::Computing;
        let run = self.runs.last_mut().expect("a lazy run is active");
        run.reader = id;
        run.rule = rule;
    }

    /// The running cell read `id`, which is in a transition.
    #[cold]
    fn track_hold(&mut self, id: u32) {
        let hold = self.nodes[id as usize].hold;
        let group = self.node_group.get(&id).copied().unwrap_or(0);
        let joined = { let run = self.runs.last().expect("a run is active"); self.union(run.group, group) };
        let run = self.runs.last_mut().expect("a run is active");
        run.hold |= hold;
        run.group = joined;
    }

    /// A node's state after a run: its bits and its group.
    #[inline]
    fn settle(&mut self, id: u32, (hold, group): (u8, u32)) {
        let node = &mut self.nodes[id as usize];
        // The usual run: final before and after, in no transition.
        if hold == 0 && node.hold == 0 { node.bits |= FINAL; return; }
        self.settle_transition(id, hold, group);
    }

    #[cold]
    fn settle_transition(&mut self, id: u32, hold: u8, group: u32) {
        let node = &mut self.nodes[id as usize];
        let had = node.hold & (Hold::PENDING | Hold::LOADING) != 0;
        node.hold = hold;
        if hold & (Hold::PENDING | Hold::LOADING) == 0 { node.bits |= FINAL; }
        if group != 0 && hold & (Hold::PENDING | Hold::LOADING) != 0 {
            let root = self.find(group);
            self.node_group.insert(id, root);
        } else if had {
            self.node_group.remove(&id);
        }
    }

    fn find(&mut self, mut g: u32) -> u32 {
        while self.groups[g as usize].parent != g {
            let parent = self.groups[g as usize].parent;
            self.groups[g as usize].parent = self.groups[parent as usize].parent;
            g = parent;
        }
        g
    }

    /// Merges two holds: they reveal together.
    fn union(&mut self, a: u32, b: u32) -> u32 {
        // A committed hold joins nothing.
        let a = if self.open(a) { self.find(a) } else { 0 };
        let b = if self.open(b) { self.find(b) } else { 0 };
        if a == 0 { return b; }
        if b == 0 { return a; }
        if a == b { return a; }
        let moved = core::mem::replace(&mut self.groups[b as usize], HoldGroup { parent: a, in_flight: 0, inputs: Vec::new(), resources: Vec::new(), done: true });
        let root = &mut self.groups[a as usize];
        root.in_flight += moved.in_flight;
        root.inputs.extend(moved.inputs);
        root.resources.extend(moved.resources);
        a
    }

    /// Holds the inputs written this tick that `node` depends on: the
    /// writes that asked a new question wait for its answer, and so do
    /// their readers. An input already held joins the two holds: one write
    /// is one change. Returns the hold.
    fn hold_inputs(&mut self, node: u32, mut group: u32) -> u32 {
        let written: alloc::collections::BTreeSet<u32> = self.written.iter().copied().collect();
        let mut seen = alloc::collections::BTreeSet::new();
        let mut stack = alloc::vec![node];
        while let Some(id) = stack.pop() {
            if !seen.insert(id) { continue; }
            match self.kind(id) {
                Kind::Input => if written.contains(&id) {
                    if self.nodes[id as usize].hold & Hold::PENDING != 0 {
                        let held = self.node_group.get(&id).copied().unwrap_or(0);
                        group = self.union(group, held);
                    } else {
                        self.nodes[id as usize].hold |= Hold::PENDING;
                        self.node_group.insert(id, group);
                        let root = self.find(group);
                        self.groups[root as usize].inputs.push(id);
                        self.write(id, ALL);
                    }
                },
                _ => stack.extend(self.sources(id).iter().map(|s| s.0)),
            }
        }
        group
    }

    fn new_group(&mut self) -> u32 {
        let g = self.groups.len() as u32;
        self.groups.push(HoldGroup { parent: g, in_flight: 0, inputs: Vec::new(), resources: Vec::new(), done: false });
        g
    }

    /// Whether a group's hold has not committed.
    fn open(&mut self, g: u32) -> bool {
        g != 0 && { let root = self.find(g); !self.groups[root as usize].done }
    }

    fn unsubscribe(&mut self, source: u32, reader: u32) {
        let node = &mut self.nodes[source as usize];
        node.subscribers.retain(|&s| s != reader);
        if node.subscribers.is_empty() && node.is_derived() { self.orphans.push(source); }
    }

    /// The aspects `reader` read of `id`; all if unknown (it is running).
    #[inline]
    fn read_by(&self, reader: u32, id: u32) -> Aspects {
        self.sources(reader).iter().find(|s| s.0 == id).map_or(ALL, |s| s.1)
    }

    /// Whether `reader` read a range of `id` beyond its source's own that
    /// meets `aspects` ([`Graph::extra`]).
    #[cold]
    fn reads_extra(&self, reader: u32, id: u32, aspects: Aspects) -> bool {
        let rule = self.nodes[reader as usize].rule;
        self.extra.get(&rule).is_some_and(|ranges| ranges.iter().any(|&(source, read)| source == id && read.meets(aspects)))
    }

    /// Whether `reader` read any of `aspects` of `id`. A whole change
    /// (`ALL`) reaches every reader without looking: only a field write
    /// asks which aspects each read, which scans the reader's sources (a
    /// sink over 100 cells would otherwise scan 100 per change, 10,000 per
    /// write).
    #[inline]
    fn reads(&self, reader: u32, id: u32, aspects: Aspects) -> bool {
        aspects == ALL || self.read_by(reader, id).meets(aspects) || (!self.extra.is_empty() && self.reads_extra(reader, id, aspects))
    }

    /// What `id` read last run (nothing, for a plain cell).
    #[inline]
    fn sources(&self, id: u32) -> &[(u32, Aspects)] {
        match self.nodes[id as usize].rule { NO_RULE => &[], rule => &self.rules[rule as usize].sources }
    }

    /// `id`'s sources, to change: a node's first run gives it its rule part.
    #[inline]
    fn sources_mut(&mut self, id: u32) -> &mut edges::Edges<(u32, Aspects), 1> {
        let rule = self.rule_of(id);
        &mut self.rules[rule as usize].sources
    }

    /// Takes `id`'s sources, leaving none.
    fn take_sources(&mut self, id: u32) -> edges::Edges<(u32, Aspects), 1> {
        match self.nodes[id as usize].rule { NO_RULE => Default::default(), rule => core::mem::take(&mut self.rules[rule as usize].sources) }
    }

    /// Panics for a cycle: `id` was read while computing. The runs from
    /// its own up to the one reading it are the loop.
    #[cold]
    #[track_caller]
    fn cycle(&self, id: u32) -> ! {
        // The cells on the way: in a debug build every cell being checked or
        // run; in a release build the running ones.
        #[cfg(debug_assertions)]
        let way: Vec<u32> = self.path.clone();
        #[cfg(not(debug_assertions))]
        let way: Vec<u32> = self.runs.iter().map(|run| run.reader).collect();
        let from = way.iter().rposition(|&cell| cell == id).unwrap_or(0);
        let mut message = alloc::format!("cycle: cell {id} reads itself:");
        for cell in &way[from..] { message.push_str(&alloc::format!(" {cell} ->")); }
        message.push_str(&alloc::format!(" {id}"));
        #[cfg(debug_assertions)]
        for &cell in &way[from..] {
            if let Some(Some(at)) = self.made.get(cell as usize) { message.push_str(&alloc::format!("\n  cell {cell} made at {at}")); }
        }
        panic!("{message}")
    }

    /// Records where a derived cell or effect was made (debug builds).
    #[inline]
    fn note_made(&mut self, _id: u32, _at: &'static core::panic::Location<'static>) {
        #[cfg(debug_assertions)]
        {
            let id = _id as usize;
            if self.made.len() <= id { self.made.resize(id + 1, None); }
            self.made[id] = Some(_at);
        }
    }

    /// Numbers the runs from 1 again before the counter wraps: a stamp
    /// older than every active run becomes 0 (older than any), the rest
    /// and the active runs move down together, so their order holds.
    #[cold]
    fn renumber(&mut self) {
        let base = self.runs.first().map_or(self.epoch, |run| run.epoch - 1);
        assert!(base > 0, "more than four billion nested runs");
        for node in self.nodes.iter_mut() {
            node.stamp.0 = if node.stamp.0 > base { node.stamp.0 - base } else { 0 };
        }
        for run in &mut self.runs { run.epoch -= base; }
        self.epoch -= base;
    }

    /// `id`'s rule part, made the first time.
    #[inline]
    fn rule_of(&mut self, id: u32) -> u32 {
        let rule = self.nodes[id as usize].rule;
        if rule != NO_RULE { return rule; }
        self.make_rule(id)
    }

    #[cold]
    fn make_rule(&mut self, id: u32) -> u32 {
        let part = Rule { sources: Default::default(), payload: KindPayload { none: () }, owner: NO_OWNER, slot: 0 };
        let rule = match self.free_rules.pop() {
            Some(rule) => { self.rules[rule as usize] = part; rule }
            None => {
                // As the node table: by a quarter, past a few thousand.
                let len = self.rules.len();
                if len == self.rules.capacity() && len >= 4096 { self.rules.reserve_exact(len / 4); }
                self.rules.push(part);
                len as u32
            }
        };
        self.nodes[id as usize].rule = rule;
        rule
    }

    #[inline]
    fn kind(&self, id: u32) -> Kind<'s, 'env> {
        let node = &self.nodes[id as usize];
        // SAFETY: `tag` says which field of the payload `set_kind` wrote; a
        // derived cell or an output has a rule part.
        unsafe {
            match node.tag {
                KIND_INPUT => Kind::Input,
                KIND_DERIVED => Kind::Derived(self.rules[node.rule as usize].payload.rule),
                KIND_OUTPUT => Kind::Output(self.rules[node.rule as usize].payload.index),
                _ => Kind::Free,
            }
        }
    }

    /// Sets `id`'s kind. Freeing it gives its rule part back (its sources
    /// were taken first).
    fn set_kind(&mut self, id: u32, kind: Kind<'s, 'env>) {
        let payload = match kind {
            Kind::Input => { self.nodes[id as usize].tag = KIND_INPUT; return; }
            Kind::Free => {
                self.nodes[id as usize].tag = KIND_FREE;
                let rule = core::mem::replace(&mut self.nodes[id as usize].rule, NO_RULE);
                if rule != NO_RULE { self.rules[rule as usize].sources.clear(); self.extra.remove(&rule); self.free_rules.push(rule); }
                return;
            }
            Kind::Derived(rule) => { self.nodes[id as usize].tag = KIND_DERIVED; KindPayload { rule } }
            Kind::Output(index) => { self.nodes[id as usize].tag = KIND_OUTPUT; KindPayload { index } }
        };
        let rule = self.rule_of(id);
        self.rules[rule as usize].payload = payload;
    }

    /// A new node, reusing a freed id.
    fn add(&mut self, kind: Kind<'s, 'env>) -> u32 {
        let node = Node { mark: Mark::Clean, tag: KIND_INPUT, rule: NO_RULE, hold: 0, bits: 0, subscribers: Default::default(), stamp: (0, 0) };
        let id = match self.free.pop() {
            Some(id) => { self.nodes[id as usize] = node; id }
            None => {
                // Past a few thousand nodes, grow by a quarter rather than
                // double: a node is 96 bytes, and doubling leaves a quarter
                // of a large graph's table unused on average. Still
                // amortized constant time.
                let len = self.nodes.len();
                if len == self.nodes.capacity() && len >= 4096 { self.nodes.reserve_exact(len / 4); }
                self.nodes.push(node);
                len as u32
            }
        };
        self.set_kind(id, kind);
        id
    }

    /// A value changed: its direct subscribers become dirty and everything
    /// downstream at least "check"; outputs reached are queued.
    fn write(&mut self, id: u32, aspects: Aspects) {
        // No aspects: nothing changed.
        if aspects.is_empty() { return; }
        if self.log_writes { self.written.push(id); }
        if self.nodes[id as usize].subscribers.is_empty() { return; }
        for i in 0..self.nodes[id as usize].subscribers.len() {
            let sub = self.nodes[id as usize].subscribers[i];
            if self.reads(sub, id, aspects) { self.raise_queued(sub, Mark::Dirty); }
        }
        self.propagate();
    }

    /// Raises a node's mark, and queues it to mark its readers "check" if
    /// it was clean and has any.
    #[inline(always)]
    fn raise_queued(&mut self, id: u32, to: Mark) {
        if self.raise(id, to) && !self.nodes[id as usize].subscribers.is_empty() { self.work.push(id); }
    }

    /// Marks everything downstream of the nodes in `work` "check".
    #[inline(always)]
    fn propagate(&mut self) {
        if !self.work.is_empty() { self.propagate_work(); }
    }

    #[inline(never)]
    fn propagate_work(&mut self) {
        while let Some(node) = self.work.pop() {
            for i in 0..self.nodes[node as usize].subscribers.len() {
                let sub = self.nodes[node as usize].subscribers[i];
                self.raise_queued(sub, Mark::Check);
            }
        }
    }

    #[inline]
    fn changed(&mut self, id: u32, aspects: Aspects) {
        if self.nodes[id as usize].subscribers.is_empty() { return; }
        self.changed_readers(id, aspects);
    }

    #[inline(never)]
    fn changed_readers(&mut self, id: u32, aspects: Aspects) {
        for i in 0..self.nodes[id as usize].subscribers.len() {
            let sub = self.nodes[id as usize].subscribers[i];
            if self.reads(sub, id, aspects) { self.raise_queued(sub, Mark::Dirty); }
        }
        // Normally empty: a subscriber of a cell that was not clean is not
        // clean either.
        self.propagate();
    }

    /// Raises a node's mark; true if it was clean (so its subscribers still
    /// need marking). A `filter_map` entry leaving the clean state is queued
    /// with its projection, whose driver becomes dirty: the entry is not
    /// among the driver's sources, so the driver re-runs queued entries
    /// instead of checking every one.
    #[inline]
    fn raise(&mut self, id: u32, to: Mark) -> bool {
        let node = &mut self.nodes[id as usize];
        match node.mark {
            Mark::Clean => node.mark = to,
            Mark::Check if to == Mark::Dirty => { node.mark = Mark::Dirty; return false; }
            _ => return false,
        }
        // Rarely: an output to queue, or a mapped entry whose driver wakes.
        if node.tag == KIND_OUTPUT || node.bits & MAPPED != 0 { self.raised_special(id); }
        true
    }

    /// The rest of [`Graph::raise`] for an output or a mapped entry that
    /// was clean.
    #[cold]
    fn raised_special(&mut self, id: u32) {
        let node = &self.nodes[id as usize];
        let owner = if node.bits & MAPPED != 0 { self.rules[node.rule as usize].owner } else { NO_OWNER };
        if node.tag == KIND_OUTPUT { let Kind::Output(w) = self.kind(id) else { unreachable!() }; self.pending.push(w); }
        if owner != NO_OWNER {
            let (driver, queue) = &mut self.maps[owner as usize];
            queue.push(id);
            let driver = *driver;
            self.raise_queued(driver, Mark::Dirty);
        }
    }
}

/// What `cx[place]` reads: a cell ([`Read`]) or a collection's entry
/// ([`Entry`]). One trait behind `Index`, so that indexing has a single
/// impl: rustc then knows the index's type and reborrows a handle instead
/// of borrowing the variable holding it, and closures that index need no
/// `move`.
pub trait Place<'s> {
    /// The value read.
    type Value: ?Sized;
    #[doc(hidden)]
    fn read_in<'a, 'env>(&self, cx: &'a Cx<'s, 'env>) -> &'a Self::Value;
    /// Reads it tracking only `aspects` (a part of it, [`Part`]); a place
    /// that cannot narrow tracks it whole.
    #[doc(hidden)]
    fn read_aspects<'a, 'env>(&self, cx: &'a Cx<'s, 'env>, aspects: Aspects) -> &'a Self::Value { let _ = aspects; self.read_in(cx) }
    /// Where its parts' leaves start ([`Read::aspect_base`]).
    #[doc(hidden)]
    fn aspect_base(&self) -> u32 { 0 }
}

/// What `cx[place] = ..` writes: a writable cell ([`Write`]) or a
/// collection's entry ([`Entry`]).
pub trait PlaceMut<'s>: Place<'s> {
    #[doc(hidden)]
    fn write_in<'a, 'env>(&self, cx: &'a mut Cx<'s, 'env>) -> &'a mut Self::Value;
    /// Writes it, counting only `aspects` as changed; a place that cannot
    /// narrow counts it whole.
    #[doc(hidden)]
    fn write_aspects<'a, 'env>(&self, cx: &'a mut Cx<'s, 'env>, aspects: Aspects) -> &'a mut Self::Value { let _ = aspects; self.write_in(cx) }
}

impl<'s, H: Read<'s> + ?Sized> Place<'s> for H {
    type Value = H::Value;
    #[inline]
    fn read_in<'a, 'env>(&self, cx: &'a Cx<'s, 'env>) -> &'a H::Value { cx.read(self, true) }
    fn aspect_base(&self) -> u32 { Read::aspect_base(self) }
}

impl<'s, H: Write<'s> + ?Sized> PlaceMut<'s> for H {
    #[inline]
    fn write_in<'a, 'env>(&self, cx: &'a mut Cx<'s, 'env>) -> &'a mut H::Value {
        // A writable derive first takes in what changed before this write,
        // so that the write is what holds.
        if H::DERIVED { cx.refresh(self.node()); cx.release(self.node()); }
        // Marked before the reference is handed out: whatever the caller
        // does with it, the graph already knows (§7.3).
        cx.collect_if_many();
        cx.graph.get_mut().write(self.node(), self.aspects());
        // SAFETY: `&mut cx` means no shared reference to any value is
        // alive; the storage lives as long as the context.
        unsafe { &mut *self.value_mut() }
    }

    /// As `write_in`, marking only `aspects` of this handle's (a field's,
    /// or a key's of a [`Which`]).
    #[inline]
    fn write_aspects<'a, 'env>(&self, cx: &'a mut Cx<'s, 'env>, aspects: Aspects) -> &'a mut H::Value {
        if H::DERIVED { cx.refresh(self.node()); cx.release(self.node()); }
        cx.collect_if_many();
        cx.graph.get_mut().write(self.node(), aspects.within(self.aspects()));
        // SAFETY: as in `write_in`.
        unsafe { &mut *self.value_mut() }
    }
}

/// One entry of a collection, as a place: `cx[entry]` reads it (tracking
/// that key only, as [`Cx::get`]); `cx[entry] = ..` and `cx[entry].f = ..`
/// write it (as [`Cx::get_mut`]). Indexing an entry whose key is absent
/// panics: an entry is for something that knows its key is there (a list
/// row, kept while its key is).
#[repr(C)]
pub struct Entry<'h, 's, K, V> {
    keyed: &'h Keyed<'s, K, V>,
    key: K,
}

/// An [`Entry`] as its collection keeps it ([`Keyed::entry`]): the same
/// layout, with no lifetimes for the collection's type to carry.
#[repr(C)]
struct EntryPlace<K> {
    keyed: *const u8,
    key: K,
    /// The key's model cells once asked for ([`Cx::entry`]), kept in the
    /// collection's arena.
    cells: core::cell::Cell<*const u8>,
}


impl<'h, 's, K, V> Entry<'h, 's, K, V> {
    /// The entry `key` of `keyed`.
    pub fn new(keyed: &'h Keyed<'s, K, V>, key: K) -> Self { Entry { keyed, key } }
    /// Its key.
    pub fn key(&self) -> &K { &self.key }
}

impl<'h, 's, K: Ord + Clone + 's, V: 's> Place<'s> for Entry<'h, 's, K, V> {
    type Value = V;
    fn read_in<'a, 'env>(&self, cx: &'a Cx<'s, 'env>) -> &'a V { self.read_aspects(cx, ALL) }
    fn read_aspects<'a, 'env>(&self, cx: &'a Cx<'s, 'env>, aspects: Aspects) -> &'a V {
        let value: *const V = cx.get_aspects(self.keyed, &self.key, aspects).expect("an entry's key is in its collection");
        // SAFETY: a collection's entries change, and the collection is
        // freed, only through `&mut Cx`; the shared borrow of `cx` for `'a`
        // keeps both from happening, as it does for a cell (`Cx::read`).
        unsafe { &*value }
    }
}

impl<'h, 's, K: Ord + Clone + 's, V: 's> Lend<'s> for Entry<'h, 's, K, V> {
    fn marker<'a, 'env>(&self, cx: &'a Cx<'s, 'env>) -> Marker<'a> {
        // SAFETY: read before any field is lent (`Cx::fields`), with `cx` borrowed.
        let inner = unsafe { &*self.keyed.inner.get() };
        let slot = inner.index.get(&self.key).copied();
        let node = slot.map_or(NO_NODE, |slot| inner.slots[slot as usize].node.get());
        let place = MarkedPlace { cx: cx as *const Cx<'s, 'env> as *const (), node, keyed: self.keyed as *const Keyed<'s, K, V> as *const (), slot: slot.unwrap_or(0) };
        Marker { place, mark: mark_entry::<'s, 'env, K, V>, _borrow: PhantomData }
    }
}

impl<'h, 's, K: Ord + Clone + 's, V: 's> PlaceMut<'s> for Entry<'h, 's, K, V> {
    fn write_in<'a, 'env>(&self, cx: &'a mut Cx<'s, 'env>) -> &'a mut V { self.write_aspects(cx, ALL) }
    fn write_aspects<'a, 'env>(&self, cx: &'a mut Cx<'s, 'env>, aspects: Aspects) -> &'a mut V {
        let value: *mut V = cx.get_mut_aspects(self.keyed, &self.key, aspects).expect("an entry's key is in its collection");
        // SAFETY: as in `read_in`, with `cx` borrowed exclusively for `'a`.
        unsafe { &mut *value }
    }
}

/// A part of a place, as a place: `lens(entry, |t| &t.title, |t| &mut
/// t.title)` reads and writes the title of the entry (`cx[&title]`), and
/// what binds to a place (a text field) binds to it. Reads track the whole
/// place, as reading it would.
pub struct Lens<'h, P: ?Sized, G, M> {
    place: &'h P,
    get: G,
    get_mut: M,
}

/// The part of `place` that `get` and `get_mut` reach ([`Lens`]).
pub fn lens<'h, 's, P: Place<'s> + ?Sized, U: ?Sized, G: Fn(&P::Value) -> &U, M: Fn(&mut P::Value) -> &mut U>(place: &'h P, get: G, get_mut: M) -> Lens<'h, P, G, M> {
    Lens { place, get, get_mut }
}

impl<'h, 's, P: Place<'s> + ?Sized, U: ?Sized, G: Fn(&P::Value) -> &U, M> Place<'s> for Lens<'h, P, G, M> {
    type Value = U;
    #[inline]
    fn read_in<'a, 'env>(&self, cx: &'a Cx<'s, 'env>) -> &'a U {
        let part: *const U = (self.get)(self.place.read_in(cx));
        // SAFETY: a part of the place's value, which the context's shared
        // borrow keeps alive and unchanged for `'a` (as `Place` reads do).
        unsafe { &*part }
    }
}

impl<'h, 's, P: PlaceMut<'s> + ?Sized, U: ?Sized, G: Fn(&P::Value) -> &U, M: Fn(&mut P::Value) -> &mut U> PlaceMut<'s> for Lens<'h, P, G, M> {
    #[inline]
    fn write_in<'a, 'env>(&self, cx: &'a mut Cx<'s, 'env>) -> &'a mut U {
        let part: *mut U = (self.get_mut)(self.place.write_in(cx));
        // SAFETY: a part of the place's value, borrowed exclusively through
        // the context for `'a`.
        unsafe { &mut *part }
    }
}

impl<'a, 's, 'env, H: Place<'s> + ?Sized> Index<&'a H> for Cx<'s, 'env> {
    type Output = H::Value;
    #[inline]
    fn index(&self, place: &H) -> &H::Value { place.read_in(self) }
}

impl<'a, 's, 'env, H: PlaceMut<'s> + ?Sized> IndexMut<&'a H> for Cx<'s, 'env> {
    #[inline]
    fn index_mut(&mut self, place: &H) -> &mut H::Value { place.write_in(self) }
}



impl<'s, 'env> Drop for Cx<'s, 'env> {
    fn drop(&mut self) {
        // Sinks and futures may own values that hold handles: drop them
        // while the storage is still there.
        for out in &mut self.outputs {
            if let Some(compute) = out.compute.take() {
                // SAFETY: allocated by `effect_with`, dropped once; the root is
                // ending and nothing runs any more.
                unsafe { (compute.drop)(compute.ptr) };
            }
        }
        self.outputs.clear();
        for (_, held) in core::mem::take(&mut self.graph.get_mut().held) {
            // SAFETY: boxed by `store_at`, dropped once; nothing reads it now.
            unsafe { (held.drop)(held.ptr) };
        }
        self.tasks.get_mut().clear();
        self.drop_scopes();
        // Newest first: a derived cell's function is dropped before its cell.
        self.owned.clear();
    }
}

#[cfg(test)]
mod layout {
    use core::mem::size_of;

    /// What a plain cell costs in the graph: its node is 32 bytes on a
    /// 64-bit target, two to a cache line (a rule's sources and pointer
    /// live apart, in `Rule`, for the nodes that run), and its readers'
    /// list holds two in place.
    #[test]
    fn a_node_is_32_bytes() {
        if size_of::<usize>() == 8 {
            assert_eq!(size_of::<super::Node>(), 32);
            assert_eq!(core::mem::align_of::<super::Node>(), 32);
            assert_eq!(size_of::<super::Rule<'static, 'static>>(), 48);
            assert_eq!(size_of::<super::edges::Edges<u32, 2>>(), 16);
        }
    }

    /// Runs are numbered in 32 bits and numbered again before the count
    /// wraps, active runs included: reads before, across and after it
    /// stay deduplicated and tracked.
    #[test]
    fn runs_are_renumbered_before_the_count_wraps() {
        super::root(|cx| {
            cx.graph.get_mut().epoch = u32::MAX - 3;
            let x = cx.input(1u64);
            let y = cx.input(2u64);
            // Each run reads x twice around a nested run, which takes the
            // count past the wrap partway through an active run.
            let inner = cx.derive(move |cx| cx[y] * 10);
            let outer = cx.derive(move |cx| cx[x] + cx[inner] + cx[x]);
            for round in 0..6u64 {
                assert_eq!(cx[outer], 2 * (1 + round) + 20 + 10 * round);
                cx[x] += 1;
                cx[y] += 1;
            }
            assert!(cx.graph.get_mut().epoch < 100, "renumbered");
            // The read twice is one source.
            let graph = cx.graph.get_mut();
            let id = outer.id;
            assert_eq!(graph.sources(id).len(), 2);
        });
    }
}
