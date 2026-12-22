//! Controls for building views. Import the builders you need alongside
//! `craft_ui::prelude::*` for shared methods such as [`Labeled::label`],
//! [`Disable::disabled_by`] and [`Control::id`]. [`crate::components`]
//! provides shared types such as icon names and sizes.
//!
//! # Choose a control by behavior
//!
//! Assistive technology and `TestApp` use the [role](crate::a11y::Role) of
//! the rendered control. The same builder can expose different roles.
//!
//! | Intent | Builder | Role | Test lookup |
//! | --- | --- | --- | --- |
//! | Run an action | [`Button`] | `Button` | `app.button(name)` |
//! | Pick one of several joined buttons | [`ButtonGroup::selected`] | `Radio` per option | `app.radio(name)` |
//! | Toggle several joined buttons | [`ButtonGroup::selected_all`] | `Button` per option | `app.button(name)` |
//! | Toggle a flag | [`Checkbox`] | `Checkbox` | `app.checkbox(name)` |
//! | Edit text | [`TextInput`] | `TextInput` | `app.text_input(name)` |
//! | Submit a field on Enter | [`TextInput::on_submit`] inside [`Field::new`] | `TextInput` | `app.text_input(name).press(Key::Enter)` |
//! | Search with Escape to clear | [`TextInput::search`] | `Searchbox` | `app.searchbox(name)` |
//! | Pick from a list | [`Select`] | `Combobox` trigger | `app.combobox(name)` |
//! | Edit a query to filter choices | [`Combobox`] | `Combobox` input | `app.combobox(name)` |
//!
//! Pass the same typed message to the control and the test. For a visible
//! field caption, use [`Field::labelled`] with `.control(...)`. Once the
//! list opens, choose a row with `app.control(Role::Option, item).click()`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use super::{Ctx, Element, IntoView, Ui, View, div};
use super::element::boxed_rule;
use crate::a11y::{Role, State};
use crate::components::{ButtonVariant, Size};
use crate::recipe::{Kit, Look, Recipe};
use crate::style::{StyleRefinement, Styled};
use alloc::boxed::Box;
use alloc::rc::Rc;
use crate::rx::Derived;
use crate::rx::collection::Picked;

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

/// A boolean input for a read-only property. A flag can be fixed, or
/// follow any readable place (including a derived value or model field).
/// Use the closure-taking setters for computed rules.
pub trait IntoFlag<'b> {
    /// Resolve the source once when building the control.
    fn into_flag(self) -> Prop<'b, bool>;
}

impl<'b> IntoFlag<'b> for bool {
    fn into_flag(self) -> Prop<'b, bool> { Prop::Const(self) }
}

impl<'b> IntoFlag<'b> for Prop<'b, bool> {
    fn into_flag(self) -> Prop<'b, bool> { self }
}

impl<'b, P: crate::rx::Place<'b, Value = bool> + 'b> IntoFlag<'b> for P {
    fn into_flag(self) -> Prop<'b, bool> { Prop::Rule(Box::new(move |cx| *self.get_in(cx))) }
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
    /// Multiple disabled conditions and permission requirements compose.
    fn disabled(self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        self.disabled_by(Prop::Rule(boxed_rule(f)))
    }

    /// Bind to a model field, input, derived flag or constant. Further
    /// conditions can only add restrictions, including permission gates.
    fn disabled_by(mut self, flag: impl IntoFlag<'b>) -> Self {
        let slot = self.disabled_slot();
        *slot = Some(match (slot.take(), flag.into_flag()) {
            (Some(Prop::Const(true)), _) | (_, Prop::Const(true)) => Prop::Const(true),
            (Some(previous), Prop::Const(false)) => previous,
            (Some(Prop::Rule(previous)), Prop::Rule(next)) =>
                Prop::Rule(Box::new(move |cx| previous(cx) || next(cx))),
            (_, next) => next,
        });
        self
    }

