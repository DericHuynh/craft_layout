//! The kit's components on the new API (`docs/history/REACTIVE.md`, R3/R4), ported one
//! by one from `crate::components`. Each takes its look from the same
//! recipe as the old one (`crate::looks`), so it looks the same. Recipes are
//! the kit's for now: installing a recipe for a subtree needs context on
//! the new API, which comes later.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::{Ctx, Element, IntoView, Ui, View, div};
use crate::a11y::{Role, State};
use crate::components::{ButtonVariant, Size};
use crate::recipe::{Kit, Look, Recipe};
use crate::style::{StyleRefinement, Styled};
use alloc::boxed::Box;
use alloc::rc::Rc;
use crate::rx::{Derived};

/// A reactive prop a component keeps until it mounts. When the view reads
/// it in more than one place, the component makes it a cell once
/// (`cx.derive(rule)`): the handle is `Copy`, so every closure captures it
/// without an `Rc` or a clone, and the rule runs once per change.
pub(crate) type Rule<'b, T> = Box<dyn Fn(&Ctx<'b>) -> T + 'b>;

/// An option as a component keeps it until it mounts: a value, or a rule
/// that follows cells. Builders take rules (`.disabled(move |cx| cx[busy])`,
/// so closures infer their argument); a component may also keep a value.
pub enum Prop<'b, T> {
    /// A fixed value.
    Const(T),
    /// A rule that follows cells: the option changes when they do.
    Rule(Rule<'b, T>),
}

impl<'b> crate::rx::Element<'b> {
    /// Its accessible name: words, or a rule following cells.
    pub(crate) fn aria_name(self, name: Prop<'b, crate::rx::Text>) -> Self {
        match name { Prop::Const(text) => self.aria_label(text), Prop::Rule(rule) => self.aria_label_with(rule) }
    }
}

/// What every kit component takes: an id (`.id(Ids::Save)`), by which
/// tests, scripts and assistive technology find it and its parts. An app's
/// own component gets `.id` by giving the place it keeps it
/// (`Option<NameId>`, put on its element with `Element::named`).
pub trait Control: Sized {
    /// Where it keeps its id.
    fn id_slot(&mut self) -> &mut Option<crate::name::NameId>;
    /// Names it.
    fn id(mut self, key: impl crate::name::Names<crate::name::kind::Id>) -> Self { *self.id_slot() = Some(crate::name::intern(&key)); self }
}

/// A component that can take no input for a while: dimmed, out of the tab
/// order, its clicks and keys ignored while `f` holds.
pub trait Disable<'b>: Sized {
    /// Where it keeps the rule.
    fn disabled_slot(&mut self) -> &mut Option<Prop<'b, bool>>;
    /// Disabled while `f` holds (`.disabled(move |cx| cx[saving])`;
    /// always: `.disabled(|_| true)`).
    fn disabled(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { *self.disabled_slot() = Some(Prop::Rule(Box::new(f))); self }
}


/// A control drawn at a [`Size`](crate::components::Size): its height,
/// padding, text and indicator. Unset, it takes its subtree's
/// [`ControlSize`](crate::env::ControlSize); controls of one size on a row
/// are one height.
pub trait Sizes: Sized {
    /// Where it keeps its size.
    fn size_slot(&mut self) -> &mut Option<crate::components::Size>;
    /// At `size`: `Checkbox::new(on).with_size(Size::Small)`.
    fn with_size(mut self, size: crate::components::Size) -> Self { *self.size_slot() = Some(size); self }
}

/// How a sized control draws at its [`Size`](crate::components::Size):
/// every box of one size is that size's height.
pub(crate) mod sized {
    use crate::components::Size;
    use crate::style::{px, Axes, tailwind::Tailwind};
    /// A field's or trigger's box: the size's height and text.
    pub fn boxed<S: Tailwind>(el: S, size: Size) -> S { text(el.h(px(size.height())), size) }
    /// A bordered text field: the size's height, its line centered.
    pub fn field<S: Tailwind>(el: S, size: Size) -> S { let (_, l) = size.text(); boxed(el, size).py(px(((size.height() - l - 2.0) / 2.0).max(0.0))) }
    /// A row with an indicator and a label: at least the size's height.
    pub fn row<S: Tailwind>(el: S, size: Size) -> S { text(el.min_h(px(size.height())), size) }
    /// A checkbox's box, a radio's circle, a thumb.
    pub fn indicator<S: Tailwind>(el: S, size: Size) -> S { el.size(Axes::BOTH, px(size.indicator())) }
    /// The size's text and leading.
    pub fn text<S: Tailwind>(el: S, size: Size) -> S { let (t, l) = size.text(); el.text_size(px(t)).line_height(px(l)) }
    /// `el` sized when there is a size.
    pub fn maybe<S>(el: S, size: Option<Size>, f: impl FnOnce(S, Size) -> S) -> S { match size { Some(size) => f(el, size), None => el } }
}

