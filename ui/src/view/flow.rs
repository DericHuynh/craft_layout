//! Control flow and boundaries, after Solid 2.0: `show`,
//! `for_each` (keyed, with item and index accessors), `repeat`, `dynamic`,
//! `loading` (initial "not ready" UI), `errored` (failures, with a reset),
//! `provide` (context) and `portal` (the overlay layer).
//!
//! Content that can appear and go is built by a closure that receives its
//! own scope, `|cx| ..`: what it makes lives while the content is shown.
//! The closure may use anything of the enclosing component (its `'a`).

use super::{ErrorContext, IntoView, ItemSpec, LoadingContext, View, mount, mount_item, mount_scoped_region, region};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::graph::{self, El};
use crate::reactive::{Child, Memo, RawSignal, ReadSignal, Scope, untrack};
use crate::style::{NodeKind, StyleRefinement, Styled};
use crate::view::arrange::{ItemBuilder, OverlayItem};
use crate::view::element::{Div, ParentElement};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use core::cell::RefCell;

/// Content built in its own scope: `|cx| row(cx, ..)`.
type Content<'a> = Box<dyn for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a>;

/// Build `content` in `cx` and mount it under `parent` before `anchor`.
fn mount_content<'r, 'a: 'r>(content: &(dyn for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a), cx: Scope<'r, '_>, parent: El, anchor: El, item: Option<&'r ItemSpec<'r>>) -> Vec<El> {
    let cx: Scope<'r, 'a> = cx.reparent();
    let view = untrack(|| content(cx));
    mount_item(view, cx, parent, Some(anchor), item) }

/// A region that shows content only while a condition holds. Build with
/// [`show`].
pub struct Show<'a> {
    when: Box<dyn Fn() -> bool + 'a>,
    then: Content<'a>,
    fallback: Option<Content<'a>>,
}

/// Show `then` while `when` is true. `then` runs untracked in its own
/// scope, so a component inside it is not re-run by what its body reads,
/// and its state goes when it hides.
pub fn show<'a>(when: impl Fn() -> bool + 'a, then: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Show<'a> {
    Show { when: Box::new(when), then: Box::new(then), fallback: None }
}

impl<'a> Show<'a> {
    /// What to show while `when` is false.
    pub fn fallback(mut self, fallback: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Self {
        self.fallback = Some(Box::new(fallback));
        self
    }
}

impl<'a> IntoView<'a> for Show<'a> {
    fn into_view(self) -> View<'a> {
        let Show { when, then, fallback } = self;
        View::mount_with(move |cursor| {
            let condition = cursor.scope.memo(move || when());
            mount_scoped_region(cursor, move |scope, parent, anchor, item| {
                let content = if condition.get() { Some(&*then) } else { fallback.as_deref() };
                match content {
                    Some(content) => mount_content(content, scope, parent, anchor, item),
                    None => Vec::new(),
                }
            });
        })
    }
}

/// A region whose content follows what `render` reads. The same as a
/// closure child.
pub fn dynamic<'a, V: IntoView<'a>>(render: impl Fn() -> V + 'a) -> View<'a> {
    region(move || render().into_view())
}

/// `count` copies of `render(cx, index)`, without diffing, as Solid's
/// `<Repeat>`.
pub fn repeat<'a>(count: impl Fn() -> usize + 'a, render: impl for<'b> Fn(Scope<'b, 'a>, usize) -> View<'b> + 'a) -> View<'a> {
    View::mount_with(move |cursor| {
        let count = cursor.scope.memo(count);
        mount_scoped_region(cursor, move |scope, parent, anchor, item| {
            let count = count.get();
            let cx: Scope<'_, 'a> = scope.reparent();
            let views: Vec<View<'_>> = untrack(|| (0..count).map(|index| render(cx, index)).collect());
            mount_item(View(super::ViewInner::Fragment(views)), cx, parent, Some(anchor), item) });
    })
}

/// A row: its own scope, holding the item and index signals it reads.
struct Row<'c, K, T> {
    key: K,
    signals: Child<'c, (ReadSignal<T>, ReadSignal<usize>)>,
    elements: Vec<El>,
}