    /// Disable this control unless the current decision allows it. Use
    /// [`crate::rx::action`] for a requirement shared across all ways to invoke an action.
    fn requires<D: Into<super::access::Decision>>(self, decide: impl Fn(&Ctx<'b>) -> D + 'b) -> Self {
        self.disabled(move |cx| !decide(cx).into().allows())
    }
}


/// A control drawn at a [`Size`]: its height,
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

/// A control with a change event shared by multiple storage formats.
/// For example, a selection can be backed by a vector or an optional key.
pub trait ReportsChanges<'b>: Sized {
    /// The payload exposed to the application.
    type Change: ?Sized + 'static;

    /// Where this control stores the callback.
    fn change_slot(&mut self) -> &mut Option<Change<'b, Self::Change>>;

    /// Listen to edits, preserving any earlier listeners in registration order.
    fn on_change(mut self, f: impl Fn(&mut Ui<'b>, &Self::Change) + 'b) -> Self {
        let slot = self.change_slot();
        *slot = Some(append_change(slot.take(), f));
        self
    }
}

/// A control that changes a value: `.on_change(f)` runs `f` after each
/// change the user makes (a click, a key, a drag), with the new value; the
/// app's own writes to the place do not run it.
pub trait Changes<'b>: Sized {
    /// What it changes.
    type Value: PartialEq + Clone + 'static;
    /// Where it keeps its binding.
    fn value_slot(&mut self) -> &mut Binding<'b, Self::Value>;
    /// Replace the source without discarding listeners already on the control.
    fn with_value(mut self, value: impl IntoBinding<'b, Self::Value>) -> Self {
        let mut slot = self.value_slot();
        while let Binding::Heard(inner, _) = slot { slot = inner; }
        *slot = value.into_binding();
        self
    }
    /// `f` after each change the user makes:
    /// `Checkbox::new(t.done).on_change(move |cx, &done| ..)`.
    fn on_change(mut self, f: impl Fn(&mut Ui<'b>, &Self::Value) + 'b) -> Self {
        let slot = self.value_slot();
        *slot = slot.take().on_change(f);
        self
    }
}

/// A control with an accessible name. Checkboxes and switches also show
/// their label. For a visible slider caption, use `Slider::visible_label`
/// or `Field::labelled(...).control(...)` instead of `Slider::label` alone.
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
    /// Derive a flag directly when the rule is known at mount time.
    pub(super) fn derived(cx: &mut Ui<'b>, rule: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self {
        Flag(Some(Val::Cell(cx.derive(rule))), None)
    }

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
    pub fn split(get: impl Fn(&Ctx<'b>) -> T + 'b, set: impl Fn(&mut Ui<'b>, T) + 'b) -> Self {
        Binding::Split(boxed_rule(get), Box::new(move |cx, value| craft_planes::hot::call(|| set(cx, value))))
    }
    // Reuse a normalized callback without wrapping an unobserved value.
    fn reporting<U: ?Sized + 'static>(
        self, change: Option<Change<'b, U>>,
        report: impl Fn(&Change<'b, U>, &mut Ui<'b>, &T) + 'b,
    ) -> Self {
        match change {
            Some(f) => self.on_change(move |cx, value| report(&f, cx, value)),
            None => self,
        }
    }

    /// This binding, and `f` after each change the component makes (a
    /// click, a key, a drag): not after the app's own writes to the place.
    /// Controls take it as `.on_change(f)`.
    pub fn on_change(self, f: impl Fn(&mut Ui<'b>, &T) + 'b) -> Self {
        // Multiple listeners need only one mirror and one write to the source.
        match self {
            Self::Heard(source, previous) => Self::Heard(source, append_change(Some(previous), f)),
            source => Self::Heard(Box::new(source), append_change(None, f)),
        }
    }
    /// It, leaving a binding that must not be read (a builder taking its
    /// own binding to wrap it).
    fn take(&mut self) -> Self { core::mem::replace(self, Binding::Split(Box::new(|_| unreachable!("a taken binding")), Box::new(|_, _| {}))) }
}

/// A component whose only stored state is one editable value.
///
/// Implement the presentation once. The default constructor accepts a
/// local initial value or a shared input, and the result supports
/// [`Changes::on_change`]. The render function borrows the resolved place
/// for exactly the mounting scope.
///
/// ```
/// use craft_ui::{prelude::*, rx::components::Button};
///
/// struct Counter;
/// impl ValueView for Counter {
///     type Value = i32;
///
///     fn render(count: Bound<i32>) -> impl IntoView {
///         row()
///             .child(Button::new(Text::untranslated("Add"))
///                 .on_press(move |cx| cx[count] += 1))
///             .child(text(move |cx| Text::data(cx[count].to_string())))
///     }
/// }
///
/// let mut app = Harness::rx(200., 100., |_| Counter::new(41).into());
/// app.click("@Add");
/// assert!(app.exists("42"));
/// ```
///
/// A control cannot keep the mounted value after its scope ends.
///
/// ```compile_fail
/// use craft_ui::prelude::*;
/// struct Leaky;
/// impl ValueView for Leaky {
///     type Value = i32;
///     fn render(count: Bound<i32>) -> impl IntoView {
///         let _: Bound<'static, i32> = count;
///         div()
///     }
/// }
/// ```
pub trait ValueView: Sized + 'static {
    /// The editable value.
    type Value: Clone + PartialEq + 'static;

    /// Draw the control using the same place for reads and writes.
    fn render(value: Bound<Self::Value>) -> impl IntoView;

    /// Construct this control without allocating its local state until mount.
    fn new<'b>(value: impl IntoBinding<'b, Self::Value>)
        -> impl super::Component<'b> + Changes<'b, Value = Self::Value> + 'b
    {
        ValueComponent::<Self>(value.into_binding())
    }
}

