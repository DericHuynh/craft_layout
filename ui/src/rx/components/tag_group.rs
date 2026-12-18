//! A tag group: React Aria's `TagGroup` (`useTagGroup`, `useTag`), on the
//! collection core.

use super::*;
use super::{Binding, Bound, IntoBinding};
use crate::events::{Key, Modifiers, MouseButton};
use crate::rx::collection::{self, Behavior, Delegate, ItemPress, KeyOptions, KeyState, Keyed, LinearDelegate, Mode, Picked, Pointer, Press, SelectionLogic, Typeahead};
use crate::rx::{Input, Sub, Text};
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

type ItemFn<'b, K, R> = Box<dyn Fn(&Ctx<'b>, &K) -> R + 'b>;
type Detail<'b, K> = Box<dyn Fn(&K) -> Option<Text> + 'b>;

/// Tags in a row that wraps, after React Aria's `TagGroup`: a grid of
/// rows that is one Tab stop, the arrows (and typing) moving between its
/// tags, round past the ends, Left and Right swapped right to left.
///
/// With [`on_remove`](Self::on_remove) each tag can be removed: Delete or
/// Backspace on it (the whole selection, when it is selected) or its
/// remove button, which Tab reaches from it; focus then goes to the tag
/// after, else the one before, else the group. With
/// [`selection`](Self::selection) tags are selected by a press (as it goes
/// down, or as it lifts with [`select_on_release`](Self::select_on_release))
/// or Space; [`on_action`](Self::on_action) runs on Enter or a press (a
/// double click, when presses replace the selection). A tag that is a
/// [`link`](Self::links) opens it instead, and is never selected. Disabled
/// tags are passed over and kept.
///
/// Its id is the grid's. The group is named by its [`label`](Self::label) and described by its
/// [`description`](Self::description) and [`error`](Self::error); with no
/// tags it shows its empty state, `No tags` by default.
pub struct TagGroup<'b, K: 'static> {
    items: Box<dyn Fn(&Ctx<'b>) -> Vec<K> + 'b>,
    name: ItemFn<'b, K, Text>,
    label: Option<Text>,
    description: Option<Text>,
    error: Option<Text>,
    selected: Option<Binding<'b, Vec<K>>>,
    mode: Mode,
    behavior: Behavior,
    disabled: Option<ItemFn<'b, K, bool>>,
    remove: Option<Box<dyn Fn(&mut Ui<'b>, Vec<K>) + 'b>>,
    action: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    detail: Option<Detail<'b, K>>,
    hint: Option<Detail<'b, K>>,
    names: Option<Detail<'b, K>>,
    tips: Option<Detail<'b, K>>,
    link: Option<Box<dyn Fn(&K) -> Option<String> + 'b>>,
    empty: Option<Text>,
    on_release: bool,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b, K: 'static> Styled for TagGroup<'b, K> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b, K: Ord + Clone + core::fmt::Display + 'static> TagGroup<'b, K> {
    /// The tags `items` gives, following cells, each showing its `Display`.
    pub fn new(items: impl Fn(&Ctx<'b>) -> Vec<K> + 'b) -> Self {
        TagGroup::labeled(items, |_, k: &K| Text::data(alloc::format!("{k}")))
    }
}

impl<'b, K: Ord + Clone + 'static> TagGroup<'b, K> {
    /// The tags `items` gives, following cells, each showing what `name`
    /// says.
    pub fn labeled<L: Into<Text>>(items: impl Fn(&Ctx<'b>) -> Vec<K> + 'b, name: impl Fn(&Ctx<'b>, &K) -> L + 'b) -> Self {
        TagGroup {
            items: Box::new(items), name: Box::new(move |cx, k| name(cx, k).into()), label: None, description: None, error: None,
            selected: None, mode: Mode::None, behavior: Behavior::Toggle, disabled: None, remove: None, action: None, detail: None,
            hint: None, names: None, tips: None, link: None, empty: None, on_release: false, id: None, style: StyleRefinement::default(),
        }
    }
    /// What names the group (its visible label).
    pub fn label(mut self, label: impl Into<Text>) -> Self { self.label = Some(label.into()); self }
    /// A hint under the tags, which describes the group.
    pub fn description(mut self, text: impl Into<Text>) -> Self { self.description = Some(text.into()); self }
    /// An error under the tags, which describes the group after its
    /// description.
    pub fn error(mut self, text: impl Into<Text>) -> Self { self.error = Some(text.into()); self }
    /// Tags are selected, one or several (`mode`), into `selected`.
    pub fn selection(mut self, mode: Mode, selected: impl IntoBinding<'b, Vec<K>>) -> Self { self.mode = mode; self.selected = Some(selected.into_binding()); self }
    /// A press selects the tag alone, as focus moving does; Ctrl (Cmd on
    /// a Mac) adds or takes away one (React Aria's `selectionBehavior:
    /// "replace"`). With an action, a double click or Enter runs it.
    pub fn replace_selection(mut self) -> Self { self.behavior = Behavior::Replace; self }
    /// A press selects as it lifts, not as it goes down (React Aria's
    /// `shouldSelectOnPressUp`).
    pub fn select_on_release(mut self) -> Self { self.on_release = true; self }
    /// Tags `f` holds disabled: shown, passed over by the keys, never
    /// selected, acted on or removed.
    pub fn disabled_tags(mut self, f: impl Fn(&Ctx<'b>, &K) -> bool + 'b) -> Self { self.disabled = Some(Box::new(f)); self }
    /// Tags can be removed: `f` gets the keys to take away.
    pub fn on_remove(mut self, f: impl Fn(&mut Ui<'b>, Vec<K>) + 'b) -> Self { self.remove = Some(Box::new(f)); self }
    /// Runs `f` with a tag on Enter, or a press (see the type).
    pub fn on_action(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self { self.action = Some(Box::new(f)); self }
    /// A second line of text in the tags `f` gives it to, read with its
    /// name (React Aria's description slot inside a tag).
    pub fn details(mut self, f: impl Fn(&K) -> Option<Text> + 'b) -> Self { self.detail = Some(Box::new(f)); self }
    /// What describes the tags `f` gives it to, unseen (a tag's
    /// `aria-describedby`); a removable tag's says how to remove it after.
    pub fn descriptions(mut self, f: impl Fn(&K) -> Option<Text> + 'b) -> Self { self.hint = Some(Box::new(f)); self }
    /// What names the tags `f` gives it to, in place of what they show
    /// (a tag's `aria-labelledby`); a detail is still read after it.
    pub fn tag_labels(mut self, f: impl Fn(&K) -> Option<Text> + 'b) -> Self { self.names = Some(Box::new(f)); self }
    /// Tags that are links: a press or Enter opens the address `f` gives.
    pub fn links(mut self, f: impl Fn(&K) -> Option<String> + 'b) -> Self { self.link = Some(Box::new(f)); self }
    /// A tooltip on the tags `f` gives one: shown a moment after the
    /// pointer rests on the tag or focus comes to it, and read as one of
    /// its descriptions, after its own, while it shows.
    pub fn tooltips(mut self, f: impl Fn(&K) -> Option<Text> + 'b) -> Self { self.tips = Some(Box::new(f)); self }
    /// What shows with no tags (`No tags` by default).
    pub fn empty(mut self, text: impl Into<Text>) -> Self { self.empty = Some(text.into()); self }
}

/// What the rows share, made once in the group's scope.
struct Parts<'b, K: 'static> {
    all: crate::rx::Derived<'b, Vec<K>>,
    focused: Input<'b, Option<K>>,
    /// The tag to give focus once it shows.
    want: Input<'b, Option<K>>,
    entry: crate::rx::Derived<'b, Option<K>>,
    name: &'b ItemFn<'b, K, Text>,
    off: &'b dyn Fn(&Ctx<'b>, &K) -> bool,
    is_selected: &'b dyn Fn(&Ctx<'b>, &K) -> bool,
    detail: Option<&'b Detail<'b, K>>,
    hint: Option<&'b Detail<'b, K>>,
    names: Option<&'b Detail<'b, K>>,
    tips: Option<&'b Detail<'b, K>>,
    removable: bool,
    mode: Mode,
    down: &'b dyn Fn(&mut Ui<'b>, K, Modifiers),
    click: &'b dyn Fn(&mut Ui<'b>, K, Modifiers),
    entered: &'b dyn Fn(&mut Ui<'b>, K),
    remove_one: &'b dyn Fn(&mut Ui<'b>, K),
    keys: &'b dyn Fn(&mut Ui<'b>, &crate::events::KeyEvent) -> bool,
    on_button: &'b Cell<bool>,
    grid_ref: Input<'b, Option<crate::view::ElementRef>>,
    label: Option<Text>,
    described: Option<Text>,
    id: Option<crate::name::NameId>,
    this: Option<crate::rx::Scope<'b>>,
    look: &'b Look,
    chosen_look: &'b Look,
}

/// Focus among the tags, by key: a [`LinearDelegate`] over their places.
struct Tags<'a, K> { keys: &'a [K], places: LinearDelegate<'a> }

impl<K: PartialEq + Clone> Tags<'_, K> {
    fn at(&self, k: &K) -> Option<usize> { self.keys.iter().position(|x| x == k) }
    fn key(&self, i: Option<usize>) -> Option<K> { i.and_then(|i| self.keys.get(i).cloned()) }
}

impl<K: PartialEq + Clone> Delegate<K> for Tags<'_, K> {
    fn below(&self, k: &K) -> Option<K> { self.key(self.at(k).and_then(|i| self.places.below(&i))) }
    fn above(&self, k: &K) -> Option<K> { self.key(self.at(k).and_then(|i| self.places.above(&i))) }
    fn sideways(&self) -> bool { true }
    fn left(&self, k: &K) -> Option<K> { self.key(self.at(k).and_then(|i| self.places.left(&i))) }
    fn right(&self, k: &K) -> Option<K> { self.key(self.at(k).and_then(|i| self.places.right(&i))) }
    fn first(&self) -> Option<K> { self.key(self.places.first()) }
    fn last(&self) -> Option<K> { self.key(self.places.last()) }
    fn page_below(&self, _: &K) -> Option<K> { None }
    fn page_above(&self, _: &K) -> Option<K> { None }
    fn for_search(&self, search: &str, from: Option<&K>) -> Option<K> {
        let from = from.and_then(|k| self.at(k));
        self.key(self.places.for_search(search, from.as_ref()))
    }
}

/// The tags in order, as a selection walks them.
struct InOrder<'a, K>(&'a [K]);

impl<K: PartialEq + Clone> collection::OrderOf<K> for InOrder<'_, K> {
    fn place(&self, key: &K) -> Option<usize> { self.0.place(key) }
    fn keys_at(&self, a: usize, b: usize) -> Vec<K> { self.0.keys_at(a, b) }
    fn len(&self) -> usize { self.0.len() }
}

impl<'b, K: Ord + Clone + 'static> From<TagGroup<'b, K>> for View<'b> {
    fn from(g: TagGroup<'b, K>) -> View<'b> { crate::rx::view(move |cx| tag_group(cx, g)) }
}

fn tag_group<'b, K: Ord + Clone + 'static>(cx: &mut Ui<'b>, g: TagGroup<'b, K>) -> Element<'b> {
    let TagGroup { items, name, label, description, error, selected, mode, behavior, disabled, remove, action, detail, hint, names, tips, link, empty, on_release, id, style } = g;
    let items: &'b Box<dyn Fn(&Ctx<'b>) -> Vec<K> + 'b> = cx.alloc(items);
    let all = cx.derive(move |cx| items(cx));
    let name: &'b ItemFn<'b, K, Text> = cx.alloc(name);
    let disabled: &'b Option<ItemFn<'b, K, bool>> = cx.alloc(disabled);
    let off: &'b dyn Fn(&Ctx<'b>, &K) -> bool = cx.alloc(move |cx: &Ctx<'b>, k: &K| disabled.as_ref().is_some_and(|f| f(cx, k)));
    let link: &'b Option<Box<dyn Fn(&K) -> Option<String> + 'b>> = cx.alloc(link);
    let address = move |k: &K| link.as_ref().and_then(|f| f(k));
    let remove: &'b Option<Box<dyn Fn(&mut Ui<'b>, Vec<K>) + 'b>> = cx.alloc(remove);
    let action: &'b Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>> = cx.alloc(action);
    let detail: Option<&'b Detail<'b, K>> = detail.map(|d| &*cx.alloc(d));
    let hint: Option<&'b Detail<'b, K>> = hint.map(|d| &*cx.alloc(d));
    let tips: Option<&'b Detail<'b, K>> = tips.map(|d| &*cx.alloc(d));
    let names: Option<&'b Detail<'b, K>> = names.map(|d| &*cx.alloc(d));
    let selected: Bound<'b, Vec<K>> = cx.bound_or(selected, Vec::new());
    let focused = cx.input(None::<K>);
    let want = cx.input(None::<K>);
    // The tag Tab comes to: the one focus was last on, else the first
    // that takes focus.
    let entry = cx.derive(move |cx| {
        let all = &cx[all];
        cx[focused].clone().filter(|k| all.contains(k) && !off(cx, k)).or_else(|| all.iter().find(|k| !off(cx, k)).cloned())
    });
    let logic: &'b RefCell<SelectionLogic<K>> = cx.alloc(RefCell::new({ let mut l = SelectionLogic::new(mode); l.behavior = behavior; l }));
    let typeahead: &'b RefCell<Typeahead<K>> = cx.alloc(RefCell::new(Typeahead::new()));
    let mac = crate::platform::primary_is_command();
    let rtl = super::rtl_here();
    // A tag can be selected: not disabled, not a link.
    let selectable = move |cx: &Ctx<'b>, k: &K| !off(cx, k) && address(k).is_none();
    let acts = move |cx: &Ctx<'b>, k: &K| !off(cx, k) && (action.is_some() || address(k).is_some());
    let read = move |cx: &Ctx<'b>| Picked::Keys(cx[selected].iter().cloned().collect());
    let write = move |cx: &mut Ui<'b>, picked: &Picked<K>| {
        let now: Vec<K> = { let c: &Ctx<'b> = cx; c[all].iter().filter(|k| picked.has(k, |k| selectable(c, k))).cloned().collect() };
        if cx[selected] != now { cx[selected] = now; }
    };
    let is_selected: &'b dyn Fn(&Ctx<'b>, &K) -> bool = cx.alloc(move |cx: &Ctx<'b>, k: &K| mode != Mode::None && cx[selected].contains(k));
    // A tag's action: its link opened, else the app's.
    let act = move |cx: &mut Ui<'b>, k: &K| {
        if let Some(url) = address(k) {
            if let Ok(url) = crate::url::Url::parse(&url) { crate::platform::platform().open_url(&url); }
        } else if let Some(f) = action { f(cx, k); }
    };
    let press_of = move |cx: &Ctx<'b>, k: &K| {
        let picked = read(cx);
        let l = logic.borrow();
        ItemPress::of(k, &l, &picked, &|k| selectable(cx, k), &|k| acts(cx, k))
    };
    // A pointer's press selects (React Aria's `useSelectableItem`).
    let select = move |cx: &mut Ui<'b>, k: &K, p: ItemPress, m: Modifiers| {
        if !p.selects || p.primary { return; }
        let mut picked = read(cx);
        let toggle = if mac { m.platform } else { m.control };
        { let c: &Ctx<'b> = cx; logic.borrow_mut().press(&mut picked, k, Press { by: Pointer::Mouse, shift: m.shift, toggle }, &InOrder(&c[all]), |k| selectable(c, k)); }
        write(cx, &picked);
    };
    let pressed: &'b RefCell<Option<(K, ItemPress)>> = cx.alloc(RefCell::new(None));
    let last_click: &'b RefCell<Option<(K, f64)>> = cx.alloc(RefCell::new(None));
    let down: &'b dyn Fn(&mut Ui<'b>, K, Modifiers) = cx.alloc(move |cx: &mut Ui<'b>, k: K, m: Modifiers| {
        if off(cx, &k) { return; }
        let p = press_of(cx, &k);
        *pressed.borrow_mut() = Some((k.clone(), p));
        if !on_release { select(cx, &k, p, m); }
    });
    let click: &'b dyn Fn(&mut Ui<'b>, K, Modifiers) = cx.alloc(move |cx: &mut Ui<'b>, k: K, m: Modifiers| {
        if off(cx, &k) { return; }
        let p = pressed.borrow_mut().take().filter(|(was, _)| *was == k).map(|(_, p)| p).unwrap_or_else(|| press_of(cx, &k));
        if on_release { select(cx, &k, p, m); }
        let now = crate::tasks::now();
        let again = last_click.replace(Some((k.clone(), now))).is_some_and(|(was, at)| was == k && now - at < 500.0);
        if p.primary || (p.secondary && again) { act(cx, &k); }
    });
    let entered: &'b dyn Fn(&mut Ui<'b>, K) = cx.alloc(move |cx: &mut Ui<'b>, k: K| if cx[focused].as_ref() != Some(&k) { cx[focused] = Some(k) });
    // Removing: what to give focus to once the tags change (React Aria
    // restores it to the tag after, else the one before, else the grid).
    let restore = cx.input(None::<(Vec<K>, K)>);
    let take = move |cx: &mut Ui<'b>, keys: Vec<K>, from: K| {
        let Some(f) = remove else { return };
        if keys.is_empty() { return; }
        let before = cx[all].clone();
        cx[restore] = Some((before, from));
        f(cx, keys);
    };
    let remove_one: &'b dyn Fn(&mut Ui<'b>, K) = cx.alloc(move |cx: &mut Ui<'b>, k: K| if !off(cx, &k) { take(cx, alloc::vec![k.clone()], k) });
    let grid_ref = cx.node_ref();
    cx.effect(move |cx| cx[all].clone(), move |cx, now| {
        let Some((before, gone)) = cx[restore].clone() else { return };
        if now.contains(&gone) { return; }
        cx[restore] = None;
        let at = before.iter().position(|k| *k == gone).unwrap_or(0);
        let usable = |k: &&K| now.contains(*k) && !off(cx, k);
        let next = before[at..].iter().find(usable).or_else(|| before[..at].iter().rev().find(usable)).cloned();
        match next {
            Some(k) => { cx[focused] = Some(k.clone()); cx[want] = Some(k); }
            None => { cx[focused] = None; if let Some(grid) = cx[grid_ref] { grid.focus(); } }
        }
    });
    let on_button: &'b Cell<bool> = cx.alloc(Cell::new(false));
    // The keys, from the focused tag (or its remove button).
    let keys: &'b dyn Fn(&mut Ui<'b>, &crate::events::KeyEvent) -> bool = cx.alloc(move |cx: &mut Ui<'b>, event: &crate::events::KeyEvent| {
        let Some(here) = cx[focused].clone().filter(|k| cx[all].contains(k)) else { return false };
        let m = event.modifiers;
        // Enter and Space on the remove button are the button's.
        if on_button.get() && matches!(event.key, Key::Enter | Key::Space | Key::Char(' ')) { return false; }
        if matches!(event.key, Key::Delete | Key::Backspace) && !(m.control || m.alt || m.platform) {
            if remove.is_none() || off(cx, &here) { return false; }
            // A selected tag takes the selection with it.
            let keys: Vec<K> = if is_selected(cx, &here) {
                cx[all].iter().filter(|k| (cx[selected].contains(k) || **k == here) && !off(cx, k)).cloned().collect()
            } else { alloc::vec![here.clone()] };
            take(cx, keys, here);
            return true;
        }
        let Some((key, modifiers)) = super::stop_key(event) else { return false };
        let mut picked = read(cx);
        let before = picked.clone();
        let outcome = {
            let c: &Ctx<'b> = cx;
            let keys = c[all].clone();
            let usable: Vec<bool> = keys.iter().map(|k| !off(c, k)).collect();
            let text = |i: usize| name(c, &keys[i]).words();
            let places = LinearDelegate::new(&usable).orientation(crate::a11y::Orientation::Horizontal).rtl(rtl).text(&text);
            let delegate = Tags { keys: &keys, places };
            let can = |k: &K| selectable(c, k);
            let does = |k: &K| acts(c, k);
            let keyed = Keyed { delegate: &delegate, order: &InOrder(&keys), selectable: &can, actionable: &does };
            let mut l = logic.borrow_mut();
            let mut options = KeyOptions::for_logic(&l);
            options.wrap = true;
            options.rtl = rtl;
            options.mac = mac;
            let mut t = typeahead.borrow_mut();
            let mut state = KeyState { focused: Some(here), logic: &mut l, selected: &mut picked, typeahead: &mut t, now: crate::tasks::now() };
            collection::on_key(key, modifiers, &keyed, &mut state, &options)
        };
        if picked != before { write(cx, &picked); }
        if let Some(k) = outcome.focus { cx[focused] = Some(k.clone()); cx[want] = Some(k); }
        if let Some(k) = outcome.action { act(cx, &k); }
        outcome.handled
    });
    let tag_look = |variant| kit::<crate::looks::Tag>(&crate::looks::TagOptions { variant, size: Size::Medium, outline: false, rounded_full: false });
    let look: &'b Look = cx.alloc(tag_look(ButtonVariant::Secondary));
    let chosen_look: &'b Look = cx.alloc(tag_look(ButtonVariant::Primary));
    let described = match (&description, &error) {
        (Some(d), Some(e)) => Some(Text::data(alloc::format!("{} {}", d.words(), e.words()))),
        (d, e) => d.clone().or_else(|| e.clone()),
    };
    let this = cx.this();
    let parts: &'b Parts<'b, K> = cx.alloc(Parts {
        all, focused, want, entry, name, off, is_selected, detail, hint, names, tips, removable: remove.is_some(), mode, down, click, entered, remove_one, keys,
        on_button, grid_ref, label: label.clone(), described, id, this, look, chosen_look,
    });
    let empty = empty.unwrap_or_else(|| Text::from(crate::strings::KitMessage::NoTags));
    let mut root = div().flex_col().gap_1p5();
    if let Some(label) = label { root = root.child(div().text_sm().font_medium().child(label.element())); }
    root = root
        .child(crate::rx::show(move |cx| !cx[all].is_empty()).then(move |row| grid(row.cx, parts)))
        // No tags: a group saying so (React Aria's empty state).
        .child(crate::rx::show(move |cx| cx[all].is_empty()).then(move |_| {
            let mut group = div().role(Role::Group).text_sm().text_color(crate::theme::colors().muted_foreground).child(empty.clone().element());
            if let Some(label) = &parts.label { group = group.aria_label(label.clone()); }
            group.into()
        }));
    if let Some(d) = description { root = root.child(div().text_sm().text_color(crate::theme::colors().muted_foreground).child(d.element())); }
    if let Some(e) = error { root = root.child(div().text_sm().text_color(crate::theme::colors().danger).child(e.element())); }
    root.take_app_style(&style);
    root
}

