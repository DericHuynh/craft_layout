//! Views: what components return. A view is built once, as in Solid: the
//! builder calls run when the component runs, and the closures it was given
//! become bindings that update the mounted elements in place.
//!
//! A view borrows: `View<'a>` may hold closures and text that borrow
//! anything living for `'a` (the component's scope and its ancestors). It
//! is mounted into a scope at most as long-lived, so nothing it borrows can
//! go first.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
mod element;
pub mod arrange;
pub mod switch;
mod flow;
mod refs;
mod virtual_list;

pub use element::{Div, Element, FluentBuilder, InteractiveElement, ParentElement, button, canvas, column, div, grid, h_flex, overlay, row, sequence, text, v_flex};
pub use arrange::{Arrangement, Child, Grid, GridItem, ItemBuilder, ItemSpec, Kind, Overlay, OverlayItem, Sequence, SequenceItem};
pub(crate) use element::icon_element;
pub use flow::{Errored, For, Loading, Presence, Show, dynamic, errored, for_each, id_scope, loading, out_of_flow, portal, presence, provide, repeat, show};
pub use switch::{Branches, CaseList, Switch, SwitchItem, SwitchOn, content, switch, switch_on};
pub(crate) use flow::provide_with;
pub use refs::{ElementRef, NodeRef, ScrollHandle};
pub use virtual_list::{VirtualList, virtual_list};

use crate::graph::{self, El};
use crate::reactive::{Cx, Memo, Outcome, RawSignal, ReadSignal, Scope, Signal};
use alloc::borrow::Cow;
use alloc::boxed::Box;
use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

/// Text: borrowed for literals and scope data, owned when built at run time.
pub type Text<'a> = Cow<'a, str>;

/// A value passed to a component: a plain value, a signal or memo, or a
/// closure read inside the component's bindings. A component that reads a
/// prop in several closures keeps its props with `cx.alloc(props)` and
/// shares the reference.
pub enum Prop<'a, T> {
    Value(T),
    Signal(&'a Signal<T>),
    Read(&'a ReadSignal<T>),
    Memo(&'a Memo<T>),
    Dynamic(Box<dyn Fn() -> T + 'a>),
}

impl<'a, T> Prop<'a, T> {
    /// A prop reading `f`, tracked where it is read.
    pub fn derived(f: impl Fn() -> T + 'a) -> Self {
        Prop::Dynamic(Box::new(f))
    }

    /// Read the value in place. Tracked when it comes from a signal, memo
    /// or closure.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        match self {
            Prop::Value(value) => f(value),
            Prop::Signal(signal) => signal.with(f),
            Prop::Read(signal) => signal.with(f),
            Prop::Memo(memo) => memo.with(f),
            Prop::Dynamic(read) => f(&read()),
        }
    }

    pub fn is_static(&self) -> bool {
        matches!(self, Prop::Value(_))
    }
}

impl<T: Clone> Prop<'_, T> {
    /// The value. Tracked when it comes from a signal, memo or closure.
    #[inline]
    pub fn get(&self) -> T {
        match self {
            Prop::Dynamic(read) => read(),
            prop => prop.with(T::clone),
        }
    }
}

/// Values that can be a [`Prop`]: plain values, signals, memos and
/// closures.
pub trait IntoProp<'a, T> {
    fn into_prop(self) -> Prop<'a, T>;
}

impl<'a, T, F: Fn() -> T + 'a> IntoProp<'a, T> for F {
    #[inline]
    fn into_prop(self) -> Prop<'a, T> {
        Prop::Dynamic(Box::new(self))
    }
}

impl<'a, T> IntoProp<'a, T> for &'a Signal<T> {
    #[inline]
    fn into_prop(self) -> Prop<'a, T> {
        Prop::Signal(self)
    }
}

impl<'a, T> IntoProp<'a, T> for &'a ReadSignal<T> {
    #[inline]
    fn into_prop(self) -> Prop<'a, T> {
        Prop::Read(self)
    }
}

impl<'a, T> IntoProp<'a, T> for &'a Memo<T> {
    #[inline]
    fn into_prop(self) -> Prop<'a, T> {
        Prop::Memo(self)
    }
}

