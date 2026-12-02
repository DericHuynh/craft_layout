//! Regions: views that come and go (`keyed`, `each`, `show`, `when`,
//! `presence`), portals and components.

#[allow(unused_imports)]
use super::*;

/// `view` in the overlay layer, above the window's content (a popover's
/// panel, a dialog); it goes with the scope that mounted it.
pub fn portal<'b>(view: impl IntoView<'b>) -> View<'b> { View(Inner::Portal(Box::new(view.into_view()))) }

/// A component as a view: `view(counter)` mounts `counter` in this scope.
pub fn view<'b>(component: impl FnOnce(&mut Ui<'b>) -> View<'b> + 'b) -> View<'b> {
    View(Inner::Component(Box::new(component)))
}

/// `view` with every id inside it under `key` (`Page::Issues / Issues::Row(42)`):
/// what a page or feature mounts in, so it composes without knowing where.
pub fn id_scope<'b>(key: impl crate::name::IdKey, view: impl IntoView<'b>) -> View<'b> {
    View(Inner::IdScope(crate::name::intern(&key), Box::new(view.into_view())))
}

/// A row's context: its scope (`cx`) and its item (`item`), one argument.
/// (A closure taking the two separately loses the bound that the parent
/// outlives the row, a rustc limitation: `mvvm-sim/FINDINGS.md`.)
pub struct Row<'a, 'c, 'b, T: 'static> {
    pub cx: &'a mut Sub<'c, 'b>,
    pub item: &'c Input<'static, T>,
}

/// The one region primitive: a row per `(key, item)`, each its own scope,
/// kept while its key is, getting its item as a cell that follows it. A key
/// that repeats keeps a row per occurrence: the first 1 of `[1, 1, 2]` is
/// the first 1 of `[2, 1, 1, 1]`.
pub fn keyed<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static>(
    items: impl Fn(&Ctx) -> Vec<(K, V)> + 'b,
    row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, V>) -> View<'c> + 'b,
) -> View<'b> {
    let items = move |cx: &Ctx| {
        let mut seen: BTreeMap<K, u32> = BTreeMap::new();
        items(cx).into_iter().map(|(key, value)| {
            let n = seen.entry(key.clone()).or_insert(0);
            *n += 1;
            ((key, *n - 1), value)
        }).collect::<Vec<_>>()
    };
    View(Inner::Keyed(Box::new(move |cx: &mut Ui<'b>, parent: El, anchor: El| {
        let this = cx.this();
        // Rows mount later, from the effect: under the id scope and the
        // theme here.
        let ids = ID_SCOPE.with(|s| s.get());
        let owner = PART_OWNER.with(|o| o.get());
        let contexts = CONTEXTS.with(|c| c.borrow().clone());
        let row = cx.alloc(row);
        // Each live row: its scope, the handler that updates its item cell
        // (stale once the row has gone), and its top elements, in order.
        let rows: &'b RefCell<BTreeMap<(K, u32), (Child<'static>, craft_reactive::HandlerId<V>, Vec<El>)>> = cx.alloc(RefCell::new(BTreeMap::new()));
        cx.rule_effect(move |cx| items(cx), move |cx, items| {
            let gone: Vec<(K, u32)> = rows.borrow().keys().filter(|k| !items.iter().any(|(key, _)| key == *k)).cloned().collect();
            for key in gone {
                if let Some((child, _, _)) = rows.borrow_mut().remove(&key) { cx.dispose_scope(child); }
            }
            for (key, value) in &items {
                let existing = rows.borrow().get(key).map(|&(_, set, _)| set);
                match existing {
                    Some(set) => { cx.call(set, value); }
                    None => {
                        let before: Vec<El> = graph::with(|g| g.children(parent)).unwrap_or_default();
                        let (child, set) = cx.scope_in(this, |scoped| {
                            let item = scoped.input(value.clone());
                            let set = scoped.handler(move |cx, v: &V| if cx[item] != *v { cx[item] = v.clone() });
                            // SAFETY: as in `Sub::deref`.
                            let sub = unsafe { &mut *(scoped as *mut _ as *mut Sub<'_, 'b>) };
                            with_contexts(contexts.clone(), || with_part_owner(owner, || with_id_scope(ids, || {
                                let view = row(Row { cx: &mut *sub, item });
                                with_insert(Some((parent, anchor)), || mount_view(sub, view, parent));
                            })));
                            set
                        });
                        let tops: Vec<El> = graph::with(|g| g.children(parent)).unwrap_or_default().into_iter().filter(|el| !before.contains(el)).collect();
                        rows.borrow_mut().insert(key.clone(), (child, set, tops));
                    }
                }
            }
            // The rows' elements in the items' order: new rows mount last,
            // and items may have moved.
            let order: Vec<El> = { let rows = rows.borrow(); items.iter().flat_map(|(key, _)| rows.get(key).map(|r| r.2.clone()).unwrap_or_default()).collect() };
            graph::with(|g| {
                let now: Vec<El> = g.children(parent).into_iter().filter(|el| order.contains(el)).collect();
                if now != order {
                    let mut next = Some(anchor);
                    for &el in order.iter().rev() { g.move_before(el, next); next = Some(el); }
                }
            });
        });
    })))
}