/// A keyed list. Build with [`for_each`].
pub struct For<'a> {
    view: View<'a>,
}

impl<'a> IntoView<'a> for For<'a> {
    fn into_view(self) -> View<'a> {
        self.view
    }
}

/// A list keyed by `key`, as Solid 2.0's `<For keyed={fn}>`: a row is created
/// once per key in its own scope, receives its item and index as read-only
/// signals, and moves when the order changes. A row updates only when its
/// item compares unequal. Repeated keys are fine: each occurrence keeps its
/// own row, matched to the same occurrence (first to first, second to
/// second) on the next update.
pub fn for_each<'a, T, K>(
    each: impl Fn() -> Vec<T> + 'a,
    key: impl Fn(&T) -> K + 'a,
    render: impl for<'b> Fn(Scope<'b, 'a>, &'b ReadSignal<T>, &'b ReadSignal<usize>) -> View<'b> + 'a,
) -> For<'a>
where
    T: PartialEq + 'a,
    K: Clone + Ord + 'a,
{
    let view = View::mount_with(move |cursor| {
        let parent = cursor.parent;
        let cx = cursor.scope;
        let place = cursor.item;
        let Some(anchor) = graph::with(|graph| graph.create(NodeKind::Anchor, parent, cursor.before)).flatten() else { return };
        cursor.out.push(anchor);
        let rows: &RefCell<Vec<Row<'_, (K, usize), T>>> = cx.alloc(RefCell::new(Vec::new()));
        cx.on_cleanup(move || {
            let rows = core::mem::take(&mut *rows.borrow_mut());
            for row in rows {
                row.elements.iter().for_each(|&el| graph::send(graph::Command::Remove(el)));
                row.signals.dispose();
            }
            graph::send(graph::Command::Remove(anchor));
        });
        let (each, key, render) = (cx.alloc(each), cx.alloc(key), cx.alloc(render));
        super::bind(cx, move || {
            let items = each();
            untrack(|| {
                let mut old: BTreeMap<(K, usize), Row<'_, (K, usize), T>> = rows.borrow_mut().drain(..).map(|row| (row.key.clone(), row)).collect();
                let mut next: Vec<Row<'_, (K, usize), T>> = Vec::with_capacity(items.len());
                let mut seen: BTreeMap<K, usize> = BTreeMap::new();
                for (index, item) in items.into_iter().enumerate() {
                    let base = key(&item);
                    let nth = seen.entry(base.clone()).or_insert(0);
                    let item_key = (base, *nth);
                    *nth += 1;
                    if let Some(row) = old.remove(&item_key) {
                        row.signals.with(|(row_item, row_index)| {
                            row_item.writer().set(item);
                            row_index.writer().set(index);
                        });
                        next.push(row);
                    } else {
                        // A row belongs to the list's scope, not to this
                        // binding: it survives the binding's re-runs.
                        let (signals, elements) = cx.child(|row| {
                            let pair = row.read_signals(item, index);
                            let view = render(row.reparent(), &pair.0, &pair.1);
                            (pair, mount_item(view, row, parent, Some(anchor), place))
                        });
                        next.push(Row { key: item_key, signals, elements });
                    }
                }
                for (_, row) in old {
                    row.elements.iter().for_each(|&el| graph::send(graph::Command::Remove(el)));
                    row.signals.dispose();
                }
                // Put the rows in order, moving only when the order differs.
                let wanted: Vec<El> = next.iter().flat_map(|row| row.elements.iter().copied()).collect();
                let siblings = graph::with(|graph| graph.children(parent)).unwrap_or_default();
                let wanted_set: hashbrown::HashSet<El> = wanted.iter().copied().collect();
                let present: Vec<El> = siblings.iter().copied().filter(|el| wanted_set.contains(el)).collect();
                if present != wanted {
                    // The verified moves (`keyed::order_moves`): with the run
                    // holding exactly the wanted elements, they leave it in
                    // order before the anchor (`keyed::moves_order_run`).
                    let mut moves = Vec::new();
                    crate::keyed::order_moves::<El, crate::memory::RustVec>(&wanted, anchor, &mut moves);
                    for (el, before) in moves {
                        graph::send(graph::Command::Move(el, Some(before)));
                    }
                }
                *rows.borrow_mut() = next;
            });
        });
    });
    For { view }
}