impl<'a, T> IntoProp<'a, T> for Prop<'a, T> {
    #[inline]
    fn into_prop(self) -> Prop<'a, T> {
        self
    }
}

macro_rules! value_props {
    ($($ty:ty),*) => {
        $(impl<'a> IntoProp<'a, $ty> for $ty {
            #[inline]
            fn into_prop(self) -> Prop<'a, $ty> {
                Prop::Value(self)
            }
        })*
    };
}

value_props!(String, bool, f32, f64, i32, i64, u32, u64, usize, char, Option<String>, Option<f32>, Option<usize>, (f32, f32));

impl<'a, T> IntoProp<'a, Vec<T>> for Vec<T> {
    #[inline]
    fn into_prop(self) -> Prop<'a, Vec<T>> {
        Prop::Value(self)
    }
}

impl<'a> IntoProp<'a, Text<'a>> for &'a str {
    fn into_prop(self) -> Prop<'a, Text<'a>> {
        Prop::Value(Cow::Borrowed(self))
    }
}

impl<'a> IntoProp<'a, Text<'a>> for String {
    fn into_prop(self) -> Prop<'a, Text<'a>> {
        Prop::Value(Cow::Owned(self))
    }
}

/// A prop holding `value`.
#[inline]
pub fn constant<'a, T>(value: T) -> Prop<'a, T> {
    Prop::Value(value)
}

/// Text content, as a builder holds it: borrowed or owned text, or a
/// closure producing it. (The closure's text goes straight to the element,
/// which keeps borrowed text without copying it.)
pub struct TextSource<'a>(pub(crate) TextKind<'a>);

pub(crate) enum TextKind<'a> {
    Static(Text<'a>),
    /// A message's text, with the message: the element records it.
    Message(crate::name::NameId, Text<'a>),
    Dynamic(crate::reactive::attach::DynamicText<'a>),
}

impl<'a> TextSource<'a> {
    /// Fixed text.
    pub fn fixed(text: impl Into<Text<'a>>) -> Self {
        TextSource(TextKind::Static(text.into()))
    }

    /// Text from a closure producing anything that converts to text.
    pub fn dynamic<S: Into<Text<'a>>>(f: impl Fn() -> S + 'a) -> Self {
        TextSource(TextKind::Dynamic(crate::reactive::attach::DynamicText::new(f)))
    }

    pub fn is_static(&self) -> bool {
        matches!(self.0, TextKind::Static(_) | TextKind::Message(..))
    }

    /// The same text, borrowed: fixed text is not copied, and a closure is
    /// called through the borrow.
    pub fn borrow(&self) -> TextSource<'_> {
        match &self.0 {
            TextKind::Static(text) => TextSource(TextKind::Static(Cow::Borrowed(text))),
            TextKind::Message(name, text) => TextSource(TextKind::Message(*name, Cow::Borrowed(text))),
            TextKind::Dynamic(read) => TextSource(TextKind::Dynamic(read.borrow())),
        }
    }

    /// The same text, owned: fixed text is copied, a closure's read now.
    pub fn borrow_owned<'b>(&self) -> TextSource<'b> {
        match &self.0 {
            TextKind::Static(text) => TextSource(TextKind::Static(Text::Owned(String::from(&**text)))),
            TextKind::Message(name, text) => TextSource(TextKind::Message(*name, Text::Owned(String::from(&**text)))),
            TextKind::Dynamic(read) => TextSource(TextKind::Static(Text::Owned(crate::reactive::untrack(|| read.with(|text: &str| String::from(text)))))),
        }
    }

    /// The text as it is now: fixed text as it is, a closure's read once,
    /// untracked.
    pub fn into_fixed(self) -> Text<'a> {
        match self.0 {
            TextKind::Static(text) | TextKind::Message(_, text) => text,
            TextKind::Dynamic(read) => Text::Owned(crate::reactive::untrack(|| read.with(|text: &str| String::from(text)))),
        }
    }

    /// The fixed text, if it is fixed.
    pub fn as_fixed(&self) -> Option<&str> {
        match &self.0 {
            TextKind::Static(text) | TextKind::Message(_, text) => Some(text),
            TextKind::Dynamic(_) => None,
        }
    }

    /// Read the text in place. Tracked when it comes from a closure.
    pub fn with_text<R>(&self, f: impl FnOnce(&str) -> R) -> R {
        match &self.0 {
            TextKind::Static(text) | TextKind::Message(_, text) => f(text),
            TextKind::Dynamic(read) => read.with(f),
        }
    }
}