/// A control that changes a value: `.on_change(f)` runs `f` after each
/// change the user makes (a click, a key, a drag), with the new value; the
/// app's own writes to the place do not run it.
pub trait Changes<'b>: Sized {
    /// What it changes.
    type Value: PartialEq + Clone + 'static;
    /// Where it keeps its binding.
    fn value_slot(&mut self) -> &mut Binding<'b, Self::Value>;
    /// `f` after each change the user makes:
    /// `Checkbox::new(t.done).on_change(move |cx, &done| ..)`.
    fn on_change(mut self, f: impl Fn(&mut Ui<'b>, &Self::Value) + 'b) -> Self {
        let slot = self.value_slot();
        *slot = slot.take().on_change(f);
        self
    }
}

/// A component with a label: the words it shows as its name, and that
/// assistive technology reads.
pub trait Labeled: Sized {
    /// Where it keeps its label.
    fn label_slot(&mut self) -> &mut Option<crate::rx::Text>;
    /// Labels it: `Checkbox::new(on).label(M::Notify)`.
    fn label(mut self, text: impl Into<crate::rx::Text>) -> Self { *self.label_slot() = Some(text.into()); self }
}

/// A component with a description: the words under its label, read after
/// its name.
pub trait Described: Sized {
    /// Where it keeps its description.
    fn description_slot(&mut self) -> &mut Option<crate::rx::Text>;
    /// Describes it: `Dialog::new(open).description(M::CannotUndo)`.
    fn description(mut self, text: impl Into<crate::rx::Text>) -> Self { *self.description_slot() = Some(text.into()); self }
}

/// A prop as the view reads it: a value of this scope or a cell of it.
/// `Copy`, so any number of closures read it.
pub(crate) enum Val<'b, T: 'static> {
    Const(&'b T),
    Cell(Derived<'b, T>),
}

impl<T: 'static> Clone for Val<'_, T> { fn clone(&self) -> Self { *self } }
impl<T: 'static> Copy for Val<'_, T> {}

impl<'b, T: 'static> Val<'b, T> {
    /// Its value now (in a rule, tracked).
    #[inline]
    pub(crate) fn get<'a>(self, cx: &'a Ctx<'b>) -> &'a T where 'b: 'a {
        match self { Val::Const(v) => v, Val::Cell(cell) => &cx[cell] }
    }
}

/// A yes-or-no prop as the view reads it: unset (never) or a value or cell
/// of this scope. `Copy`, so any number of closures read it.
/// A control's disabled flag also holds while a scope around it disables
/// ([`env::Disabled`](crate::env::Disabled)).
#[derive(Clone, Copy)]
pub(crate) struct Flag<'b>(Option<Val<'b, bool>>, Option<crate::env::DisabledHere>);

impl<'b> Flag<'b> {
    /// A fixed flag without allocating a cell or a closure.
    pub(crate) fn constant(on: bool) -> Self { Flag(on.then_some(Val::Const(&true)), None) }