/// A boundary for initial async UI. Build with [`loading`].
pub struct Loading<'a> {
    container: Div<'a>,
    children: Content<'a>,
    fallback: Option<Content<'a>>,
}

/// Show `fallback` until everything `children` reads has resolved once, as
/// Solid 2.0's `<Loading>`. Later refetches keep the content on screen; read
/// `is_pending` to show them. The boundary is a block box that can be styled.
pub fn loading<'a>(children: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Loading<'a> {
    Loading { container: column(), children: Box::new(children), fallback: None }
}

impl<'a> Loading<'a> {
    pub fn fallback(mut self, fallback: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Self {
        self.fallback = Some(Box::new(fallback));
        self
    }
}

impl Styled for Loading<'_> {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        self.container.style()
    }
}

impl<'a> IntoView<'a> for Loading<'a> {
    fn into_view(self) -> View<'a> {
        let Loading { container, children, fallback } = self;
        View::mount_with(move |cursor| {
            let cx = cursor.scope;
            let Some(wrapper) = container.mount_item(cx, cursor.parent, cursor.before, cursor.item) else { return };
            cursor.out.push(wrapper);
            let Some(content) = graph::with(|graph| graph.create(NodeKind::Box, wrapper, None)).flatten() else { return };
            graph::send(graph::Command::Hidden(content, true));
            // The boundary: a scope under this one that holds its context,
            // living as long as it.
            let boundary = cx.sub();
            let version = RawSignal::new(0u64);
            cx.on_cleanup(move || version.dispose());
            boundary.provide(LoadingContext { pending: RefCell::new(BTreeSet::new()), version });
            let pending: &LoadingContext = boundary.expect_context();
            let inner: Scope<'_, 'a> = boundary.reparent();
            mount(untrack(|| children(inner)), inner, content, None);
            // The fallback shows until the boundary has nothing pending, once.
            let revealed = cx.signal(false);
            let fallback = cx.alloc(fallback);
            let mut region = super::Cursor { scope: cx, parent: wrapper, before: None, out: Vec::new(), item: None };
            mount_scoped_region(&mut region, move |child, parent, anchor, item| {
                let _ = version.get();
                if revealed.get() || pending.pending.borrow().is_empty() {
                    if !revealed.get_untracked() {
                        revealed.set(true);
                    }
                    graph::send(graph::Command::Hidden(content, false));
                    Vec::new()
                } else {
                    match fallback.as_deref() {
                        Some(fallback) => mount_content(fallback, child, parent, anchor, item),
                        None => Vec::new(),
                    }
                }
            });
        })
    }
}

/// A boundary for failures. Build with [`errored`].
pub struct Errored<'a> {
    container: Div<'a>,
    children: Content<'a>,
    fallback: Option<Box<dyn for<'b> Fn(Scope<'b, 'a>, &str, &'b dyn Fn()) -> View<'b> + 'a>>,
}

/// Show `fallback(cx, error, reset)` instead of `children` when a binding
/// under it fails or a value it reads fails, as Solid 2.0's `<Errored>`.
/// `reset()` mounts the children again.
pub fn errored<'a>(children: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> Errored<'a> {
    Errored { container: column(), children: Box::new(children), fallback: None }
}

impl<'a> Errored<'a> {
    pub fn fallback(mut self, fallback: impl for<'b> Fn(Scope<'b, 'a>, &str, &'b dyn Fn()) -> View<'b> + 'a) -> Self {
        self.fallback = Some(Box::new(fallback));
        self
    }
}

