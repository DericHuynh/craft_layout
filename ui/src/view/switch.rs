//! `switch`: one place whose arrangement or content follows a key
//! (`LAYOUT.md` §2.4).
//!
//! A case is a container (`grid()`, `column()`, …), whose arrangement and
//! own children show while the case is selected, or one view,
//! `content(|cx| view)`. Children added to the switch itself are shared: in every
//! case, arranged by the selected one, each with one item per arrangement
//! kind (`.item(chart, |it| it.on::<Grid>(|g| g.span(2, 1)).on::<Sequence>(|s| s.grow(1.0)))`).
//!
//! Enumerable keys take their cases as a struct literal with a field per
//! variant ([`switch`]: `Cases` from `open_enum!` or [`cases!`](crate::cases),
//! [`Branches`] for `bool`), so none can be left out and there is no
//! default. Other keys take the builder ([`switch_on`]), where exactly one
//! case is the default (`case_or_default`).
//!
//! Nothing unmounts: a case mounts the first time it is selected and is
//! then hidden while another is (out of layout, paint, hit testing, focus
//! and the accessibility tree), keeping its state. Shared children are never
//! remounted, only re-placed. `.unmount_hidden()` returns content cases to
//! remounting.
//!
//! The shapes that do not compile:
//!
//! ```
//! use craft_ui::prelude::*;
//! # #[derive(Clone, Copy, PartialEq)] enum Width { Wide, Narrow }
//! craft_ui::cases!(mod width_cases for Width { Wide, Narrow });
//! # fn main() {}
//! fn layout<'a>(width: &'a Signal<Width>, chart: Div<'a>) -> impl IntoView<'a> {
//!     switch(move || width.get(), width_cases::Cases { Wide: grid().grid_cols(2), Narrow: column() })
//!         .item(chart, |it| it.on::<Grid>(|g| g.col_span(2)).on::<Sequence>(|s| s.self_end()))
//! }
//! ```
//!
//! An item for a kind no case has:
//!
//! ```compile_fail,E0277
//! use craft_ui::prelude::*;
//! # #[derive(Clone, Copy, PartialEq)] enum Width { Wide, Narrow }
//! craft_ui::cases!(mod width_cases for Width { Wide, Narrow });
//! # fn main() {}
//! fn layout<'a>(width: &'a Signal<Width>, chart: Div<'a>) -> impl IntoView<'a> {
//!     switch(move || width.get(), width_cases::Cases { Wide: grid(), Narrow: column() })
//!         .item(chart, |it| it.on::<Overlay>(|o| o.top_0()))
//! }
//! ```
//!
//! A property one case's arrangement does not read (a grid item does not grow):
//!
//! ```compile_fail,E0599
//! use craft_ui::prelude::*;
//! # #[derive(Clone, Copy, PartialEq)] enum Width { Wide, Narrow }
//! craft_ui::cases!(mod width_cases for Width { Wide, Narrow });
//! # fn main() {}
//! fn layout<'a>(width: &'a Signal<Width>, chart: Div<'a>) -> impl IntoView<'a> {
//!     switch(move || width.get(), width_cases::Cases { Wide: grid(), Narrow: column() }).item(chart, |it| it.flex_1())
//! }
//! ```
//!
//! A variant without its case:
//!
//! ```compile_fail,E0063
//! use craft_ui::prelude::*;
//! # #[derive(Clone, Copy, PartialEq)] enum Width { Wide, Narrow }
//! craft_ui::cases!(mod width_cases for Width { Wide, Narrow });
//! # fn main() {}
//! fn layout<'a>(width: &'a Signal<Width>) -> impl IntoView<'a> {
//!     switch(move || width.get(), width_cases::Cases { Wide: grid() })
//! }
//! ```
//!
//! A builder switch without a default, or with two:
//!
//! ```compile_fail,E0599
//! use craft_ui::prelude::*;
//! fn layout<'a>(n: &'a Signal<u32>) -> View<'a> {
//!     switch_on(move || n.get()).case(1, grid()).end_case().into_view()
//! }
//! ```
//!
//! ```compile_fail,E0277
//! use craft_ui::prelude::*;
//! fn layout<'a>(n: &'a Signal<u32>) -> View<'a> {
//!     switch_on(move || n.get()).case_or_default(1, grid()).end_case().case_or_default(2, column()).end_case().into_view()
//! }
//! ```
//!
//! An item of another arrangement than its parent's:
//!
//! ```compile_fail,E0599
//! use craft_ui::prelude::*;
//! fn layout<'a>(chart: Div<'a>) -> Div<'a> {
//!     row().item(chart, |it| it.col_span(2))
//! }
//! ```

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::arrange::{Arrangement, Child, Grid, ItemBuilder, ItemSpec, Kind, Overlay, OverlayItem, Sequence};
use super::element::{Div, Element};
use super::{IntoView, View, ViewInner, bind, mount_item};
use crate::graph::{self, Command, El};
use crate::reactive::{Memo, Scope, untrack};
use crate::style::{ItemOps, NodeKind, Op, StyleRefinement, Styled};
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::marker::PhantomData;