    /// Whether it holds now.
    #[inline]
    pub(crate) fn holds(self, cx: &Ctx<'b>) -> bool { self.0.is_some_and(|v| *v.get(cx)) || self.1.is_some_and(|scope| scope.holds(cx)) }
}

impl<'b> Ui<'b> {
    /// `prop` as the view reads it: a value kept in this scope, or a cell
    /// its rule computes.
    pub(crate) fn val<T: PartialEq + 'static>(&mut self, prop: Prop<'b, T>) -> Val<'b, T> {
        match prop { Prop::Const(v) => Val::Const(self.alloc(v)), Prop::Rule(rule) => Val::Cell(self.derive(rule)) }
    }
    /// `prop` as a [`Flag`]: nothing when unset.
    pub(crate) fn flag(&mut self, prop: Option<Prop<'b, bool>>) -> Flag<'b> { Flag(prop.map(|p| self.val(p)), None) }
    /// A control's disabled `prop` as a [`Flag`]: it, or a scope around
    /// the control that disables ([`env::Disabled`](crate::env::Disabled)).
    pub(crate) fn disabled_flag(&mut self, prop: Option<Prop<'b, bool>>) -> Flag<'b> { Flag(prop.map(|p| self.val(p)), crate::env::disabled_here()) }
    /// A control's read-only `prop` as a [`Flag`]: it, or a scope around
    /// the control that makes it read-only ([`env::ReadOnly`](crate::env::ReadOnly)).
    pub(crate) fn read_only_flag(&mut self, prop: Option<Prop<'b, bool>>) -> Flag<'b> { Flag(prop.map(|p| self.val(p)), crate::env::read_only_here()) }
    /// A control's invalid `prop` as a [`Flag`]: it, or a scope around the
    /// control that reads it as wrong ([`env::Invalid`](crate::env::Invalid)).
    pub(crate) fn invalid_flag(&mut self, prop: Option<Prop<'b, bool>>) -> Flag<'b> { Flag(prop.map(|p| self.val(p)), crate::env::invalid_here()) }
}

/// Where a component keeps a value it shows and changes (a checkbox's
/// state, a menu's openness, a field's text): its own cell starting at a
/// value, a place the app owns, or a getter and a setter.
pub enum Binding<'b, T: 'static> {
    /// Its own cell, starting at this value.
    Own(T),
    /// A place the app owns: an input, a model's field, an entry, a lens.
    Place(alloc::boxed::Box<dyn crate::rx::PlaceMut<'b, Value = T> + 'b>),
    /// Read through `get`, written through `set`: the app decides what a
    /// change does (keeps it, refuses it, writes something else).
    Split(Rule<'b, T>, Box<dyn Fn(&mut Ui<'b>, T) + 'b>),
    /// Another binding, and what the component's own changes to it also
    /// do ([`on_change`](Self::on_change)).
    Heard(Box<Binding<'b, T>>, Box<dyn Fn(&mut Ui<'b>, &T) + 'b>),
}

impl<'b, T: 'static> Binding<'b, T> {
    /// Its own cell, starting at `value`.
    pub fn own(value: T) -> Self { Binding::Own(value) }
    /// Read through `get`, written through `set`
    /// (`Binding::split(move |cx| cx[task].done, move |cx, v| cx[task].done = v)`).
    pub fn split(get: impl Fn(&Ctx<'b>) -> T + 'b, set: impl Fn(&mut Ui<'b>, T) + 'b) -> Self { Binding::Split(Box::new(get), Box::new(set)) }
    /// This binding, and `f` after each change the component makes (a
    /// click, a key, a drag): not after the app's own writes to the place.
    /// Controls take it as `.on_change(f)`.
    pub fn on_change(self, f: impl Fn(&mut Ui<'b>, &T) + 'b) -> Self { Binding::Heard(Box::new(self), Box::new(f)) }
    /// It, leaving a binding that must not be read (a builder taking its
    /// own binding to wrap it).
    fn take(&mut self) -> Self { core::mem::replace(self, Binding::Split(Box::new(|_| unreachable!("a taken binding")), Box::new(|_, _| {}))) }
}

/// What a value-taking component accepts: a writable place of `T` (an
/// input, a model's field, an entry, a lens), or a [`Binding`].
pub trait IntoBinding<'b, T: 'static> {
    /// This, as a binding the component reads and writes.
    fn into_binding(self) -> Binding<'b, T>;
}

impl<'b, T: 'static, P: crate::rx::PlaceMut<'b, Value = T> + 'b> IntoBinding<'b, T> for P {
    #[inline]
    fn into_binding(self) -> Binding<'b, T> { Binding::Place(alloc::boxed::Box::new(self)) }
}

impl<'b, T: 'static> IntoBinding<'b, T> for Binding<'b, T> {
    #[inline]
    fn into_binding(self) -> Binding<'b, T> { self }
}

impl<'b> Ui<'b> {
    /// `model` as a place the component reads and writes. A split model,
    /// or one with `on_change`, is a cell of this scope kept in step with
    /// it ([`split_place`](Self::split_place)).
    pub(crate) fn place<T: PartialEq + Clone + 'static>(&mut self, model: Binding<'b, T>) -> Bound<'b, T> {
        match model {
            Binding::Own(start) => { let cell = self.input(start); self.alloc(cell) }
            Binding::Place(place) => &**self.alloc(place),
            Binding::Split(get, set) => {
                let get: &'b dyn Fn(&Ctx<'b>) -> T = self.alloc(get);
                let set: &'b dyn Fn(&mut Ui<'b>, T) = self.alloc(set);
                self.split_place(get, set)
            }
            Binding::Heard(inner, heard) => {
                let inner = self.place(*inner);
                let heard: &'b dyn Fn(&mut Ui<'b>, &T) = self.alloc(heard);
                let get: &'b dyn Fn(&Ctx<'b>) -> T = self.alloc(move |cx: &Ctx<'b>| cx[inner].clone());
                let set: &'b dyn Fn(&mut Ui<'b>, T) = self.alloc(move |cx: &mut Ui<'b>, v: T| {
                    cx[inner] = v.clone();
                    heard(cx, &v);
                });
                self.split_place(get, set)
            }
        }
    }

    /// A cell of this scope kept in step with `get`: the getter's changes
    /// come in, the component's writes go out through `set`, and if `set`
    /// refuses (the getter does not follow), the cell goes back to what
    /// the getter says. Whether it followed is asked once the write has
    /// settled: a getter that reads what the write changes through a rule
    /// or a list's row follows only then.
    fn split_place<T: PartialEq + Clone + 'static>(&mut self, get: &'b dyn Fn(&Ctx<'b>) -> T, set: &'b dyn Fn(&mut Ui<'b>, T)) -> Bound<'b, T> {
        let now = get(self);
        let cell = self.input(now);
        self.effect(move |cx| get(cx), move |cx, v| if cx[cell] != v { cx[cell] = v });
        let refused = self.handler(move |cx, _: &()| { let now = get(cx); if cx[cell] != now { cx[cell] = now; } });
        self.effect(move |cx| cx[cell].clone(), move |cx, v| {
            if get(cx) == v { return; }
            set(cx, v);
            crate::rx::after_settle(refused);
        });
        self.alloc(cell)
    }
}

/// A piece of a component's state where the app keeps it: an input, a
/// writable derive, a field of a model through a lens, an entry of a map.
/// The component reads and writes it as its own, so the app reads it (in
/// a rule, an effect), writes it (to open a menu, move a caret), or keeps
/// it in its model. `Copy`; any number of closures capture it.
pub(crate) use crate::rx::Nested;
/// A writable place of `T`, erased: a component's state where the app keeps it.
pub type Bound<'b, T> = &'b dyn crate::rx::PlaceMut<'b, Value = T>;

/// What a component's state can be bound to: any writable place of `T`
/// (an `Input`, a lens, an entry), or a [`Bound`] already erased.
pub trait Bind<'b, T: 'static> {
    /// It, as the component holds it.
    fn bound(&'b self) -> Bound<'b, T>;
}

impl<'b, T: 'static, H: crate::rx::PlaceMut<'b, Value = T> + 'b> Bind<'b, T> for H {
    #[inline]
    fn bound(&'b self) -> Bound<'b, T> { self }
}

impl<'b, T: 'static> Bind<'b, T> for dyn crate::rx::PlaceMut<'b, Value = T> + 'b {
    #[inline]
    fn bound(&'b self) -> Bound<'b, T> { self }
}

/// Whether the layout where a component is built runs right to left (a
/// scope's `env::Layout`, a right-to-left language's strings): its
/// horizontal arrow keys swap.
pub(crate) fn rtl_here() -> bool { crate::style::layout_defaults().dir == crate::style::Dir::Rtl }

/// Where Left or Right takes focus among the controls inside a grid's
/// item (a row of a grid list or a tree grid, a cell of a table), as
/// React Aria's grid keys move it: round from the item to its first
/// control (its last, going back), from each control to the next, and
/// from the last back to the item. `on` is toward the end of the row
/// (Right, or Left right to left). `None` when the item holds no control
/// that takes focus; else where focus goes, `None` being the item itself.
pub(crate) fn around_controls(item: crate::view::ElementRef, on: bool) -> Option<Option<crate::view::ElementRef>> {
    let (stops, here) = item.focus_stops();
    let usable: Vec<crate::view::ElementRef> = stops.iter().filter(|(_, usable)| *usable).map(|(el, _)| *el).collect();
    if usable.is_empty() { return None; }
    // Places: 0 is the item, then its controls.
    let n = usable.len() + 1;
    let at = here.and_then(|i| usable.iter().position(|el| *el == stops[i].0)).map_or(0, |p| p + 1);
    let next = if on { (at + 1) % n } else { (at + n - 1) % n };
    Some(next.checked_sub(1).map(|i| usable[i]))
}

/// The control inside `item` after the focused one (before it, with
/// `on` false), if any: Tab or an arrow along a cell's controls.
pub(crate) fn next_control(item: crate::view::ElementRef, on: bool) -> Option<crate::view::ElementRef> {
    let (stops, here) = item.focus_stops();
    let usable: Vec<crate::view::ElementRef> = stops.iter().filter(|(_, usable)| *usable).map(|(el, _)| *el).collect();
    let here = stops[here?].0;
    let at = usable.iter().position(|el| *el == here)?;
    if on { usable.get(at + 1).copied() } else { at.checked_sub(1).map(|i| usable[i]) }
}

/// A mouse press that selected an item as the button went down (React
/// Aria selects on press down; a finger, as it lifts): the click that
/// ends that press selects no more.
pub(crate) struct DownPress<K>(core::cell::RefCell<Option<(K, u64)>>);

impl<K: PartialEq + Clone> DownPress<K> {
    pub(crate) fn new() -> Self { DownPress(core::cell::RefCell::new(None)) }
    /// Whether a press going down now selects: a mouse's (not a
    /// finger's), when the collection does not select on the way up.
    pub(crate) fn selects_down() -> bool { !crate::events::pressed_by_touch() }
    /// The press held now selected `key`.
    pub(crate) fn mark(&self, key: &K) { if let Some(id) = crate::events::current_press() { *self.0.borrow_mut() = Some((key.clone(), id)); } }
    /// Whether the press ending now already selected `key`.
    pub(crate) fn took(&self, key: &K) -> bool {
        let id = crate::events::current_press();
        self.0.borrow_mut().take().is_some_and(|(was, at)| was == *key && Some(at) == id)
    }
}

/// The first (or last) control inside `item` that takes focus.
pub(crate) fn end_control(item: crate::view::ElementRef, first: bool) -> Option<crate::view::ElementRef> {
    let (stops, _) = item.focus_stops();
    let mut usable = stops.into_iter().filter(|(_, usable)| *usable).map(|(el, _)| el);
    if first { usable.next() } else { usable.last() }
}

/// The key a press stands for among a few stops ([`on_stop_key`](crate::rx::collection::on_stop_key)),
/// as the keymap binds the kit's moves: a rebound Down (`j`) is Down, and
/// an arrow, Home or End bound to nothing is nothing (`None`). Other keys
/// are themselves.
pub(crate) fn stop_key(event: &crate::events::KeyEvent) -> Option<(crate::events::Key, crate::events::Modifiers)> {
    use crate::events::Key;
    use crate::keymap::KitAction as A;
    let moved = match event.kit_action() {
        Some(A::Down) => Key::Down,
        Some(A::Up) => Key::Up,
        Some(A::Left) => Key::Left,
        Some(A::Right) => Key::Right,
        Some(A::First) => Key::Home,
        Some(A::Last) => Key::End,
        _ => return match event.key { Key::Down | Key::Up | Key::Left | Key::Right | Key::Home | Key::End => None, ref key => Some((key.clone(), event.modifiers)) },
    };
    Some((moved, crate::events::Modifiers::default()))
}

/// `view` with `style` over the elements it puts in its parent (the
/// caller's style wins over the component's own): where a component's
/// `Styled` builders land. As [`View`]'s own `Styled`.
pub(crate) fn restyle<'b>(view: View<'b>, style: StyleRefinement) -> View<'b> {
    if style.is_empty() { view } else { view.styled_tops(&style) }
}

