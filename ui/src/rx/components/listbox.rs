//! A listbox on the collection core (`docs/design/COLLECTIONS.md` §7):
//! items in sections, focus moved by React Aria's keys
//! ([`collection::on_key`]), a selection by its rules
//! ([`SelectionLogic`]), each option asking whether it is focused and
//! selected through `which` and `members`, so a move or a change runs
//! the rules of the rows it changes and no others.

use super::{Binding, Bound, Ctx, IntoBinding, SelectionBinding, SelectionControl, ReadSelection, Ui, View, WriteSelection, div, kit};
use crate::a11y::{Orientation, Role, State};
use crate::events::{Key, Modifiers};
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::looks::ListPart;
use crate::rx::collection::{self, Behavior, DisabledBehavior, Escape, ItemPress, KeyOptions, KeyState, Keyed, ListDelegate, Mode, Outline, Paging, Picked, Pointer, Press, SelectionLogic, Typeahead};
use crate::rx::{Input, Sub, Text};
use crate::style::{StyleRefinement, Styled};
use alloc::boxed::Box;
use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

/// The anchored surface used by option pickers. The picker owns focus and dismissal policy.
pub(super) fn popup_surface<'b>(
    anchor: Input<'b, Option<crate::view::ElementRef>>,
    width: f32,
    dismissed_by: Input<'b, Option<u64>>,
    close: impl Fn(&mut Ui<'b>) + 'b,
) -> crate::rx::Element<'b> {
    div().part(crate::name::Part::List)
        .look(&kit::<crate::looks::Surface>(&crate::looks::SurfaceKind::Listbox))
        .min_w(crate::style::px(width))
        .place(crate::rx::At::anchored(anchor, crate::graph::Placement::BottomStart).gap(crate::style::px(4.0)))
        .on(crate::rx::Dismiss, move |cx, _| {
            cx[dismissed_by] = crate::events::current_press();
            close(cx);
        })
}

/// A titled group of items.
#[derive(Clone, Debug, PartialEq)]
pub struct ListSection<T> {
    /// The heading over the items, if any.
    pub title: Option<Text>,
    /// The items, in order.
    pub items: Vec<T>,
}

impl<T> ListSection<T> {
    /// Items with no title.
    pub fn new(items: impl IntoIterator<Item = T>) -> Self { ListSection { title: None, items: items.into_iter().collect() } }
    /// Items under `title`.
    pub fn titled(title: impl Into<Text>, items: impl IntoIterator<Item = T>) -> Self { ListSection { title: Some(title.into()), items: items.into_iter().collect() } }
}

/// Where focus is while keys move it (React Aria's focus strategies).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    /// The focused option holds focus, and is the listbox's one tab stop
    /// (React Aria's default for a listbox).
    #[default]
    Roving,
    /// Focus stays on the listbox (or its search field) and the focused
    /// option is its active descendant (`aria-activedescendant`): a
    /// combobox's popup, a command palette.
    Virtual,
}

/// Which option takes focus as a listbox shows (React Aria's
/// `autoFocus`): a select's or menu's popup, opened from the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutoFocus {
    /// The focused option, else the first selected, else the first
    /// (`autoFocus: true`).
    #[default]
    Selected,
    /// The first option (`'first'`: Down on a closed select).
    First,
    /// The last option (`'last'`: Up on a closed select).
    Last,
}

/// How an option shows the selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Marks {
    /// Selected options are selected (`aria-selected`), React Aria's
    /// listbox.
    #[default]
    Selection,
    /// The focused option is the one selected, a cursor, and the
    /// selection is checks (`aria-checked`, a check before each): a list
    /// to pick from, and to check several in. A click moves the cursor
    /// (and the anchor a Shift extends from) and runs the action; Shift
    /// with a click extends; Space checks; Enter runs the action.
    Checks,
}

/// How the app keeps a collection's selection: one key
/// (`Option<K>`, one selection), or several (`Vec<K>` in the items'
/// order, `BTreeSet<K>`, or [`Picked<K>`], which keeps "all" as itself).
pub trait SelectionValue<K>: Clone + PartialEq + 'static {
    /// How many it holds.
    const MODE: Mode;
    /// The keys it holds.
    fn picked(&self) -> Picked<K>;
    /// The value holding `picked`, `all` being every item that can be
    /// selected, in order (for `All`, and for an order of its own).
    fn from_picked(picked: &Picked<K>, all: &dyn Fn() -> Vec<K>) -> Self;
}

impl<K: Ord + Clone + 'static> SelectionValue<K> for Option<K> {
    const MODE: Mode = Mode::Single;
    fn picked(&self) -> Picked<K> { self.iter().cloned().collect() }
    fn from_picked(picked: &Picked<K>, all: &dyn Fn() -> Vec<K>) -> Self {
        match picked {
            Picked::Keys(keys) => keys.iter().next().cloned(),
            Picked::All => all().into_iter().next(),
        }
    }
}

/// In the collection's order; selected keys no longer in that collection
/// come after its items.
impl<K: Ord + Clone + 'static> SelectionValue<K> for Vec<K> {
    const MODE: Mode = Mode::Multiple;
    fn picked(&self) -> Picked<K> { self.iter().cloned().collect() }
    fn from_picked(picked: &Picked<K>, all: &dyn Fn() -> Vec<K>) -> Self {
        match picked {
            Picked::All => all(),
            Picked::Keys(keys) => {
                let mut out: Vec<K> = all().into_iter().filter(|k| keys.contains(k)).collect();
                if out.len() < keys.len() {
                    let shown: BTreeSet<K> = out.iter().cloned().collect();
                    out.extend(keys.iter().filter(|k| !shown.contains(k)).cloned());
                }
                out
            }
        }
    }
}

impl<K: Ord + Clone + 'static> SelectionValue<K> for BTreeSet<K> {
    const MODE: Mode = Mode::Multiple;
    fn picked(&self) -> Picked<K> { Picked::Keys(self.clone()) }
    fn from_picked(picked: &Picked<K>, all: &dyn Fn() -> Vec<K>) -> Self {
        match picked { Picked::Keys(keys) => keys.clone(), Picked::All => all().into_iter().collect() }
    }
}

impl<K: Ord + Clone + 'static> SelectionValue<K> for Picked<K> {
    const MODE: Mode = Mode::Multiple;
    fn picked(&self) -> Picked<K> { self.clone() }
    fn from_picked(picked: &Picked<K>, _: &dyn Fn() -> Vec<K>) -> Self { picked.clone() }
}

/// An option's row as [`Listbox::option`] builds it: its scope and its
/// item's key. The row's scope is under the listbox's (`'b`), perhaps by
/// way of a section's (`'p`): `rx::outer(cx)` reads the listbox's cells.
pub struct OptionRow<'a, 'c, 'p, 'b, K: 'static> {
    /// The row's scope.
    pub cx: &'a mut Sub<'c, 'p>,
    /// Its item.
    pub key: K,
    /// The scopes' nesting: the row's in the section's in the listbox's.
    within: core::marker::PhantomData<(&'c &'p (), &'p &'b ())>,
    /// Its drag and drop states.
    states: crate::rx::drag::RowStates<'b, K>,
}

impl<'b, K: Ord + Clone + 'static> OptionRow<'_, '_, '_, 'b, K> {
    /// Whether it is being dragged, and whether a drag is over it to drop
    /// on it, for its content's rules to ask.
    pub fn states(&self) -> crate::rx::drag::RowStates<'b, K> { self.states.clone() }
}

type OptionFn<'b, K> = Box<dyn for<'a, 'c, 'p> Fn(OptionRow<'a, 'c, 'p, 'b, K>) -> View<'c> + 'b>;

/// A visible line of a windowed listbox.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Line<K> {
    Divider(usize),
    Title(usize),
    Item(K),
    /// The row that shows a page loading.
    Loader,
}