type Content<'a> = Box<dyn for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a>;
type Refine<'a> = Box<dyn Fn(StyleRefinement) -> StyleRefinement + 'a>;

// ---- The kinds of a switch's cases, at the type level.

/// A kind is among a switch's cases.
pub struct Yes;
/// A kind is not.
pub struct No;

#[doc(hidden)]
pub trait Bit: 'static {
    type Or<B: Bit>: Bit;
}
impl Bit for Yes {
    type Or<B: Bit> = Yes;
}
impl Bit for No {
    type Or<B: Bit> = B;
}

/// Which arrangement kinds a switch's cases use: a sequence, a grid, an
/// overlay. Its shared children's items have a slot for each.
pub struct Kinds<S, G, O>(PhantomData<fn() -> (S, G, O)>);

#[doc(hidden)]
pub trait KindSet: 'static {
    type S: Bit;
    type G: Bit;
    type O: Bit;
}
impl<S: Bit, G: Bit, O: Bit> KindSet for Kinds<S, G, O> {
    type S = S;
    type G = G;
    type O = O;
}

/// The kinds of two sets of cases together. Through a trait, so a union of
/// many names each part once (an alias over the three bits would name its
/// right side three times, and a long nested union grow as 3^n).
#[doc(hidden)]
pub trait UnionWith<B: KindSet>: KindSet {
    type Out: KindSet;
}
impl<A: KindSet, B: KindSet> UnionWith<B> for A {
    type Out = Kinds<<A::S as Bit>::Or<B::S>, <A::G as Bit>::Or<B::G>, <A::O as Bit>::Or<B::O>>;
}

/// The kinds of two sets of cases together.
#[doc(hidden)]
pub type Union<A, B> = <A as UnionWith<B>>::Out;

/// No case yet.
pub type NoKinds = Kinds<No, No, No>;

/// The kind set of an arrangement.
#[doc(hidden)]
pub trait KindOf: Arrangement {
    type Kinds: KindSet;
}
impl KindOf for Sequence {
    type Kinds = Kinds<Yes, No, No>;
}
impl KindOf for Grid {
    type Kinds = Kinds<No, Yes, No>;
}
impl KindOf for Overlay {
    type Kinds = Kinds<No, No, Yes>;
}

/// A switch whose cases include arrangement `L`, which `on::<L>` needs.
#[diagnostic::on_unimplemented(message = "this switch has no `{L}` case", label = "no case of this switch arranges its children as a `{L}`", note = "`on::<{L}>` sets the item a shared child has in the switch's `{L}` cases")]
pub trait Contains<L> {}
impl<G: Bit, O: Bit> Contains<Sequence> for Kinds<Yes, G, O> {}
impl<S: Bit, O: Bit> Contains<Grid> for Kinds<S, Yes, O> {}
impl<S: Bit, G: Bit> Contains<Overlay> for Kinds<S, G, Yes> {}

/// A switch with at least one case, which a shared item needs: its slots
/// follow the cases written before it.
#[diagnostic::on_unimplemented(message = "this switch has no case yet", label = "write the cases before the shared children whose items depend on them")]
pub trait SomeKind {}
impl<G: Bit, O: Bit> SomeKind for Kinds<Yes, G, O> {}
impl<O: Bit> SomeKind for Kinds<No, Yes, O> {}
impl SomeKind for Kinds<No, No, Yes> {}

// ---- Cases.

/// A case as it is given: a container's arrangement, style and children, or
/// a view closure.
#[doc(hidden)]
pub enum CaseEntry<'a> {
    Layout(Kind, Element<'a>),
    Content(Content<'a>),
}

/// What a case can be: a container (`grid()`, `column()`, …) or one view
/// (`content(|cx| view)`).
#[diagnostic::on_unimplemented(message = "`{Self}` is not a case", label = "a case is a container (`row()`, `grid()`, …) or one view, `content(|cx| view)`")]
pub trait Case<'a> {
    /// The kind it adds to the switch (a view closure lays out as a column).
    type Kinds: KindSet;
    #[doc(hidden)]
    fn into_entry(self) -> CaseEntry<'a>;
}

impl<'a, L: KindOf> Case<'a> for Div<'a, L> {
    type Kinds = L::Kinds;
    #[inline]
    fn into_entry(self) -> CaseEntry<'a> {
        CaseEntry::Layout(L::KIND, self.el)
    }
}

