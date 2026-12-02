//! The stand-in with three redesigns (`FINDINGS.md`, "Redesigns"):
//!
//! 1. Handlers and effects get their own scope's context (`&mut Ui<'b>`),
//!    not the root's: no `Ctx` in user code, no `enter`, no `this()`.
//! 2. One keyed primitive: `keyed(items, row)`, whose rows get their item
//!    as a cell updated in place. `when` (a branch with a payload) and
//!    `each` are `keyed` over zero-or-one and many items.
//! 3. ViewModels are one `model!` cell with per-field tracking.

use craft_reactive::{Child, Cx, Input, Scoped};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// What rules read with (bindings, derives): read-only, tracked.
pub type Reads = Cx<'static, 'static>;

/// The one context of user code: a scope, `'b` its lifetime. Components,
/// handlers and effects all get it.
#[repr(transparent)]
pub struct Ui<'b>(Scoped<'b, 'b, 'static, 'static>);

/// A child scope while it builds (`'p` its parent); a `Ui` to its code.
#[repr(transparent)]
pub struct Sub<'b, 'p>(Scoped<'b, 'p, 'static, 'static>);

impl<'b, 'p> std::ops::Deref for Sub<'b, 'p> {
    type Target = Ui<'b>;
    fn deref(&self) -> &Ui<'b> { unsafe { &*(self as *const Self as *const Ui<'b>) } }
}
impl<'b, 'p> std::ops::DerefMut for Sub<'b, 'p> {
    fn deref_mut(&mut self) -> &mut Ui<'b> { unsafe { &mut *(self as *mut Self as *mut Ui<'b>) } }
}

fn ui<'a, 'b, 'p>(s: &'a mut Scoped<'b, 'p, 'static, 'static>) -> &'a mut Ui<'b> { unsafe { &mut *(s as *mut _ as *mut Ui<'b>) } }
fn sub<'a, 'b, 'p>(s: &'a mut Scoped<'b, 'p, 'static, 'static>) -> &'a mut Sub<'b, 'p> { unsafe { &mut *(s as *mut _ as *mut Sub<'b, 'p>) } }

/// Re-enters `this` with `f`: what the runtime does before every handler
/// and effect, so user code never does.
fn in_scope<'b>(cx: &mut Cx<'static, 'static>, this: craft_reactive::Scope<'b>, f: impl FnOnce(&mut Ui<'b>)) {
    cx.enter(this, |s| f(ui(s)));
}

impl<'b> Ui<'b> {
    pub fn input<T: 'b>(&mut self, v: T) -> &'b Input<'static, T> { self.0.input(v) }
    pub fn derive<T: PartialEq + 'b>(&mut self, f: impl Fn(&Reads) -> T + 'b) -> &'b craft_reactive::Derived<'static, T> { self.0.derive(f) }
    pub fn alloc<X: 'b>(&mut self, x: X) -> &'b X { self.0.alloc(x) }
    pub fn task<T: 'static>(&mut self, fut: impl std::future::Future<Output = T> + 'b, done: impl FnOnce(&mut Ui<'b>, T) + 'b) {
        let this = self.0.this();
        self.0.task(fut, move |cx, v| in_scope(cx, this, |cx| done(cx, v)));
    }
    /// `apply` runs in this scope: it may start tasks and make cells here.
    pub fn effect<T: 'static>(&mut self, compute: impl Fn(&Reads) -> T + 'b, mut apply: impl FnMut(&mut Ui<'b>, T) + 'b) {
        let this = self.0.this();
        self.0.effect(compute, move |cx, v| in_scope(cx, this, |cx| apply(cx, v)));
    }
    pub fn reads(&self) -> &Reads { &self.0 }
    pub fn set<H: craft_reactive::Write<'static, Value = T> + ?Sized, T: PartialEq>(&mut self, h: &H, v: T) { self.0.set(h, v) }
}

impl<'a, 'b, H: craft_reactive::Read<'static> + ?Sized> std::ops::Index<&'a H> for Ui<'b> {
    type Output = H::Value;
    fn index(&self, h: &'a H) -> &H::Value { &self.0[h] }
}
impl<'a, 'b, H: craft_reactive::Write<'static> + ?Sized> std::ops::IndexMut<&'a H> for Ui<'b> {
    fn index_mut(&mut self, h: &'a H) -> &mut H::Value { &mut self.0[h] }
}

// ---------------------------------------------------------------- views

type Handler<'b> = Box<dyn FnMut(&mut Ui<'b>) + 'b>;
type InputHandler<'b> = Box<dyn FnMut(&mut Ui<'b>, &str) + 'b>;