impl<'b> Ui<'b> {
    /// `given`, or a cell of this scope starting at `start`: a component's
    /// state, the app's when it bound it, else the component's own.
    pub(crate) fn bound_or<T: PartialEq + Clone + 'static>(&mut self, given: Option<Binding<'b, T>>, start: T) -> Bound<'b, T> {
        match given { Some(model) => self.place(model), None => { let cell = self.input(start); self.alloc(cell) } }
    }
}

mod bars;
mod button;
mod calendar;
mod carousel;
mod chart;
mod code_editor;
#[cfg(feature = "diff")]
mod diff_view;
mod color_picker;
mod combobox;
mod command;
mod display;
mod entry;
mod forms;
mod layout;
mod list;
mod listbox;
mod markdown;
mod menus;
mod overlays;
mod resizable;
mod scroll_area;
mod settings;
mod sidebar;
mod table;
mod tag_group;
mod time_field;
mod title_bar;
mod tree;
pub use bars::*;
pub use button::*;
pub use calendar::{Calendar, CalendarView, DatePicker, DateRange, DateValue};
pub use carousel::Carousel;
pub use chart::{Chart, Sankey};
pub use code_editor::{CodeEditor, highlighted, line_column};
#[cfg(feature = "diff")]
pub use diff_view::{DiffMode, DiffView};
pub use color_picker::{ColorPicker, hex_code};
pub use combobox::{Combobox, Unmatched};
pub use command::{Command, CommandPalette};
pub use display::*;
pub use entry::*;
pub use forms::*;
pub use super::text_input::{Segment, TextInput, TokenField, selectable_text};
pub use layout::*;
pub use list::List;
pub use listbox::{AutoFocus, Focus, GridList, ListSection, Listbox, Marks, OptionRow, SelectionValue};
pub use markdown::Markdown;
pub use menus::*;
pub use overlays::*;
pub use resizable::{Resizable, ResizablePanel};
pub use scroll_area::{ScrollArea, ScrollbarShow};
pub use settings::{Settings, SettingsGroup, SettingsItem, SettingsPage};
pub use sidebar::{Sidebar, SidebarEdge, SidebarGroup, SidebarItem, SidebarTrigger};
pub use tag_group::TagGroup;
pub use table::{Column, Columns, RowState, SortOrder, Table};
pub use time_field::{HourCycle, Time, TimeField, TimePrecision};
pub use title_bar::TitleBar;
pub use tree::{Tree, TreeItem};