struct ValueComponent<'b, V: ValueView>(Binding<'b, V::Value>);

controls! {
    { [V: ValueView] ValueComponent<V> => value(V::Value): 0 }
}

impl<'b, V: ValueView> super::Component<'b> for ValueComponent<'b, V> {
    fn view(self, cx: &mut Ui<'b>) -> impl IntoView<'b> {
        V::render(cx.place(self.0))
    }
}

mod projections;
pub use projections::{ReadBinding, WriteBinding};

/// A plain initial value, a writable place such as an input or a lens,
/// or an explicit [`Binding`]. Plain values are local to each mount.
/// Use [`Binding::own`] for an application-specific type without a conversion.
pub trait IntoBinding<'b, T: 'static> {
    /// This, as a binding the component reads and writes.
    fn into_binding(self) -> Binding<'b, T>;

    /// Observe a secondary property, such as `picker.open(open.observed(f))`.
    fn observed(self, f: impl Fn(&mut Ui<'b>, &T) + 'b) -> Binding<'b, T> where Self: Sized {
        self.into_binding().on_change(f)
    }
}

// A blanket impl for T would overlap the one for writable places. Cover
// the kit's value types, including containers of application-defined keys.
macro_rules! initial_values {
    ($($ty:ty),+ $(,)?) => {$(
        impl<'b> IntoBinding<'b, $ty> for $ty {
            fn into_binding(self) -> Binding<'b, $ty> { Binding::own(self) }
        }
    )+};
    (generic $($ty:ty),+ $(,)?) => {$(
        impl<'b, T: 'static> IntoBinding<'b, $ty> for $ty {
            fn into_binding(self) -> Binding<'b, $ty> { Binding::own(self) }
        }
    )+};
}

initial_values!(
    bool, char, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32, f64,
    String, &'static str, RichDocument, (f32, f32), crate::style::Hsla, crate::style::Rgba,
    crate::intl::Date, CalendarView, ChartWindow, DateTimeRange, PeriodSelection, crate::markdown::Selection, DockLayout,
);
initial_values!(generic Option<T>, Vec<T>, alloc::collections::BTreeSet<T>, Picked<T>);
#[cfg(feature = "diff")]
initial_values!(DiffMode);

