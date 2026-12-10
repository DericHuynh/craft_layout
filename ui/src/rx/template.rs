//! What the rows of one template hold once (FAMILIES_UI.md §4.1, stage R):
//! a site's base style, its condition styles and the style its rule
//! computes are the same in row after row, so each is kept once and every
//! row's element of that site shares it, as an element's resolved style
//! is (`graph::scene::Resolved`). A row then costs its key's own values
//! (its words, its cells) and the rules that read them, not a copy of
//! the template's styles.
//!
//! Shared by value: the values lately made are kept, most recent first,
//! and a new one equal to a kept one is that one. A list builds its rows
//! one after another, so a row's sites find the previous row's values
//! near the front.

use crate::alloc_prelude::*;
#[allow(unused_imports)]
use super::*;
use super::bind::{Shared, StyleSite, StyleTarget, StyleValue, TextTarget};
use crate::style::StyleRefinement;

/// Values kept to share, at most: more than a row's styled sites.
const KEPT: usize = 48;

crate::local::ui_local! {
    static STYLES: RefCell<Vec<Rc<StyleRefinement>>> = RefCell::new(Vec::new());
    static CONDITIONS: RefCell<Vec<Rc<[StyleRefinement]>>> = RefCell::new(Vec::new());
    /// No conditions: one list for every site without any.
    static NONE: Rc<[StyleRefinement]> = Rc::from(Vec::new());
}

/// The one of `kept` equal to `value`, moved to the front; else `value`,
/// made shared and put in front.
fn share<T: ?Sized + PartialEq, V>(kept: &mut Vec<Rc<T>>, value: V, same: impl Fn(&T, &V) -> bool, make: impl FnOnce(V) -> Rc<T>) -> Rc<T> {
    if let Some(i) = kept.iter().position(|t| same(t, &value)) {
        let found = kept[i].clone();
        if i > 0 { kept[..=i].rotate_right(1); }
        return found;
    }
    let made = make(value);
    if kept.len() == KEPT { kept.pop(); }
    kept.insert(0, made.clone());
    made
}

/// `style`, shared with an equal one a site lately made.
pub(crate) fn style(style: StyleRefinement) -> Rc<StyleRefinement> {
    STYLES.with(|kept| share(&mut kept.borrow_mut(), style, |a, b| a == b, Rc::new))
}

/// A site's condition styles, shared with an equal list lately made.
pub(crate) fn conditions(conditions: Vec<StyleRefinement>) -> Rc<[StyleRefinement]> {
    if conditions.is_empty() { return NONE.with(Rc::clone); }
    CONDITIONS.with(|kept| share(&mut kept.borrow_mut(), conditions, |a, b| *a == **b, Rc::from))
}

// Template rows (FAMILIES_UI.md §4.1): a list whose rows are one view over
// each entry is built once, its sites' rules shared computes, and each row
// is its key: the members of the sites' families with the row's elements
// as their targets. A row costs its elements and their members, not its
// own copy of every rule.


/// A template's row: its table and its slot there (`NONE`: a binding of no
/// template, whose compute is its own).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Row { table: u32, slot: u32 }

impl Row {
    pub(crate) const NONE: Row = Row { table: 0, slot: 0 };
}

crate::local::ui_local! {
    /// The row whose compute is running: what a template's `Item` reads.
    static CURRENT: core::cell::Cell<Row> = core::cell::Cell::new(Row::NONE);
    /// The last table made.
    static TABLES: core::cell::Cell<u32> = core::cell::Cell::new(0);
}

/// Runs `f` as row `row`'s (a shared compute's run).
pub(super) fn in_row<R>(row: Row, f: impl FnOnce() -> R) -> R {
    if row == Row::NONE { return f(); }
    let outer = CURRENT.with(|c| c.replace(row));
    let out = f();
    CURRENT.with(|c| c.set(outer));
    out
}

