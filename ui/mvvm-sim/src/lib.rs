//! A stand-in for craft_ui on craft_reactive with child scopes: just
//! enough view layer to write real-shaped apps against and see what the
//! API feels like. Elements go into a fake tree (`Dom`) instead of the
//! renderer; clicks and typing are delivered by id.

use craft_reactive::{Child, Cx, Scoped};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// The context handlers and effects get: may write.
pub type Ctx = Cx<'static, 'static>;

/// A scope's context while it builds, `'p` its parent's lifetime. Derefs
/// to `Ui<'b>`, which components take.
#[repr(transparent)]
pub struct Sub<'b, 'p>(Scoped<'b, 'p, 'static, 'static>);

/// What a component takes: its scope's context.
#[repr(transparent)]
pub struct Ui<'b>(Scoped<'b, 'b, 'static, 'static>);

impl<'b, 'p> std::ops::Deref for Sub<'b, 'p> {
    type Target = Ui<'b>;
    fn deref(&self) -> &Ui<'b> { unsafe { &*(self as *const Self as *const Ui<'b>) } }
}
impl<'b, 'p> std::ops::DerefMut for Sub<'b, 'p> {
    fn deref_mut(&mut self) -> &mut Ui<'b> { unsafe { &mut *(self as *mut Self as *mut Ui<'b>) } }
}

fn sub<'a, 'b, 'p>(s: &'a mut Scoped<'b, 'p, 'static, 'static>) -> &'a mut Sub<'b, 'p> {
    unsafe { &mut *(s as *mut _ as *mut Sub<'b, 'p>) }
}

impl<'b> Ui<'b> {
    pub fn input<T: 'b>(&mut self, v: T) -> &'b craft_reactive::Input<'static, T> { self.0.input(v) }
    pub fn derive<T: PartialEq + 'b>(&mut self, f: impl Fn(&Ctx) -> T + 'b) -> &'b craft_reactive::Derived<'static, T> { self.0.derive(f) }
    pub fn effect<T: 'static>(&mut self, compute: impl Fn(&Ctx) -> T + 'b, apply: impl FnMut(&mut Ctx, T) + 'b) { self.0.effect(compute, apply); }
    pub fn alloc<X: 'b>(&mut self, x: X) -> &'b X { self.0.alloc(x) }
    pub fn on_cleanup(&mut self, f: impl FnOnce(&mut Ctx) + 'b) { self.0.on_cleanup(f) }
    pub fn task<T: 'static>(&mut self, fut: impl std::future::Future<Output = T> + 'b, done: impl FnOnce(&mut Ctx, T) + 'b) { self.0.task(fut, done); }
    /// Reads, as any context.
    pub fn cx(&self) -> &Ctx { &self.0 }
    /// This scope, to open scopes under it later.
    pub fn this(&self) -> craft_reactive::Scope<'b> { self.0.this() }
    /// Writes during the build.
    pub fn write(&mut self) -> &mut Ctx { self.0.root() }

    /// Style B: add a view where this component is being mounted.
    pub fn add(&mut self, view: View<'b>) {
        let parent = CURSOR.with(Cell::get);
        mount(self, view, parent);
    }

    /// A value for every scope below this one (`use_ctx`).
    pub fn provide<T: 'static>(&mut self, value: T) -> &'b T {
        let r: &'b T = self.0.alloc(value);
        let key = std::any::TypeId::of::<T>();
        let prev = CONTEXT.with(|c| c.borrow_mut().insert(key, r as *const T as *const ()));
        self.0.on_cleanup(move |_| CONTEXT.with(|c| { let mut c = c.borrow_mut(); match prev { Some(p) => { c.insert(key, p); } None => { c.remove(&key); } } }));
        r
    }
    /// The nearest provided `T`. The lookup is by type at run time.
    pub fn use_ctx<T: 'static>(&self) -> &'b T {
        let p = CONTEXT.with(|c| c.borrow().get(&std::any::TypeId::of::<T>()).copied()).unwrap_or_else(|| panic!("no {} provided", std::any::type_name::<T>()));
        unsafe { &*(p as *const T) }
    }
}