/// A listbox (React Aria's `ListBox`): options in sections, one or many
/// selected, focus moved by the arrows, Home and End, Page Up and Down
/// and typing, as React Aria moves it.
///
/// Items are keys (`K`, each once), from a rule that gives them in
/// sections ([`sections`](Self::sections)) or a fixed list
/// ([`items`](Self::items)); the text it is made with names each (what
/// typing finds, and the option's words unless [`option`](Self::option)
/// builds its row). The selection is the app's to keep
/// ([`selection`](Self::selection)): an `Option<K>` selects one, a
/// `Vec<K>`, `BTreeSet<K>` or `Picked<K>` several, as React Aria's
/// `selectionMode`; presses toggle or replace ([`behavior`](Self::behavior)).
/// An action ([`on_action`](Self::on_action)) runs on Enter, or on a
/// press that does not select.
///
/// Focus roves by default: the focused option holds focus, and is the
/// one tab stop. [`Focus::Virtual`] keeps focus on the listbox (or on its
/// search field, [`search`](Self::search)) and makes the focused option
/// its active descendant. A long list mounts only the options in view
/// ([`virtualized`](Self::virtualized)); its options then say their place
/// in the whole set.
pub struct Listbox<'b, K: 'static> {
    caps: crate::rx::Capabilities<'b>,
    sections: Box<dyn Fn(&Ctx<'b>) -> Vec<ListSection<K>> + 'b>,
    separate_sections: bool,
    text: Box<dyn Fn(&Ctx<'b>, &K) -> Text + 'b>,
    option_name: Option<Box<dyn Fn(&Ctx<'b>, &K) -> Text + 'b>>,
    option_href: Option<Box<dyn Fn(&K) -> Option<crate::url::Url<'b>> + 'b>>,
    option: Option<OptionFn<'b, K>>,
    disabled: Option<Box<dyn Fn(&Ctx<'b>, &K) -> bool + 'b>>,
    description: Option<Box<dyn Fn(&Ctx<'b>, &K) -> Option<Text> + 'b>>,
    checked: Option<Box<dyn Fn(&Ctx<'b>, &K) -> bool + 'b>>,
    focused: Binding<'b, Option<K>>,
    selection: SelectionBinding<'b, K>,
    focus: Focus,
    marks: Marks,
    escape: Escape,
    wrap: bool,
    typeahead: bool,
    select_on_focus: Option<bool>,
    orientation: Orientation,
    rtl: bool,
    page: Option<usize>,
    mac: Option<bool>,
    action: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    empty: Option<Text>,
    estimate: Option<f32>,
    query: Option<Binding<'b, String>>,
    matching: Option<Box<dyn Fn(&Ctx<'b>, &K, &str) -> bool + 'b>>,
    follow_search: bool,
    /// React Aria's autocomplete rules for the field's edits (see
    /// [`Listbox::autocomplete`]).
    autocomplete: bool,
    highlight_first_match: bool,
    auto_focus: Option<AutoFocus>,
    hover: bool,
    press_up: Option<bool>,
    pub(super) outside_field: bool,
    /// The options and the search field sit a step in from the listbox's
    /// edge (a select's popup, whose surface is the listbox's).
    pub(super) inset: bool,
    /// A provisional press before a popup commits on release.
    pub(super) preview: Option<super::PressFlag<'b>>,
    /// Runs after an option is pressed, or Enter or Space acts on the
    /// focused one, whatever that did to the selection: a select's popup
    /// closes.
    pub(super) pressed: Option<Box<dyn Fn(&mut Ui<'b>, &K) + 'b>>,
    /// The options' look in place of the kit's (a select's `style_part`).
    pub(super) option_look: Option<crate::recipe::Look>,
    placeholder: Text,
    pub(super) name: Option<Text>,
    labelled_by: Option<Input<'b, Option<crate::view::ElementRef>>>,
    pub(super) list_ref: Option<Input<'b, Option<crate::view::ElementRef>>>,
    pub(super) id: Option<crate::name::NameId>,
    dnd: Option<crate::rx::drag::DragAndDrop<'b, K>>,
    loading: Option<Box<dyn Fn(&Ctx<'b>) -> bool + 'b>>,
    load_more: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    /// Laid out in lines of this many items (a grid layout).
    lines: Option<usize>,
    /// A grid list's rows, when it is one ([`GridList`]).
    grid: Option<GridRows>,
    /// What it shows while empty, holding controls of its own.
    empty_view: Option<EmptyFn<'b>>,
    style: StyleRefinement,
}

/// What a listbox shows while it has no items, built when it shows.
type EmptyFn<'b> = Box<dyn for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b>;

/// How a [`GridList`]'s rows take focus and keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct GridRows {
    /// A checkbox in each row shows and toggles its selection.
    checkboxes: bool,
    /// Tab goes from a row into its controls (React Aria's
    /// `keyboardNavigationBehavior="tab"`); else only the arrows reach
    /// them, and Tab leaves the list.
    tab: bool,
    /// Focus coming to a row goes on to its first control (React Aria's
    /// `focusMode="child"`).
    child_focus: bool,
    /// Up and Down from a row's control move between rows even when Tab
    /// reaches the controls (React Aria's `allowsArrowNavigation`).
    arrows: bool,
    /// A mouse press selects as the button comes up, not down (React
    /// Aria's `shouldSelectOnPressUp`).
    press_up: bool,
    /// The grid itself takes focus on mount.
    auto_focus_root: bool,
}

impl<'b, K: 'static> crate::rx::DragPreview<'b> for Listbox<'b, K> {
    type Item = K;
    fn preview_slot(&mut self) -> &mut Option<crate::rx::drag::PreviewContent<'b, K>> {
        self.dnd.get_or_insert_with(Default::default).preview_slot()
    }
}

impl<K: 'static> Styled for Listbox<'_, K> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<K: Ord + Clone + core::fmt::Display + 'static> Listbox<'_, K> {
    /// A listbox naming its items by their `Display`.
    pub fn new() -> Self { Listbox::labeled(|_, k: &K| Text::data(alloc::format!("{k}"))) }
}

impl<'b, K: Ord + Clone + 'static> SelectionControl<'b> for Listbox<'b, K> {
    type Key = K;
    fn selection_slot(&mut self) -> &mut SelectionBinding<'b, K> { &mut self.selection }
}

impl<'b, K: Ord + Clone + 'static> Listbox<'b, K> {
    /// A listbox whose items `text` names, with no items yet and nothing
    /// selectable: give it [`items`](Self::items) or [`sections`](Self::sections),
    /// and a [`selection`](Self::selection).
    pub fn labeled<T: Into<Text>>(text: impl Fn(&Ctx<'b>, &K) -> T + 'b) -> Self {
        Listbox {
            caps: Default::default(),
            sections: Box::new(|_| Vec::new()),
            text: Box::new(move |cx, k| text(cx, k).into()),
            option_name: None,
            option_href: None,
            option: None,
            disabled: None,
            description: None,
            checked: None,
            focused: Binding::Own(None),
            selection: SelectionBinding::new(Mode::None),
            focus: Focus::Roving,
            marks: Marks::Selection,
            escape: Escape::Clear,
            wrap: false,
            typeahead: true,
            select_on_focus: None,
            orientation: Orientation::Vertical,
            rtl: false,
            page: None,
            mac: None,
            action: None,
            empty: None,
            estimate: None,
            query: None,
            matching: None,
            follow_search: false,
            autocomplete: false,
            highlight_first_match: true,
            auto_focus: None,
            hover: false,
            press_up: None,
            outside_field: false,
            separate_sections: false,
            inset: false,
            preview: None,
            pressed: None,
            option_look: None,
            placeholder: Text::from(crate::strings::KitMessage::Search),
            name: None,
            labelled_by: None,
            list_ref: None,
            id: None,
            dnd: None,
            loading: None,
            load_more: None,
            lines: None,
            grid: None,
            empty_view: None,
            style: StyleRefinement::default(),
        }
    }
    /// Options in a popup track the hovered row and expose their list to the trigger.
    pub(super) fn popup<T: Into<Text>>(list: Input<'b, Option<crate::view::ElementRef>>, text: impl Fn(&Ctx<'b>, &K) -> T + 'b) -> Self {
        let mut options = Self::labeled(text).focus_on_hover();
        options.list_ref = Some(list);
        options
    }
    crate::rx::drag::dnd_builders!(dnd);
    /// Loading while `f` holds: a row says so after the options, the
    /// listbox is busy (`aria-busy`), and no empty state shows.
    pub fn loading(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.loading = Some(Box::new(f)); self }
    /// Runs `f` as a windowed listbox ([`virtualized`](Self::virtualized))
    /// scrolls near its end (React Aria's `onLoadMore`), again after each
    /// page that lands while it is there. A listbox without a window shows
    /// what has loaded and asks for no more.
    pub fn on_load_more(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self { self.load_more = Some(Box::new(f)); self }
    /// Its items from `items`, a page at a time: loading while a page
    /// loads, the next page asked for near the end.
    pub fn load<C: Clone + PartialEq + 'static>(mut self, items: &'b crate::rx::AsyncItems<'b, K, C>) -> Self {
        self.sections = Box::new(move |cx| alloc::vec![ListSection::new(items.get(cx).clone())]);
        self.loading = Some(Box::new(move |cx| items.is_loading(cx)));
        self.load_more = Some(Box::new(move |cx| items.load_more(cx)));
        self
    }
    /// Its items, in one untitled section.
    pub fn items(mut self, items: impl IntoIterator<Item = K>) -> Self {
        let items: Vec<K> = items.into_iter().collect();
        self.sections = Box::new(move |_| alloc::vec![ListSection::new(items.clone())]);
        self
    }
    /// Name items directly from their keys, for both rendering and search.
    pub fn label_by<T: Into<Text>>(mut self, label: impl Fn(&K) -> T + 'b) -> Self {
        self.text = Box::new(move |_, key| label(key).into());
        self
    }
    /// Its items in sections, following cells. A section with no items
    /// shows nothing, not even its title.
    pub fn sections(mut self, f: impl Fn(&Ctx<'b>) -> Vec<ListSection<K>> + 'b) -> Self { self.sections = Box::new(f); self }
    /// Draws a decorative divider between adjacent nonempty sections.
    pub fn separate_sections(mut self) -> Self { self.separate_sections = true; self }
    /// The visible element that names the listbox. When it is unavailable,
    /// the listbox uses its own name.
    pub fn labelled_by_ref(mut self, target: Input<'b, Option<crate::view::ElementRef>>) -> Self { self.labelled_by = Some(target); self }
    /// Builds each option's content (its role, states and presses are the
    /// listbox's): an icon, a description, a shortcut beside its text.
    /// The option is named by its text, not by all its content says.
    /// Each row is built for its key, not shared as a template
    /// (`docs/design/COLLECTIONS.md` §9).
    pub fn option(mut self, f: impl for<'a, 'c, 'p> Fn(OptionRow<'a, 'c, 'p, 'b, K>) -> View<'c> + 'b) -> Self { self.option = Some(Box::new(f)); self }
    /// Gives each option a name for assistive technology. Its visible text
    /// still supplies its search and typeahead text.
    pub fn option_label(mut self, name: impl Fn(&Ctx<'b>, &K) -> Text + 'b) -> Self { self.option_name = Some(Box::new(name)); self }
    /// Turns options with a destination into links while keeping their option
    /// role. They navigate directly, or select on Space or single click and
    /// navigate on Enter or double click in replace mode.
    pub fn option_href(mut self, href: impl Fn(&K) -> Option<crate::url::Url<'b>> + 'b) -> Self { self.option_href = Some(Box::new(href)); self }
    /// What assistive technology reads after an option's name, where `f`
    /// gives something (`aria-description`): a line under its text.
    pub fn description(mut self, f: impl Fn(&Ctx<'b>, &K) -> Option<Text> + 'b) -> Self { self.description = Some(Box::new(f)); self }
    /// With [`Marks::Checks`] and no selection, a check before the items
    /// `f` holds checked (a setting that is on).
    pub fn checked(mut self, f: impl Fn(&Ctx<'b>, &K) -> bool + 'b) -> Self { self.checked = Some(Box::new(f)); self }
    /// Items `f` holds disabled: never selected and, as the disabled
    /// behavior says, passed over by the keys ([`DisabledBehavior::All`],
    /// the default) or focused and acted on still.
    pub fn disabled(mut self, f: impl Fn(&Ctx<'b>, &K) -> bool + 'b) -> Self { self.disabled = Some(Box::new(f)); self }
    /// What a disabled item may still do.
    pub fn disabled_behavior(self, behavior: DisabledBehavior) -> Self { SelectionControl::disabled_behavior(self, behavior) }
    /// The focused item, kept where the app says.
    pub fn focused(mut self, key: impl IntoBinding<'b, Option<K>>) -> Self { self.focused = key.into_binding(); self }
    /// The selection, kept where the app says: `Option<K>` selects one,
    /// `Vec<K>`, `BTreeSet<K>` or `Picked<K>` several.
    pub fn selection<S: SelectionValue<K>>(self, value: impl IntoBinding<'b, S>) -> Self {
        SelectionControl::selection(self, value)
    }
    /// How many can be selected: by default as the selection's type says.
    pub fn mode(mut self, mode: Mode) -> Self { self.selection.logic.mode = mode; self }
    /// What a press does in a multiple selection: toggle (the default) or
    /// replace.
    pub fn behavior(self, behavior: Behavior) -> Self { SelectionControl::behavior(self, behavior) }
    /// The last item can not be taken out of the selection.
    pub fn disallow_empty(self) -> Self { SelectionControl::disallow_empty(self) }
    /// Where focus is while the keys move it ([`Focus::Roving`] by default).
    pub fn focus(mut self, focus: Focus) -> Self { self.focus = focus; self }
    /// How an option shows the selection.
    pub fn marks(mut self, marks: Marks) -> Self { self.marks = marks; self }
    /// What Escape does ([`Escape::Clear`] by default).
    pub fn escape(mut self, escape: Escape) -> Self { self.escape = escape; self }
    /// The arrows go round past either end (React Aria's `shouldFocusWrap`).
    pub fn wrap(mut self) -> Self { self.wrap = true; self }
    /// Typing letters does not search.
    pub fn no_typeahead(mut self) -> Self { self.typeahead = false; self }
    /// Whether focus moving selects (by default when presses replace).
    pub fn select_on_focus(mut self, on: bool) -> Self { self.select_on_focus = Some(on); self }
    /// Which way the options run: horizontal takes Left and Right too.
    pub fn orientation(mut self, orientation: Orientation) -> Self { self.orientation = orientation; self }
    /// A horizontal listbox laid out right to left: Left moves on.
    pub fn rtl(mut self, rtl: bool) -> Self { self.rtl = rtl; self }
    /// Page Up and Down move `rows` items; by default a windowed listbox
    /// pages by its viewport and any other goes to the ends.
    pub fn page_size(mut self, rows: usize) -> Self { self.page = Some(rows); self }
    /// Takes modifiers as a Mac does (`true`: Command selects all,
    /// Option moves focus alone) or as Windows and Linux do (`false`:
    /// Control for both), whatever the platform says
    /// ([`platform::primary_is_command`](crate::platform::primary_is_command)).
    pub fn mac_keys(mut self, on: bool) -> Self { self.mac = Some(on); self }
    /// Runs `f` with an item acted on: Enter on it, or a press that does
    /// not select it (React Aria's `onAction`).
    pub fn on_action(mut self, f: impl Fn(&mut Ui<'b>, &K) + 'b) -> Self { self.action = Some(Box::new(f)); self }
    /// What it says, as a status assistive technology reads out, while it
    /// has no items (React Aria's `renderEmptyState`).
    pub fn empty(mut self, text: impl Into<Text>) -> Self { self.empty = Some(text.into()); self }
    /// Only the options in view mount, each `estimate` tall until
    /// measured. Give the listbox a height.
    pub fn virtualized(mut self, estimate: f32) -> Self { self.estimate = Some(estimate); self }
    /// A search field over it, its query kept where the app says: it keeps
    /// the items whose text contains the query, ignoring case and accents
    /// (or as [`matching`](Self::matching) says), and holds focus while
    /// the arrows move the active descendant.
    pub fn search(mut self, query: impl IntoBinding<'b, String>) -> Self { self.query = Some(query.into_binding()); self.focus = Focus::Virtual; self }
    /// Whether an item matches a search query (not empty): by default its
    /// text contains it, folded ([`crate::intl::fold`]).
    pub fn matching(mut self, f: impl Fn(&Ctx<'b>, &K, &str) -> bool + 'b) -> Self { self.matching = Some(Box::new(f)); self }
    /// Each search (and the first showing) focuses its first match.
    pub fn follow_search(mut self) -> Self { self.follow_search = true; self }
    /// A search that follows its field as React Aria's `Autocomplete` does:
    /// typing on highlights the first match, while a deletion or a
    /// replacement takes the highlight off until an arrow brings it back,
    /// and so does a move of the field's caret (Left, Right), after which
    /// Up or Down go on from the option it left.
    pub fn autocomplete(mut self) -> Self { self.follow_search = true; self.autocomplete = true; self }
    /// Whether typing into an autocomplete highlights the first match.
    /// Arrow navigation still works when automatic highlighting is off.
    pub fn highlight_first_match(mut self, on: bool) -> Self { self.highlight_first_match = on; self }
    /// An option takes focus as the listbox shows (React Aria's
    /// `autoFocus`): the focused or first selected one, or the first or
    /// last.
    pub fn auto_focus(mut self, at: AutoFocus) -> Self { self.auto_focus = Some(at); self }
    /// The pointer over an option focuses it (React Aria's
    /// `shouldFocusOnHover`): the keys go on from where it left focus, as
    /// in a select's or combobox's popup.
    pub fn focus_on_hover(mut self) -> Self { self.hover = true; self }
    /// Select on a completed pointer press when `on` is true. A plain listbox
    /// selects on mouse down by default.
    pub fn select_on_press_up(mut self, on: bool) -> Self { self.press_up = Some(on); self }
    /// What the search field shows while empty (`Search…` by default).
    pub fn placeholder(mut self, text: impl Into<Text>) -> Self { self.placeholder = text.into(); self }
    /// Laid out in lines of `n` items, a grid (React Aria's `layout="grid"`):
    /// rows of `n` across, whose arrows move in two dimensions (columns of
    /// `n` down, with [`Orientation::Horizontal`]).
    pub fn grid_layout(mut self, n: usize) -> Self { self.lines = (n > 1).then_some(n); self }
    /// What it shows while it has no items, controls and all (React
    /// Aria's `renderEmptyState` with links or a field): Tab reaches its
    /// controls, not the empty listbox.
    pub fn empty_view(mut self, f: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> Self { self.empty_view = Some(Box::new(f)); self }
}

capabilities!([K: Ord + Clone + 'static] Listbox<K>, caps => Focusable, Scrollable);

impl<'b, K: Ord + Clone + 'static> crate::rx::Component<'b> for Listbox<'b, K> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let mut listbox = self;
        let style = core::mem::take(&mut listbox.style);
        super::restyle(build(cx, listbox).into(), style)
    }
}


controls! {
    { [K: Ord + Clone + 'static] Listbox<K> => id: id; label: name }
}

/// A grid list (React Aria's `GridList`): a list whose rows hold controls
/// of their own (buttons, fields, a checkbox for the selection), each row
/// a `row` with one `gridcell` in a `grid`. Focus and the selection go as
/// in a [`Listbox`], from row to row; the arrows across a row go round
/// its controls and the row (or, with [`tab_keys`](Self::tab_keys), a
/// [`grid_layout`](Self::grid_layout) or a horizontal list, Tab goes from
/// the row into its controls and on out of the list).
pub struct GridList<'b, K: 'static> {
    list: Listbox<'b, K>,
}

impl<'b, K: 'static> crate::rx::DragPreview<'b> for GridList<'b, K> {
    type Item = K;
    fn preview_slot(&mut self) -> &mut Option<crate::rx::drag::PreviewContent<'b, K>> {
        self.list.dnd.get_or_insert_with(Default::default).preview_slot()
    }
}

impl<K: Ord + Clone + core::fmt::Display + 'static> GridList<'_, K> {
    /// A grid list naming its items by their `Display`.
    pub fn new() -> Self { GridList::labeled(|_, k: &K| Text::data(alloc::format!("{k}"))) }
}

/// Builders passed on to the list.
macro_rules! forward {
    ($($(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*);)*) => {
        $( $(#[$doc])* pub fn $name(self, $($arg: $ty),*) -> Self { GridList { list: self.list.$name($($arg),*) } } )*
    };
}

impl<'b, K: Ord + Clone + 'static> SelectionControl<'b> for GridList<'b, K> {
    type Key = K;
    fn selection_slot(&mut self) -> &mut SelectionBinding<'b, K> { &mut self.list.selection }
}

impl<'b, K: Ord + Clone + 'static> GridList<'b, K> {
    /// A grid list whose rows `text` names (what typing finds, and each
    /// row's name), with no rows yet.
    pub fn labeled<T: Into<Text>>(text: impl Fn(&Ctx<'b>, &K) -> T + 'b) -> Self {
        let mut list = Listbox::labeled(text);
        list.grid = Some(GridRows::default());
        GridList { list }
    }
    fn rows(mut self, f: impl FnOnce(&mut GridRows)) -> Self { if let Some(g) = &mut self.list.grid { f(g); } self }
    /// A checkbox in each row shows its selection and toggles it, whatever
    /// a press on the row does.
    pub fn checkboxes(self) -> Self { self.rows(|g| g.checkboxes = true) }
    /// Tab goes from the focused row into its controls, and from the last
    /// out of the list (React Aria's `keyboardNavigationBehavior="tab"`);
    /// the arrows move between rows only.
    pub fn tab_keys(self) -> Self { self.rows(|g| g.tab = true) }
    /// Focus coming to a row goes on to its first control (React Aria's
    /// `focusMode="child"`).
    pub fn child_focus(self) -> Self { self.rows(|g| g.child_focus = true) }
    /// With [`tab_keys`](Self::tab_keys), Up and Down from a row's control
    /// still move between rows (React Aria's `allowsArrowNavigation`).
    pub fn arrows_from_controls(self) -> Self { self.rows(|g| g.arrows = true) }
    /// A mouse press selects as the button comes up, not as it goes down
    /// (React Aria's `shouldSelectOnPressUp`).
    pub fn select_on_press_up(self) -> Self { self.rows(|g| g.press_up = true) }
    /// Focus the grid itself when it mounts, leaving its rows unselected.
    pub fn auto_focus_root(mut self) -> Self {
        self.list.auto_focus = None;
        self.rows(|g| g.auto_focus_root = true)
    }
    /// Focus a row when the grid mounts.
    pub fn auto_focus(mut self, at: AutoFocus) -> Self {
        self.list.auto_focus = Some(at);
        self.rows(|g| g.auto_focus_root = false)
    }
    /// Builds each row's content beside its checkbox: its text, and its
    /// controls.
    pub fn row(self, f: impl for<'a, 'c, 'p> Fn(OptionRow<'a, 'c, 'p, 'b, K>) -> View<'c> + 'b) -> Self { GridList { list: self.list.option(f) } }
    /// A destination for rows that also navigate on activation.
    pub fn row_href(self, href: impl Fn(&K) -> Option<crate::url::Url<'b>> + 'b) -> Self { GridList { list: self.list.option_href(href) } }
    /// The selection, kept where the app says ([`Listbox::selection`]).
    pub fn selection<S: SelectionValue<K>>(self, value: impl IntoBinding<'b, S>) -> Self { SelectionControl::selection(self, value) }
    /// Its rows' drag and drop.
    pub fn drag_and_drop(mut self, config: crate::rx::drag::DragAndDrop<'b, K>) -> Self { config.install(&mut self.list.dnd); self }
    /// Name rows directly from their keys, for both rendering and search.
    pub fn label_by<T: Into<Text>>(self, label: impl Fn(&K) -> T + 'b) -> Self {
        Self { list: self.list.label_by(label) }
    }
    forward! {
        /// Bind a search field in the grid. Empty sections disappear while filtering.
        search(query: impl IntoBinding<'b, String>);
        /// Choose a custom search predicate.
        matching(f: impl Fn(&Ctx<'b>, &K, &str) -> bool + 'b);
        /// Its rows, in one untitled section.
        items(items: Vec<K>);
        /// Its rows in sections (each a `rowgroup` named by its title).
        sections(f: impl Fn(&Ctx<'b>) -> Vec<ListSection<K>> + 'b);
        /// Rows `f` holds disabled.
        disabled(f: impl Fn(&Ctx<'b>, &K) -> bool + 'b);
        /// What a disabled row may still do.
        disabled_behavior(behavior: DisabledBehavior);
        /// What assistive technology reads after a row's name.
        description(f: impl Fn(&Ctx<'b>, &K) -> Option<Text> + 'b);
        /// The focused row, kept where the app says.
        focused(key: impl IntoBinding<'b, Option<K>>);
        /// How many can be selected.
        mode(mode: Mode);
        /// What a press does in a multiple selection.
        behavior(behavior: Behavior);
        /// The last row can not be taken out of the selection.
        disallow_empty();
        /// What Escape does.
        escape(escape: Escape);
        /// The arrows go round past either end.
        wrap();
        /// Typing letters does not search.
        no_typeahead();
        /// Which way the rows run.
        orientation(orientation: Orientation);
        /// Laid out right to left: Left and Right swap.
        rtl(rtl: bool);
        /// Page Up and Down move this many rows.
        page_size(rows: usize);
        /// Takes modifiers as a Mac does, or not.
        mac_keys(on: bool);
        /// Runs `f` with a row acted on (React Aria's `onAction`).
        on_action(f: impl Fn(&mut Ui<'b>, &K) + 'b);
        /// What it says while it has no rows.
        empty(text: impl Into<Text>);
        /// Only the rows in view mount, each `estimate` tall until
        /// measured; each says its place among the rows.
        virtualized(estimate: f32);
        /// Laid out in lines of `n` rows, a grid.
        grid_layout(n: usize);
        /// Loading while `f` holds.
        loading(f: impl Fn(&Ctx<'b>) -> bool + 'b);
        /// Runs `f` as a windowed list scrolls near its end.
        on_load_more(f: impl Fn(&mut Ui<'b>) + 'b);
    }
    /// Whether focus moving selects.
    pub fn select_on_focus(self, on: bool) -> Self { GridList { list: self.list.select_on_focus(on) } }
    /// What it shows while it has no rows, controls and all.
    pub fn empty_view(self, f: impl for<'c> Fn(&mut Sub<'c, 'b>) -> View<'c> + 'b) -> Self { GridList { list: self.list.empty_view(f) } }
}

impl<K: 'static> Styled for GridList<'_, K> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.list.style }
}

capabilities!([K: Ord + Clone + 'static] GridList<K>, list.caps => Focusable, Scrollable);

impl<'b, K: Ord + Clone + 'static> crate::rx::Component<'b> for GridList<'b, K> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        crate::rx::Component::view(self.list, cx)
    }
}


controls! {
    { [K: Ord + Clone + 'static] GridList<K> => id: list.id; label: list.name }
}

/// The listbox, in its scope.
fn build<'b, K: Ord + Clone + 'static>(cx: &mut Ui<'b>, listbox: Listbox<'b, K>) -> crate::rx::Element<'b> {
    let Listbox { mut caps, sections, separate_sections, text, option_name, option_href, option, disabled, description, checked, focused, selection: SelectionBinding { value: selection, change, logic }, focus, marks, escape, wrap, typeahead, select_on_focus, orientation, rtl, page, mac, action, empty, estimate, query, matching, follow_search, autocomplete, highlight_first_match, auto_focus, hover, press_up, outside_field, inset, preview, pressed, option_look: own_option_look, placeholder, name, labelled_by, list_ref, id, dnd, loading, load_more, lines, grid, empty_view, style: _ } = listbox;
    let auto_focus = if caps.take_autofocus() { auto_focus.or(Some(AutoFocus::Selected)) } else { auto_focus };
    let loading: Option<&'b dyn Fn(&Ctx<'b>) -> bool> = match loading { Some(f) => Some(&**cx.alloc(f)), None => None };
    let load_more: Option<&'b dyn Fn(&mut Ui<'b>)> = match load_more { Some(f) => Some(&**cx.alloc(f)), None => None };
    let pressed: Option<&'b dyn Fn(&mut Ui<'b>, &K)> = match pressed { Some(f) => Some(&**cx.alloc(f)), None => None };
    let text: &'b dyn Fn(&Ctx<'b>, &K) -> Text = cx.alloc(text);
    let option_name: Option<&'b dyn Fn(&Ctx<'b>, &K) -> Text> = option_name.map(|f| &**cx.alloc(f));
    let option_href: Option<&'b dyn Fn(&K) -> Option<crate::url::Url<'b>>> = match option_href { Some(f) => Some(&**cx.alloc(f)), None => None };
    let off: &'b dyn Fn(&Ctx<'b>, &K) -> bool = match disabled { Some(f) => &**cx.alloc(f), None => &|_: &Ctx<'b>, _: &K| false };
    let checked: Option<&'b dyn Fn(&Ctx<'b>, &K) -> bool> = match checked { Some(f) => Some(&**cx.alloc(f)), None => None };
    let description: Option<&'b dyn Fn(&Ctx<'b>, &K) -> Option<Text>> = match description { Some(f) => Some(&**cx.alloc(f)), None => None };
    let option: Option<&'b OptionFn<'b, K>> = match option { Some(f) => Some(&*cx.alloc(f)), None => None };
    let action: Option<&'b dyn Fn(&mut Ui<'b>, &K)> = match action { Some(f) => Some(&**cx.alloc(f)), None => None };
    let is_link = move |k: &K| option_href.and_then(|href| href(k)).is_some();
    let activate = move |cx: &mut Ui<'b>, k: &K| {
        if let Some(href) = option_href.and_then(|href| href(k)) { crate::platform::platform().open_url(&href); }
        if let Some(action) = action { action(cx, k); }
    };
    let query: Option<Bound<'b, String>> = query.map(|q| cx.place(q));
    let matching: Option<&'b dyn Fn(&Ctx<'b>, &K, &str) -> bool> = match matching { Some(f) => Some(&**cx.alloc(f)), None => None };
    let focused: Bound<'b, Option<K>> = cx.place(focused);
    let empty_view: Option<&'b EmptyFn<'b>> = match empty_view { Some(f) => Some(&*cx.alloc(f)), None => None };
    // A grid list's rows: whether Tab reaches the focused row's controls
    // (asked for, or the arrows all move between rows: a grid layout, a
    // horizontal list), and else Left and Right go round them.
    let tabs = grid.is_some_and(|g| g.tab || lines.is_some() || orientation == Orientation::Horizontal);
    let virtual_focus = focus == Focus::Virtual;
    let press_up = grid.map_or_else(|| press_up.unwrap_or(outside_field || autocomplete), |g| g.press_up);
    let mac = mac.unwrap_or_else(crate::platform::primary_is_command);
    let disabled_behavior = logic.disabled_behavior;
    let explicit_focus_selection = select_on_focus == Some(true);
    let select_on_focus = select_on_focus.unwrap_or(logic.behavior == Behavior::Replace);
    let has_drag_zone = dnd.is_some();
    let draggable = dnd.as_ref().is_some_and(|drag| drag.drags);
    let toggle_links = logic.behavior == Behavior::Toggle;
    let can_select = move |cx: &Ctx<'b>, k: &K| !off(cx, k) && !(grid.is_none() && toggle_links && is_link(k));
    let can_act = move |cx: &Ctx<'b>, k: &K| (is_link(k) || action.is_some()) && !(disabled_behavior == DisabledBehavior::All && off(cx, k));
    let checks = marks == Marks::Checks;
    let mode = logic.mode;
    let touch_actions = move |cx: &Ctx<'b>| {
        grid.is_none() && draggable && !checks && mode == Mode::Multiple && action.is_some()
            && crate::env::get(cx, crate::env::AssistiveTouchDrag)
    };
    let logic: &'b RefCell<SelectionLogic<K>> = cx.alloc(RefCell::new(logic));
    let search: &'b RefCell<Typeahead<K>> = cx.alloc(RefCell::new(Typeahead::new()));
    // Keep the source separate for select-all. Only the shown items take
    // part in keyboard navigation and Shift selection ranges.
    let source = cx.derive(move |cx| sections(cx));
    let shown = cx.derive(move |cx| {
        let q = query.map_or("", |q| cx[q].trim());
        let search = super::navigation::Search::new(cx, q);
        let keeps = |k: &K| q.is_empty() || match matching {
            Some(f) => f(cx, k, q),
            None => search.matches_label(&text(cx, k)),
        };
        cx[source].iter()
            .map(|s| ListSection { title: s.title.clone(), items: s.items.iter().filter(|k| keeps(k)).cloned().collect() })
            .filter(|s| !s.items.is_empty())
            .collect::<Vec<_>>()
    });
    // The items as the keys see them: each section a group, its items
    // ranked by their place in it.
    let outline = cx.derive(move |cx| {
        let mut o: Outline<K, usize, usize> = Outline::new();
        for (g, s) in cx[shown].iter().enumerate() {
            for (r, k) in s.items.iter().enumerate() { o.insert(k.clone(), g, r); }
        }
        o
    });
    let selectable = move |cx: &Ctx<'b>, k: &K| cx[outline].contains(k) && can_select(cx, k);
    let all: &'b dyn Fn(&Ctx<'b>) -> Vec<K> = cx.alloc(move |cx: &Ctx<'b>| {
        cx[source].iter().flat_map(|section| section.items.iter()).filter(|k| can_select(cx, k)).cloned().collect()
    });
    let (read, write): (ReadSelection<'b, K>, WriteSelection<'b, K>) = match selection {
        Some(place) => place(cx, change, all),
        None => {
            let own = cx.place(super::observe_selection(Binding::own(Picked::<K>::none()), change));
            (cx.alloc(move |cx: &Ctx<'b>| cx[own].clone()), cx.alloc(move |cx: &mut Ui<'b>, p: &Picked<K>| if cx[own] != *p { cx[own] = p.clone() }))
        }
    };
    // Each option asks of these alone: a move reruns two options, a
    // change of the selection those whose answer flips.
    let which = cx.which(move |cx| cx[focused].clone());
    let members = cx.members(move |cx| read(cx));
    // Where Tab enters the options while focus roves: the focused item,
    // else the first selected, else the first usable (React Aria's
    // `onFocus` of the collection).
    let entry_of = move |cx: &Ctx<'b>| {
        let o = &cx[outline];
        if let Some(k) = cx[focused].as_ref().filter(|k| o.contains(k)) { return Some(k.clone()); }
        let picked = read(cx);
        let keys = || (0..o.len()).filter_map(|i| o.key_at(i));
        let first = keys().find(|k| mode != Mode::None && !off(cx, k) && picked.has(k, |_| true))
            .or_else(|| keys().find(|k| disabled_behavior == DisabledBehavior::Selection || !off(cx, k)));
        first.cloned()
    };
    let entry = cx.which(entry_of);
    // A key moved focus while focus roves: the option it went to takes it
    // (an effect of the row's, once it is mounted).
    let steer: &'b Cell<bool> = cx.alloc(Cell::new(false));
    let last_press: &'b RefCell<Option<(K, f64)>> = cx.alloc(RefCell::new(None));
    // The item focus selected as a press began (focus comes on the
    // pointer's down): the press that follows has selected it already,
    // and does not take it out again.
    let focus_picked: &'b RefCell<Option<K>> = cx.alloc(RefCell::new(None));
    let this = cx.this();
    let handle: &'b Cell<Option<crate::rx::ListHandle<'b, Line<K>>>> = cx.alloc(Cell::new(None));

    // With a search field: the option a move of its caret (Left, Right)
    // took the highlight off, for the next Up or Down to go on from.
    let caret = query.filter(|_| autocomplete).map(|_| cx.input(0usize));
    let paste_revision = cx.input(0usize);
    let announcement = (autocomplete && virtual_focus).then(|| cx.input(false));
    let announcement_revision = &*cx.alloc(Cell::new(0usize));
    let announce_now = move |cx: &mut Ui<'b>| {
        if let Some(announcement) = announcement {
            announcement_revision.set(announcement_revision.get().wrapping_add(1));
            if cx[announcement] { cx[announcement] = false; }
        }
    };
    let parked: &'b RefCell<Option<K>> = cx.alloc(RefCell::new(None));
    if let (Some(q), Some(caret)) = (query, caret) {
        // The caret moved and the text did not: the highlight goes, so the
        // field's text is what is read (React Aria's), kept for the arrows.
        let last: &'b RefCell<Option<String>> = cx.alloc(RefCell::new(None));
        cx.effect(move |cx| (cx[caret], cx[q].clone()), move |cx, (_, text)| {
            let same = last.borrow().as_ref() == Some(&text);
            *last.borrow_mut() = Some(text);
            if !same { *parked.borrow_mut() = None; return; }
            if let Some(k) = cx[focused].clone() { *parked.borrow_mut() = Some(k); cx[focused] = None; }
        });
    }

    // A searchable list can follow its first match. An autocomplete
    // does so only after a typed edit and leaves time for the screen
    // reader to announce the inserted text before announcing the option.
    if follow_search && (!autocomplete || virtual_focus) {
        let edit = &*cx.alloc(RefCell::new((None::<String>, 0usize, false)));
        cx.effect(move |cx| {
            let off = |k: &K| off(cx, k);
            let first = collection::Delegate::first(&ListDelegate::new(&cx[outline]).disabled(&off, disabled_behavior));
            (first, query.map(|q| cx[q].clone()), cx[paste_revision], loading.is_some_and(|f| f(cx)))
        }, move |cx, (first, text, pastes, waiting)| {
            let forward_typing = {
                let mut edit = edit.borrow_mut();
                if edit.0 != text || edit.1 != pastes {
                    let forward = match (&edit.0, &text) {
                        (Some(was), Some(now)) => !now.is_empty() && now.starts_with(was.as_str()),
                        _ => false,
                    };
                    let pasted = edit.1 != pastes;
                    *edit = (text, pastes, forward && !pasted);
                }
                edit.2
            };
            let can_highlight = !autocomplete || (highlight_first_match && forward_typing && !waiting);
            let first = if can_highlight { first } else { None };
            if cx[focused] != first { cx[focused] = first.clone(); }
            announce_now(cx);
            if first.is_some() && let Some(announcement) = announcement {
                let revision = announcement_revision.get();
                cx[announcement] = true;
                cx.task(async { crate::tasks::sleep(240.0).await; }, move |cx, ()| {
                    if announcement_revision.get() == revision { cx[announcement] = false; }
                });
            }
            if select_on_focus && mode != Mode::None && let Some(k) = first {
                let mut picked = read(cx);
                logic.borrow_mut().replace(&mut picked, &k, |k| selectable(cx, k));
                write(cx, &picked);
            }
        });
    }

    // Moves DOM focus to `k`'s option, while focus roves.
    let rove = move |cx: &mut Ui<'b>, k: &K| {
        if virtual_focus { return; }
        match handle.get() {
            Some(h) => { h.focus(cx, &Line::Item(k.clone())); }
            None => steer.set(true),
        }
    };

    // The first usable item from either end; the last selected one.
    let usable_end = move |cx: &Ctx<'b>, last: bool| {
        let off = |k: &K| off(cx, k);
        let d = ListDelegate::new(&cx[outline]).disabled(&off, disabled_behavior);
        if last { collection::Delegate::last(&d) } else { collection::Delegate::first(&d) }
    };
    let last_selected = move |cx: &Ctx<'b>| {
        if mode == Mode::None { return None; }
        let o = &cx[outline];
        let picked = read(cx);
        (0..o.len()).rev().filter_map(|i| o.key_at(i)).find(|k| !off(cx, k) && picked.has(k, |_| true)).cloned()
    };

    // An option takes focus as the listbox shows, once its items are there.
    if let Some(at) = auto_focus {
        let done: &'b Cell<bool> = cx.alloc(Cell::new(false));
        cx.effect(move |cx| if done.get() { None } else {
            match at {
                AutoFocus::Selected => entry_of(cx),
                // A selected option first, as React Aria's `autoFocus`.
                AutoFocus::First => entry_of(cx).filter(|k| read(cx).has(k, |_| true)).or_else(|| usable_end(cx, false)),
                AutoFocus::Last => last_selected(cx).or_else(|| usable_end(cx, true)),
            }
        }, move |cx, target| {
            let Some(k) = target else { return };
            done.set(true);
            if cx[focused].as_ref() != Some(&k) { cx[focused] = Some(k.clone()); }
            if grid.is_some() && select_on_focus && mode != Mode::None {
                let mut picked = read(cx);
                if !picked.has(&k, |_| true) {
                    logic.borrow_mut().replace(&mut picked, &k, |item| selectable(cx, item));
                    write(cx, &picked);
                }
            }
            if !virtual_focus {
                match handle.get() {
                    Some(h) => { h.focus(cx, &Line::Item(k)); }
                    None => steer.set(true),
                }
            }
        });
    }

    // An option pressed with the pointer (React Aria's `useSelectableItem`
    // on a press): focus to it; then it is selected when the press is not
    // its action, and the action runs when it is. A second press soon
    // after on an option that both selects and acts runs the action (a
    // double click).
    let field_ref = cx.node_ref();
    // A mouse press can select as it goes down; the click that
    // ends it does the rest.
    let downed: &'b super::DownPress<K> = cx.alloc(super::DownPress::new());
    let handle_down = !press_up || preview.is_some();
    let press = move |cx: &mut Ui<'b>, k: K, modifiers: Modifiers, by: Pointer, down: bool| {
        if down && press_up {
            if let Some(flag) = preview && can_select(cx, &k) { flag.begin(cx); }
            return;
        }
        // As an autocomplete, focus stays in (or goes back to) the field.
        if autocomplete && virtual_focus && let Some(el) = cx[field_ref] { el.focus(); }
        if logic.borrow().is_disabled(off(cx, &k)) { return; }
        announce_now(cx);
        if cx[focused].as_ref() != Some(&k) { cx[focused] = Some(k.clone()); }
        rove(cx, &k);
        let now = crate::tasks::now();
        let again = !down && last_press.replace(Some((k.clone(), now))).is_some_and(|(was, at)| was == k && now - at < 500.0);
        let mut picked = read(cx);
        if by == Pointer::Touch && picked.is_empty() && touch_actions(cx) && can_act(cx, &k) {
            if !down {
                activate(cx, &k);
                if let Some(f) = pressed { f(cx, &k); }
            }
            return;
        }
        if checks && down { return; }
        if checks {
            if modifiers.shift && mode == Mode::Multiple {
                let order = SelectionOrder { visible: &cx[outline], all: &|| all(cx) };
                logic.borrow_mut().extend(&mut picked, &k, &order, |k| selectable(cx, k));
                write(cx, &picked);
                return;
            }
            { let mut l = logic.borrow_mut(); l.anchor = Some(k.clone()); l.current = Some(k.clone()); }
            if can_act(cx, &k) { activate(cx, &k); }
            return;
        }
        let acts = |k: &K| can_act(cx, k);
        let p = { let l = logic.borrow(); ItemPress::of(&k, &l, &picked, &|k| selectable(cx, k), &acts) };
        let picked_by_focus = focus_picked.take().is_some_and(|f| f == k);
        let selected_down = !down && downed.took(&k);
        if down && p.selects && !p.primary { downed.mark(&k); }
        if p.selects && !p.primary && !picked_by_focus && !selected_down {
            let toggle = if mac { modifiers.platform } else { modifiers.control };
            let press = Press { by, shift: modifiers.shift, toggle };
            let order = SelectionOrder { visible: &cx[outline], all: &|| all(cx) };
            logic.borrow_mut().press(&mut picked, &k, press, &order, |k| can_select(cx, k));
            write(cx, &picked);
        }
        if down { return; }
        if p.primary || (p.secondary && again) { activate(cx, &k); }
        if let Some(f) = pressed { f(cx, &k); }
    };
    let press: &'b dyn Fn(&mut Ui<'b>, K, Modifiers, Pointer, bool) = cx.alloc(press);
    // A grid list's row checkbox: toggles its row, whatever presses do.
    let toggle = move |cx: &mut Ui<'b>, k: K| {
        let mut picked = read(cx);
        let order = SelectionOrder { visible: &cx[outline], all: &|| all(cx) };
        logic.borrow_mut().toggle(&mut picked, &k, &order, |k| can_select(cx, k));
        write(cx, &picked);
    };
    let toggle: &'b dyn Fn(&mut Ui<'b>, K) = cx.alloc(toggle);
    // A touch hold enters selection mode in a toggle list that normally
    // takes an action on its first tap.
    let long_press: Option<&'b dyn Fn(&Ctx<'b>, &K) -> bool> = if !checks && mode == Mode::Multiple && action.is_some() {
        Some(cx.alloc(move |cx: &Ctx<'b>, key: &K| {
            (touch_actions(cx) || (toggle_links && (grid.is_some() || !has_drag_zone)))
                && selectable(cx, key) && read(cx).is_empty()
        }))
    } else {
        None
    };
    // Focus going into a row's control: the row is the focused item (not
    // selected: a click on a control is the control's).
    let reached = move |cx: &mut Ui<'b>, k: K| if cx[focused].as_ref() != Some(&k) { cx[focused] = Some(k); };
    let reached: &'b dyn Fn(&mut Ui<'b>, K) = cx.alloc(reached);

    // Focus coming to an option by Tab or a click: it is the focused item
    // (selected too, when focus selects and it is not).
    let entered = move |cx: &mut Ui<'b>, k: K| {
        if cx[focused].as_ref() == Some(&k) { return; }
        // Entered by Shift+Tab before any option had focus: the last
        // selected option, else the last (React Aria's collection `onFocus`
        // with focus coming from after it).
        if cx[focused].is_none() && crate::events::tabbing_back() {
            let target = last_selected(cx).or_else(|| usable_end(cx, true));
            if let Some(t) = target.filter(|t| *t != k) {
                cx[focused] = Some(t.clone());
                match handle.get() {
                    Some(h) => { h.focus(cx, &Line::Item(t.clone())); }
                    None => steer.set(true),
                }
                let mut picked = read(cx);
                if select_on_focus && mode != Mode::None && !picked.has(&t, |_| true) {
                    logic.borrow_mut().replace(&mut picked, &t, |k| selectable(cx, k));
                    write(cx, &picked);
                }
                return;
            }
        }
        cx[focused] = Some(k.clone());
        let mut picked = read(cx);
        // A grid's pointer handler owns selection, including modified
        // mouse presses and touch. Focus arriving first cannot replace it.
        let pointer_selects = (grid.is_some() || press_up) && crate::events::current_press().is_some();
        if select_on_focus && mode != Mode::None && !picked.has(&k, |_| true)
            && !pointer_selects && (explicit_focus_selection || !touch_actions(cx)) {
            logic.borrow_mut().replace(&mut picked, &k, |k| selectable(cx, k));
            write(cx, &picked);
            if crate::events::current_press().is_some() { focus_picked.replace(Some(k)); }
        }
    };
    let entered: &'b dyn Fn(&mut Ui<'b>, K) = cx.alloc(entered);

    let look = |part| kit::<crate::looks::List>(&part);
    let (option_look, title_look, empty_look) = (own_option_look.unwrap_or_else(|| look(ListPart::Option)), look(ListPart::Label), look(ListPart::Empty));
    let (option_look, title_look): (&'b crate::recipe::Look, &'b crate::recipe::Look) = (cx.alloc(option_look), cx.alloc(title_look));

    // The pointer over an option focuses it.
    let hovered = move |cx: &mut Ui<'b>, k: K| {
        if logic.borrow().is_disabled(off(cx, &k)) { return; }
        announce_now(cx);
        if cx[focused].as_ref() == Some(&k) { return; }
        cx[focused] = Some(k.clone());
        rove(cx, &k);
    };
    let hovered: Option<&'b dyn Fn(&mut Ui<'b>, K)> = if hover { Some(cx.alloc(hovered)) } else { None };
    let list_ref = list_ref.unwrap_or_else(|| cx.node_ref());
    // Drag and drop: the listbox is a zone, its options its rows.
    let zone: Option<&'b crate::rx::drag::Zone<'b, K>> = dnd.map(|mut cfg| {
        cfg.indicator_cell = grid.map(|_| Role::GridCell);
        let w = crate::rx::drag::Wiring {
            flow: cx.alloc(move |cx: &Ctx<'b>, f: &mut dyn FnMut(&dyn crate::rx::collection::Flow<K>)| {
                use crate::rx::collection::dnd::Paged;
                let flow = &cx[outline];
                match (page, handle.get()) {
                    (Some(rows), _) => f(&Paged(flow, Paging::Rows(rows))),
                    (None, Some(handle)) => f(&Paged(flow, Paging::Extents(&Extents { handle, cx }))),
                    (None, None) => f(flow),
                }
            }),
            text: cx.alloc(move |cx: &Ctx<'b>, k: &K| text(cx, k).words()),
            focused: cx.alloc(move |cx: &Ctx<'b>| cx[focused].clone()),
            selected: cx.alloc(move |cx: &Ctx<'b>| {
                if mode == Mode::None { return Vec::new(); }
                let o = &cx[outline];
                let picked = read(cx);
                o.keys_at(0, o.len()).into_iter().filter(|k| picked.has(k, |_| true)).collect()
            }),
            focus: cx.alloc(move |cx: &mut Ui<'b>, k: &K, row: Option<crate::view::ElementRef>| {
                if cx[focused].as_ref() != Some(k) { cx[focused] = Some(k.clone()); }
                if virtual_focus {
                    if let Some(el) = cx[field_ref] { el.focus(); }
                } else if let Some(el) = row { el.focus(); } else { rove(cx, k); }
            }),
            select: cx.alloc(move |cx: &mut Ui<'b>, keys: &[K]| if mode != Mode::None {
                let mut picked = Picked::none();
                if let Picked::Keys(set) = &mut picked { set.extend(keys.iter().take(if mode == Mode::Single { 1 } else { keys.len() }).cloned()); }
                write(cx, &picked);
            }),
            reveal: cx.alloc(move |cx: &mut Ui<'b>, k: &K| if let Some(h) = handle.get() { h.scroll_to(cx, &Line::Item(k.clone()), crate::rx::Align::Nearest); }),
            acts: cx.alloc(move |cx: &Ctx<'b>, k: &K| can_act(cx, k)),
            disabled: off,
            folder: None,
            expand: None,
            scroll_by: Some(cx.alloc(move |cx: &mut Ui<'b>, dy: f32| handle.get().is_some_and(|h| h.scroll_by(cx, dy)))),
            orientation,
            line_len: lines,
            rtl: super::Flag::constant(rtl),
            mac,
            focus_root: virtual_focus && !outside_field && query.is_none(),
            role: if grid.is_some() { Role::Row } else { Role::Option },
            moved: None,
        };
        crate::rx::drag::zone_at_node(cx, cfg, w, list_ref)
    });
    let rows: &'b Rows<'b, K> = cx.alloc(Rows { text, option_name, option_href, off, checked, description, option, outline, which, members, entry, entered, press, handle_down, long_press, hovered, steer, this, mode, checks, virtual_focus, announcement, look: option_look, zone, grid, tabs, toggle, reached, lines, horizontal: orientation == Orientation::Horizontal });


    // The listbox's own element: options in named groups, or a window of
    // titles and options.
    let item_role = if grid.is_some() { Role::Row } else { Role::Option };
    let mut list = if orientation == Orientation::Horizontal { crate::rx::row().aria_orientation(Orientation::Horizontal) } else { crate::rx::column() }
        .role(if grid.is_some() { Role::Grid } else { Role::Listbox }).node_ref(list_ref);
    if virtual_focus && !outside_field {
        list = list.focusable();
        if auto_focus.is_some() && query.is_none() { list = list.auto_focus(); }
    }
    if !virtual_focus {
        // Empty (or loading its first options), the listbox itself is the
        // tab stop, unless what it shows empty holds controls of its own;
        // options that come while it has focus take it.
        let held = cx.input(false);
        let own_stop = empty_view.is_none();
        list = list.focusable().tab_stop(move |cx| own_stop && entry.is(cx, &None))
            .on(crate::rx::Focus, move |cx, on| {
                let waiting = *on && cx[outline].is_empty();
                if cx[held] != waiting { cx[held] = waiting; }
            });
        if grid.is_some_and(|g| g.auto_focus_root) { list = list.auto_focus(); }
        cx.effect(move |cx| if cx[held] {
            let o = &cx[outline];
            (0..o.len()).filter_map(|i| o.key_at(i)).find(|k| !off(cx, k)).cloned()
        } else { None }, move |cx, first| if let Some(k) = first {
            cx[focused] = Some(k.clone());
            rove(cx, &k);
        });
    }
    if inset { list = list.p_1(); }
    if let Some(name) = &name { list = list.aria_label(name.clone()); }
    if let Some(source) = labelled_by { list = list.aria_labelled_by_ref(source); }
    let divider = move || {
        let line = if orientation == Orientation::Horizontal { super::Separator::vertical() } else { super::Separator::horizontal() };
        line.decorative().flex_shrink_0()
    };
    match estimate {
        Some(estimate) => {
            let lines = crate::rx::for_each(move |cx| {
                let mut out = Vec::new();
                for (g, s) in cx[shown].iter().enumerate() {
                    if separate_sections && g > 0 { out.push(Line::Divider(g)); }
                    if s.title.is_some() { out.push(Line::Title(g)); }
                    out.extend(s.items.iter().cloned().map(Line::Item));
                }
                if loading.is_some_and(|f| f(cx)) { out.push(Line::Loader); }
                out
            }).key(|l: &Line<K>| l.clone());
            let window = lines.virtualized(cx, estimate, move |row| {
                match row.cx.untracked(row.item).clone() {
                    Line::Divider(_) => divider().into(),
                    Line::Title(g) => div().look(title_look).child(crate::rx::text(move |cx| cx[shown].get(g).and_then(|s| s.title.clone()).unwrap_or_else(|| Text::data(String::new())))).into(),
                    Line::Item(k) => option_row(row.cx, k, true, rows),
                    Line::Loader => loader_row(item_role, move |cx| crate::rx::outer(cx)[outline].is_empty()),
                }
            });
            let window = caps.viewport(window);
            let h = window.handle();
            handle.set(Some(h));
            if virtual_focus {
                // A field holding focus still has to reveal the option it
                // points to, including the first enabled option on open.
                cx.effect(move |cx| {
                    if h.viewport_height(cx) <= 0.0 { return None; }
                    cx[focused].clone().map(Line::Item).filter(|key| h.index_of(cx, key).is_some())
                }, move |cx, key| if let Some(key) = key { h.scroll_to(cx, &key, crate::rx::Align::Nearest); });
            }
            // Near the end, the next page: again after each page that lands
            // while the window is still there.
            if let Some(more) = load_more {
                cx.effect(move |cx| {
                    let len = cx[outline].len();
                    let near = h.visible(cx).end + 10 >= h.len(cx);
                    (near && !loading.is_some_and(|f| f(cx)), len)
                }, move |cx, (go, _)| if go { more(cx); });
            }
            // A full-height virtual viewport would push the empty-state
            // message (or controls) below the list. Keep it mounted for
            // its handle, but let the empty state take its place.
            if empty.is_some() || empty_view.is_some() {
                list = list.child(div().size_full().style_with(move |cx, style| {
                    // An empty selection model can still have real virtual
                    // rows, such as the first-page loader or a section title.
                    if !cx[outline].is_empty() { style }
                    else if h.is_empty(cx) { style.hidden() }
                    else { style.h(crate::style::px(h.content_height(cx))) }
                }).child(window.size_full()));
            } else {
                list = list.child(window.size_full());
            }
        }
        None => {
            // A titled section is a group to assistive technology, named by
            // its title: its options are counted within it ("2 of 3" in
            // Fruit). An untitled one is no group.
            let groups = crate::rx::for_each(move |cx| cx[shown].iter().enumerate().map(|(i, s)| (i, s.title.is_some())).collect::<Vec<_>>()).key(|s: &(usize, bool)| *s).row(move |section| {
                let (index, titled) = *section.cx.untracked(section.item);
                let line = if orientation == Orientation::Horizontal { crate::rx::row() } else { crate::rx::column() };
                let group = if !titled { line } else {
                    let heading = section.cx.node_ref();
                    line.role(if grid.is_some() { Role::RowGroup } else { Role::Group })
                        .aria_labelled_by_ref(heading)
                        .child(div().role(Role::Text).node_ref(heading).look(title_look)
                            .child(crate::rx::text(move |cx| cx[shown].get(index).and_then(|s| s.title.clone()).unwrap_or_default())))
                };
                let items = crate::rx::for_each(move |cx| cx[shown].get(index).map(|s| s.items.clone()).unwrap_or_default()).key(|k: &K| k.clone()).row(move |row| {
                    let key = row.cx.untracked(row.item).clone();
                    option_row(row.cx, key, false, rows)
                });
                // A grid layout: lines of `n` across (down, horizontal).
                let group = match lines {
                    Some(_) if orientation == Orientation::Horizontal => group.child(crate::rx::column().flex_wrap().gap_1().child(items)),
                    Some(_) => group.child(crate::rx::row().flex_wrap().child(items)),
                    None => group.child(items),
                };
                if separate_sections && index > 0 {
                    let line = if orientation == Orientation::Horizontal { crate::rx::row() } else { crate::rx::column() };
                    line.child(divider()).child(group).into()
                } else {
                    group.into()
                }
            });
            list = list.child(groups);
            if let Some(loading) = loading { list = list.child(crate::rx::show(move |cx| loading(cx)).then(move |_| loader_row(item_role, |_| false))); }
        }
    }
    if let Some(loading) = loading { list = list.aria_busy(loading); }
    if let Some(empty) = empty {
        // A status, read out as it shows: a search that finds nothing is
        // heard.
        let empty: &'b Text = cx.alloc(empty);
        list = list.child(crate::rx::show(move |cx| cx[outline].is_empty() && (grid.is_some() || !loading.is_some_and(|f| f(cx))))
            .then(move |_| {
                let message = div().look(&empty_look).live().child(crate::rx::label(empty.clone()));
                if grid.is_some() {
                    div().role(Role::Row).aria_label(empty.clone()).child(div().role(Role::GridCell).child(message)).into()
                } else {
                    message.into()
                }
            }));
    }
    if let Some(f) = empty_view {
        list = list.child(crate::rx::show(move |cx| cx[outline].is_empty() && (grid.is_some() || !loading.is_some_and(|f| f(cx))))
            .then(move |row| {
                let content = f(row.cx);
                if grid.is_some() { div().role(Role::Row).child(div().role(Role::GridCell).child(content)).into() }
                else { content }
            }));
    }

    if caps.skips_tab() {
        list = list.state(State::ArrowsOnly, |_| true);
    }
    list = caps.apply(list);
    if let Some(z) = zone { list = z.wrap(list); }
    let mut root = crate::rx::column().gap_1().on(crate::rx::KeyDown, move |cx, event| {
        // A drag's keys first, and Enter starting one.
        if let Some(z) = zone && z.keys(cx, event) { event.stop_propagation(); return; }
        let list_el = cx[list_ref];
        // A toolbar or combobox occupies one place in a grid's Tab order.
        // Tabbing out resumes outside the row instead of visiting another
        // control in the same composite.
        if tabs && event.key == Key::Tab && !event.modifiers.control && !event.modifiers.alt && !event.modifiers.platform
            && let Some(list) = list_el
            && [Role::Toolbar, Role::Combobox].into_iter().any(|role| list.focused_in_role(role).is_some())
            && let Some(row) = list.focused_in_role(Role::Row)
        {
            let moved = if event.modifiers.shift { row.focus(); true } else { row.tab_past(true) };
            if moved { event.stop_propagation(); return; }
        }
        // A text field inside (a row's, the empty state's) keeps its keys.
        if list_el.and_then(|l| l.focused_inside()).is_some_and(|el| el.edits_text()) { return; }
        if !virtual_focus && cx[field_ref].is_some_and(|el| el.is_focused()) { return; }
        // A grid list's row, and the control in it focus is on.
        if let Some(g) = grid && let Some(row) = list_el.and_then(|l| l.focused_in_role(Role::Row)) {
            let child = row.focused_inside();
            let flat = !tabs && lines.is_none() && orientation == Orientation::Vertical;
            let side = match event.key { Key::Right => Some(!rtl), Key::Left => Some(rtl), _ => None };
            if let Some(on) = side.filter(|_| flat && !event.modifiers.shift && !event.modifiers.control && !event.modifiers.alt && !event.modifiers.platform) {
                // Left and Right go round the row's controls and the row.
                if let Some(to) = super::around_controls(row, on) {
                    to.unwrap_or(row).focus();
                    event.stop_propagation();
                }
                return;
            }
            // From a control, only Up and Down move between rows (and not
            // while Tab reaches the controls, unless asked); the control
            // takes the other keys.
            if child.is_some() && !(matches!(event.key, Key::Up | Key::Down) && (!tabs || g.arrows)) { return; }
        }
        // In a list of checks, Enter acts rather than checking.
        let bare = !event.modifiers.shift && !event.modifiers.control && !event.modifiers.alt && !event.modifiers.platform;
        if checks && event.key == Key::Enter && bare {
            let target = cx[focused].clone().filter(|k| cx[outline].contains(k) && !off(cx, k));
            if let Some(k) = target.filter(|k| can_act(cx, k)) { activate(cx, &k); event.stop_propagation(); }
            return;
        }
        let options = KeyOptions {
            wrap,
            escape,
            select_on_focus: select_on_focus && !checks,
            no_select_all: false,
            typeahead,
            from_field: query.is_some() && virtual_focus,
            rtl,
            mac,
        };
        let on_list = grid.is_some() && !virtual_focus && list_el.is_some_and(|l| l.is_focused());
        let mut picked = read(cx);
        let before = picked.clone();
        let search_going = search.borrow().is_active(crate::tasks::now());
        // Up or Down after the caret took the highlight off goes on from
        // where it was (or stays on it, at an end).
        let resumed = if cx[focused].is_none() && matches!(event.key, Key::Up | Key::Down) { parked.take() } else { None };
        let outcome = {
            let c: &Ctx<'b> = cx;
            let o = &c[outline];
            let off_now = |k: &K| off(c, k);
            let words = |k: &K| text(c, k).words();
            let extents;
            let paging = match (handle.get(), page) {
                (_, Some(n)) => Paging::Rows(n),
                (Some(h), None) => { extents = Extents { handle: h, cx: c }; Paging::Extents(&extents) }
                (None, None) => Paging::Ends,
            };
            let delegate = ListDelegate::new(o).disabled(&off_now, disabled_behavior).orientation(orientation).rtl(rtl).text(&words).paging(paging).lines(lines.unwrap_or(1));
            let select = |k: &K| can_select(c, k);
            // (Read before `logic` is borrowed for the keys.)
            let acts = |k: &K| can_act(c, k);
            let order = SelectionOrder { visible: o, all: &|| all(c) };
            let keyed = Keyed { delegate: &delegate, order: &order, selectable: &select, actionable: &acts };
            let mut l = logic.borrow_mut();
            let mut t = search.borrow_mut();
            // Focus on a grid list itself (empty when Tab reached it, its
            // rows come since): the keys start from no row, as React Aria's.
            // Up or Down after an autocomplete's caret took the highlight off
            // go on from where it was.
            let from = c[focused].clone().or_else(|| resumed.clone()).filter(|k| o.contains(k) && !on_list);
            let mut state = KeyState { focused: from, logic: &mut l, selected: &mut picked, typeahead: &mut t, now: crate::tasks::now() };
            collection::on_key(event.key, event.modifiers, &keyed, &mut state, &options)
        };
        if picked != before { write(cx, &picked); }
        if outcome.focus.is_none() && let Some(k) = resumed.filter(|k| cx[outline].contains(k)) { announce_now(cx); cx[focused] = Some(k); }
        if let Some(k) = outcome.focus {
            announce_now(cx);
            // In a list of checks, the anchor a Shift extends from is the
            // item last moved to without it.
            if checks && !event.modifiers.shift { let mut l = logic.borrow_mut(); l.anchor = Some(k.clone()); l.current = Some(k.clone()); }
            if cx[focused].as_ref() != Some(&k) { cx[focused] = Some(k.clone()); }
            rove(cx, &k);
        }
        if let Some(k) = outcome.action { activate(cx, &k); }
        let acted = event.key == Key::Enter || (event.key == Key::Space && !search_going);
        if outcome.handled && acted && let Some(f) = pressed && let Some(k) = cx[focused].clone() { f(cx, &k); }
        if outcome.handled { event.stop_propagation(); }
    });
    if let Some(q) = query {
        if !autocomplete {
            // In the older search-field pattern the wrapper groups the
            // editable field with the list that it filters.
            root = root.role(Role::Combobox).not_focusable("its search field takes focus");
            if let Some(name) = name { root = root.aria_label(name); }
        }
        let field = div().part(crate::name::Part::Search);
        let field = if inset { field.px_1().pt_1() } else { field };
        let field_input = crate::rx::text_input::TextInput::new(q).placeholder(placeholder).input_kind(crate::editing::InputKind::Search).node_ref(field_ref);
        // As an autocomplete, the keys that move through the list leave
        // the caret where it is.
        let field_input = if autocomplete {
            field_input.searching_list(list_ref, move |cx| cx[paste_revision] = cx[paste_revision].wrapping_add(1))
        } else { field_input };
        let field_input = match caret.filter(|_| virtual_focus) { Some(c) => field_input.caret(c).leave_up_down().leave_home_end(), None => field_input };
        root = root.child(field.child(field_input));
    }
    root = root.child(list.flex_1().min_h(crate::style::px(0.0)));
    root.id = id;
    root
}

struct SelectionOrder<'a, K> {
    visible: &'a Outline<K, usize, usize>,
    all: &'a dyn Fn() -> Vec<K>,
}

impl<K: Ord + Clone> collection::OrderOf<K> for SelectionOrder<'_, K> {
    fn place(&self, key: &K) -> Option<usize> { self.visible.place(key) }
    fn keys_at(&self, a: usize, b: usize) -> Vec<K> { self.visible.keys_at(a, b) }
    fn len(&self) -> usize { self.visible.len() }
    fn keys_for_all(&self) -> Vec<K> { (self.all)() }
}

/// What every option reads: its listbox's cells and closures.
struct Rows<'b, K: 'static> {
    text: &'b dyn Fn(&Ctx<'b>, &K) -> Text,
    option_name: Option<&'b dyn Fn(&Ctx<'b>, &K) -> Text>,
    option_href: Option<&'b dyn Fn(&K) -> Option<crate::url::Url<'b>>>,
    off: &'b dyn Fn(&Ctx<'b>, &K) -> bool,
    checked: Option<&'b dyn Fn(&Ctx<'b>, &K) -> bool>,
    description: Option<&'b dyn Fn(&Ctx<'b>, &K) -> Option<Text>>,
    option: Option<&'b OptionFn<'b, K>>,
    outline: crate::rx::Derived<'b, Outline<K, usize, usize>>,
    which: crate::rx::Which<'b, Option<K>>,
    members: craft_planes::Members<K, Picked<K>, crate::rx::Brand<'b>>,
    entry: crate::rx::Which<'b, Option<K>>,
    entered: &'b dyn Fn(&mut Ui<'b>, K),
    press: &'b dyn Fn(&mut Ui<'b>, K, Modifiers, Pointer, bool),
    handle_down: bool,
    long_press: Option<&'b dyn Fn(&Ctx<'b>, &K) -> bool>,
    hovered: Option<&'b dyn Fn(&mut Ui<'b>, K)>,
    steer: &'b Cell<bool>,
    this: Option<crate::rx::Scope<'b>>,
    mode: Mode,
    checks: bool,
    virtual_focus: bool,
    announcement: Option<Input<'b, bool>>,
    look: &'b crate::recipe::Look,
    zone: Option<&'b crate::rx::drag::Zone<'b, K>>,
    grid: Option<GridRows>,
    tabs: bool,
    toggle: &'b dyn Fn(&mut Ui<'b>, K),
    reached: &'b dyn Fn(&mut Ui<'b>, K),
    lines: Option<usize>,
    horizontal: bool,
}