/// The row whose compute or handler is running.
pub(super) fn current() -> Row { CURRENT.with(|c| c.get()) }

/// A row entered until dropped: an element's handlers run as its row's
/// while they are delivered to (`events`).
pub(crate) struct InRow(Row);

impl InRow {
    pub(crate) fn enter(row: Row) -> InRow { InRow(CURRENT.with(|c| c.replace(row))) }
}

impl Drop for InRow {
    fn drop(&mut self) { CURRENT.with(|c| c.set(self.0)); }
}

/// The keys of a template's rows, by slot.
pub(crate) struct Rows<K> {
    table: u32,
    keys: RefCell<Vec<Option<K>>>,
    free: RefCell<Vec<u32>>,
}

impl<K: Clone> Rows<K> {
    fn new() -> Self {
        let table = TABLES.with(|t| { t.set(t.get() + 1); t.get() });
        Rows { table, keys: RefCell::new(Vec::new()), free: RefCell::new(Vec::new()) }
    }

    /// A slot for a row of `key`.
    fn insert(&self, key: K) -> Row {
        let mut keys = self.keys.borrow_mut();
        let slot = match self.free.borrow_mut().pop() {
            Some(slot) => { keys[slot as usize] = Some(key); slot }
            None => { keys.push(Some(key)); keys.len() as u32 - 1 }
        };
        Row { table: self.table, slot }
    }

    fn remove(&self, row: Row) {
        self.keys.borrow_mut()[row.slot as usize] = None;
        self.free.borrow_mut().push(row.slot);
    }

    fn key(&self, slot: u32) -> K {
        self.keys.borrow()[slot as usize].clone().expect("a template row read after it went")
    }
}

/// A template row's entry ([`ForEachIn::template`]): `cx[item]` reads the
/// value of the row being run, `item.key()` its key. It is one handle for
/// every row: a site's rule reads it as the row it runs for.
pub struct Item<'c, K: 'static, V: 'static> {
    source: Keyed<'c, K, V>,
    rows: &'c Rows<K>,
    /// The row's slot, for a row built on its own (a template a site of
    /// which cannot be shared).
    fixed: Option<u32>,
}

impl<K, V> Clone for Item<'_, K, V> { fn clone(&self) -> Self { *self } }
impl<K, V> Copy for Item<'_, K, V> {}

impl<'c, K: Ord + Clone + 'static, V: 'static> Item<'c, K, V> {
    /// The key of the row being run.
    #[track_caller]
    pub fn key(&self) -> K {
        let slot = match self.fixed {
            Some(slot) => slot,
            None => {
                let row = CURRENT.with(|c| c.get());
                assert!(row.table == self.rows.table, "a template's item read outside its rows' rules (read it in a closure, not while building)");
                row.slot
            }
        };
        self.rows.key(slot)
    }
}

impl<'c, M: craft_planes::Mode, B: craft_planes::Brand, K: Ord + Clone + 'static, V: 'static> core::ops::Index<Item<'c, K, V>> for Cx<M, B> where Brand<'c>: craft_planes::Under<B> {
    type Output = V;
    #[track_caller]
    fn index(&self, item: Item<'c, K, V>) -> &V {
        let key = item.key();
        self.get(item.source, &key).expect("a template row read while its key is absent")
    }
}

/// What a template's builder gets: its rows' entry. `'c` is the scope its
/// view is for, within the list's `'b`.
pub struct Template<'c, 'b, K: 'static, V: 'static> {
    pub item: Item<'c, K, V>,
    pub _within: core::marker::PhantomData<&'c &'b ()>,
}

/// A template's builder.
pub(super) type Build<'b, K, V> = Box<dyn for<'c> Fn(Template<'c, 'b, K, V>) -> View<'c> + 'b>;

