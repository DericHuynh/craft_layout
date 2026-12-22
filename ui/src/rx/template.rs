//! What the rows of one template hold once (docs/history/FAMILIES_UI.md §4.1, stage R):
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
use super::bind::{SiteOf, StyleAt, StyleSite, StyleValue, Table, TextAt};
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

// Template rows (docs/history/FAMILIES_UI.md §4.1): a list whose rows are one view over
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
    pub(super) fn new(table: u32, slot: u32) -> Row { Row { table, slot } }

    /// A preview is mounted outside its source row. Preserve the capture
    /// both for its builder and for bindings that run after it returns.
    pub(super) fn preview<'c>(self, build: impl FnOnce() -> View<'c>) -> View<'c> {
        if self == Self::NONE { return build(); }
        let mut contexts = super::context::captured();
        Rc::make_mut(&mut contexts).push((core::any::TypeId::of::<Row>(), Rc::new(self)));
        let view = super::context::with_contexts(contexts.clone(), build);
        View(Inner::Contexts(contexts, Box::new(view)))
    }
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

/// The keys of a template's rows, by slot (its row table's: the engine
/// gives a row its slot, the same in every site of the template).
pub(crate) struct Rows<K> {
    table: u32,
    keys: RefCell<Vec<Option<K>>>,
}

impl<K: Clone> Rows<K> {
    fn new() -> Self {
        let table = TABLES.with(|t| { t.set(t.get() + 1); t.get() });
        Rows { table, keys: RefCell::new(Vec::new()) }
    }

    /// Row `slot` is `key`'s.
    fn insert(&self, slot: u32, key: K) -> Row {
        let mut keys = self.keys.borrow_mut();
        if keys.len() <= slot as usize { keys.resize_with(slot as usize + 1, || None); }
        keys[slot as usize] = Some(key);
        Row { table: self.table, slot }
    }

    fn remove(&self, row: Row) {
        self.keys.borrow_mut()[row.slot as usize] = None;
    }

    /// The slot of the row of `key`.
    fn slot_of(&self, key: &K) -> Option<u32> where K: PartialEq {
        self.keys.borrow().iter().position(|k| k.as_ref() == Some(key)).map(|s| s as u32)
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

impl<K: Ord + Clone + 'static, V: 'static> Item<'_, K, V> {
    /// The key of the row being run.
    #[track_caller]
    pub fn key(&self) -> K {
        let slot = match self.fixed {
            Some(slot) => slot,
            None => {
                let mut row = current();
                if row.table != self.rows.table {
                    row = super::context::with_context::<Row, _>(|r| *r).unwrap_or(Row::NONE);
                }
                assert!(row.table == self.rows.table, "a template's item read outside its rows' rules (read it in a closure, not while building)");
                row.slot
            }
        };
        self.rows.key(slot)
    }
}

impl<'c, M: craft_planes::Mode, B: craft_planes::Brand, K: Ord + Clone + 'static, V: 'static> core::ops::Index<Item<'c, K, V>> for Cx<M, B> where Brand<'c>: craft_planes::Under<B> + craft_planes::Brand<Stamp = ()> {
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
    /// The row the template builds for.
    pub item: Item<'c, K, V>,
    /// Ties the row's scope `'c` within the list's `'b`.
    pub _within: core::marker::PhantomData<&'c &'b ()>,
}

/// A template's builder.
pub(super) type Build<'b, K, V> = Box<dyn for<'c> Fn(Template<'c, 'b, K, V>) -> View<'c> + 'b>;