/// A case of one view (see [`content`]).
pub struct ContentCase<'a>(Content<'a>);

/// A case of one view, `content(|cx| view)`: built in a scope of its own the
/// first time its case is selected (and again each time under
/// `unmount_hidden`). The function fixes the closure's signature, which a
/// struct field cannot.
#[inline]
pub fn content<'a>(build: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) -> ContentCase<'a> {
    ContentCase(Box::new(build))
}

impl<'a> Case<'a> for ContentCase<'a> {
    type Kinds = Kinds<Yes, No, No>;
    #[inline]
    fn into_entry(self) -> CaseEntry<'a> {
        CaseEntry::Content(self.0)
    }
}

/// Every case of a key, as a struct with a field per value: generated by
/// `open_enum!` (`width_views::Cases`) and [`cases!`](crate::cases), and
/// [`Branches`] for `bool`.
pub trait CaseList<'a, K> {
    /// The kinds of all its cases.
    type Kinds: KindSet;
    #[doc(hidden)]
    fn into_cases(self) -> Vec<CaseEntry<'a>>;
    /// Which case `key` selects: the position of its field.
    #[doc(hidden)]
    fn index(key: &K) -> usize;
}

/// The two cases of a `bool` key.
pub struct Branches<Y, N> {
    pub yes: Y,
    pub no: N,
}

impl<'a, Y: Case<'a>, N: Case<'a>> CaseList<'a, bool> for Branches<Y, N> {
    type Kinds = Union<Y::Kinds, N::Kinds>;
    fn into_cases(self) -> Vec<CaseEntry<'a>> {
        alloc::vec![self.yes.into_entry(), self.no.into_entry()]
    }
    fn index(key: &bool) -> usize {
        if *key { 0 } else { 1 }
    }
}

/// Cases for an app's key enum, as `open_enum!` makes them for the kit's:
/// `cases!(pub mod page_cases for Page { Dashboard, Tasks, Settings });`
/// makes `page_cases::Cases`, with a field per variant. Naming every
/// variant is checked: one left out is a compile error, here and in every
/// switch over the enum.
#[macro_export]
macro_rules! cases {
    ($vis:vis mod $module:ident for $($enum:ident)::+ { $($variant:ident),+ $(,)? }) => {
        #[allow(non_snake_case, non_camel_case_types, dead_code)]
        $vis mod $module {
            #[allow(unused_imports)]
            use super::*;

            /// A case for each variant (see `switch`).
            pub struct Cases<$($variant),+> {
                $(pub $variant: $variant),+
            }

            enum Slot {
                $($variant),+
            }

            type Key = $($enum)::+;

            impl<'a, $($variant: $crate::view::switch::Case<'a>),+> $crate::view::switch::CaseList<'a, Key> for Cases<$($variant),+> {
                type Kinds = $crate::__case_kinds!('a; $($variant),+);
                fn into_cases(self) -> $crate::__alloc::vec::Vec<$crate::view::switch::CaseEntry<'a>> {
                    $crate::__alloc::vec![$($crate::view::switch::Case::into_entry(self.$variant)),+]
                }
                fn index(key: &Key) -> usize {
                    match key {
                        $(Key::$variant { .. } => Slot::$variant as usize),+
                    }
                }
            }
        }
    };
}

/// The union of the cases' kinds (`cases!`).
#[doc(hidden)]
#[macro_export]
macro_rules! __case_kinds {
    ($a:lifetime; $only:ident) => { <$only as $crate::view::switch::Case<$a>>::Kinds };
    ($a:lifetime; $first:ident, $($rest:ident),+) => {
        $crate::view::switch::Union<<$first as $crate::view::switch::Case<$a>>::Kinds, $crate::__case_kinds!($a; $($rest),+)>
    };
}

// ---- Shared items.

/// A shared child's item: one slot per arrangement kind of the switch's
/// cases (`K`), each applied in the cases of its kind. A property every
/// case's arrangement reads is one method (`align`, `my_2`); one only some
/// read goes in its kind's slot, `on::<Grid>(|g| g.span(2, 1))`.
pub struct SwitchItem<'a, K> {
    slots: [ItemSpec<'a>; 3],
    kinds: PhantomData<fn() -> K>,
}

impl<K> ItemOps for SwitchItem<'_, K> {
    #[inline(always)]
    fn op(mut self, op: Op) -> Self {
        for slot in &mut self.slots {
            slot.base.push(op.clone());
        }
        self
    }
}

impl<'a, K: KindSet> SwitchItem<'a, K> {
    fn new() -> Self {
        SwitchItem { slots: Default::default(), kinds: PhantomData }
    }