impl<'b, const N: usize> IntoBinding<'b, [f32; N]> for [f32; N] {
    fn into_binding(self) -> Binding<'b, [f32; N]> { Binding::own(self) }
}

impl<'b> IntoBinding<'b, String> for &str {
    fn into_binding(self) -> Binding<'b, String> { Binding::own(String::from(self)) }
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
    /// it. Resolve the binding once when the component mounts.
    pub fn place<T: PartialEq + Clone + 'static>(&mut self, model: Binding<'b, T>) -> Bound<'b, T> {
        let cell = match model {
            Binding::Place(place) => return &**self.alloc(place),
            Binding::Own(start) => self.input(start),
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
        };
        self.alloc(cell)
    }

    /// A cell of this scope kept in step with `get`: the getter's changes
    /// come in, the component's writes go out through `set`, and if `set`
    /// refuses (the getter does not follow), the cell goes back to what
    /// the getter says. Whether it followed is asked once the write has
    /// settled: a getter that reads what the write changes through a rule
    /// or a list's row follows only then.
    fn split_place<T: PartialEq + Clone + 'static>(&mut self, get: &'b dyn Fn(&Ctx<'b>) -> T, set: &'b dyn Fn(&mut Ui<'b>, T)) -> super::Input<'b, T> {
        let now = get(self);
        let cell = self.input(now);
        // A unit key (e.g. in an unkeyed sidebar) has no edits to propagate.
        if core::mem::size_of::<T>() == 0 { return cell; }
        self.effect_value(move |cx| get(cx), move |cx, v| if cx[cell] != v { cx[cell] = v });
        let refused = self.handler(move |cx, _: &()| { let now = get(cx); if cx[cell] != now { cx[cell] = now; } });
        self.effect_value(move |cx| cx[cell].clone(), move |cx, v| {
            if get(cx) == v { return; }
            set(cx, v);
            crate::rx::after_settle(refused);
        });
        cell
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

/// Capture the window default at mount. A rule may follow a live
/// provider's direction, but cannot query the window graph directly.
pub(crate) fn rtl_reader() -> impl Fn() -> bool + Copy + 'static {
    let scope = crate::style::scoped_layout();
    let default = scope.is_none() && rtl_here();
    move || match scope {
        None => default,
        Some(scope) => {
            crate::strings::note_locale_read();
            scope.current().rules.dir == crate::style::Dir::Rtl
        }
    }
}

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

/// A transient state that ends on release or cancellation, even if the
/// pointer leaves the initiating element. The handler belongs to its owner.
#[derive(Clone, Copy)]
struct PressFlag<'b> {
    active: super::Input<'b, bool>,
    finish: super::HandlerId<()>,
}

impl<'b> PressFlag<'b> {
    fn new(cx: &mut Ui<'b>) -> Self {
        let active = cx.input(false);
        let finish = cx.handler(move |cx, _: &()| cx[active] = false);
        Self { active, finish }
    }

    fn within<'c>(self) -> PressFlag<'c> where 'b: 'c {
        PressFlag { active: self.active.within(), finish: self.finish }
    }

    fn begin(self, cx: &mut Ui<'b>) {
        if crate::events::after_pointer_press(self.finish) { cx[self.active] = true; }
    }
}

/// The row under a control that says what is wrong with it, or nothing.
///
/// A press that leaves a field can clear or raise its error, and a row
/// coming or going then would move the button being pressed out from under
/// the pointer: the release would land beside it and click nothing. So
/// while a pointer press is held the row keeps the room it had as the press
/// began: an error that cleared leaves it blank, one that came is shown once
/// the press ends.
pub(crate) fn error_row<'b>(
    cx: &mut Ui<'b>, error: impl Fn(&Ctx<'b>) -> Option<super::Text> + 'b,
    slot: Option<super::Input<'b, Option<crate::view::ElementRef>>>,
) -> View<'b> {
    let error = cx.derive(error);
    let press = PressFlag::new(cx);
    // The error whose room is kept (none: no row) during that press.
    let before = cx.input(None::<super::Text>);
    let last = cx.alloc(core::cell::RefCell::new(None::<Option<super::Text>>));
    cx.effect(move |cx| cx[error].clone(), move |cx, now| {
        let was = last.replace(Some(now.clone()));
        let Some(was) = was else { return };
        if was.is_some() == now.is_some() || cx[press.active] { return; }
        press.begin(cx);
        if cx[press.active] { cx[before] = was; }
    });
    crate::rx::show(move |cx| if cx[press.active] { cx[before].is_some() } else { cx[error].is_some() }).then_element(move |_| {
        let mut row = crate::rx::div().role(crate::a11y::Role::Text).live().text_sm().text_color(crate::theme::colors().danger)
            .inert(move |cx| cx[error].is_none())
            .style_with(move |cx, s| if cx[error].is_some() { s } else { s.invisible() })
            .child(crate::rx::text(move |cx| cx[error].clone().or_else(|| cx[before].clone()).unwrap_or_default()));
        if let Some(slot) = slot { row = row.node_ref(slot.within()); }
        row
    }).into()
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
    pub(crate) fn mark(&self, key: &K) {
        if let Some(id) = crate::events::current_press() { *self.0.borrow_mut() = Some((key.clone(), id)); }
        crate::events::press_worked();
    }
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
pub(crate) fn restyle(view: View<'_>, style: StyleRefinement) -> View<'_> {
    if style.is_empty() { view } else { view.styled_tops(&style) }
}

/// Build the group's controls under its disabled setting. When there is
/// no override the caller already has the right mounting context.
fn with_disabled<'b, V: IntoView<'b>>(
    cx: &mut Ui<'b>,
    disabled: Option<Prop<'b, bool>>,
    build: impl FnOnce(&mut Ui<'b>) -> V + 'b,
) -> View<'b> {
    match disabled {
        None => build(cx).into_view(),
        Some(Prop::Const(on)) => crate::env::provide(crate::env::Disabled, on, build),
        Some(Prop::Rule(rule)) => crate::env::provide_rule(crate::env::Disabled, rule, build),
    }
}

impl<'b> Ui<'b> {
    /// `given`, or a cell of this scope starting at `start`: a component's
    /// state, the app's when it bound it, else the component's own.
    pub(crate) fn bound_or<T: PartialEq + Clone + 'static>(&mut self, given: Option<Binding<'b, T>>, start: T) -> Bound<'b, T> {
        match given { Some(model) => self.place(model), None => { let cell = self.input(start); self.alloc(cell) } }
    }
}