/// A property bound per row.
enum Bind<'b> {
    TabStop(Shared<'b, bool, El>),
    Value(Shared<'b, Option<[f32; 3]>, El>),
    Label(Shared<'b, super::Text, El>),
    ValueText(Shared<'b, super::Text, El>),
    Inert(Shared<'b, bool, El>),
    StateBit(u32, Shared<'b, bool, (El, u32)>),
    State(crate::a11y::State, Shared<'b, bool, (El, crate::a11y::State)>),
}

/// A template's element: what each row's element of it is made with.
pub(super) struct Site<'b> {
    kind: NodeKind,
    made_at: &'static core::panic::Location<'static>,
    /// Made with this style (else plain: its rule styles it).
    made: Option<Style>,
    image: Option<crate::image::ImageId>,
    live: bool,
    arrows: bool,
    names: [Option<crate::name::NameId>; 3],
    text: Option<Shared<'b, (super::Text, u64), TextTarget>>,
    own_theme: Option<crate::theme::RxTheme>,
    /// Its conditions' tests, and whether one is a `has`.
    tests: Option<(Rc<[crate::condition::Condition]>, bool)>,
    /// A static style that reads tokens: resolved again when the theme
    /// changes.
    themed: Option<Rc<StyleRefinement>>,
    layout: Option<crate::style::ScopeRules>,
    /// Its style rule, what it resolves against, and whether a row's
    /// element is made with the style it first gives.
    style: Option<(Shared<'b, StyleValue, StyleTarget>, Rc<StyleSite>, bool)>,
    focusable: bool,
    modal: Option<bool>,
    icon: Option<(&'static str, Option<&'static str>, f32, bool)>,
    semantics: Option<(Option<crate::a11y::Role>, Option<String>, Option<crate::name::NameId>, Option<String>, Option<String>)>,
    binds: Vec<Bind<'b>>,
    /// Its handlers, bound once: every row's element of it holds this
    /// table, and runs them as its row's.
    handlers: Option<Rc<crate::events::Handlers<'static>>>,
    children: Vec<Site<'b>>,
}

/// Whether every element of `view` can be a site: no component, region or
/// scope of its own, and none of what an element holds per row of its own
/// (an id, a transition, a cell it writes). Handlers are bound once: a
/// row's element runs them as its row's.
fn shareable(view: &View<'_>) -> bool {
    match &view.0 {
        Inner::Empty => true,
        Inner::Many(views) => views.iter().all(shareable),
        Inner::Element(e) => {
            e.transition.is_none() && e.id.is_none() && e.bounds.is_none() && e.node_ref.is_none()
                && !matches!(e.text, Some(super::element::TextRule::Borrowed(_)))
                && e.overlay.as_ref().is_none_or(|o| o.anchor.is_none() && o.anchor_point.is_none() && o.dismiss.is_none())
                && e.scrolling.is_none()
                && e.drawing.as_ref().is_none_or(|d| d.canvas.is_none())
                && e.children.iter().all(shareable)
        }
        _ => false,
    }
}

/// `view`'s sites, their rules shared in `cx`'s scope.
fn compile<'b>(cx: &mut Ui<'b>, view: View<'b>, out: &mut Vec<Site<'b>>) {
    match view.0 {
        Inner::Empty => {}
        Inner::Many(views) => for view in views { compile(cx, view, out) },
        Inner::Element(element) => out.push(site(cx, *element)),
        _ => unreachable!("a shareable view"),
    }
}

fn site<'b>(cx: &mut Ui<'b>, element: super::element::Element<'b>) -> Site<'b> {
    use super::element::{Drawing, Overlay, Semantics};
    let super::element::Element { kind, made_at, text, transition: _, arrangement: _, app_states, part: _, conditions, names, style: base, reactive, id: _, handlers, focusable, tab_stop, bounds: _, node_ref: _, recipe: _, arrows, flags, semantics, overlay, scrolling: _, drawing, children } = element;
    let Semantics { role, label, label_message, description, live, href, value, value_text, label_rule } = semantics.map(|p| *p).unwrap_or_default();
    let Overlay { modal, inert, .. } = overlay.map(|p| *p).unwrap_or_default();
    let Drawing { icon, image, .. } = drawing.map(|p| *p).unwrap_or_default();
    let layout = crate::style::scoped_layout();
    let own_theme = subtree_theme();
    let families = super::bind::families();
    let text = match text {
        Some(super::element::TextRule::Built(f)) => Some(cx.share(families.text, move |cx| {
            let text = f(cx);
            let theme = if text.runs().is_empty() { 0 } else { super::env::track(cx, super::env::Env::Theme) };
            (text, theme)
        })),
        _ => None,
    };
    let mut conditions: Vec<_> = conditions.into_iter().map(|(c, s)| (c.in_subtree(), s)).collect();
    if focusable && !base.set_fields().iter().any(|f| f.starts_with("outline")) {
        let ring = crate::recipe::ambient_look::<crate::looks::FocusIndicator>(&()).base;
        conditions.insert(0, (crate::condition::Condition::from(crate::a11y::State::FocusVisible), ring));
    }
    conditions.sort_by_key(|(c, _)| super::element::layer_rank(c));
    let tests = (!conditions.is_empty()).then(|| {
        let has = conditions.iter().any(|(c, _)| c.terms().iter().any(|k| matches!(k, crate::condition::Kind::Has(_))));
        (conditions.iter().map(|(c, _)| c.clone()).collect::<Rc<[_]>>(), has)
    });
    let conditions = super::template::conditions(conditions.into_iter().map(|(_, r)| r).collect());
    let themed = base.uses_theme() || !reactive.is_empty() || conditions.iter().any(|r| r.uses_theme());
    let resolve = |refinement: &StyleRefinement| {
        let mut style = Style::default();
        style.layout = layout;
        let theme = own_theme.as_ref().map_or_else(crate::theme::current_theme, |t| t.now());
        refinement.apply(&mut style, &theme);
        style
    };
    let made = reactive.is_empty().then(|| resolve(&base));
    let (themed, style) = if reactive.is_empty() && tests.is_none() {
        (themed.then(|| Rc::new(base)), None)
    } else {
        let made_with = reactive.is_empty();
        let rule = super::mount::style_rule(super::template::style(base), reactive, None, themed);
        let shared = cx.share_at(families.style, move |cx, target: &StyleTarget| {
            let (refined, _, theme) = rule(cx);
            (refined, target.holding.map_or(0, |cell| cx[cell]), theme)
        });
        (None, Some((shared, Rc::new(StyleSite { layout, theme: own_theme.clone(), conditions }), made_with)))
    };
    let mut binds = Vec::new();
    if let Some(f) = tab_stop { binds.push(Bind::TabStop(cx.share(families.tab_stop, f))); }
    if let Some(f) = value { binds.push(Bind::Value(cx.share(families.value, f))); }
    if let Some(f) = label_rule { binds.push(Bind::Label(cx.share(families.label, f))); }
    if let Some(f) = value_text { binds.push(Bind::ValueText(cx.share(families.value_text, f))); }
    if let Some(f) = inert { binds.push(Bind::Inert(cx.share(families.inert, f))); }
    for (bit, f) in app_states { binds.push(Bind::StateBit(bit, cx.share(families.state_bit, f))); }
    for (state, f) in flags { binds.push(Bind::State(state, cx.share(families.state, f))); }
    let semantics = (role.is_some() || label.is_some() || href.is_some() || description.is_some()).then_some((role, label, label_message, href, description));
    let handlers = (!handlers.is_empty()).then(|| {
        let mut bound = crate::events::Handlers::default();
        for bind in handlers { bind(&mut bound, cx); }
        Rc::new(bound)
    });
    let mut sites = Vec::new();
    for child in children { compile(cx, child, &mut sites); }
    Site { kind, made_at, made, image, live, arrows, names, text, own_theme, tests, themed, layout, style, focusable, modal, icon, semantics, binds, handlers, children: sites }
}

/// What a row holds: its members, to dispose when it goes.
type Members<'c> = Vec<craft_planes::Binding<Brand<'c>>>;

/// Makes `sites`' elements under `parent` for row `row`: elements and
/// their members, and the conditions' outputs (in `cx`'s scope).
fn instantiate<'b, 'c>(cx: &mut Ui<'c>, sites: &[Site<'b>], parent: El, row: Row, members: &mut Members<'c>, tops: Option<&mut Vec<El>>) {
    let mut tops = tops;
    for site in sites {
        let made = match &site.made { Some(style) => super::mount::create_styled(site.kind, parent, style.clone()), None => super::mount::create(site.kind, parent) };
        let Some(el) = made else { continue };
        if let Some(tops) = tops.as_deref_mut() { tops.push(el); }
        if let Some(image) = site.image { graph::with(|graph| graph.set_image(el, Some(image))); }
        if site.live || site.arrows {
            graph::with(|graph| if let Some(data) = graph.data_mut(el) { let extra = data.extra_mut(); extra.live = site.live; extra.arrows = site.arrows; });
        }
        if graph::recording_sites() { graph::with(|graph| graph.tools.made_at.insert(el, site.made_at)); }
        let families = super::bind::families();
        let _ = families;
        if let Some(text) = site.text {
            members.push(cx.bind_shared(text, TextTarget { el, own: site.own_theme.clone(), had: (false, false) }, row));
        }
        if site.names.iter().any(Option::is_some) {
            graph::with(|graph| if let Some(data) = graph.data_mut(el) {
                let extra = data.extra_mut();
                extra.group = site.names[0];
                (extra.peer, extra.container) = (site.names[1], site.names[2]);
            });
        }
        let holding = site.tests.as_ref().map(|(tests, has)| {
            if *has { graph::with(|graph| graph.watch_has(el)); }
            super::layout::track_new(cx, el, super::layout::Track::Conditions(tests.clone()), super::layout::pick_conditions, 0)
        });
        if let Some(base) = &site.themed {
            let themed = crate::graph::Themed { base: base.clone(), theme: site.own_theme.clone(), layout: site.layout };
            graph::with(|graph| graph.read_tokens(el, themed));
        }
        if let Some((rule, style, made_with)) = &site.style {
            // SAFETY: read by the member, which the row disposes before its
            // scope (and the cell) ends.
            let holding = holding.map(|cell| unsafe { erase::<_, Derived<'static, u64>>(cell) });
            members.push(cx.bind_shared(*rule, StyleTarget { el, site: style.clone(), holding, made_with: *made_with }, row));
        }
        if let Some(bound) = &site.handlers {
            graph::with(|graph| if let Some(data) = graph.data_mut(el) {
                let extra = data.extra_mut();
                extra.handlers = Some(graph::Held::Owned(bound.clone()));
                extra.row = Some(row);
            });
            // Focus may have come to it before its handlers were in place.
            let (has, within) = graph::with(|graph| match graph.focus.focused {
                Some(f) => (f == el, graph.path(f).contains(&el)),
                None => (false, false),
            }).unwrap_or((false, false));
            if has || within {
                let _row = InRow::enter(row);
                if has { for handler in &bound.focus { handler(true); } }
                if within { for handler in &bound.focus_within { handler(true); } }
            }
        }
        if site.focusable { graph::with(|graph| if let Some(data) = graph.data_mut(el) { data.focusable = true }); }
        if let Some(trap) = site.modal { graph::send(Command::FocusScope(el, trap)); }
        if let Some((data, mirrored, stroke_width, fill)) = site.icon {
            graph::with(|graph| graph.set_icon(el, Some(crate::graph::IconPaint { data, mirrored, stroke_width, fill })));
        }
        if let Some((role, label, label_message, href, description)) = &site.semantics {
            let semantics = crate::a11y::Semantics { role: *role, label: label.clone().map(ElementText::Owned), label_message: *label_message, href: href.clone().map(ElementText::Owned), description: description.clone().map(ElementText::Owned), ..Default::default() };
            graph::with(|graph| if let Some(data) = graph.data_mut(el) { data.extra_mut().semantics = Some(Box::new(semantics)) });
        }
        for bind in &site.binds {
            members.push(match *bind {
                Bind::TabStop(f) => cx.bind_shared(f, el, row),
                Bind::Value(f) => cx.bind_shared(f, el, row),
                Bind::Label(f) => cx.bind_shared(f, el, row),
                Bind::ValueText(f) => cx.bind_shared(f, el, row),
                Bind::Inert(f) => cx.bind_shared(f, el, row),
                Bind::StateBit(bit, f) => cx.bind_shared(f, (el, bit), row),
                Bind::State(state, f) => cx.bind_shared(f, (el, state), row),
            });
        }
        instantiate(cx, &site.children, el, row, members, None);
    }
}

/// A list's rows from `build`: built once, its sites shared by every row,
/// when every element of it can be a site; else built for each row.
pub(super) fn rows<'b, K: Ord + Clone + 'static, V: 'static>(source: Keyed<'b, K, V>, build: Build<'b, K, V>, list: impl FnOnce(super::regions::RowFn<'b, K>) -> View<'b> + 'b) -> View<'b> {
    View(Inner::Component(Box::new(move |cx: &mut Ui<'b>| {
        let rows: &'b Rows<K> = cx.alloc(Rows::new());
        let view = build(Template { item: Item { source, rows, fixed: None }, _within: core::marker::PhantomData });
        if !crate::condition::recording_layers() && shareable(&view) {
            let mut sites = Vec::new();
            compile(cx, view, &mut sites);
            let sites: &'b [Site<'b>] = &**cx.alloc(sites);
            cx.on_cleanup(move |cx| unshare(cx, sites));
            return list(Box::new(move |super::regions::Row { cx, item, .. }| {
                let key = cx.untracked(item).clone();
                View(Inner::Placed(Box::new(move |cx: &mut Ui<'_>, parent: El| {
                    let row = rows.insert(key);
                    let mut members = Vec::new();
                    let mut tops = Vec::new();
                    instantiate(cx, sites, parent, row, &mut members, Some(&mut tops));
                    // Held as long as the row: no room to grow.
                    let (members, tops) = (members.into_boxed_slice(), tops.into_boxed_slice());
                    cx.on_cleanup(move |cx| {
                        for member in members { cx.dispose(member); }
                        for el in tops { graph::send(Command::Remove(el)); }
                        rows.remove(row);
                    });
                })))
            }));
        }
        drop(view);
        let build: &'b Build<'b, K, V> = cx.alloc(build);
        list(Box::new(move |super::regions::Row { cx, item, .. }| {
            let key = cx.untracked(item).clone();
            let row = rows.insert(key);
            cx.on_cleanup(move |_| rows.remove(row));
            build(Template { item: Item { source: source.within(), rows, fixed: Some(row.slot) }, _within: core::marker::PhantomData })
        }))
    })))
}

/// Ends the sites' shared computes: each goes with its last member.
fn unshare<'b>(cx: &mut Ctx<'b>, sites: &[Site<'b>]) {
    for site in sites {
        if let Some(text) = site.text { cx.unshare(text) }
        if let Some((rule, ..)) = &site.style { cx.unshare(*rule) }
        for bind in &site.binds {
            match *bind {
                Bind::TabStop(f) | Bind::Inert(f) => cx.unshare(f),
                Bind::Value(f) => cx.unshare(f),
                Bind::Label(f) | Bind::ValueText(f) => cx.unshare(f),
                Bind::StateBit(_, f) => cx.unshare(f),
                Bind::State(_, f) => cx.unshare(f),
            }
        }
        unshare(cx, &site.children);
    }
}