impl Styled for Errored<'_> {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        self.container.style()
    }
}

impl<'a> IntoView<'a> for Errored<'a> {
    fn into_view(self) -> View<'a> {
        let Errored { container, children, fallback } = self;
        let region = View::mount_with(move |cursor| {
            let cx = cursor.scope;
            let error = RawSignal::<Option<String>>::new(None);
            cx.on_cleanup(move || error.dispose());
            let attempt = cx.signal(0u32);
            mount_scoped_region(cursor, move |scope, parent, anchor, item| {
                let _ = attempt.get();
                let inner: Scope<'_, 'a> = scope.reparent();
                match error.get().flatten() {
                    Some(message) => {
                        let reset: &dyn Fn() = inner.alloc(move || {
                            error.set(None);
                            attempt.set_with(|attempt| attempt + 1);
                        });
                        let view = untrack(|| match &fallback {
                            Some(fallback) => fallback(inner, &message, reset),
                            None => super::text(message).into_view(),
                        });
                        mount_item(view, inner, parent, Some(anchor), item)
                    }
                    None => {
                        inner.provide(ErrorContext { error });
                        // A component body that throws fails the boundary.
                        let (view, outcome) = crate::reactive::capture(|| untrack(|| children(inner)));
                        match outcome.error {
                            Some(message) => {
                                error.set(Some(message));
                                Vec::new()
                            }
                            None => mount_item(view, inner, parent, Some(anchor), item),
                        }
                    }
                }
            });
        });
        container.child(region).into_view()
    }
}

/// Provide `value` as context to `children`, as Solid 2.0's
/// `<Context value={..}>`. In a component, `cx.provide(value)` does the
/// same for everything the component makes.
pub fn provide<'a, T: 'static>(value: T, children: impl for<'b> FnOnce(Scope<'b, 'a>) -> View<'b> + 'a) -> View<'a> {
    View::mount_with(move |cursor| {
        let cx = cursor.scope.sub();
        cx.provide(value);
        // Built as the new scope, so lookups made while building (an
        // ambient theme, recipe, strings or icon set) see what it provides.
        let view = crate::reactive::with_owner(cx.raw(), || children(cx));
        let elements = mount_item(view, cx, cursor.parent, cursor.before, cursor.item);
        cursor.out.extend(elements);
    })
}

/// `provide` with a setup step: `setup` runs in the new scope first (to
/// make what is provided), then `children` builds in the same scope.
pub(crate) fn provide_with<'a>(setup: impl for<'b> FnOnce(Scope<'b, 'a>) + 'a, children: impl for<'b> FnOnce(Scope<'b, 'a>) -> View<'b> + 'a) -> View<'a> {
    View::mount_with(move |cursor| {
        let cx = cursor.scope.sub();
        setup(cx);
        let view = crate::reactive::with_owner(cx.raw(), || children(cx));
        let elements = mount_item(view, cx, cursor.parent, cursor.before, cursor.item);
        cursor.out.extend(elements);
    })
}

/// Content that is shown while a condition holds and animates in and out
/// (see [`presence`]): how far in it is, and whether it is leaving.
pub struct Presence<'a> {
    open: &'a Memo<bool>,
    progress: &'a Memo<f32>,
}

impl Presence<'_> {
    /// 0 when out, 1 when in; eases between them over the motion token's
    /// duration. Reactive.
    pub fn progress(&self) -> f32 {
        self.progress.get()
    }

    /// Whether it is on its way out: still shown, but `inert` (it takes no
    /// pointer, focus or reading). Reactive.
    pub fn leaving(&self) -> bool {
        !self.open.get()
    }
}