type Change<'b, T> = Box<dyn Fn(&mut Ui<'b>, &T) + 'b>;

// Keep the concrete listener type available for patch dispatch. Each
// previous listener already owns its own dispatch point.
fn append_change<'b, T: ?Sized + 'static>(
    previous: Option<Change<'b, T>>,
    f: impl Fn(&mut Ui<'b>, &T) + 'b,
) -> Change<'b, T> {
    match previous {
        None => Box::new(move |cx, value| craft_planes::hot::call(|| f(cx, value))),
        Some(previous) => Box::new(move |cx, value| {
            previous(cx, value);
            craft_planes::hot::call(|| f(cx, value));
        }),
    }
}

mod selection;
pub use selection::{SelectionBinding, SelectionControl};
use selection::{ReadSelection, WriteSelection, observe_selection};

mod app_shell;
pub use app_shell::AppShell;
mod bars;
mod button;
mod date_field;
mod segmented_field;
mod calendar;
mod calendar_system;
mod carousel;
mod chart;
mod code_editor;
#[cfg(feature = "diff")]
mod diff_view;
mod color_area;
mod color_field;
mod color_name;
mod color_picker;
mod color_slider;
mod color_swatch;
mod color_wheel;
mod combobox;
mod command;
mod display;
mod dock;
mod drop_zone;
mod editable;
mod entry;
mod files;
mod forms;
mod grid;
mod layout;
mod list;
mod listbox;
mod live_announcer;
mod markdown;
mod menus;
mod overlays;
mod parts;
pub use parts::{HasLeading, HasTrailing, Decorated, HasParts, PartStyles, ThemedComponent};
mod patterns;
mod period;
mod pickers;
mod preview;
mod range_slider;
mod resizable;
mod rich;
mod scroll_area;
mod settings;
mod navigation;
pub use navigation::{Collection, Navigable, Searchable, Selectable};
mod sidebar;
mod table;
mod tag_group;
mod time_field;
mod title_bar;
mod tree;
mod virtual_layout;
pub use bars::*;
pub use button::*;
pub use calendar_system::{CalendarSystem, IcuCalendarSystem};
pub use calendar::{Calendar, CalendarDuration, CalendarSelectionAlignment, CalendarView, DatePicker, DateRange, DateTimeRange, DateValue};
pub use date_field::{DateField, DateFieldValue};
pub use carousel::Carousel;
pub use chart::{Chart, ChartScale, ChartWindow, Sankey};
pub use code_editor::{CodeEditor, highlighted, line_column};
#[cfg(feature = "diff")]
pub use diff_view::{DiffMode, DiffView};
pub use color_area::ColorArea;
pub use color_field::{ColorChannel, ColorField};
pub use color_name::{ColorNameMessage, ColorNamesGerman, color_name};
pub use color_picker::{ColorPicker, hex_code};
pub use color_slider::ColorSlider;
pub use color_swatch::{ColorSwatch, ColorSwatchPicker};
pub use color_wheel::ColorWheel;
pub use combobox::{Combobox, Unmatched};
pub use command::{Command, CommandPalette};
pub use display::*;
pub use dock::*;
pub use drop_zone::DropZone;
pub use editable::*;
pub use entry::*;
pub use files::*;
pub use forms::*;
pub use super::text_input::{Segment, TextInput, TokenField, selectable_text};
pub use grid::*;
pub use layout::*;
pub use list::List;
pub use listbox::{AutoFocus, Focus, GridList, ListSection, Listbox, Marks, OptionRow, SelectionValue};
pub use live_announcer::{LiveAnnouncer, LivePriority};
pub use markdown::Markdown;
pub use menus::*;
pub use overlays::*;
pub use patterns::*;
pub use period::*;
pub use pickers::*;
pub use preview::*;
pub use range_slider::RangeSlider;
pub use resizable::{SplitParts, IntoPanel, ResizeHandle, ResizablePart, Resizable, ResizablePanel, Split};
pub use rich::*;
pub use scroll_area::{ScrollArea, ScrollbarShow};
pub use settings::{Settings, SettingsGroup, SettingsItem, SettingsPage};
pub use sidebar::{Sidebar, SidebarEdge, SidebarGroup, SidebarItem, SidebarItems, SidebarPart, SidebarStyle, SidebarTrigger};
pub use tag_group::TagGroup;
pub use table::{Column, Columns, RowState, SortOrder, Table, TableCell, TableRows, TableTree};
pub use time_field::{HourCycle, Time, TimeField, TimePrecision};
pub use title_bar::TitleBar;
pub use virtual_layout::*;
pub use tree::{Tree, TreeItem, TreeNavigationState, TreeSection};

/// The kit's look for `C`.
pub(crate) fn kit_look<C: crate::recipe::Styleable>(options: &C::Options) -> Look where Kit: Recipe<C> { kit::<C>(options) }

fn kit<C: crate::recipe::Styleable>(options: &C::Options) -> Look where Kit: Recipe<C> {
    // The recipes installed above (`env::Looks`), layered over the kit's.
    crate::recipe::ambient_look::<C>(options)
}