impl<'a, 'b, H: craft_reactive::Read<'static> + ?Sized> std::ops::Index<&'a H> for Ui<'b> {
    type Output = H::Value;
    fn index(&self, h: &'a H) -> &H::Value { &self.0[h] }
}
impl<'a, 'b, H: craft_reactive::Write<'static> + ?Sized> std::ops::IndexMut<&'a H> for Ui<'b> {
    fn index_mut(&mut self, h: &'a H) -> &mut H::Value { &mut self.0[h] }
}

/// Re-enter `scope` from a handler or effect (`Cx::enter`).
pub fn enter<'b, R>(cx: &mut Ctx, scope: craft_reactive::Scope<'b>, f: impl FnOnce(&mut Ui<'b>) -> R) -> Option<R> {
    cx.enter(scope, |s| f(unsafe { &mut *(s as *mut _ as *mut Ui<'b>) }))
}

// ---------------------------------------------------------------------
// Views

type Handler<'b> = Box<dyn FnMut(&mut Ctx) + 'b>;
type TextFn<'b> = Box<dyn Fn(&Ctx) -> String + 'b>;
type Branch<'b> = Box<dyn for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b>;
type Row<'b> = Box<dyn for<'c> Fn(&mut Sub<'c, 'b>, u64) -> View<'c> + 'b>;

pub enum View<'b> {
    Empty,
    Text(TextFn<'b>),
    El { tag: &'static str, id: Option<String>, on_click: Option<Handler<'b>>, on_input: Option<Box<dyn FnMut(&mut Ctx, &str) + 'b>>, children: Vec<View<'b>> },
    /// Style B: a component that adds itself.
    Build(Box<dyn FnOnce(&mut Ui<'b>) + 'b>),
    Show { when: Box<dyn Fn(&Ctx) -> bool + 'b>, then: Branch<'b> },
    Each { keys: Box<dyn Fn(&Ctx) -> Vec<u64> + 'b>, row: Row<'b> },
}

pub fn text<'b>(f: impl Fn(&Ctx) -> String + 'b) -> View<'b> { View::Text(Box::new(f)) }
pub fn label<'b>(s: &str) -> View<'b> { let s = s.to_string(); View::Text(Box::new(move |_| s.clone())) }
pub fn el<'b>(tag: &'static str) -> View<'b> { View::El { tag, id: None, on_click: None, on_input: None, children: vec![] } }
pub fn column<'b>() -> View<'b> { el("column") }
pub fn row<'b>() -> View<'b> { el("row") }
pub fn button<'b>(caption: &str) -> View<'b> { el("button").child(label(caption)) }
pub fn field<'b>(value: impl Fn(&Ctx) -> String + 'b, on_input: impl FnMut(&mut Ctx, &str) + 'b) -> View<'b> {
    let mut v = el("field").child(text(value));
    if let View::El { on_input: slot, .. } = &mut v { *slot = Some(Box::new(on_input)); }
    v
}
/// Style B: mount a component function here.
pub fn comp<'b>(f: impl FnOnce(&mut Ui<'b>) + 'b) -> View<'b> { View::Build(Box::new(f)) }
pub fn show<'b>(when: impl Fn(&Ctx) -> bool + 'b, then: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> View<'b> { View::Show { when: Box::new(when), then: Box::new(then) } }
pub fn each<'b>(keys: impl Fn(&Ctx) -> Vec<u64> + 'b, row: impl for<'c> Fn(&mut Sub<'c, 'b>, u64) -> View<'c> + 'b) -> View<'b> { View::Each { keys: Box::new(keys), row: Box::new(row) } }

impl<'b> View<'b> {
    pub fn child(mut self, c: View<'b>) -> Self { if let View::El { children, .. } = &mut self { children.push(c) } self }
    pub fn id(mut self, s: impl Into<String>) -> Self { if let View::El { id, .. } = &mut self { *id = Some(s.into()) } self }
    pub fn on_click(mut self, f: impl FnMut(&mut Ctx) + 'b) -> Self { if let View::El { on_click, .. } = &mut self { *on_click = Some(Box::new(f)) } self }
}

// ---------------------------------------------------------------------
// The fake element tree

#[derive(Default)]
pub struct Node { pub tag: &'static str, pub id: Option<String>, pub text: String, pub parent: Option<usize>, pub alive: bool }

thread_local! {
    static DOM: RefCell<Vec<Node>> = RefCell::new(vec![Node { tag: "root", alive: true, ..Default::default() }]);
    static CLICK: RefCell<BTreeMap<usize, *const RefCell<Handler<'static>>>> = RefCell::new(BTreeMap::new());
    static INPUT: RefCell<BTreeMap<usize, *const RefCell<Box<dyn FnMut(&mut Ctx, &str)>>>> = RefCell::new(BTreeMap::new());
    static CURSOR: Cell<usize> = Cell::new(0);
    static CONTEXT: RefCell<BTreeMap<std::any::TypeId, *const ()>> = RefCell::new(BTreeMap::new());
    static ROOT: RefCell<Option<Box<Ctx>>> = RefCell::new(None);
}

fn create(tag: &'static str, id: Option<String>, parent: usize) -> usize {
    DOM.with(|d| { let mut d = d.borrow_mut(); d.push(Node { tag, id, text: String::new(), parent: Some(parent), alive: true }); d.len() - 1 })
}

fn remove(n: usize) {
    DOM.with(|d| d.borrow_mut()[n].alive = false);
    CLICK.with(|c| c.borrow_mut().remove(&n));
    INPUT.with(|c| c.borrow_mut().remove(&n));
}

fn mount<'b>(cx: &mut Ui<'b>, view: View<'b>, parent: usize) {
    match view {
        View::Empty => {}
        View::Text(f) => {
            let n = create("text", None, parent);
            cx.0.effect(move |cx| f(cx), move |_, s| DOM.with(|d| d.borrow_mut()[n].text = s));
            cx.0.on_cleanup(move |_| remove(n));
        }
        View::El { tag, id, on_click, on_input, children } => {
            let n = create(tag, id, parent);
            if let Some(h) = on_click {
                let h: &'b RefCell<Handler<'b>> = cx.0.alloc(RefCell::new(h));
                CLICK.with(|c| c.borrow_mut().insert(n, h as *const _ as *const RefCell<Handler<'static>>));
            }
            if let Some(h) = on_input {
                let h: &'b RefCell<Box<dyn FnMut(&mut Ctx, &str) + 'b>> = cx.0.alloc(RefCell::new(h));
                INPUT.with(|c| c.borrow_mut().insert(n, h as *const _ as *const RefCell<Box<dyn FnMut(&mut Ctx, &str)>>));
            }
            cx.0.on_cleanup(move |_| remove(n));
            for c in children { mount(cx, c, n); }
        }
        View::Build(f) => {
            let before = CURSOR.with(|c| c.replace(parent));
            f(cx);
            CURSOR.with(|c| c.set(before));
        }
        View::Show { when, then } => {
            let anchor = create("show", None, parent);
            let this = cx.0.this();
            let current: &'b Cell<Option<Child<'static>>> = cx.0.alloc(Cell::new(None));
            let then: &'b Branch<'b> = cx.0.alloc(then);
            cx.0.effect(move |cx| when(cx), move |cx, on| {
                if let Some(old) = current.take() { cx.dispose_scope(old); }
                if on {
                    let (child, ()) = cx.scope_in(this, |s| { let s = sub(s); let v = then(s); mount(s, v, anchor); });
                    current.set(Some(child));
                }
            });
            cx.0.on_cleanup(move |_| remove(anchor));
        }
        View::Each { keys, row } => {
            let anchor = create("each", None, parent);
            let this = cx.0.this();
            let rows: &'b RefCell<BTreeMap<u64, Child<'static>>> = cx.0.alloc(RefCell::new(BTreeMap::new()));
            let row: &'b Row<'b> = cx.0.alloc(row);
            cx.0.effect(move |cx| keys(cx), move |cx, keys| {
                let gone: Vec<u64> = rows.borrow().keys().filter(|k| !keys.contains(k)).copied().collect();
                for k in gone { let c = rows.borrow_mut().remove(&k).unwrap(); cx.dispose_scope(c); }
                for k in keys {
                    if rows.borrow().contains_key(&k) { continue; }
                    let (child, ()) = cx.scope_in(this, |s| { let s = sub(s); let v = row(s, k); mount(s, v, anchor); });
                    rows.borrow_mut().insert(k, child);
                }
            });
            cx.0.on_cleanup(move |_| remove(anchor));
        }
    }
}

// ---------------------------------------------------------------------
// The app and the test driver

/// Mounts `app` as the window's content.
pub fn run(app: impl for<'b> FnOnce(&mut Ui<'b>)) {
    reset();
    let mut cx = Box::new(unsafe { Ctx::new_unbranded() });
    cx.scope(|s| { CURSOR.with(|c| c.set(0)); app(&mut **sub(s)); });
    ROOT.with(|r| *r.borrow_mut() = Some(cx));
}

fn reset() {
    if let Some(mut cx) = ROOT.with(|r| r.borrow_mut().take()) { cx.end(); }
    DOM.with(|d| { let mut d = d.borrow_mut(); d.truncate(1); });
    CLICK.with(|c| c.borrow_mut().clear());
    INPUT.with(|c| c.borrow_mut().clear());
    CONTEXT.with(|c| c.borrow_mut().clear());
}

fn find(id: &str) -> usize {
    DOM.with(|d| d.borrow().iter().position(|n| n.alive && n.id.as_deref() == Some(id))).unwrap_or_else(|| panic!("no element #{id}"))
}

fn with_root<R>(f: impl FnOnce(&mut Ctx) -> R) -> R {
    let mut cx = ROOT.with(|r| r.borrow_mut().take()).expect("an app is running");
    let out = f(&mut cx);
    ROOT.with(|r| *r.borrow_mut() = Some(cx));
    out
}

pub fn click(id: &str) {
    let n = find(id);
    let h = CLICK.with(|c| c.borrow().get(&n).copied()).unwrap_or_else(|| panic!("#{id} has no click handler"));
    with_root(|cx| cx.transaction(|cx| (unsafe { &*h }.borrow_mut())(cx)));
}

pub fn type_into(id: &str, s: &str) {
    let n = find(id);
    let h = INPUT.with(|c| c.borrow().get(&n).copied()).unwrap_or_else(|| panic!("#{id} takes no input"));
    with_root(|cx| cx.transaction(|cx| (unsafe { &*h }.borrow_mut())(cx, s)));
}

/// Runs ready tasks (services answer at once here).
pub fn settle() {
    with_root(|cx| {
        let waker = std::task::Waker::noop();
        let mut c = std::task::Context::from_waker(waker);
        // Until nothing more is ready: a listener keeps a task pending.
        for _ in 0..64 { if !cx.poll(&mut c) { break } }
    });
}

/// The text under `id`, in tree order.
pub fn text_of(id: &str) -> String {
    let n = find(id);
    DOM.with(|d| {
        let d = d.borrow();
        let under = |mut i: usize| loop { if i == n { return true } match d[i].parent { Some(p) => i = p, None => return false } };
        d.iter().enumerate().filter(|(i, x)| x.alive && x.tag == "text" && under(*i)).map(|(_, x)| x.text.clone()).collect::<Vec<_>>().join(" ")
    })
}

pub fn exists(id: &str) -> bool { DOM.with(|d| d.borrow().iter().any(|n| n.alive && n.id.as_deref() == Some(id))) }
pub fn live_nodes() -> usize { DOM.with(|d| d.borrow().iter().filter(|n| n.alive).count()) }
pub mod v2;
