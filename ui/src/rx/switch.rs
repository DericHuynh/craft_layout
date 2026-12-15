//! `switch` on the new API (`docs/history/LAYOUT.md` §2.4): one place whose arrangement
//! or content follows a key. Its own style is refined by the active case's
//! (a grid when wide, a column when narrow); shared children stay mounted
//! and are re-placed, with item properties per arrangement; a case's own
//! children show only in it, kept mounted and hidden otherwise (their state
//! kept), unless `unmount_hidden`.

use super::{Ctx, Element, Sub, View, div};
use crate::style::{StyleRefinement, Styled};
use crate::style::ItemOps;
use crate::view::arrange::{Arrangement, ItemBuilder, Kind};
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec::Vec;
use crate::rx::{Derived};

/// A shared child's item properties: the same in every case, or per
/// arrangement (`it.on::<Grid>(|g| g.col_span(2))`).
pub struct SwitchItem {
    slots: [StyleRefinement; 3],
}

impl ItemOps for SwitchItem {
    fn item_op(mut self, op: crate::style::Op) -> Self {
        for slot in &mut self.slots {
            let mut refinement = StyleRefinement::default();
            refinement = refinement.op(op.clone());
            slot.refine(&refinement);
        }
        self
    }
}

impl crate::style::Grows for SwitchItem {}
impl crate::style::Aligns for SwitchItem {}
impl crate::style::Orders for SwitchItem {}
impl crate::style::Margins for SwitchItem {}