pub enum View<'b> {
    Empty,
    Text(Box<dyn Fn(&Reads) -> String + 'b>),
    El { tag: &'static str, id: Option<String>, click: Option<Handler<'b>>, input: Option<InputHandler<'b>>, children: Vec<View<'b>> },
    Keyed(Box<dyn FnOnce(&mut Ui<'b>, usize) + 'b>),
}

pub fn text<'b>(f: impl Fn(&Reads) -> String + 'b) -> View<'b> { View::Text(Box::new(f)) }
pub fn label<'b>(s: &str) -> View<'b> { let s = s.to_string(); text(move |_| s.clone()) }
pub fn el<'b>(tag: &'static str) -> View<'b> { View::El { tag, id: None, click: None, input: None, children: vec![] } }
pub fn column<'b>() -> View<'b> { el("column") }
pub fn row<'b>() -> View<'b> { el("row") }
pub fn button<'b>(caption: &str) -> View<'b> { el("button").child(label(caption)) }
pub fn field<'b>(value: impl Fn(&Reads) -> String + 'b, on_input: impl FnMut(&mut Ui<'b>, &str) + 'b) -> View<'b> {
    let mut v = el("field").child(text(value));
    if let View::El { input, .. } = &mut v { *input = Some(Box::new(on_input)) }
    v
}

impl<'b> View<'b> {
    pub fn child(mut self, c: View<'b>) -> Self { if let View::El { children, .. } = &mut self { children.push(c) } self }
    pub fn id(mut self, s: impl Into<String>) -> Self { if let View::El { id, .. } = &mut self { *id = Some(s.into()) } self }
    pub fn on_click(mut self, f: impl FnMut(&mut Ui<'b>) + 'b) -> Self { if let View::El { click, .. } = &mut self { *click = Some(Box::new(f)) } self }
}

/// A row's context: its scope (`cx`) and its item (`item`), one argument.
/// (Two arguments, the context and the item, lose the bound that the
/// parent outlives the row: a rustc limitation, see `FINDINGS.md`.)
pub struct Row<'a, 'c, 'b, T: 'static> { pub cx: &'a mut Sub<'c, 'b>, pub item: &'c Input<'static, T> }

/// A row per item, keyed by `K`, each its own scope, getting its item as a
/// cell that follows the item while its key stays.
pub fn keyed<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static>(
    items: impl Fn(&Reads) -> Vec<(K, V)> + 'b,
    row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, V>) -> View<'c> + 'b,
) -> View<'b> {
    View::Keyed(Box::new(move |cx: &mut Ui<'b>, anchor: usize| {
        let this = cx.0.this();
        let row = cx.alloc(row);
        // Each live row: its scope and its item cell (valid while the row is).
        let rows: &'b RefCell<BTreeMap<K, (Child<'static>, *const Input<'static, V>)>> = cx.alloc(RefCell::new(BTreeMap::new()));
        cx.0.effect(move |cx| items(cx), move |cx, items| {
            let keys: Vec<&K> = items.iter().map(|(k, _)| k).collect();
            let gone: Vec<K> = rows.borrow().keys().filter(|k| !keys.contains(k)).cloned().collect();
            for k in gone { let (c, _) = rows.borrow_mut().remove(&k).unwrap(); cx.dispose_scope(c); }
            for (k, v) in items {
                let existing = rows.borrow().get(&k).map(|&(_, item)| item);
                match existing {
                    Some(item) => cx.set(unsafe { &*item }, v),
                    None => {
                        let (child, item) = cx.scope_in(this, |s| {
                            let item = s.input(v);
                            let s = sub(s);
                            let view = row(Row { cx: &mut *s, item });
                            mount(s, view, anchor);
                            item as *const _
                        });
                        rows.borrow_mut().insert(k, (child, item));
                    }
                }
            }
        });
    }))
}

/// Zero or one branch: `then` while `f` gives `Some`, with its payload as a
/// cell. The branch is rebuilt only when it comes and goes.
pub fn when<'b, T: PartialEq + Clone + 'static>(f: impl Fn(&Reads) -> Option<T> + 'b, then: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, T>) -> View<'c> + 'b) -> View<'b> {
    keyed(move |cx| f(cx).map(|t| ((), t)).into_iter().collect(), then)
}

/// `then` while `f` holds.
pub fn show<'b>(f: impl Fn(&Reads) -> bool + 'b, then: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> View<'b> {
    when(move |cx| f(cx).then_some(()), move |row| then(row.cx))
}

/// A row per element of a list, keyed by `key`.
pub fn each<'b, K: Ord + Clone + 'static, V: PartialEq + Clone + 'static>(items: impl Fn(&Reads) -> Vec<V> + 'b, key: impl Fn(&V) -> K + 'b, row: impl for<'a, 'c> Fn(Row<'a, 'c, 'b, V>) -> View<'c> + 'b) -> View<'b> {
    keyed(move |cx| items(cx).into_iter().map(|v| (key(&v), v)).collect(), row)
}

// ------------------------------------------------- the fake tree, again