    /// The item in the cases arranged as `L`.
    #[inline]
    pub fn on<L: Arrangement>(mut self, item: impl FnOnce(L::Item<'a>) -> L::Item<'a>) -> Self
    where
        K: Contains<L>,
    {
        let slot = &mut self.slots[L::KIND as usize];
        *slot = item(L::Item::from_spec(core::mem::take(slot))).into_spec();
        self
    }
}

impl<K> crate::view::FluentBuilder for SwitchItem<'_, K> {}

// What every case's arrangement reads is a method on the shared item.
impl<S: Bit, G: Bit, O: Bit> crate::style::Margins for SwitchItem<'_, Kinds<S, G, O>> {}
impl<S: Bit> crate::style::Grows for SwitchItem<'_, Kinds<S, No, No>> {}
impl<S: Bit, G: Bit> crate::style::Aligns for SwitchItem<'_, Kinds<S, G, No>> {}
impl<S: Bit, G: Bit> crate::style::Orders for SwitchItem<'_, Kinds<S, G, No>> {}
impl<G: Bit> crate::style::Spans for SwitchItem<'_, Kinds<No, G, No>> {}
impl<O: Bit> crate::style::Insets for SwitchItem<'_, Kinds<No, No, O>> {}

// ---- The switch's parts, in the order written.

struct CaseData<'a> {
    /// `None` for a view closure, laid out as the switch's own column.
    kind: Option<Kind>,
    style: StyleRefinement,
    reactive: Vec<Refine<'a>>,
}