impl SwitchItem {
    /// The item in the cases arranged as `L` (`Grid`, `Sequence`).
    pub fn on<L: Arrangement>(mut self, item: impl FnOnce(L::Item<'static>) -> L::Item<'static>) -> Self {
        let slot = &mut self.slots[L::KIND as usize];
        let spec = item(L::Item::from_spec(crate::view::arrange::ItemSpec { base: core::mem::take(slot), _scope: core::marker::PhantomData })).into_spec();
        *slot = spec.base;
        self
    }
}

enum Entry<'b, K> {
    /// A child of every case, with its item per arrangement.
    Shared(Element<'b>, [StyleRefinement; 3]),
    /// A case's own child.
    Own(usize, View<'b>),
    /// A content case's builder: built once and kept, or (`unmount_hidden`)
    /// built each time it shows.
    Content(usize, Rc<dyn for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b>),
    /// A matching case's content: given the switch's key, which case is
    /// active, and its own index, the view that shows it.
    Matched(usize, Box<dyn FnOnce(Derived<'b, K>, Derived<'b, Option<usize>>, usize) -> View<'b> + 'b>),
}

/// A place whose arrangement or content follows `key` ([`switch`]).
pub struct Switch<'b, K> {
    key: Box<dyn Fn(&Ctx<'b>) -> K + 'b>,
    /// Each case's test of the key, style and arrangement.
    cases: Vec<(Box<dyn Fn(&K) -> bool + 'b>, StyleRefinement, Kind)>,
    default: Option<usize>,
    entries: Vec<Entry<'b, K>>,
    unmount_hidden: bool,
    style: StyleRefinement,
    id: Option<crate::name::NameId>,
}

/// A place whose arrangement or content follows `key`: add cases
/// (`case`, `case_or_default`, `content_case`) and shared children
/// (`child`, `item`) in the order they are placed.
pub fn switch<'b, K: PartialEq + Clone + 'static>(key: impl Fn(&Ctx<'b>) -> K + 'b) -> Switch<'b, K> {
    Switch { key: Box::new(key), cases: Vec::new(), default: None, entries: Vec::new(), unmount_hidden: false, style: StyleRefinement::default(), id: None }
}

impl<K> Styled for Switch<'_, K> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, K: PartialEq + Clone + 'static> Switch<'b, K> {
    /// The case `key`: `arrangement`'s style (a `grid()`, a `row()`) while it
    /// is active, and its children, shown only in it.
    pub fn case(mut self, key: K, arrangement: Element<'b>) -> Self {
        let index = self.cases.len();
        let (style, kind, children) = arrangement.into_case();
        self.cases.push((Box::new(move |k| *k == key), style, kind));
        self.entries.extend(children.into_iter().map(|child| Entry::Own(index, child)));
        self
    }
    /// As [`case`](Self::case), and the case shown when the key names none.
    pub fn case_or_default(mut self, key: K, arrangement: Element<'b>) -> Self {
        self.default = Some(self.cases.len());
        self.case(key, arrangement)
    }
    /// A case whose content is `content`, built in its own scope (a page of
    /// a router). The content may use anything of the switch's scope (the
    /// app's state).
    pub fn content_case(mut self, key: K, content: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> Self {
        let index = self.cases.len();
        self.cases.push((Box::new(move |k| *k == key), StyleRefinement::default(), Kind::Sequence));
        self.entries.push(Entry::Content(index, Rc::new(content)));
        self
    }
    /// As [`content_case`](Self::content_case), and the default.
    pub fn content_or_default(mut self, key: K, content: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> Self {
        self.default = Some(self.cases.len());
        self.content_case(key, content)
    }
    /// A case for every key `select` finds a parameter in (a route with an
    /// id: `|r| match r { Route::Issue(id) => Some(*id), _ => None }`). Its
    /// content gets the parameter, and is built again when the parameter
    /// changes (from one issue to another), so it never shows the previous
    /// one's state.
    pub fn content_match<P: Ord + Clone + PartialEq + 'static>(
        mut self,
        select: impl Fn(&K) -> Option<P> + 'b,
        content: impl for<'c> Fn(&mut Sub<'c, 'b>, P) -> View<'c> + 'b,
    ) -> Self {
        let index = self.cases.len();
        let select: Rc<dyn Fn(&K) -> Option<P> + 'b> = Rc::new(select);
        let test = select.clone();
        self.cases.push((Box::new(move |k| test(k).is_some()), StyleRefinement::default(), Kind::Sequence));
        self.entries.push(Entry::Matched(index, Box::new(move |key, active, me| {
            super::keyed(
                move |cx| if cx[active] == Some(me) { select(&cx[key]).map(|p| (p.clone(), p)) } else { None },
                move |super::Row { cx, item, .. }| { let p = cx.untracked(item).clone(); content(cx, p) },
            )
        })));
        self
    }
    /// A child of every case.
    pub fn child(self, child: Element<'b>) -> Self { self.item(child, |it| it) }
    /// A child of every case, with its item properties (per arrangement
    /// with `on::<Grid>(..)`).
    pub fn item(mut self, child: Element<'b>, f: impl FnOnce(SwitchItem) -> SwitchItem) -> Self {
        let item = f(SwitchItem { slots: Default::default() });
        self.entries.push(Entry::Shared(child, item.slots));
        self
    }
    /// Unmount a case's own children while it is hidden (built again when
    /// it shows), instead of keeping them.
    pub fn unmount_hidden(mut self) -> Self { self.unmount_hidden = true; self }
    /// Its id: `key` under the id scope it mounts in.
    pub fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { self.id = Some(crate::name::intern(&key)); self }
}

impl<'b, K: PartialEq + Clone + 'static> From<Switch<'b, K>> for View<'b> {
    fn from(s: Switch<'b, K>) -> View<'b> {
        super::view(move |cx| {
            let Switch { key, cases, default, entries, unmount_hidden, style, id } = s;
            // The key, and which case it picks: what every case reads.
            let key = cx.derive(key);
            let mut tests = Vec::new();
            let mut looks = Vec::new();
            for (test, style, kind) in cases { tests.push(test); looks.push((style, kind)); }
            let active = cx.derive(move |cx| { let k = &cx[key]; tests.iter().position(|t| t(k)).or(default) });
            let looks: &'b [(StyleRefinement, Kind)] = cx.alloc(looks);
            let mut root = div().style_with(move |cx, s| match cx[active] { Some(i) => { let mut s = s; s.refine(&looks[i].0); s } None => s });
            root.style.refine(&style);
            root.id = id;
            for entry in entries {
                root = match entry {
                    Entry::Shared(child, slots) => {
                        root.child(child.style_with(move |cx, s| {
                            let kind = cx[active].map_or(Kind::Sequence, |i| looks[i].1);
                            let mut s = s;
                            s.refine(&slots[kind as usize]);
                            s
                        }))
                    }
                    // A case's own elements are built once: kept, hidden.
                    Entry::Own(index, view) => root.child(view.hidden_unless(move |cx| cx[active] == Some(index))),
                    Entry::Content(index, make) if unmount_hidden => root.child(super::show(move |cx| cx[active] == Some(index)).then(move |crate::rx::Row { cx, .. }| make(cx))),
                    // Built once, at mount, and kept: hidden while another
                    // case shows.
                    Entry::Content(index, make) => root.child(View::from(super::show(|_| true).then(move |crate::rx::Row { cx, .. }| make(cx))).hidden_unless(move |cx| cx[active] == Some(index))),
                    Entry::Matched(index, make) => root.child(make(key, active, index)),
                };
            }
            root
        })
    }
}

use super::IntoView;
impl<'b, K: PartialEq + Clone + 'static> IntoView<'b> for Switch<'b, K> { fn into_view(self) -> View<'b> { self.into() } }