/// The row that shows the next page loading: no option the keys reach.
#[crate::view]
fn loader_row<'c>(role: Role, first: impl Fn(&Ctx<'c>) -> bool + 'c) {
    let line = crate::rx::row().items_center().gap_2().px_2().py_1p5()
        .text_sm().text_color(crate::theme::colors().muted_foreground)
        .child(super::spinner())
        .child(crate::rx::label(crate::strings::KitMessage::LoadingMore));
    let loading = crate::strings::KitMessage::LoadingMore;
    if role == Role::Row {
        crate::rx::row().role(role).aria_label(loading)
            .aria_structure_with(move |cx| crate::a11y::Structure {
                row_index: first(cx).then_some(1),
                ..Default::default()
            })
            .child(line.role(Role::GridCell))
    } else {
        line.role(role).aria_label(loading)
    }
}

/// An option, for its key; `set` declares its place in the whole set (a
/// windowed list's).
#[crate::view]
fn option_row<'c, 'p: 'c, 'b: 'p, K: Ord + Clone + 'static>(cx: &mut Sub<'c, 'p>, key: K, set: bool, r: &'b Rows<'b, K>) {
    let Rows { text, option_name, option_href, off, checked, description, option, outline, which, members, entry, entered, press, handle_down, long_press, hovered, steer, this, mode, checks, virtual_focus, announcement, look, zone, grid, tabs, toggle, reached, lines, horizontal } = *r;
    let me = cx.node_ref();
    let k = key.clone();
    let is_focused = move |cx: &Ctx<'c>| which.is(cx, &Some(k.clone()));
    let k = key.clone();
    let is_member = move |cx: &Ctx<'c>| mode != Mode::None && members.is(cx, &k) && !off(crate::rx::outer(cx), &k);
    let k = key.clone();
    let is_off = move |cx: &Ctx<'c>| off(crate::rx::outer(cx), &k);
    // A list of checks: the selection, or what the app says is on.
    let k = key.clone();
    let m = is_member.clone();
    let is_checked = move |cx: &Ctx<'c>| if mode != Mode::None { m(cx) } else { checked.is_some_and(|f| f(crate::rx::outer(cx), &k)) };
    let check_column = checks && (mode != Mode::None || checked.is_some());
    let mut el = crate::rx::row().items_center().role(if grid.is_some() { Role::Row } else { Role::Option })
        .state(State::Disabled, is_off.clone())
        .look(&look.interactions());
    if let Some(href) = option_href.and_then(|href| href(&key)) { el = el.href(href.as_str()); }
    if checks { el = el.state(State::Selected, is_focused.clone()); }
    else if grid.is_none() || mode != Mode::None { el = el.state(State::Selected, is_member.clone()); }
    if check_column { el = el.state(State::Checked, is_checked.clone()); }
    if virtual_focus {
        let focused = is_focused.clone();
        el = el.aria_active_descendant(move |cx| focused(cx) && !announcement.is_some_and(|pending| crate::rx::outer(cx)[pending]));
    } else {
        let k = key.clone();
        el = el.focusable().tab_stop(move |cx| entry.is(cx, &Some(k.clone())));
        let k = key.clone();
        // Whether focus is in the row (on it, or a control in it).
        let within = cx.input(false);
        let child_focus = grid.is_some_and(|g| g.child_focus);
        el = el.on(crate::rx::Focus, move |cx, on| if *on {
            // Focus coming to the row from outside it goes on to its first
            // control, in a row that focuses its children.
            if child_focus && !cx[within] && let Some(row) = cx[me] && let Some(c) = super::end_control(row, true) { c.focus(); return; }
            let k = k.clone();
            crate::rx::enter(cx, this, move |cx| entered(cx, k));
        });
        if grid.is_some() {
            let k = key.clone();
            el = el.on(crate::rx::FocusWithin, move |cx, on| {
                if cx[within] != *on { cx[within] = *on; }
                let inside = cx[me].and_then(|row| row.focused_inside()).is_some();
                if *on && inside { let k = k.clone(); crate::rx::enter(cx, this, move |cx| reached(cx, k)); }
            });
            // Its controls are Tab's only while focus is in the row, and
            // Tab reaches them; else only the arrows reach them.
            el = el.state(State::ArrowsOnly, move |cx| !(tabs && cx[within]));
        }
        let f = is_focused.clone();
        cx.effect(move |cx| f(cx) && cx[me].is_some(), move |cx, now| {
            if now && steer.get() && let Some(el) = cx[me] { steer.set(false); el.focus(); }
        });
    }
    if set && grid.is_some() {
        // A grid's row says its place among the rows.
        let k = key.clone();
        el = el.aria_structure_with(move |cx| crate::a11y::Structure {
            row_index: crate::rx::outer(cx)[outline].place(&k).map(|i| i + 1),
            ..crate::a11y::Structure::default()
        });
    } else if set {
        let k = key.clone();
        el = el.aria_set_position_with(move |cx| {
            let o = &crate::rx::outer(cx)[outline];
            Some((o.place(&k)? + 1, o.len()))
        });
    }
    if let Some(hovered) = hovered {
        let k = key.clone();
        el = el.on(crate::rx::Hover, move |cx, &over| if over { let k = k.clone(); crate::rx::enter(cx, this, move |cx| hovered(cx, k)); });
    }
    let k = key.clone();
    el = el.on(crate::rx::Click, move |cx, event| {
        // A click on a control in a grid's row is the control's.
        if grid.is_some() && cx[me].and_then(|row| row.focused_inside()).is_some() { return; }
        let (k, m) = (k.clone(), event.modifiers);
        let pointer = if event.touch && (grid.is_some() || crate::env::get(cx, crate::env::AssistiveTouchDrag)) {
            Pointer::Touch
        } else { Pointer::Mouse };
        crate::rx::enter(cx, this, move |cx| press(cx, k, m, pointer, false));
    });
    // A row that drags selects as the press ends (React Aria's draggable
    // items), so a drag starts from what was selected.
    if handle_down && zone.is_none_or(|zone| zone.pointer_from_handle()) {
        let k = key.clone();
        el = el.on(crate::rx::MouseDown(crate::events::MouseButton::Left), move |cx, event| {
            if !super::DownPress::<K>::selects_down() || cx[me].and_then(|row| row.focused_inside()).is_some() { return; }
            let (k, m) = (k.clone(), event.modifiers);
            crate::rx::enter(cx, this, move |cx| press(cx, k, m, Pointer::Mouse, true));
        });
    }
    let touch_selects = long_press;
    if let Some(can_hold) = touch_selects {
        let eligibility_key = key.clone();
        let toggle_key = key.clone();
        el = el.on_long_press_when(crate::events::LONG_PRESS_MS, move |cx, touch| {
            touch && zone.is_none_or(|zone| !zone.owns_pointer_press()) && can_hold(crate::rx::outer(cx), &eligibility_key)
        }, move |cx| {
            let key = toggle_key.clone();
            crate::rx::enter(cx, this, move |cx| toggle(cx, key));
        });
    }
    let sized = |row: crate::rx::Element<'c>| match lines {
        // A grid layout's item takes a share of its line.
        Some(_) if horizontal => row.h(crate::style::px(40.0)),
        Some(n) => row.w(crate::style::Length::Frac(1.0 / n as f32)),
        None => row,
    };
    if grid.is_none() || zone.is_none() { el = sized(el); }
    el.style.refine(&look.base);
    let (f, m, o) = (is_focused.clone(), is_member.clone(), is_off.clone());
    el = el.style_with(move |cx, mut s| {
        if o(cx) { s.refine(&look.disabled); return s; }
        s = s.cursor_pointer();
        let lit = if checks { f(cx) } else { m(cx) || (virtual_focus && f(cx)) };
        if lit { s.refine(&look.selected); }
        s
    });
    if check_column {
        el = el.child(div().size_4().flex_shrink_0().child(crate::rx::show(is_checked).then(|_| crate::rx::icon(crate::components::IconName::Check).into())));
    }
    el = el.node_ref(me);
    if let Some(z) = zone {
        el = z.row_with_touch_selection(cx, el, key.clone(), me, touch_selects);
        if description.is_none() {
            let k = key.clone();
            el = el.aria_description_with(move |cx| {
                let cx = crate::rx::outer(cx);
                if grid.is_none() && crate::env::get(cx, crate::env::AssistiveTouchDrag) {
                    z.assistive_touch_hint(cx, &k, touch_selects.is_some_and(|selects| selects(cx, &k)))
                } else { z.hint(cx, &k) }.unwrap_or_default()
            });
        }
    }
    if let Some(line) = description.and_then(|f| f(crate::rx::outer(cx), &key)) { el = el.aria_description(line); }
    if let Some(name) = option_name.or_else(|| (grid.is_some() || option.is_some()).then_some(text)) {
        let k = key.clone();
        el = el.aria_label_with(move |cx| name(crate::rx::outer(cx), &k));
    }
    let row_key = key.clone();
    let content: View<'c> = match option {
        Some(f) => {
            f(OptionRow { cx, states: crate::rx::drag::RowStates::new(zone, key.clone()), key, within: core::marker::PhantomData })
        }
        None => div().flex_1().text_no_wrap().child(crate::rx::text(move |cx| text(crate::rx::outer(cx), &key))).into(),
    };
    let Some(g) = grid else { return el.child(content) };
    // A grid's row holds one cell, its content and its controls.
    let mut cell = crate::rx::row().flex_1().min_w_0().items_center().gap_2().role(Role::GridCell);
    if g.checkboxes && mode != Mode::None {
        let (get, k) = (is_member.clone(), row_key.clone());
        let check = super::Checkbox::new(Binding::split(move |cx| get(cx), move |cx, _| {
            let k = k.clone();
            crate::rx::enter(cx, this, move |cx| toggle(cx, k));
        })).accessibility_label(crate::strings::KitMessage::SelectRow);
        // Its click checks; it does not press the row.
        cell = cell.child(div().flex_shrink_0().on(crate::rx::Click, |_, event| event.stop_propagation())
            .on(crate::rx::MouseDown(crate::events::MouseButton::Left), |_, event| event.stop_propagation()).child(check));
    }
    // A disabled row's controls are disabled with it.
    let cell: View<'c> = cell.child(content).into();
    let el = el.child(crate::env::provide_rule(crate::env::Disabled, move |cx: &Ctx<'c>| is_off(cx), move |_| cell));
    match zone {
        Some(zone) => sized(zone.wrap_row_indicators(el.flex_1(), row_key)),
        None => el,
    }
}

/// A windowed listbox's rows' extents, as paging reads them.
struct Extents<'x, 'b, K: 'static> {
    handle: crate::rx::ListHandle<'b, Line<K>>,
    cx: &'x Ctx<'b>,
}

impl<K: Ord + Clone + 'static> collection::Extents<K> for Extents<'_, '_, K> {
    fn extent(&self, key: &K) -> Option<(f32, f32)> { self.handle.extent(self.cx, &Line::Item(key.clone())) }
    fn viewport(&self) -> f32 { self.handle.viewport_height(self.cx) }
    fn content(&self) -> f32 { self.handle.content_height(self.cx) }
}