enum Part<'a> {
    /// In every case: with no item, an item of its own (out of flow), or a
    /// slot per kind.
    Shared(View<'a>, Option<ItemSpec<'a>>, Option<Box<[ItemSpec<'a>; 3]>>),
    /// A layout case's own children.
    Own(usize, Vec<Child<'a>>),
    /// A view closure's content.
    Content(usize, Content<'a>),
}

#[derive(Default)]
struct Body<'a> {
    base: StyleRefinement,
    cases: Vec<CaseData<'a>>,
    parts: Vec<Part<'a>>,
    unmount_hidden: bool,
}

impl<'a> Body<'a> {
    fn add_case(&mut self, entry: CaseEntry<'a>) -> usize {
        let case = self.cases.len();
        match entry {
            CaseEntry::Layout(kind, el) => {
                let Element { style, reactive, children, .. } = el;
                self.cases.push(CaseData { kind: Some(kind), style, reactive });
                self.parts.push(Part::Own(case, children));
            }
            CaseEntry::Content(content) => {
                self.cases.push(CaseData { kind: None, style: StyleRefinement::default(), reactive: Vec::new() });
                self.parts.push(Part::Content(case, content));
            }
        }
        case
    }

    fn own_children(&mut self, case: usize) -> &mut Vec<Child<'a>> {
        match self.parts.iter_mut().rev().find(|part| matches!(part, Part::Own(c, _) if *c == case)) {
            Some(Part::Own(_, children)) => children,
            _ => unreachable!("a layout case has its block"),
        }
    }

    fn into_view(self, pick: Box<dyn Fn() -> Option<usize> + 'a>) -> View<'a> {
        View::mount_with(move |cursor| {
            let Body { base, cases, parts, unmount_hidden } = self;
            let cx: Scope<'_, '_> = cursor.scope.reparent();
            let active: &Memo<Option<usize>> = cx.memo(move || pick());
            // A switch of view closures alone is no element: each mounts in
            // its parent, with the switch's item.
            let element = cases.iter().any(|case| case.kind.is_some()) || parts.iter().any(|part| matches!(part, Part::Shared(..)));
            let kinds: &Vec<Kind> = cx.alloc(cases.iter().map(|case| case.kind.unwrap_or(Kind::Sequence)).collect());
            let views: Vec<View<'_>> = parts
                .into_iter()
                .map(|part| match part {
                    Part::Shared(view, own, slots) => {
                        let item = match (own, slots) {
                            (Some(own), _) => Some(own),
                            (None, Some(slots)) => {
                                let slots: &[ItemSpec<'_>; 3] = cx.alloc(*slots);
                                let pick: Refine<'_> = Box::new(move |mut refinement| {
                                    let kind = active.get().and_then(|case| kinds.get(case).copied()).unwrap_or(Kind::Sequence);
                                    let slot = &slots[kind as usize];
                                    refinement.refine(&slot.base);
                                    for refine in &slot.reactive {
                                        refinement = refine(refinement);
                                    }
                                    refinement
                                });
                                Some(ItemSpec { base: StyleRefinement::default(), reactive: alloc::vec![pick] })
                            }
                            (None, None) => None,
                        };
                        with_item(view, item)
                    }
                    Part::Own(case, children) => kept(case, active, children),
                    Part::Content(case, content) => {
                        if unmount_hidden { remounted(case, active, content) } else { kept_content(case, active, content) }
                    }
                })
                .collect();
            if element {
                let cases: &Vec<CaseData<'_>> = cx.alloc(cases);
                let mut el = Element::new(NodeKind::Box);
                el.style = base;
                // The selected case's arrangement and style, over the switch's.
                el.reactive.push(Box::new(move |mut refinement| {
                    if let Some(case) = active.get().and_then(|case| cases.get(case)) {
                        refinement.refine(&case.style);
                        for refine in &case.reactive {
                            refinement = refine(refinement);
                        }
                    }
                    refinement
                }));
                el.children = views.into_iter().map(Child::plain).collect();
                if let Some(el) = el.mount_item(cx, cursor.parent, cursor.before, cursor.item) {
                    cursor.out.push(el);
                }
            } else {
                let elements = mount_item(View(ViewInner::Fragment(views)), cx, cursor.parent, cursor.before, cursor.item);
                cursor.out.extend(elements);
            }
        })
    }
}

/// `view` mounted with `item`, replacing what its parent gives it.
fn with_item<'a>(view: View<'a>, item: Option<ItemSpec<'a>>) -> View<'a> {
    match item {
        None => view,
        Some(item) => View::mount_with(move |cursor| {
            let item: &ItemSpec<'_> = cursor.scope.alloc(item);
            let elements = mount_item(view, cursor.scope, cursor.parent, cursor.before, Some(item));
            cursor.out.extend(elements);
        }),
    }
}

/// Show or hide `elements`.
fn set_hidden(elements: &[El], hidden: bool) {
    for &el in elements {
        graph::send(Command::Hidden(el, hidden));
    }
}

/// A place for content that mounts the first time its case is selected,
/// before an anchor, and is hidden while another case is.
fn keep<'c>(cursor: &mut super::Cursor<'c, '_>, case: usize, active: &'c Memo<Option<usize>>, mut mount: impl FnMut(Scope<'c, 'c>, El, El, Option<&'c ItemSpec<'c>>) -> Vec<El> + 'c) {
    let cx: Scope<'c, 'c> = cursor.scope.reparent();
    let (parent, item) = (cursor.parent, cursor.item);
    let Some(anchor) = graph::with(|graph| graph.create(NodeKind::Anchor, parent, cursor.before)).flatten() else { return };
    cursor.out.push(anchor);
    let shown: &RefCell<Option<Vec<El>>> = cx.alloc(RefCell::new(None));
    cx.on_cleanup(move || {
        for el in shown.borrow_mut().take().unwrap_or_default() {
            graph::send(Command::Remove(el));
        }
        graph::send(Command::Remove(anchor));
    });
    let mount = cx.alloc(RefCell::new(Some(move |cx, parent, anchor, item| mount(cx, parent, anchor, item))));
    bind(cx, move || {
        let on = active.get() == Some(case);
        untrack(|| {
            let mut shown = shown.borrow_mut();
            match (&*shown, on) {
                (None, true) => {
                    if let Some(mut mount) = mount.borrow_mut().take() {
                        *shown = Some(mount(cx, parent, anchor, item));
                    }
                }
                (Some(elements), on) => set_hidden(elements, !on),
                (None, false) => {}
            }
        });
    });
}

/// A layout case's own children, kept once mounted.
fn kept<'a>(case: usize, active: &'a Memo<Option<usize>>, children: Vec<Child<'a>>) -> View<'a> {
    View::mount_with(move |cursor| {
        let mut children = Some(children);
        keep(cursor, case, active, move |cx, parent, anchor, _| {
            let mut elements = Vec::new();
            for child in children.take().unwrap_or_default() {
                let item = child.item.map(|item| &*cx.alloc(*item));
                elements.extend(mount_item(child.view, cx, parent, Some(anchor), item));
            }
            elements
        });
    })
}

/// A content case, kept once mounted, in a scope of its own. (The content
/// keeps its own lifetime `'a`: a view closure is invariant in it.)
fn kept_content<'c, 'a: 'c>(case: usize, active: &'c Memo<Option<usize>>, content: Content<'a>) -> View<'c> {
    View::mount_with(move |cursor| {
        let content: &Content<'a> = cursor.scope.alloc(content);
        keep(cursor, case, active, move |cx, parent, anchor, item| {
            let inner = cx.sub();
            let view = untrack(|| content(inner.reparent()));
            mount_item(view, inner, parent, Some(anchor), item)
        });
    })
}