/// The kit's look for `C`.
pub(crate) fn kit_look<C: crate::recipe::Styleable>(options: &C::Options) -> Look where Kit: Recipe<C> { kit::<C>(options) }

fn kit<C: crate::recipe::Styleable>(options: &C::Options) -> Look where Kit: Recipe<C> {
    // The recipes installed above (`env::Looks`), layered over the kit's.
    crate::recipe::ambient_look::<C>(options)
}


impl<'b> IntoView<'b> for Button<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Label<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Field<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Fieldset<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Form<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Header<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Kbd { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Separator { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Tag { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Checkbox<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Switch<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b, V: Clone + PartialEq + 'b> IntoView<'b> for RadioGroup<'b, V> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Radio<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Badge<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Popover<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Dialog<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Progress<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Alert<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Spinner<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Link<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Empty<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for GroupBox<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Card<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for AspectRatio<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Typography { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Avatar { fn into_view(self) -> View<'b> { self.into() } }
impl<'b, V: Clone + PartialEq + 'b> IntoView<'b> for TabBar<'b, V> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Collapsible<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Breadcrumb<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Slider<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for DropdownMenu<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b, T: Clone + PartialEq + 'b, V: Choice<Item = T>> IntoView<'b> for Select<'b, T, V> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for ContextMenu<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b, V: Clone + PartialEq + 'b> IntoView<'b> for Accordion<'b, V> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Pagination<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for DescriptionList<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Toggle<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b, V: Clone + PartialEq + 'b> IntoView<'b> for ButtonGroup<'b, V> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Sheet<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for HoverCard<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for AlertDialog<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for NumberInput<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Toolbar<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for ToolbarGroup<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for StatusBar<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Rating<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for Stepper<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for OtpInput<'b> { fn into_view(self) -> View<'b> { self.into() } }
impl<'b> IntoView<'b> for MenuBar<'b> { fn into_view(self) -> View<'b> { self.into() } }