/// Text content: a string (borrowed or owned), or a closure returning
/// anything that converts to one. Borrowed text is never copied.
pub trait IntoText<'a> {
    fn into_text(self) -> TextSource<'a>;
}

/// A message's text, through the nearest `Strings` for its type (see
/// [`crate::strings`]), recorded with the element so tests and scripts can
/// name it by its key: `text(msg(IssueMsg::NewIssue))`.
pub fn msg<'a>(message: impl crate::name::Message) -> TextSource<'a> {
    TextSource(TextKind::Message(crate::name::intern(&message), Text::Owned(crate::strings::text(&message))))
}

impl<'a> IntoText<'a> for &'a str {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        TextSource::fixed(self)
    }
}

impl<'a> IntoText<'a> for String {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        TextSource::fixed(self)
    }
}

impl<'a> IntoText<'a> for Text<'a> {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        TextSource::fixed(self)
    }
}

impl<'a> IntoText<'a> for TextSource<'a> {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        self
    }
}

impl<'a> IntoText<'a> for &'a Signal<String> {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        TextSource::dynamic(move || self.get())
    }
}

impl<'a> IntoText<'a> for &'a Memo<String> {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        TextSource::dynamic(move || self.get())
    }
}

impl<'a> IntoText<'a> for Prop<'a, String> {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        TextSource::dynamic(move || self.get())
    }
}

impl<'a> IntoText<'a> for Prop<'a, Text<'a>> {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        match self {
            Prop::Value(text) => TextSource::fixed(text),
            prop => TextSource::dynamic(move || prop.get()),
        }
    }
}

impl<'a, S: Into<Text<'a>>, F: Fn() -> S + 'a> IntoText<'a> for F {
    #[inline]
    fn into_text(self) -> TextSource<'a> {
        TextSource::dynamic(self)
    }
}

/// What a component returns.
pub struct View<'a>(pub(crate) ViewInner<'a>);

pub(crate) enum ViewInner<'a> {
    Empty,
    Text(Text<'a>),
    Element(Box<element::Element<'a>>),
    Fragment(Vec<View<'a>>),
    // Stored without `'a` in its argument, so that `View` stays covariant
    // in `'a` (`mount_with` restores it).
    Mount(Box<dyn for<'c> FnOnce(&mut Cursor<'c, 'c>) + 'a>),
}

impl<'a> View<'a> {
    pub fn empty() -> View<'a> {
        View(ViewInner::Empty)
    }

    /// A view that mounts itself with `mount`, given a cursor in a scope
    /// its borrows outlive.
    #[allow(unsafe_code)]
    pub(crate) fn mount_with(mount: impl for<'c> FnOnce(&mut Cursor<'c, 'a>) + 'a) -> View<'a> {
        let mount: Box<dyn for<'c> FnOnce(&mut Cursor<'c, 'a>) + 'a> = Box::new(mount);
        // SAFETY: only lifetimes change (the same closure, the same vtable).
        // The stored closure is called only with cursors in scopes the view's
        // borrows outlive: `mount` requires `'v: 'c` of a `View<'v>`, and a
        // view shortened to `'b` (by covariance) mounts within `'b`, so within
        // `'a`. For those cursors the two types say the same.
        let mount = unsafe { core::mem::transmute::<Box<dyn for<'c> FnOnce(&mut Cursor<'c, 'a>) + 'a>, Box<dyn for<'c> FnOnce(&mut Cursor<'c, 'c>) + 'a>>(mount) };
        View(ViewInner::Mount(mount))
    }
}

/// A view built when it mounts, in the scope it mounts into: the place for
/// a builder or component to make state (`cx.signal`, `cx.alloc(props)`)
/// without being handed a scope.
pub fn scoped<'a>(build: impl for<'b> FnOnce(Scope<'b, 'a>) -> View<'b> + 'a) -> View<'a> {
    View::mount_with(move |cursor| {
        let view = build(cursor.scope);
        let elements = mount_item(view, cursor.scope, cursor.parent, cursor.before, cursor.item);
        cursor.out.extend(elements);
    })
}