/// The grid of tags.
fn grid<'c, 'p: 'c, 'b: 'p, K: Ord + Clone + 'static>(_: &mut Sub<'c, 'p>, p: &'b Parts<'b, K>) -> View<'c> {
    let (all, off, this, keys) = (p.all, p.off, p.this, p.keys);
    let mut el = crate::rx::row().flex_wrap().gap_1p5().role(Role::Grid).focusable().node_ref(p.grid_ref)
        // The grid is a Tab stop itself only with no tag that takes focus.
        .tab_stop(move |cx| { let c = crate::rx::outer(cx); c[all].iter().all(|k| off(c, k)) })
        .on(crate::rx::KeyDown, move |cx, event| {
            if crate::rx::enter(cx, this, move |cx| keys(cx, event)).unwrap_or(false) { event.stop_propagation(); }
        })
        .child(crate::rx::for_each(move |cx| crate::rx::outer(cx)[all].clone()).key(|k: &K| k.clone()).row(move |row| {
            let k = row.cx[row.item].clone();
            tag(row.cx, k, p)
        }));
    if let Some(label) = &p.label { el = el.aria_label(label.clone()); }
    if let Some(d) = &p.described { el = el.aria_description(d.clone()); }
    el.id = p.id;
    el.into()
}

/// A tag: a row holding a cell with its name, its detail and its remove
/// button.
fn tag<'c, 'p: 'c, 'b: 'p, K: Ord + Clone + 'static>(cx: &mut Sub<'c, 'p>, key: K, p: &'b Parts<'b, K>) -> View<'c> {
    let Parts { focused: _, want, entry, name, off, is_selected, detail, hint, names, tips, removable, mode, down, click, entered, remove_one, on_button, this, look, chosen_look, .. } = *p;
    let me = cx.node_ref();
    let shown = name(crate::rx::outer(cx), &key);
    let detail = detail.and_then(|f| f(&key));
    // Read with its name, as React Aria labels a tag by its description
    // slot too.
    let called = names.and_then(|f| f(&key)).unwrap_or_else(|| shown.clone());
    let named = match &detail { Some(d) => Text::data(alloc::format!("{} {}", called.words(), d.words())), None => called };
    let k = key.clone();
    let is_off = move |cx: &Ctx<'c>| off(crate::rx::outer(cx), &k);
    let k = key.clone();
    let is_entry = move |cx: &Ctx<'c>| crate::rx::outer(cx)[entry].as_ref() == Some(&k);
    let k = key.clone();
    let chosen = move |cx: &Ctx<'c>| is_selected(crate::rx::outer(cx), &k);
    let mut row = crate::rx::row().items_center().role(Role::Row).focusable().node_ref(me).aria_label(named)
        .tab_stop({ let (e, o) = (is_entry.clone(), is_off.clone()); move |cx| e(cx) && !o(cx) })
        .state(State::Disabled, is_off.clone())
        .look(look);
    if mode != Mode::None { row = row.state(State::Selected, chosen.clone()); }
    let hint = hint.and_then(|f| f(&key));
    let says = match (hint, removable) {
        (Some(h), true) => Some(Text::data(alloc::format!("{} {}", h.words(), Text::from(crate::strings::KitMessage::RemoveHint).words()))),
        (Some(h), false) => Some(h),
        (None, true) => Some(Text::from(crate::strings::KitMessage::RemoveHint)),
        (None, false) => None,
    };
    // Its tooltip, while it shows, is read after what describes it.
    let tip = tips.and_then(|f| f(&key));
    let tip_open = cx.input(false);
    match (&tip, says) {
        (Some(tip), says) => {
            let (tip, says) = (tip.clone(), says.map(|t| t.words()));
            row = row.aria_description_with(move |cx| {
                let mut parts: Vec<String> = says.iter().cloned().collect();
                if cx[tip_open] { parts.push(tip.words()); }
                Text::data(parts.join(" "))
            });
        }
        (None, Some(says)) => { row = row.aria_description(says); }
        (None, None) => {}
    }
    if tip.is_some() {
        // Shown after the tooltip delay while the pointer or focus stays.
        let (hovered, focused_now) = (cx.input(false), cx.input(false));
        let wait = move |cx: &mut Ui<'c>| cx.task(crate::tasks::sleep(crate::components::tooltip::tooltip_delay()), move |cx, ()| if cx[hovered] || cx[focused_now] { cx[tip_open] = true });
        row = row.on(crate::rx::Hover, move |cx, &on| { cx[hovered] = on; if on { wait(cx) } else if !cx[focused_now] { cx[tip_open] = false } })
            .on(crate::rx::Focus, move |cx, &on| { cx[focused_now] = on; if on { wait(cx) } else if !cx[hovered] { cx[tip_open] = false } });
    }
    let (o, c) = (is_off.clone(), chosen.clone());
    row = row.style_with(move |cx, mut s| {
        if c(cx) { s.refine(&chosen_look.base); }
        if o(cx) { s.refine(&look.disabled); s = s.opacity(0.5); } else { s = s.cursor_pointer(); }
        s
    });
    let k = key.clone();
    row = row.on(crate::rx::FocusWithin, move |cx, on| if *on { let k = k.clone(); crate::rx::enter(cx, this, move |cx| entered(cx, k)); });
    let k = key.clone();
    row = row.on(crate::rx::MouseDown(MouseButton::Left), move |cx, event| { let (k, m) = (k.clone(), event.modifiers); crate::rx::enter(cx, this, move |cx| down(cx, k, m)); });
    let k = key.clone();
    row = row.on(crate::rx::Click, move |cx, event| { let (k, m) = (k.clone(), event.modifiers); crate::rx::enter(cx, this, move |cx| click(cx, k, m)); });
    // Focus asked for this tag (the keys moved to it, or a removal
    // restored it): given once it shows.
    let k = key.clone();
    cx.effect(move |cx| crate::rx::outer(cx)[want].as_ref() == Some(&k) && cx[me].is_some(), move |cx, now| {
        if !now { return; }
        if let Some(el) = cx[me] { el.focus(); }
        crate::rx::enter(cx, this, move |cx| cx[want] = None);
    });
    let mut cell = crate::rx::row().items_center().gap_1().role(Role::GridCell).child(shown.element());
    if let Some(d) = detail { cell = cell.child(div().text_xs().opacity(0.75).child(d.element())); }
    if removable {
        let k = key.clone();
        let o = is_off.clone();
        let button = div().role(Role::Button).aria_label(crate::strings::KitMessage::RemoveTag).focusable().cursor_pointer().rounded_sm()
            .tab_stop({ let (e, o) = (is_entry.clone(), is_off.clone()); move |cx| e(cx) && !o(cx) })
            .state(State::Disabled, is_off.clone())
            .on(crate::rx::Focus, move |_, on| on_button.set(*on))
            // Not the tag's press.
            .on(crate::rx::MouseDown(MouseButton::Left), |_, event| event.stop_propagation())
            .on(crate::rx::Click, move |cx, event| {
                event.stop_propagation();
                if o(cx) { return; }
                let k = k.clone();
                crate::rx::enter(cx, this, move |cx| remove_one(cx, k));
            })
            .child(crate::rx::icon(crate::components::IconName::Close).size(crate::style::Axes::BOTH, crate::style::px(12.0)));
        cell = cell.child(button);
    }
    let row = row.child(cell);
    let Some(tip) = tip else { return row.into() };
    let surface: &'c Look = cx.alloc(kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Tooltip));
    div().child(row).child(crate::rx::show(move |cx| cx[tip_open]).then(move |_| {
        crate::rx::portal(div().pointer_events_none().place(crate::rx::At::anchored(me, crate::graph::Placement::Top).gap(crate::style::px(6.0)))
            .child(crate::rx::row().role(Role::Tooltip).aria_label(tip.clone()).look(surface).px_2().py_1().text_xs().text_no_wrap().child(tip.element())))
    })).into()
}

controls! {
    { ['b, K: Ord + Clone + 'static] TagGroup<'b, K> => id: id; label: label }
}