/// Show `children` while `when()` holds, as [`show`], but keep them mounted
/// while they leave: their [`Presence`] eases from 1 to 0 over `motion`'s
/// duration (and back in from 0 when shown again, from wherever it is), and
/// they are unmounted once it reaches 0. Give the content `.inert(move ||
/// presence.leaving())`, so it lets go of focus and input the moment it
/// starts leaving. Under reduced motion it comes and goes in one frame.
pub fn presence<'a>(when: impl Fn() -> bool + 'a, motion: crate::motion::Motion, children: impl for<'b> Fn(Scope<'b, 'a>, &'b Presence<'b>) -> View<'b> + 'a) -> View<'a> {
    View::mount_with(move |cursor| {
        let cx = cursor.scope;
        let open = cx.memo(when);
        let progress = cx.animated_with(move || if open.get() { 1.0 } else { 0.0 }, move || motion.ms());
        let mounted = cx.memo(move || open.get() || progress.get() > 0.0);
        let presence: &Presence<'_> = cx.alloc(Presence { open, progress });
        let children = cx.alloc(children);
        mount_scoped_region(cursor, move |scope, parent, anchor, item| {
            if !mounted.get() {
                return Vec::new();
            }
            let inner: Scope<'_, 'a> = scope.reparent();
            let view = untrack(|| children(inner, presence));
            mount_item(view, inner, parent, Some(anchor), item)
        });
    })
}

/// Mount `view` with every id inside it under `key`: what a page or feature
/// is mounted in, so it composes without knowing where it is
/// (`Page::Issues / Issues::Row(42)`). Scopes nest.
pub fn id_scope<'a>(key: impl crate::name::IdKey, view: impl IntoView<'a>) -> View<'a> {
    let view = view.into_view();
    View::mount_with(move |cursor| {
        let cx = cursor.scope.sub();
        let outer = cx.use_context::<crate::name::IdScope>().map(|scope| scope.0);
        let id = match outer {
            Some(outer) => outer.child(key),
            None => crate::name::Id::new(key),
        };
        cx.provide(crate::name::IdScope(id));
        let elements = mount_item(view, cx, cursor.parent, cursor.before, cursor.item);
        cursor.out.extend(elements);
    })
}

/// `child` out of its parent's flow, placed by the insets `at` gives it:
/// what `.overlay(child, at)` does, said by the child. Every arrangement
/// places an overlay item, so the child can say it wherever it goes: rows
/// of a `for_each` each at its own offset, or content for the overlay layer
/// (`portal(out_of_flow(toasts, |at| at.bottom(px(16.0)).right(px(16.0))))`).
/// It replaces the item its parent gave it.
pub fn out_of_flow<'a>(child: impl IntoView<'a>, at: impl FnOnce(OverlayItem<'a>) -> OverlayItem<'a>) -> View<'a> {
    let view = child.into_view();
    let item = at(OverlayItem::out_of_flow()).into_spec();
    View::mount_with(move |cursor| {
        let item: &ItemSpec<'_> = cursor.scope.alloc(item);
        let elements = mount_item(view, cursor.scope, cursor.parent, cursor.before, Some(item));
        cursor.out.extend(elements);
    })
}

/// Mount `children` in the overlay layer above the window's content, as
/// Solid's `<Portal>`. Position the content with `anchored` or `centered`.
pub fn portal<'a>(children: impl IntoView<'a>) -> View<'a> {
    let view = children.into_view();
    View::mount_with(move |cursor| {
        let Some(overlay) = graph::with(|graph| graph.overlay) else { return };
        // Parts inside are named under the portal's owner, though they
        // mount in the overlay.
        let owner = graph::with(|graph| graph.nearest_id(cursor.parent)).flatten().or_else(|| cursor.scope.use_context::<crate::name::PartOwner>().map(|owner| owner.0));
        let cx = cursor.scope;
        let cx = match owner {
            Some(owner) => {
                let sub = cx.sub();
                sub.provide(crate::name::PartOwner(owner));
                sub
            }
            None => cx,
        };
        let elements = mount(view, cx, overlay, None);
        let elements = cx.alloc(elements);
        cx.on_cleanup(move || elements.iter().for_each(|&el| graph::send(graph::Command::Remove(el))));
    })
}

#[allow(dead_code)]
fn _memo_is_used(_: &Memo<()>) {}