/// Everything a component can return or take as a child.
pub trait IntoView<'a> {
    fn into_view(self) -> View<'a>;
}

impl<'a> IntoView<'a> for View<'a> {
    #[inline]
    fn into_view(self) -> View<'a> {
        self
    }
}

impl<'a> IntoView<'a> for () {
    #[inline]
    fn into_view(self) -> View<'a> {
        View::empty()
    }
}

impl<'a> IntoView<'a> for &'a str {
    #[inline]
    fn into_view(self) -> View<'a> {
        View(ViewInner::Text(Cow::Borrowed(self)))
    }
}

impl<'a> IntoView<'a> for String {
    #[inline]
    fn into_view(self) -> View<'a> {
        View(ViewInner::Text(Cow::Owned(self)))
    }
}

impl<'a> IntoView<'a> for Text<'a> {
    #[inline]
    fn into_view(self) -> View<'a> {
        View(ViewInner::Text(self))
    }
}

macro_rules! number_views {
    ($($ty:ty),*) => {
        $(impl<'a> IntoView<'a> for $ty {
            fn into_view(self) -> View<'a> {
                View(ViewInner::Text(Cow::Owned(self.to_string())))
            }
        })*
    };
}

number_views!(i32, i64, u32, u64, usize, f32, f64);

impl<'a, V: IntoView<'a>> IntoView<'a> for Option<V> {
    #[inline]
    fn into_view(self) -> View<'a> {
        match self {
            Some(view) => view.into_view(),
            None => View::empty(),
        }
    }
}

impl<'a, V: IntoView<'a>> IntoView<'a> for Vec<V> {
    fn into_view(self) -> View<'a> {
        View(ViewInner::Fragment(self.into_iter().map(IntoView::into_view).collect()))
    }
}

macro_rules! tuple_views {
    ($($name:ident),*) => {
        #[allow(non_snake_case)]
        impl<'a, $($name: IntoView<'a>),*> IntoView<'a> for ($($name,)*) {
            fn into_view(self) -> View<'a> {
                let ($($name,)*) = self;
                View(ViewInner::Fragment(alloc::vec![$($name.into_view()),*]))
            }
        }
    };
}

tuple_views!(A, B);
tuple_views!(A, B, C);
tuple_views!(A, B, C, D);
tuple_views!(A, B, C, D, E);
tuple_views!(A, B, C, D, E, F);

/// A closure is a dynamic region: it re-renders whenever what it reads
/// changes. Text in, text out updates the text in place.
impl<'a, F: Fn() -> V + 'a, V: IntoView<'a>> IntoView<'a> for F {
    fn into_view(self) -> View<'a> {
        region(move || self().into_view())
    }
}

/// Where a view whose borrows live for `'a` mounts: in `scope` (which
/// lives for `'c`, within `'a`), under `parent`, before `before`, recording
/// the top-level elements it creates.
pub(crate) struct Cursor<'c, 'a> {
    pub scope: Scope<'c, 'a>,
    pub parent: El,
    pub before: Option<El>,
    pub out: Vec<El>,
    /// The item the parent gave the view being mounted: its top-level
    /// elements take it, and so does what a region there mounts later.
    pub item: Option<&'c ItemSpec<'a>>,
}

/// Mount `view` in `scope` under `parent` before `before`; returns its
/// top-level elements. The view's borrows outlive the scope (`'v: 'c`).
///
/// An explicit worklist, so nesting elements costs no native stack: each
/// task mounts one view into one cursor, children go on the list in order,
/// and an element's refs run after its children. (A dynamic boundary
/// mounts its content from its binding, which calls `mount` again: native
/// stack grows only with nested dynamic boundaries.)
pub(crate) fn mount<'v: 'c, 'c>(view: View<'v>, scope: Scope<'c, '_>, parent: El, before: Option<El>) -> Vec<El> {
    mount_item(view, scope, parent, before, None)
}

/// `mount`, with the item its parent gave `view` (see `Cursor::item`).
pub(crate) fn mount_item<'v: 'c, 'c>(view: View<'v>, scope: Scope<'c, '_>, parent: El, before: Option<El>, item: Option<&'c ItemSpec<'v>>) -> Vec<El> {
    let scope: Scope<'c, 'v> = scope.reparent();
    crate::reactive::with_owner(scope.raw(), || mount_in(view, scope, parent, before, item))
}