/// A content case mounted while selected and unmounted when not
/// (`unmount_hidden`).
fn remounted<'c, 'a: 'c>(case: usize, active: &'c Memo<Option<usize>>, content: Content<'a>) -> View<'c> {
    View::mount_with(move |cursor| {
        let content: &Content<'a> = cursor.scope.alloc(content);
        super::mount_scoped_region(cursor, move |scope, parent, anchor, item| {
            if active.get() != Some(case) {
                return Vec::new();
            }
            let inner: Scope<'_, 'a> = scope.reparent();
            let view = untrack(|| content(inner));
            mount_item(view, inner, parent, Some(anchor), item)
        });
    })
}

// ---- The exhaustive form.

/// A switch whose cases are every value of its key (see [`switch`]).
pub struct Switch<'a, K> {
    pick: Box<dyn Fn() -> Option<usize> + 'a>,
    body: Body<'a>,
    kinds: PhantomData<fn() -> K>,
}

/// Show the case of `cases` that `selector`'s value names: a struct literal
/// with a field per value (`width_views::Cases { Wide: grid()…, Medium: …,
/// Narrow: column()… }`, `Branches { yes, no }`), so every value has its
/// case and there is no default. The switch's own children are shared by
/// every case; see the module documentation.
pub fn switch<'a, K: 'a, C: CaseList<'a, K>>(selector: impl Fn() -> K + 'a, cases: C) -> Switch<'a, C::Kinds> {
    let mut body = Body::default();
    for entry in cases.into_cases() {
        body.add_case(entry);
    }
    Switch { pick: Box::new(move || Some(C::index(&selector()))), body, kinds: PhantomData }
}

macro_rules! shared_children {
    ($kinds:ident) => {
        /// A child in every case, with the default item.
        #[inline]
        pub fn child(mut self, child: impl IntoView<'a>) -> Self {
            self.body.parts.push(Part::Shared(child.into_view(), None, None));
            self
        }

        /// Children in every case, with the default item.
        #[inline]
        pub fn children<V: IntoView<'a>>(mut self, children: impl IntoIterator<Item = V>) -> Self {
            for child in children {
                self.body.parts.push(Part::Shared(child.into_view(), None, None));
            }
            self
        }

        /// A child in every case, with an item per arrangement kind of the
        /// cases written before it (`it.on::<Grid>(..)`).
        #[inline]
        pub fn item(mut self, child: impl IntoView<'a>, item: impl FnOnce(SwitchItem<'a, $kinds>) -> SwitchItem<'a, $kinds>) -> Self
        where
            $kinds: SomeKind,
        {
            let item = item(SwitchItem::new());
            self.body.parts.push(Part::Shared(child.into_view(), None, Some(Box::new(item.slots))));
            self
        }

        /// A child in every case, out of the flow at the insets `item` gives it.
        #[inline]
        pub fn overlay(mut self, child: impl IntoView<'a>, item: impl FnOnce(OverlayItem<'a>) -> OverlayItem<'a>) -> Self {
            let item = item(OverlayItem::out_of_flow()).into_spec();
            self.body.parts.push(Part::Shared(child.into_view(), Some(item), None));
            self
        }

        /// Unmount a view closure's content when another case is selected,
        /// and build it again when it is (for heavy cases rarely revisited).
        #[inline]
        pub fn unmount_hidden(mut self) -> Self {
            self.body.unmount_hidden = true;
            self
        }
    };
}

impl<'a, K: KindSet> Switch<'a, K> {
    shared_children!(K);
}

impl<K> Styled for Switch<'_, K> {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.body.base
    }
}

impl<'a, K> IntoView<'a> for Switch<'a, K> {
    fn into_view(self) -> View<'a> {
        self.body.into_view(self.pick)
    }
}

// ---- The builder form.

/// A builder switch with no default case yet: it does not become a view.
pub struct NoDefault;
/// A builder switch with its default case.
pub struct HasDefault;

/// A switch that has its default case, which it needs to become a view.
#[diagnostic::on_unimplemented(message = "this switch has no default case", label = "mark one case with `case_or_default`: the selector may name no case")]
pub trait Defaulted {}
impl Defaulted for HasDefault {}

/// A switch that can take its default case.
#[diagnostic::on_unimplemented(message = "this switch already has a default case", label = "a switch has one `case_or_default`")]
pub trait Undefaulted {}
impl Undefaulted for NoDefault {}

/// A switch over keys that cannot be listed, built case by case (see
/// [`switch_on`]).
pub struct SwitchOn<'a, K, Ks, D> {
    selector: Box<dyn Fn() -> K + 'a>,
    keys: Vec<K>,
    default: Option<usize>,
    body: Body<'a>,
    state: PhantomData<fn() -> (Ks, D)>,
}