#[derive(Default)]
pub struct Node { pub tag: &'static str, pub id: Option<String>, pub text: String, pub parent: Option<usize>, pub alive: bool }

thread_local! {
    static DOM: RefCell<Vec<Node>> = RefCell::new(vec![Node { tag: "root", alive: true, ..Default::default() }]);
    static CLICK: RefCell<BTreeMap<usize, *const RefCell<Box<dyn FnMut(&mut Cx<'static, 'static>)>>>> = RefCell::new(BTreeMap::new());
    static INPUT: RefCell<BTreeMap<usize, *const RefCell<Box<dyn FnMut(&mut Cx<'static, 'static>, &str)>>>> = RefCell::new(BTreeMap::new());
    static ROOT: RefCell<Option<Box<Cx<'static, 'static>>>> = RefCell::new(None);
}

fn create(tag: &'static str, id: Option<String>, parent: usize) -> usize {
    DOM.with(|d| { let mut d = d.borrow_mut(); d.push(Node { tag, id, text: String::new(), parent: Some(parent), alive: true }); d.len() - 1 })
}
fn remove(n: usize) { DOM.with(|d| d.borrow_mut()[n].alive = false); CLICK.with(|c| c.borrow_mut().remove(&n)); INPUT.with(|c| c.borrow_mut().remove(&n)); }

fn mount<'b>(cx: &mut Ui<'b>, view: View<'b>, parent: usize) {
    match view {
        View::Empty => {}
        View::Text(f) => {
            let n = create("text", None, parent);
            cx.0.effect(move |cx| f(cx), move |_, s| DOM.with(|d| d.borrow_mut()[n].text = s));
            cx.0.on_cleanup(move |_| remove(n));
        }
        View::El { tag, id, click, input, children } => {
            let n = create(tag, id, parent);
            let this = cx.0.this();
            if let Some(mut h) = click {
                // The runtime enters the element's scope for its handler.
                let erased: Box<dyn FnMut(&mut Cx<'static, 'static>) + 'b> = Box::new(move |cx| in_scope(cx, this, |cx| h(cx)));
                let h: &'b RefCell<Box<dyn FnMut(&mut Cx<'static, 'static>) + 'b>> = cx.alloc(RefCell::new(erased));
                CLICK.with(|c| c.borrow_mut().insert(n, h as *const _ as *const _));
            }
            if let Some(mut h) = input {
                let erased: Box<dyn FnMut(&mut Cx<'static, 'static>, &str) + 'b> = Box::new(move |cx, s| in_scope(cx, this, |cx| h(cx, s)));
                let h: &'b RefCell<Box<dyn FnMut(&mut Cx<'static, 'static>, &str) + 'b>> = cx.alloc(RefCell::new(erased));
                INPUT.with(|c| c.borrow_mut().insert(n, h as *const _ as *const _));
            }
            cx.0.on_cleanup(move |_| remove(n));
            for c in children { mount(cx, c, n) }
        }
        View::Keyed(f) => {
            let anchor = create("keyed", None, parent);
            f(cx, anchor);
            cx.0.on_cleanup(move |_| remove(anchor));
        }
    }
}

pub fn run(app: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b>) {
    if let Some(mut cx) = ROOT.with(|r| r.borrow_mut().take()) { cx.end(); }
    DOM.with(|d| d.borrow_mut().truncate(1));
    CLICK.with(|c| c.borrow_mut().clear());
    INPUT.with(|c| c.borrow_mut().clear());
    let mut cx = Box::new(unsafe { Cx::new_unbranded() });
    cx.scope(|s| { let s = ui(s); let v = app(s); mount(s, v, 0); });
    ROOT.with(|r| *r.borrow_mut() = Some(cx));
}

fn with_root<R>(f: impl FnOnce(&mut Cx<'static, 'static>) -> R) -> R {
    let mut cx = ROOT.with(|r| r.borrow_mut().take()).expect("running");
    let out = f(&mut cx);
    ROOT.with(|r| *r.borrow_mut() = Some(cx));
    out
}
fn find(id: &str) -> usize { DOM.with(|d| d.borrow().iter().position(|n| n.alive && n.id.as_deref() == Some(id))).unwrap_or_else(|| panic!("no #{id}")) }
pub fn click(id: &str) { let n = find(id); let h = CLICK.with(|c| c.borrow()[&n]); with_root(|cx| cx.transaction(|cx| (unsafe { &*h }.borrow_mut())(cx))); }
pub fn type_into(id: &str, s: &str) { let n = find(id); let h = INPUT.with(|c| c.borrow()[&n]); with_root(|cx| cx.transaction(|cx| (unsafe { &*h }.borrow_mut())(cx, s))); }
pub fn settle() { with_root(|cx| { let w = std::task::Waker::noop(); let mut c = std::task::Context::from_waker(w); for _ in 0..64 { if !cx.poll(&mut c) { break } } }); }
pub fn exists(id: &str) -> bool { DOM.with(|d| d.borrow().iter().any(|n| n.alive && n.id.as_deref() == Some(id))) }
pub fn live_nodes() -> usize { DOM.with(|d| d.borrow().iter().filter(|n| n.alive).count()) }
pub fn text_of(id: &str) -> String {
    let n = find(id);
    DOM.with(|d| { let d = d.borrow(); let under = |mut i: usize| loop { if i == n { return true } match d[i].parent { Some(p) => i = p, None => return false } };
        d.iter().enumerate().filter(|(i, x)| x.alive && x.tag == "text" && under(*i)).map(|(_, x)| x.text.clone()).collect::<Vec<_>>().join(" ") })
}
// Silence the unused import in builds without `Cell` users.
#[allow(dead_code)] fn _cell(_: Cell<()>) {}