/// A branch while `f` gives `Some`, with its payload as the row's item; it
/// is rebuilt only when it comes and goes.
pub fn when<'b, T: PartialEq + Clone + 'static>(f: impl Fn(&Ctx) -> Option<T> + 'b, then: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, T>) -> View<'c> + 'b) -> View<'b> {
    keyed(move |cx| f(cx).map(|t| ((), t)).into_iter().collect(), then)
}

/// What a [`presence`] branch knows of its coming and going.
pub struct Presence<'b> {
    open: &'b Derived<'static, bool>,
    progress: &'b Derived<'static, f32>,
}

impl Presence<'_> {
    /// 0 when out, 1 when in; eases between them over the motion token's
    /// duration.
    pub fn progress(&self, cx: &Ctx) -> f32 { cx[self.progress] }
    /// Whether it is on its way out: still shown, but to be inert (no
    /// pointer, focus or reading).
    pub fn leaving(&self, cx: &Ctx) -> bool { !cx[self.open] }
}

/// Shows `children` while `when` holds, as [`show`], but keeps them mounted
/// while they leave: their [`Presence`] eases from 1 to 0 over `motion`'s
/// duration (none under reduced motion), and they unmount when it lands.
/// Showing again while leaving keeps them, easing back in.
pub fn presence<'b>(when: impl Fn(&Ctx) -> bool + 'b, motion: crate::motion::Motion, children: impl for<'c> Fn(&mut Sub<'c, 'b>, &'b Presence<'b>) -> View<'c> + 'b) -> View<'b> {
    view(move |cx| {
        let open = cx.derive(when);
        let progress = cx.animated_with(move |cx| if cx[open] { 1.0 } else { 0.0 }, move || motion.ms());
        let mounted = cx.derive(move |cx| cx[open] || cx[progress] > 0.0);
        let presence: &'b Presence<'b> = cx.alloc(Presence { open, progress });
        let children = cx.alloc(children);
        show(move |cx| cx[mounted], move |cx| children(cx, presence))
    })
}

/// `then` while `when` holds; its state goes when it hides.
pub fn show<'b>(when_: impl Fn(&Ctx) -> bool + 'b, then: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> View<'b> {
    when(move |cx| when_(cx).then_some(()), move |row| then(row.cx))
}

/// A row per element of `items`, keyed by `key`.
pub fn each<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static>(
    items: impl Fn(&Ctx) -> Vec<V> + 'b,
    key: impl Fn(&V) -> K + 'b,
    row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, V>) -> View<'c> + 'b,
) -> View<'b> {
    keyed(move |cx| items(cx).into_iter().map(|v| (key(&v), v)).collect(), row)
}