/// A property bound per row: a site whose members' targets are their
/// elements (what it sets is the site's delivery).
enum Bind<'b> {
    Flag(SiteOf<'b, bool, El>),
    Value(SiteOf<'b, Option<[f32; 3]>, El>),
    Position(SiteOf<'b, Option<(usize, usize)>, El>),
    Controls(SiteOf<'b, Option<crate::view::ElementRef>, El>),
    LabelSource(SiteOf<'b, [Option<crate::view::ElementRef>; 2], El>),
    DescriptionSource(SiteOf<'b, [Option<crate::view::ElementRef>; 2], El>),
    DetailsSource(SiteOf<'b, Option<crate::view::ElementRef>, El>),
    Structure(SiteOf<'b, crate::a11y::Structure, El>),
    Text(SiteOf<'b, super::Text, El>),
}

/// A template's element: what each row's element of it is made with.
pub(super) struct Site<'b> {
    kind: NodeKind,
    made_at: &'static core::panic::Location<'static>,
    /// Made with this style (else plain: its rule styles it).
    /// Interned once (`Graph::intern_style`): each row's element holds it.
    made: Option<alloc::sync::Arc<Style>>,
    /// The inspector's layers, where they are recorded: each row's
    /// element holds them.
    layers: Option<crate::graph::Layers>,
    image: Option<crate::image::ImageId>,
    live: bool,
    arrows: bool,
    names: [Option<crate::name::NameId>; 3],
    text: Option<SiteOf<'b, super::Text, TextAt>>,
    own_theme: Option<crate::theme::RxTheme>,
    /// Style conditions and their shared input dependencies.
    tests: Option<super::layout::Track>,
    /// A static style that reads tokens: resolved again when the theme
    /// changes.
    themed: Option<Rc<StyleRefinement>>,
    layout: Option<crate::style::ScopeRules>,
    /// Its style rule (what it resolves against held by its delivery),
    /// and whether a row's element is made with the style it first gives.
    style: Option<(SiteOf<'b, StyleValue, StyleAt>, bool)>,
    focusable: bool,
    modal: Option<crate::graph::FocusScope>,
    icon: Option<(&'static str, Option<&'static str>, f32, bool)>,
    semantics: Option<(Option<crate::a11y::Role>, Option<String>, Option<String>, (Option<String>, Option<String>), crate::a11y::Declared)>,
    binds: Vec<Bind<'b>>,
    /// Its handlers, bound once: every row's element of it holds this
    /// table, and runs them as its row's.
    handlers: Option<Rc<crate::events::Handlers<'static>>>,
    children: Vec<Site<'b>>,
    /// What its rows may hold differently (`holes`): analysis only.
    own: Vec<super::holes::Own>,
    fixed_text: bool,
    /// Its fixed text is a message: the same in every row, but not in
    /// every locale.
    message: bool,
}

/// Whether every element of `view` can be a site: no component, region or
/// scope of its own, and none of what an element holds per row of its own
/// (an id, a transition, a cell it writes). Handlers are bound once: a
/// row's element runs them as its row's.
fn shareable(view: &View<'_>) -> bool { unshareable(view).is_none() }

/// Why some element of `view` cannot be a site (`shareable`), if one
/// cannot.
fn unshareable(view: &View<'_>) -> Option<&'static str> {
    match &view.0 {
        Inner::Empty => None,
        Inner::Many(views) => views.iter().find_map(unshareable),
        Inner::Styled(style, _) if style.component_motion().is_some() => Some("a transition"),
        Inner::Styled(_, view) => unshareable(view),
        Inner::Element(e) => {
            if e.transition.is_some() || e.style.component_motion().is_some() { return Some("a transition"); }
            if e.id.is_some() { return Some("an id"); }
            if e.bounds.is_some() || e.node_ref.is_some() { return Some("its bounds or node read"); }
            if matches!(e.text, Some(super::element::TextRule::Borrowed(_))) { return Some("borrowed text"); }
            if !e.overlay.as_ref().is_none_or(|o| o.anchor.is_none() && o.anchor_point.is_none() && o.dismiss.is_none() && o.initial_focus.is_none() && o.restore_target.is_none() && o.restore_callback.is_none()) { return Some("an anchored or dismissable overlay"); }
            if e.scrolling.is_some() { return Some("scrolling"); }
            if !e.drawing.as_ref().is_none_or(|d| d.canvas.is_none() && d.flash.is_none()) { return Some("a canvas or flash"); }
            e.children.iter().find_map(unshareable)
        }
        _ => Some("a component, region or scope"),
    }
}

/// A list's row built on its own (`ForEach::row`), as its holes would be
/// listed (`holes`): only whether it could be a template's.
pub(super) fn own_rows(view: &View<'_>, at: &'static core::panic::Location<'static>) -> super::holes::TemplateHoles {
    super::holes::TemplateHoles { own_rows: Some(at), unshareable: unshareable(view), ..Default::default() }
}

/// One window pointer can capture at most one of this template's sources.
/// No per-row registration, even for templates with several source sites.
#[derive(Default)]
pub(super) struct Capture(core::cell::Cell<Option<(Row, HandlerId<()>)>>);

impl Capture {
    pub(super) fn begin(&self, row: Row, clear: HandlerId<()>) { self.0.set(Some((row, clear))); }
    pub(super) fn end(&self) { self.0.set(None); }

    fn retire(&self, cx: &mut Ctx<'_>, row: Row) {
        // Also invalidate a press that has not crossed the drag slop yet.
        // A recycled virtual row keeps its element and slot.
        graph::peek(|g| {
            let Some(source) = g.pointer.drag.as_ref().map(|d| d.source) else { return };
            if g.data(source).and_then(|d| d.extra()?.row) == Some(row) {
                g.cancel_pointer_interaction();
                g.pointer.pressed.clear();
            }
        });
        // Closing after settle would let the preview's pending bindings
        // read the missing key. Close its branch in this very transaction,
        // including when the drop itself removed the row.
        if let Some((owner, clear)) = self.0.get() && owner == row {
            cx.call(local(clear), &());
        }
    }
}

/// `view`'s sites, their rules sites of row table `table` (`rows` its id)
/// in `cx`'s scope.
fn compile<'b>(cx: &mut Ui<'b>, table: Table<'b>, rows: u32, view: View<'b>, out: &mut Vec<Site<'b>>, capture: &mut Option<&'b Capture>) {
    match view.0 {
        Inner::Empty => {}
        Inner::Many(views) => for view in views { compile(cx, table, rows, view, out, capture) },
        Inner::Styled(style, view) => compile(cx, table, rows, view.styled_tops(&style), out, capture),
        Inner::Element(element) => out.push(site(cx, table, rows, *element, capture)),
        _ => unreachable!("a shareable view"),
    }
}

fn site<'b>(cx: &mut Ui<'b>, table: Table<'b>, rows: u32, element: super::element::Element<'b>, capture: &mut Option<&'b Capture>) -> Site<'b> {
    use super::element::{Drawing, Overlay, Semantics};
    let super::element::Element { kind, made_at, text, transition: _, arrangement: _, app_states, part: _, mut conditions, names, style: mut base, reactive, id: _, handlers, focusable, tab_stop, bounds: _, node_ref: _, recipe, arrows, flags, semantics, overlay, scrolling: _, drawing, children, wraps: _ } = element;
    let Semantics { role, label, description, role_description, live, href, value, value_text, controls, label_source, description_source, details_source, description_rule, label_rule, set_position_rule, structure_rule, declared } = semantics.map(|p| *p).unwrap_or_default();
    let Overlay { modal, inert, drag, .. } = overlay.map(|p| *p).unwrap_or_default();
    let Drawing { icon, image, .. } = drawing.map(|p| *p).unwrap_or_default();
    let layout = crate::style::scoped_layout();
    let own_theme = subtree_theme();
    // A text's delivery compares (the element keeps its words): a text
    // site keeps no copy of its value.
    use super::holes::{HoleKind, Own};
    let mut own = Vec::new();
    let fixed_text = matches!(text, Some(super::element::TextRule::Fixed(_)));
    let message = matches!(&text, Some(super::element::TextRule::Fixed(t)) if t.key().is_some());
    if matches!(text, Some(super::element::TextRule::Built(_))) { own.push(Own { kind: HoleKind::Text, layout: true, paint: true }); }
    let text = match text {
        Some(super::element::TextRule::Fixed(t)) => Some(super::element::TextRule::Built(super::element::fixed_text(*t))),
        other => other,
    };
    let text = match text {
        Some(super::element::TextRule::Built(f)) => {
            let own = own_theme.clone();
            Some(cx.site(table, rows, false, move |cx, _: &TextAt| {
                let text = f(cx);
                if !text.runs().is_empty() { super::env::track(cx, super::env::Env::Theme); }
                text
            }, move |_, at: &mut TextAt, text: &super::Text| super::bind::send_text(at.el, own.as_ref(), &mut at.had, text)))
            // Its words size its rows: a layout waits for them.
            .inspect(|&site| cx.fence(site))
        }
        _ => None,
    };
    super::element::take_layers(&mut conditions, &mut base);
    let mut conditions: Vec<_> = conditions.into_iter().map(|(c, s)| (c.in_subtree(), s)).collect();
    if focusable && !base.set_fields().iter().any(|f| f.starts_with("outline")) {
        let ring = crate::recipe::ambient_look::<crate::looks::FocusIndicator>(&()).base;
        conditions.insert(0, (crate::condition::Condition::from(crate::a11y::State::FocusVisible), ring));
    }
    conditions.sort_by_key(|(c, _)| super::element::layer_rank(c));
    if !conditions.is_empty() {
        let layout = conditions.iter().any(|(_, r)| super::holes::sets_layout(&r.set_fields()));
        own.push(Own { kind: HoleKind::Conditions, layout, paint: true });
    }
    if !reactive.is_empty() { own.push(Own { kind: HoleKind::Style, layout: true, paint: true }); }
    // The inspector's layers, as a row's element mounted alone has them
    // (`mount::layer_list`, its reactive styles as one rule), once for
    // every row.
    let layers = crate::condition::recording_layers().then(|| {
        let list = super::mount::layer_list(made_at, recipe.as_deref(), &base, reactive.len().min(1), &conditions);
        graph::peek(|graph| graph.intern_layers(list.clone())).unwrap_or_else(|| list.into())
    });
    let tests = (!conditions.is_empty()).then(|| {
        super::layout::Track::conditions(conditions.iter().map(|(c, _)| c.clone()).collect())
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
    let made = reactive.is_empty().then(|| super::bind::shared_style(resolve(&base)));
    let (themed, style) = if reactive.is_empty() && tests.is_none() {
        (themed.then(|| Rc::new(base)), None)
    } else {
        let made_with = reactive.is_empty();
        let rule = super::mount::style_rule(super::template::style(base), reactive, None, themed);
        let resolves = StyleSite { layout, theme: own_theme.clone(), conditions, resolved: Default::default() };
        let site = cx.site(table, rows, true, move |cx, target: &StyleAt| {
            let (refined, _, theme) = rule(cx);
            (refined, target.holding.map_or(0, |cell| cx[cell]), theme)
        }, move |_, target: &mut StyleAt, (refined, bits, theme): &StyleValue| {
            if core::mem::replace(&mut target.made_with, false) && *bits == 0 { return; }
            graph::send(Command::SharedStyle(target.el, resolves.resolve_shared(refined, *bits, *theme)));
        });
        // Its styles size its rows: a layout waits for them.
        cx.fence(site);
        (None, Some((site, made_with)))
    };
    let mut binds = Vec::new();
    fn flag<'b>(cx: &mut Ui<'b>, table: Table<'b>, rows: u32, f: impl Fn(&Ctx<'b>) -> bool + 'b, set: impl Fn(bool) -> graph::Attr + 'b) -> Bind<'b> {
        Bind::Flag(cx.site(table, rows, true, move |cx, _: &El| f(cx), move |_, el: &mut El, on: &bool| graph::set(*el, set(*on))))
    }
    fn words<'b>(cx: &mut Ui<'b>, table: Table<'b>, rows: u32, f: impl Fn(&Ctx<'b>) -> super::Text + 'b, set: fn(El, &super::Text)) -> Bind<'b> {
        Bind::Text(cx.site(table, rows, true, move |cx, _: &El| f(cx), move |_, el: &mut El, text: &super::Text| set(*el, text)))
    }
    if tab_stop.is_some() { own.push(Own { kind: HoleKind::Input, layout: false, paint: false }); }
    if let Some(f) = tab_stop { binds.push(flag(cx, table, rows, f, graph::Attr::TabStop)); }
    for _ in 0..usize::from(value.is_some()) + usize::from(value_text.is_some()) + usize::from(description_rule.is_some()) { own.push(Own { kind: HoleKind::Semantics, layout: false, paint: false }); }
    if label_rule.is_some() { own.push(Own { kind: HoleKind::Semantics, layout: false, paint: false }); }
    if set_position_rule.is_some() { own.push(Own { kind: HoleKind::Semantics, layout: false, paint: false }); }
    if structure_rule.is_some() { own.push(Own { kind: HoleKind::Semantics, layout: false, paint: false }); }
    if let Some(f) = controls { binds.push(Bind::Controls(cx.site(table, rows, true, move |cx, _: &El| f(cx), |_, el: &mut El, target: &Option<crate::view::ElementRef>| graph::set(*el, graph::Attr::Controls(*target))))); }
    if let Some(f) = label_source { binds.push(Bind::LabelSource(cx.site(table, rows, true, move |cx, _: &El| f(cx), |_, el: &mut El, targets: &[Option<crate::view::ElementRef>; 2]| graph::set(*el, graph::Attr::LabelSource(*targets))))); }
    if let Some(f) = description_source { binds.push(Bind::DescriptionSource(cx.site(table, rows, true, move |cx, _: &El| f(cx), |_, el: &mut El, targets: &[Option<crate::view::ElementRef>; 2]| graph::set(*el, graph::Attr::DescriptionSource(*targets))))); }
    if let Some(f) = details_source { binds.push(Bind::DetailsSource(cx.site(table, rows, true, move |cx, _: &El| f(cx), |_, el: &mut El, target: &Option<crate::view::ElementRef>| graph::set(*el, graph::Attr::DetailsSource(*target))))); }
    if let Some(f) = structure_rule { binds.push(Bind::Structure(cx.site(table, rows, true, move |cx, _: &El| f(cx), |_, el: &mut El, s: &crate::a11y::Structure| graph::set(*el, graph::Attr::Structure(*s))))); }
    if let Some(f) = set_position_rule { binds.push(Bind::Position(cx.site(table, rows, true, move |cx, _: &El| f(cx), |_, el: &mut El, p: &Option<(usize, usize)>| graph::set(*el, graph::Attr::SetPosition(*p))))); }
    if let Some(f) = value { binds.push(Bind::Value(cx.site(table, rows, true, move |cx, _: &El| f(cx), |_, el: &mut El, v: &Option<[f32; 3]>| graph::set(*el, graph::Attr::Value(*v))))); }
    let (label, label_rule) = super::element::semantic_text(label, label_rule);
    let (description, description_rule) = super::element::semantic_text(description, description_rule);
    let (role_description, role_description_rule) = super::element::semantic_text(role_description, None);
    if let Some(f) = label_rule {
        binds.push(words(cx, table, rows, f, |el, text| {
            graph::set(el, graph::Attr::Label(text.graph_words(), text.key()));
        }));
    }
    if let Some(f) = value_text { binds.push(words(cx, table, rows, f, |el, text| graph::set(el, graph::Attr::ValueText(text.graph_value_text())))); }
    if let Some(f) = description_rule { binds.push(words(cx, table, rows, f, |el, text| graph::set(el, graph::Attr::Description(text.graph_words())))); }
    if let Some(f) = role_description_rule { binds.push(words(cx, table, rows, f, |el, text| graph::set(el, graph::Attr::RoleDescription(text.graph_words())))); }
    if inert.is_some() { own.push(Own { kind: HoleKind::Input, layout: false, paint: false }); }
    for _ in 0..app_states.len() + flags.len() { own.push(Own { kind: HoleKind::State, layout: false, paint: false }); }
    if let Some(f) = inert { binds.push(flag(cx, table, rows, f, graph::Attr::Inert)); }
    for (bit, f) in app_states { binds.push(flag(cx, table, rows, f, move |on| graph::Attr::StateBit(bit, on))); }
    for (state, f) in flags { binds.push(flag(cx, table, rows, f, move |on| graph::Attr::State(state, on))); }
    let semantics = (role.is_some() || label.is_some() || href.is_some() || description.is_some() || role_description.is_some() || declared != Default::default()).then_some((role, label, href, (description, role_description), declared));
    let handlers = (!handlers.is_empty() || drag.is_some()).then(|| {
        let mut bound = crate::events::Handlers::default();
        for bind in handlers { bind(&mut bound, cx, None); }
        if let Some(source) = drag {
            let capture = *capture.get_or_insert_with(|| cx.alloc(Capture::default()));
            source.attach(cx, &mut bound, Some(capture));
        }
        Rc::new(bound)
    });
    let mut sites = Vec::new();
    for child in children { compile(cx, table, rows, child, &mut sites, capture); }
    Site { kind, made_at, made, layers, image, live, arrows, names, text, own_theme, tests, themed, layout, style, focusable, modal, icon, semantics, binds, handlers, children: sites, own, fixed_text, message }
}

/// `sites`' holes (`holes`): each site's own, in preorder, and a state
/// hole counted as layout or paint where some condition of the template
/// is (a state is read by conditions, its own or its group's or peer's).
fn analyse(sites: &[Site<'_>]) -> super::holes::TemplateHoles {
    use super::holes::{Hole, HoleKind, SiteHoles, TemplateHoles};
    fn walk(sites: &[Site<'_>], depth: usize, out: &mut TemplateHoles) {
        for site in sites {
            let at = out.sites.len();
            out.sites.push(SiteHoles { depth, kind: format!("{:?}", site.kind), made_at: site.made_at, end: 0, fixed_text: site.fixed_text, message: site.message });
            for own in &site.own { out.holes.push(Hole { site: at, kind: own.kind, layout: own.layout, paint: own.paint }); }
            walk(&site.children, depth + 1, out);
            out.sites[at].end = out.sites.len();
        }
    }
    let mut out = TemplateHoles::default();
    walk(sites, 0, &mut out);
    let conditions = |f: fn(&Hole) -> bool| out.holes.iter().any(|h| h.kind == HoleKind::Conditions && f(h));
    let (layout, paint) = (conditions(|h| h.layout), conditions(|h| h.paint));
    for h in out.holes.iter_mut().filter(|h| h.kind == HoleKind::State) { (h.layout, h.paint) = (layout, paint); }
    out
}

/// Makes `sites`' elements under `parent` for row `row`: elements and
/// their members (at the row's slot of each site), and the conditions'
/// outputs (in `cx`'s scope).
fn instantiate(cx: &mut Ui<'_>, sites: &[Site<'_>], parent: El, row: Row, tops: Option<&mut Vec<El>>) {
    let mut tops = tops;
    for site in sites {
        let made = match &site.made { Some(style) => super::mount::create_shared(site.kind, parent, style.clone()), None => super::mount::create(site.kind, parent) };
        let Some(el) = made else { continue };
        if let Some(tops) = tops.as_deref_mut() { tops.push(el); }
        if let Some(image) = site.image { graph::with(|graph| graph.set_image(el, Some(image))); }
        if site.live || site.arrows {
            graph::with(|graph| if let Some(data) = graph.data_mut(el) { let extra = data.extra_mut(); extra.live = site.live; extra.arrows = site.arrows; });
        }
        if graph::recording_sites() { graph::with(|graph| graph.tools.made_at.insert(el, site.made_at)); }
        if let Some(layers) = &site.layers { graph::send(Command::SharedLayers(el, layers.clone())); }
        if let Some(text) = site.text { cx.put_member(text, row.slot, TextAt { el, had: Default::default() }); }
        if site.names.iter().any(Option::is_some) {
            graph::with(|graph| if let Some(data) = graph.data_mut(el) {
                let extra = data.extra_mut();
                extra.group = site.names[0];
                (extra.peer, extra.container) = (site.names[1], site.names[2]);
            });
        }
        let holding = site.tests.as_ref().map(|tests| {
            super::layout::track_new(cx, el, tests.clone(), super::layout::pick_conditions, 0)
        });
        if let Some(base) = &site.themed {
            let themed = crate::graph::Themed { base: base.clone(), theme: site.own_theme.clone(), layout: site.layout };
            graph::with(|graph| graph.read_tokens(el, themed));
        }
        if let Some((rule, made_with)) = &site.style {
            // SAFETY: read by the member, which the row ends before its
            // scope (and the cell) ends.
            let holding = holding.map(|cell| unsafe { erase::<_, Derived<'static, u64>>(cell) });
            cx.put_member(*rule, row.slot, StyleAt { el, holding, made_with: *made_with });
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
        if let Some(kind) = site.modal { graph::send(Command::FocusScope(el, kind, None)); }
        if let Some((data, mirrored, stroke_width, fill)) = site.icon {
            graph::with(|graph| graph.set_icon(el, Some(crate::graph::IconPaint { data, mirrored, stroke_width, fill })));
        }
        if let Some((role, label, href, (description, role_description), declared)) = &site.semantics {
            let semantics = crate::a11y::Semantics { role: *role, label: label.clone().map(ElementText::Owned), href: href.clone().map(ElementText::Owned), description: description.clone().map(ElementText::Owned), role_description: role_description.clone().map(ElementText::Owned), declared: *declared, ..Default::default() };
            graph::with(|graph| if let Some(data) = graph.data_mut(el) { data.extra_mut().semantics = Some(Box::new(semantics)) });
        }
        for bind in &site.binds {
            match *bind {
                Bind::Flag(f) => cx.put_member(f, row.slot, el),
                Bind::Value(f) => cx.put_member(f, row.slot, el),
                Bind::Controls(f) => cx.put_member(f, row.slot, el),
                Bind::LabelSource(f) => cx.put_member(f, row.slot, el),
                Bind::DescriptionSource(f) => cx.put_member(f, row.slot, el),
                Bind::DetailsSource(f) => cx.put_member(f, row.slot, el),
                Bind::Position(f) => cx.put_member(f, row.slot, el),
                Bind::Structure(f) => cx.put_member(f, row.slot, el),
                Bind::Text(f) => cx.put_member(f, row.slot, el),
            }
        }
        instantiate(cx, &site.children, el, row, None);
    }
}

/// A template's rows, to give a row another key ([`rows`]).
pub(super) trait Rekey<'b, K> {
    /// The row of `old` is now `new`'s: its elements stay, its members run
    /// again for `new`'s entry. Whether there was such a row.
    fn rekey(&self, cx: &mut Ctx<'b>, old: &K, new: K) -> bool;
}

struct Rekeys<'b, K: 'static, V: 'static> {
    rows: &'b Rows<K>,
    table: Table<'b>,
    source: Keyed<'b, K, V>,
    capture: Option<&'b Capture>,
}

impl<'b, K: Ord + Clone + 'static, V: 'static> Rekey<'b, K> for Rekeys<'b, K, V> {
    fn rekey(&self, cx: &mut Ctx<'b>, old: &K, new: K) -> bool {
        let Some(slot) = self.rows.slot_of(old) else { return false };
        if let Some(capture) = self.capture { capture.retire(cx, Row::new(self.rows.table, slot)); }
        let source = self.source;
        let row = self.rows.insert(slot, new.clone());
        cx.rekey_row(self.table, row.slot, |cx| { let _ = cx.get(source, &new); });
        true
    }
}

/// A list's rows from `build`: built once, its sites shared by every row,
/// when every element of it can be a site; else built for each row. The
/// list is given a way to reuse a row for another key when its rows are
/// shared ones.
pub(super) fn rows<'b, K: Ord + Clone + 'static, V: 'static>(source: Keyed<'b, K, V>, build: Build<'b, K, V>, list: impl FnOnce(super::regions::RowFn<'b, K>, Option<&'b dyn Rekey<'b, K>>) -> View<'b> + 'b) -> View<'b> {
    View(Inner::Component(Box::new(move |cx: &mut Ui<'b>| {
        let rows: &'b Rows<K> = cx.alloc(Rows::new());
        // The rows' table: a row is a slot, its one edge the entry it is
        // of; the table and its sites end with this scope, after its rows.
        let table: Table<'b> = cx.0.row_table();
        let view = build(Template { item: Item { source, rows, fixed: None }, _within: core::marker::PhantomData });
        if shareable(&view) {
            // The style the list was given goes on each row's top sites.
            let view = match super::context::view_style() { Some(style) => view.styled_tops(&style), None => view };
            let mut sites = Vec::new();
            let mut capture = None;
            compile(cx, table, rows.table, view, &mut sites, &mut capture);
            if super::holes::recording() { super::holes::note(analyse(&sites)); }
            let checked = super::holes::checking().then(|| super::holes::Checked::new(&analyse(&sites)));
            let sites: &'b [Site<'b>] = &**cx.alloc(sites);
            // Keep the table, keys and optional capture in one shared owner.
            // Per-row cleanup needs only its address, even on a non-draggable list.
            let rekeys: &'b Rekeys<'b, K, V> = cx.alloc(Rekeys { rows, table, source, capture });
            return list(Box::new(move |super::regions::Row { cx, item, .. }| {
                let key = cx.untracked(item).clone();
                let checked = checked.clone();
                View(Inner::Placed(Box::new(move |cx: &mut Ui<'_>, parent: El| {
                    let slot = cx.add_row(rekeys.table, |cx| { let _ = cx.get(rekeys.source.within(), &key); });
                    let row = rekeys.rows.insert(slot, key);
                    let mut tops = Vec::new();
                    instantiate(cx, sites, parent, row, Some(&mut tops));
                    if let Some(checked) = &checked { checked.add(row.slot, &tops); }
                    let checked = checked.clone();
                    // Held as long as the row: no room to grow.
                    let tops = tops.into_boxed_slice();
                    cx.on_cleanup(move |cx| {
                        if let Some(capture) = rekeys.capture { capture.retire(cx, row); }
                        // SAFETY: the table's scope ends after its rows.
                        cx.end_row(unsafe { erase::<_, Table<'_>>(rekeys.table) }, row.slot);
                        for el in tops { graph::send(Command::Remove(el)); }
                        if let Some(checked) = &checked { checked.remove(row.slot); }
                        rekeys.rows.remove(row);
                    });
                })))
            }), Some(rekeys));
        }
        if super::holes::recording() { super::holes::note(super::holes::TemplateHoles { unshareable: unshareable(&view), ..Default::default() }); }
        drop(view);
        let build: &'b Build<'b, K, V> = cx.alloc(build);
        list(Box::new(move |super::regions::Row { cx, item, .. }| {
            let key = cx.untracked(item).clone();
            let row = rows.insert(cx.add_row(table, |_| {}), key);
            cx.on_cleanup(move |cx| {
                // SAFETY: as above.
                cx.end_row(unsafe { erase::<_, Table<'_>>(table) }, row.slot);
                rows.remove(row);
            });
            build(Template { item: Item { source: source.within(), rows, fixed: Some(row.slot) }, _within: core::marker::PhantomData })
        }), None)
    })))
}