fn mount_in<'v: 'c, 'c>(view: View<'v>, scope: Scope<'c, 'v>, parent: El, before: Option<El>, item: Option<&'c ItemSpec<'v>>) -> Vec<El> {
    enum Task<'c, 'v> {
        /// A view, the cursor it mounts at, and the item its parent gave it.
        View(View<'v>, usize, Option<&'c ItemSpec<'v>>),
        Refs(Vec<element::RefCallback<'v>>, El),
    }
    let mut cursors = alloc::vec![Cursor { scope, parent, before, out: Vec::new(), item: None }];
    let mut tasks = alloc::vec![Task::View(view, 0, item)];
    while let Some(task) = tasks.pop() {
        match task {
            Task::View(view, at, item) => {
                let Some(cursor) = cursors.get_mut(at) else { continue };
                match view.0 {
                    ViewInner::Empty => {}
                    ViewInner::Text(text) => {
                        let el = graph::with(|graph| graph.create(crate::style::NodeKind::Text, cursor.parent, cursor.before)).flatten();
                        if let Some(el) = el {
                            if let Some(item) = item {
                                element::bind_item_style(cursor.scope, el, item);
                            }
                            graph::send(graph::Command::Text(el, cursor.scope.text(text)));
                            cursor.out.push(el);
                        }
                    }
                    ViewInner::Element(div) => {
                        if let Some((el, children, refs)) = div.mount_own(cursor.scope, cursor.parent, cursor.before, item) {
                            cursor.out.push(el);
                            let inner = cursors.len();
                            cursors.push(Cursor { scope, parent: el, before: None, out: Vec::new(), item: None });
                            tasks.push(Task::Refs(refs, el));
                            tasks.extend(children.into_iter().rev().map(|child| {
                                let item = child.item.map(|item| &*scope.alloc(*item));
                                Task::View(child.view, inner, item)
                            }));
                        }
                    }
                    ViewInner::Fragment(views) => tasks.extend(views.into_iter().rev().map(|view| Task::View(view, at, item))),
                    ViewInner::Mount(mount) => {
                        let mut erased = Cursor { scope: cursor.scope, parent: cursor.parent, before: cursor.before, out: core::mem::take(&mut cursor.out), item };
                        mount(&mut erased);
                        cursor.out = erased.out;
                    }
                }
            }
            Task::Refs(refs, el) => {
                for callback in refs {
                    crate::reactive::untrack(|| callback(refs::ElementRef(el)));
                }
            }
        }
    }
    core::mem::take(&mut cursors[0].out)
}

/// The `loading` boundary a binding reports "not ready" to. Its own type
/// is the context key; it lives in the boundary's scope.
pub(crate) struct LoadingContext {
    pub pending: RefCell<BTreeSet<u64>>,
    pub version: RawSignal<u64>,
}

/// The `errored` boundary a binding reports failures to.
pub(crate) struct ErrorContext {
    pub error: RawSignal<Option<String>>,
}

ui_local! {
    static NEXT_TOKEN: Cell<u64> = Cell::new(1);
}

fn next_token() -> u64 {
    NEXT_TOKEN.with(|next| {
        let token = next.get();
        next.set(token + 1);
        token
    })
}

/// What a binding reports to: the nearest `loading` boundary hears "not
/// ready" runs, the nearest `errored` boundary hears failures.
fn report<'c>(cx: Scope<'c, '_>) -> impl Fn(Outcome) + 'c {
    let loading = cx.use_context::<LoadingContext>();
    let errored = cx.use_context::<ErrorContext>();
    let token = next_token();
    let waiting = Cell::new(false);
    move |outcome: Outcome| {
        let was_waiting = waiting.replace(outcome.not_ready);
        if was_waiting != outcome.not_ready
            && let Some(loading) = loading
        {
            if outcome.not_ready {
                loading.pending.borrow_mut().insert(token);
            } else {
                loading.pending.borrow_mut().remove(&token);
            }
            loading.version.set_with(|version| version + 1);
        }
        if let Some(error) = outcome.error {
            match errored {
                Some(errored) => {
                    if crate::reactive::untrack(|| errored.error.with(Option::is_none)).unwrap_or(false) {
                        errored.error.set(Some(error));
                    }
                }
                None => crate::log::warn(alloc::format!("a binding failed: {error}")),
            }
        }
    }
}

/// A binding in `cx`: `run` writes to the tree now and whenever what it
/// reads changes. A run that read a value that is not ready holds the
/// nearest `loading` boundary until a later run reads only ready values; a
/// failed run goes to the nearest `errored` boundary.
pub(crate) fn bind<'c>(cx: Scope<'c, '_>, run: impl Fn() + 'c) {
    cx.render_effect(run, report(cx));
}

/// A binding whose every run gets a fresh child scope, disposed before the
/// next run: what a dynamic region mounts its content in.
pub(crate) fn bind_scoped<'c>(cx: Scope<'c, '_>, run: impl for<'r> Fn(Scope<'r, 'c>) + 'c) {
    let cx: Cx<'c> = cx;
    cx.render_effect_scoped(run, report(cx));
}