/// A switch over `selector`'s value, built case by case:
/// `.case(key, container)` opens a case whose own children follow until
/// `.end_case()`, `.case(key, content(|cx| view))` is a case of one view, and exactly
/// one case is `case_or_default`, shown when the value names none.
/// Children added outside a case are shared; everything is placed in the
/// order written. `.cases(|s| ..)` takes loops and conditions.
pub fn switch_on<'a, K: PartialEq + 'a>(selector: impl Fn() -> K + 'a) -> SwitchOn<'a, K, NoKinds, NoDefault> {
    SwitchOn { selector: Box::new(selector), keys: Vec::new(), default: None, body: Body::default(), state: PhantomData }
}

/// What `.case` takes: a container opens a block of its own children, a
/// view closure is one case.
pub trait IntoCase<'a, K, Ks: KindSet, D>: Case<'a> + Sized {
    /// What `.case` returns.
    type Next;
    #[doc(hidden)]
    fn add(self, switch: SwitchOn<'a, K, Ks, D>, key: K, default: bool) -> Self::Next;
}

impl<'a, K: PartialEq + 'a, Ks: KindSet, D, L: KindOf> IntoCase<'a, K, Ks, D> for Div<'a, L> {
    type Next = CaseBlock<'a, K, Union<Ks, L::Kinds>, D, L>;
    fn add(self, switch: SwitchOn<'a, K, Ks, D>, key: K, default: bool) -> Self::Next {
        let mut switch = switch.push(key, self.into_entry(), default);
        let case = switch.body.cases.len() - 1;
        let _ = switch.body.own_children(case);
        CaseBlock { switch: switch.retype(), case, layout: PhantomData }
    }
}

impl<'a, K: PartialEq + 'a, Ks: KindSet, D> IntoCase<'a, K, Ks, D> for ContentCase<'a> {
    type Next = SwitchOn<'a, K, Union<Ks, Kinds<Yes, No, No>>, D>;
    fn add(self, switch: SwitchOn<'a, K, Ks, D>, key: K, default: bool) -> Self::Next {
        switch.push(key, self.into_entry(), default).retype()
    }
}

impl<'a, K: PartialEq + 'a, Ks: KindSet, D> SwitchOn<'a, K, Ks, D> {
    fn push(mut self, key: K, entry: CaseEntry<'a>, default: bool) -> Self {
        let case = self.body.add_case(entry);
        self.keys.push(key);
        if default {
            self.default = Some(case);
        }
        self
    }

    fn retype<Ks2, D2>(self) -> SwitchOn<'a, K, Ks2, D2> {
        let SwitchOn { selector, keys, default, body, .. } = self;
        SwitchOn { selector, keys, default, body, state: PhantomData }
    }

    /// A case for `key`: a container (its own children follow until
    /// `.end_case()`) or one view (`content(|cx| view)`).
    #[inline]
    pub fn case<C: IntoCase<'a, K, Ks, D>>(self, key: K, case: C) -> C::Next {
        case.add(self, key, false)
    }

    /// The case for `key`, also shown when the value names no case.
    #[inline]
    pub fn case_or_default<C: IntoCase<'a, K, Ks, HasDefault>>(self, key: K, case: C) -> C::Next
    where
        D: Undefaulted,
    {
        case.add(self.retype(), key, true)
    }

    /// Cases and shared children from ordinary code (loops, conditions):
    /// `s.case(key, |cx| view)` and `s.child(view)`.
    #[inline]
    pub fn cases(mut self, build: impl FnOnce(&mut CaseSet<'_, 'a, K>)) -> SwitchOn<'a, K, Union<Ks, Kinds<Yes, No, No>>, D> {
        build(&mut CaseSet { keys: &mut self.keys, body: &mut self.body });
        self.retype()
    }

    /// Layout cases of arrangement `L` from ordinary code: `s.case(key,
    /// grid()..)` returns the open case, whose children follow in the same
    /// statement (`s.case(key, column()).child(log)`).
    #[inline]
    pub fn layout_cases<L: KindOf>(mut self, build: impl FnOnce(&mut LayoutCaseSet<'_, 'a, K, L>)) -> SwitchOn<'a, K, Union<Ks, L::Kinds>, D> {
        build(&mut LayoutCaseSet { keys: &mut self.keys, body: &mut self.body, layout: PhantomData });
        self.retype()
    }

    shared_children!(Ks);
}

impl<K, Ks, D> Styled for SwitchOn<'_, K, Ks, D> {
    #[inline(always)]
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.body.base
    }
}

impl<'a, K: PartialEq + 'a, Ks, D: Defaulted> IntoView<'a> for SwitchOn<'a, K, Ks, D> {
    fn into_view(self) -> View<'a> {
        let SwitchOn { selector, keys, default, body, .. } = self;
        let pick = Box::new(move || {
            let key = selector();
            keys.iter().position(|known| *known == key).or(default)
        });
        body.into_view(pick)
    }
}