/// A dynamic region: `render` builds the content, again whenever what it
/// reads changes, and the content replaces the previous one in place. Each
/// content is mounted in its own child scope, disposed when it is replaced.
pub(crate) fn region<'a>(render: impl Fn() -> View<'a> + 'a) -> View<'a> {
    View::mount_with(move |cursor| {
        let cx = cursor.scope;
        let parent = cursor.parent;
        let item = cursor.item;
        let Some(anchor) = graph::with(|graph| graph.create(crate::style::NodeKind::Anchor, parent, cursor.before)).flatten() else { return };
        cursor.out.push(anchor);
        let current: &RefCell<Vec<El>> = cx.alloc(RefCell::new(Vec::new()));
        // Removing the region removes what it shows.
        cx.on_cleanup(move || {
            let elements = core::mem::take(&mut *current.borrow_mut());
            for el in elements {
                graph::send(graph::Command::Remove(el));
            }
            graph::send(graph::Command::Remove(anchor));
        });
        let render = cx.alloc(render);
        bind_scoped(cx, move |child| {
            let view = render();
            let mut current = current.borrow_mut();
            if let ViewInner::Text(text) = &view.0
                && let [el] = current.as_slice()
                && graph::with(|graph| graph.data(*el).is_some_and(|data| data.kind == crate::style::NodeKind::Text && data.style.text == Default::default())) == Some(true)
            {
                graph::send(graph::Command::Text(*el, child.reparent().text(text.clone())));
                return;
            }
            let old = core::mem::take(&mut *current);
            for el in old {
                graph::send(graph::Command::Remove(el));
            }
            *current = mount_item(view, child, parent, Some(anchor), item);
        });
    })
}

/// Mount a dynamic region at `cursor` whose content `render` builds in
/// its child scope, given the place to mount into: again whenever what it
/// reads changes, replacing the previous content.
///
/// `render` also gets the item the region's parent gave it, for what it
/// mounts (`mount_item`).
pub(crate) fn mount_scoped_region<'c, 'a>(cursor: &mut Cursor<'c, 'a>, render: impl for<'r> Fn(Scope<'r, 'c>, El, El, Option<&'c ItemSpec<'a>>) -> Vec<El> + 'c) {
    let cx = cursor.scope;
    let parent = cursor.parent;
    let item = cursor.item;
    let Some(anchor) = graph::with(|graph| graph.create(crate::style::NodeKind::Anchor, parent, cursor.before)).flatten() else { return };
    cursor.out.push(anchor);
    let current: &RefCell<Vec<El>> = cx.alloc(RefCell::new(Vec::new()));
    cx.on_cleanup(move || {
        let elements = core::mem::take(&mut *current.borrow_mut());
        for el in elements {
            graph::send(graph::Command::Remove(el));
        }
        graph::send(graph::Command::Remove(anchor));
    });
    let render = cx.alloc(render);
    bind_scoped(cx, move |child| {
        let old = core::mem::take(&mut *current.borrow_mut());
        for el in old {
            graph::send(graph::Command::Remove(el));
        }
        let elements = render(child, parent, anchor, item);
        *current.borrow_mut() = elements;
    });
}