/// An open layout case of a [`SwitchOn`]: its own children, typed by its
/// arrangement `L`, until `.end_case()`.
pub struct CaseBlock<'a, K, Ks, D, L> {
    switch: SwitchOn<'a, K, Ks, D>,
    case: usize,
    layout: PhantomData<fn() -> L>,
}

impl<'a, K: PartialEq + 'a, Ks: KindSet, D, L: Arrangement> CaseBlock<'a, K, Ks, D, L> {
    /// A child of this case alone, with the default item.
    #[inline]
    pub fn child(mut self, child: impl IntoView<'a>) -> Self {
        self.switch.body.own_children(self.case).push(Child::plain(child.into_view()));
        self
    }

    /// Children of this case alone.
    #[inline]
    pub fn children<V: IntoView<'a>>(mut self, children: impl IntoIterator<Item = V>) -> Self {
        let own = self.switch.body.own_children(self.case);
        own.extend(children.into_iter().map(|child| Child::plain(child.into_view())));
        self
    }

    /// A child of this case alone, with an item of its arrangement.
    #[inline]
    pub fn item(mut self, child: impl IntoView<'a>, item: impl FnOnce(L::Item<'a>) -> L::Item<'a>) -> Self {
        let item = item(ItemBuilder::empty()).into_spec();
        self.switch.body.own_children(self.case).push(Child::with_item(child.into_view(), item));
        self
    }

    /// A child of this case alone, out of the flow.
    #[inline]
    pub fn overlay(mut self, child: impl IntoView<'a>, item: impl FnOnce(OverlayItem<'a>) -> OverlayItem<'a>) -> Self {
        let item = item(OverlayItem::out_of_flow()).into_spec();
        self.switch.body.own_children(self.case).push(Child::with_item(child.into_view(), item));
        self
    }

    /// The end of this case: what follows is shared, or another case.
    #[inline]
    pub fn end_case(self) -> SwitchOn<'a, K, Ks, D> {
        self.switch
    }
}

/// Cases added from code (`SwitchOn::cases`).
pub struct CaseSet<'s, 'a, K> {
    keys: &'s mut Vec<K>,
    body: &'s mut Body<'a>,
}

impl<'a, K> CaseSet<'_, 'a, K> {
    /// A case of one view for `key`.
    pub fn case(&mut self, key: K, content: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) {
        self.body.add_case(CaseEntry::Content(Box::new(content)));
        self.keys.push(key);
    }

    /// A child in every case, with the default item.
    pub fn child(&mut self, child: impl IntoView<'a>) {
        self.body.parts.push(Part::Shared(child.into_view(), None, None));
    }
}

/// Layout cases of one arrangement added from code (`SwitchOn::layout_cases`).
pub struct LayoutCaseSet<'s, 'a, K, L> {
    keys: &'s mut Vec<K>,
    body: &'s mut Body<'a>,
    layout: PhantomData<fn() -> L>,
}

impl<'a, K, L: KindOf> LayoutCaseSet<'_, 'a, K, L> {
    /// A case for `key` arranged by `container`; its own children follow on
    /// what this returns.
    pub fn case(&mut self, key: K, container: Div<'a, L>) -> OpenCase<'_, 'a, L> {
        let case = self.body.add_case(container.into_entry());
        self.keys.push(key);
        OpenCase { body: &mut *self.body, case, layout: PhantomData }
    }

    /// A case of one view for `key`.
    pub fn content(&mut self, key: K, content: impl for<'b> Fn(Scope<'b, 'a>) -> View<'b> + 'a) {
        self.body.add_case(CaseEntry::Content(Box::new(content)));
        self.keys.push(key);
    }

    /// A child in every case, with the default item.
    pub fn child(&mut self, child: impl IntoView<'a>) {
        self.body.parts.push(Part::Shared(child.into_view(), None, None));
    }
}

/// A case being filled from code: it ends with the statement.
pub struct OpenCase<'s, 'a, L> {
    body: &'s mut Body<'a>,
    case: usize,
    layout: PhantomData<fn() -> L>,
}

impl<'a, L: Arrangement> OpenCase<'_, 'a, L> {
    /// A child of this case alone.
    pub fn child(self, child: impl IntoView<'a>) -> Self {
        self.body.own_children(self.case).push(Child::plain(child.into_view()));
        self
    }

    /// A child of this case alone, with an item of its arrangement.
    pub fn item(self, child: impl IntoView<'a>, item: impl FnOnce(L::Item<'a>) -> L::Item<'a>) -> Self {
        let item = item(ItemBuilder::empty()).into_spec();
        self.body.own_children(self.case).push(Child::with_item(child.into_view(), item));
        self
    }
}
