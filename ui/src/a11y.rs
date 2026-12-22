//! Accessibility: the element graph as assistive technology sees it.
//!
//! craft_ui draws everything into one canvas, which screen readers cannot
//! read. So the graph also describes itself as an accessibility tree
//! (`Graph::accessibility`): every element with meaning, its role, its
//! accessible name, where it is, and whether it is focusable or focused.
//! The web host mirrors that tree into an invisible DOM over the canvas
//! (`web/craft-canvas.js`, `applyAccessibility`), as Google Docs and Flutter
//! do, and routes the DOM's focus and activation back (`WebApp::a11y_action`).
//! The mirror is retained: after each frame the host sends only what changed
//! ([`Retained`], [`TreeUpdate`], shaped as AccessKit's tree updates), so it
//! is current at every frame.
//!
//! Roles are inferred where they are clear (a focusable box with a click
//! handler is a button, a scroll container a scroll region, text is text)
//! and set with `.role(..)` and `.aria_label(..)` otherwise.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::paint::Bounds;
use crate::open_enum;
use core::fmt::Write as _;

#[path = "a11y_aria.rs"]
pub mod aria;
#[path = "a11y_audit.rs"]
pub mod audit;
#[cfg(feature = "accesskit")]
#[path = "a11y_accesskit.rs"]
mod accesskit_tree;
#[cfg(feature = "accesskit")]
pub use accesskit_tree::{accesskit_action, to_accesskit};

/// What an element is, for assistive technology.
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A button (`button`).
    Button,
    /// A link (`link`).
    Link,
    /// A heading at a level, 1 to 6 (`heading`).
    Heading(u8),
    /// Plain text (`text`).
    Text,
    /// A text field (`textbox`).
    TextInput,
    /// A checkbox (`checkbox`).
    Checkbox,
    /// An on/off switch (`switch`).
    Switch,
    /// A list (`list`).
    List,
    /// An item in a list (`listitem`).
    ListItem,
    /// An image (`img`).
    Image,
    /// A dialog (`dialog`).
    Dialog,
    /// A dialog that asks for a response to something urgent (`alertdialog`).
    AlertDialog,
    /// An important message, announced at once (`alert`).
    Alert,
    /// A radio button (`radio`).
    Radio,
    /// A group of radio buttons (`radiogroup`).
    RadioGroup,
    /// A slider (`slider`).
    Slider,
    /// A number stepped up and down or typed (a time field's hour).
    SpinButton,
    /// A progress bar (`progressbar`).
    ProgressBar,
    /// A measurement of a known range (meter).
    Meter,
    /// A tab (`tab`).
    Tab,
    /// A row of tabs (`tablist`).
    TabList,
    /// The content a tab shows (`tabpanel`).
    TabPanel,
    /// A set of navigation links (`navigation`).
    Navigation,
    /// A menu (`menu`).
    Menu,
    /// An item in a menu (`menuitem`).
    MenuItem,
    /// A menu item that is checked or not, on its own
    /// (`menuitemcheckbox`).
    MenuItemCheckbox,
    /// A menu item that is one of a group of which one is checked
    /// (`menuitemradio`).
    MenuItemRadio,
    /// A list of options to choose from (`listbox`).
    Listbox,
    /// An option in a listbox (`option`).
    Option,
    /// A field with a popup list to choose from (`combobox`).
    Combobox,
    /// A table (`table`).
    Table,
    /// A table row (`row`).
    Row,
    /// A table column's heading (`columnheader`).
    ColumnHeader,
    /// A table cell (`cell`).
    Cell,
    /// A grid: rows of cells the arrow keys move through, whose cells
    /// may hold controls (`grid`): a grid list, a table taking keys.
    Grid,
    /// A cell of a grid (`gridcell`).
    GridCell,
    /// A grid whose rows open and close as a tree's do (`treegrid`).
    TreeGrid,
    /// A group of a grid's or table's rows (`rowgroup`): a section of a
    /// grid list, a table's body or footer.
    RowGroup,
    /// A cell that heads its row (`rowheader`): a line number in a diff.
    RowHeader,
    /// Content inserted, as a diff shows it (`insertion`).
    Insertion,
    /// Content deleted, as a diff shows it (`deletion`).
    Deletion,
    /// A tree view (`tree`).
    Tree,
    /// An item in a tree (`treeitem`).
    TreeItem,
    /// A dividing line (`separator`).
    Separator,
    /// A labelled section of the page (`region`).
    Region,
    /// A scroll container (`region`).
    ScrollRegion,
    /// A group of related elements (`group`).
    Group,
    /// An interactive area with its own keyboard navigation (`application`).
    Application,
    /// Present only for its look: not exposed itself, and the text in
    /// it is not read (a separator, a caption that already names its
    /// control); controls in it still are.
    Presentation,
    /// A live region whose changes are announced politely: a result
    /// count, the selected result (`Element::live`).
    Status,
    /// A live record of additions, such as an announcement queue (`log`).
    Log,
    /// An application's menu bar: its items open menus.
    MenuBar,
    /// A row of controls the arrow keys move between (`Toolbar`).
    Toolbar,
    /// The page's main content (`main`): a landmark.
    Main,
    /// The page's header, with its title and site-wide tools (`banner`):
    /// a landmark.
    Banner,
    /// The page's footer (`contentinfo`): a landmark.
    ContentInfo,
    /// Content beside the main content, of its own (`complementary`): a
    /// landmark.
    Complementary,
    /// A form, named (`form`): a landmark.
    Form,
    /// Where to search (`search`): a landmark.
    Search,
    /// A text field for a search (`searchbox`): Escape clears it.
    Searchbox,
    /// A tooltip's bubble (`tooltip`): it describes what it is shown for.
    Tooltip,
}

impl Role {
    /// Whether it takes its name from its text (ARIA's "name from
    /// content"), which then is not read again as separate text.
    pub fn named_by_content(self) -> bool {
        matches!(
            self,
            Role::Button | Role::Link | Role::Heading(_) | Role::Checkbox | Role::Switch | Role::Radio | Role::Tab | Role::MenuItem | Role::MenuItemCheckbox | Role::MenuItemRadio | Role::Option | Role::TreeItem | Role::Cell | Role::GridCell | Role::RowHeader | Role::Tooltip
        )
    }

    /// Whether a keyboard operates it, so it must take focus or say why not
    /// (`Element::not_focusable`): a keystroke reaches only the focused
    /// element. The audit's [`KeyboardFocus`](audit::Rule::KeyboardFocus)
    /// rule asks it of every such node that is not disabled.
    ///
    /// Not on the list, on purpose: the items of a composite (tabs, menu
    /// items, options, tree items), which arrow keys reach inside the one
    /// tab stop their composite owns, so a tab stop on each would be the
    /// mistake the ARIA authoring practices warn of; containers and
    /// landmarks, which are read, not operated; and the separator, which is
    /// a control (a splitter) only when it takes focus.
    pub fn operated_by_keyboard(self) -> bool {
        matches!(
            self,
            Role::Button | Role::Link | Role::Checkbox | Role::Switch | Role::Radio | Role::Slider | Role::SpinButton | Role::Combobox | Role::TextInput | Role::Searchbox
        )
    }

    /// Whether it is one of a set its siblings of the same role make, and
    /// announces its place in it ("2 of 3"): an option, a menu item, a tab,
    /// a list item, a row, a radio. The tree counts the place as browsers
    /// do (`A11yNode::pos_in_set`), unless the element declares it
    /// (`Element::aria_set_position`).
    pub fn in_a_set(self) -> bool {
        matches!(self, Role::Option | Role::MenuItem | Role::MenuItemCheckbox | Role::MenuItemRadio | Role::Tab | Role::ListItem | Role::Row | Role::Radio)
    }

    /// Whether F6 can visit this role during [landmark navigation](crate::focus::landmark).
    /// A region also needs an accessible name to count as a landmark.
    pub fn is_landmark(self) -> bool {
        matches!(self, Role::Navigation | Role::Region | Role::Main | Role::Banner | Role::ContentInfo | Role::Complementary | Role::Form | Role::Search)
    }

    /// Whether it is a composite that can own an active descendant
    /// (`aria-activedescendant`): its highlighted item is announced while
    /// focus stays where it is.
    pub fn owns_active_descendant(self) -> bool {
        matches!(
            self,
            Role::Combobox | Role::Listbox | Role::Menu | Role::MenuBar | Role::Tree | Role::Table | Role::TabList | Role::RadioGroup | Role::Toolbar | Role::Grid | Role::TreeGrid
        )
    }

    /// The role with this ARIA name (`heading` is `Heading(level)`; both
    /// regions are `Region`).
    pub fn from_aria(name: &str, level: u8) -> Option<Role> {
        const ROLES: [Role; 62] = [
            Role::Button, Role::Link, Role::Heading(0), Role::Text, Role::TextInput, Role::Checkbox, Role::Switch, Role::List, Role::ListItem, Role::Image, Role::Dialog,
            Role::AlertDialog, Role::Alert, Role::Radio, Role::RadioGroup, Role::Slider, Role::SpinButton, Role::ProgressBar, Role::Meter, Role::Tab, Role::TabList, Role::TabPanel, Role::Navigation, Role::Menu,
            Role::MenuItem, Role::Listbox, Role::Option, Role::Combobox, Role::Table, Role::Row, Role::ColumnHeader, Role::Cell, Role::Tree, Role::TreeItem, Role::Separator, Role::Region,
            Role::ScrollRegion, Role::Group, Role::Presentation, Role::Region, Role::Status, Role::Log, Role::MenuBar, Role::Toolbar, Role::MenuItemCheckbox, Role::MenuItemRadio,
            Role::RowHeader, Role::Insertion, Role::Deletion, Role::Main, Role::Banner, Role::ContentInfo, Role::Complementary, Role::Form, Role::Search, Role::Grid, Role::GridCell, Role::TreeGrid, Role::RowGroup, Role::Searchbox, Role::Tooltip, Role::Application,
        ];
        let role = ROLES.into_iter().find(|role| role.aria() == name)?;
        Some(if role == Role::Heading(0) { Role::Heading(level) } else { role })
    }

    /// The ARIA role name the web host uses.
    pub fn aria(self) -> &'static str {
        match self {
            Role::Button => "button",
            Role::Link => "link",
            Role::Heading(_) => "heading",
            Role::Text => "text",
            Role::TextInput => "textbox",
            Role::Checkbox => "checkbox",
            Role::Switch => "switch",
            Role::List => "list",
            Role::ListItem => "listitem",
            Role::Image => "img",
            Role::Dialog => "dialog",
            Role::AlertDialog => "alertdialog",
            Role::Alert => "alert",
            Role::Status => "status",
            Role::Log => "log",
            Role::MenuBar => "menubar",
            Role::Toolbar => "toolbar",
            Role::Searchbox => "searchbox",
            Role::Tooltip => "tooltip",
            Role::Radio => "radio",
            Role::RadioGroup => "radiogroup",
            Role::Slider => "slider",
            Role::SpinButton => "spinbutton",
            Role::ProgressBar => "progressbar",
            Role::Meter => "meter",
            Role::Tab => "tab",
            Role::TabList => "tablist",
            Role::TabPanel => "tabpanel",
            Role::Navigation => "navigation",
            Role::Menu => "menu",
            Role::MenuItem => "menuitem",
            Role::MenuItemCheckbox => "menuitemcheckbox",
            Role::MenuItemRadio => "menuitemradio",
            Role::Listbox => "listbox",
            Role::Option => "option",
            Role::Combobox => "combobox",
            Role::Table => "table",
            Role::Row => "row",
            Role::ColumnHeader => "columnheader",
            Role::Cell => "cell",
            Role::Grid => "grid",
            Role::GridCell => "gridcell",
            Role::TreeGrid => "treegrid",
            Role::RowGroup => "rowgroup",
            Role::RowHeader => "rowheader",
            Role::Insertion => "insertion",
            Role::Deletion => "deletion",
            Role::Tree => "tree",
            Role::TreeItem => "treeitem",
            Role::Separator => "separator",
            Role::Region => "region",
            Role::ScrollRegion => "region",
            Role::Group => "group",
            Role::Application => "application",
            Role::Presentation => "presentation",
            Role::Main => "main",
            Role::Banner => "banner",
            Role::ContentInfo => "contentinfo",
            Role::Complementary => "complementary",
            Role::Form => "form",
            Role::Search => "search",
        }
    }
}

/// Which way a control or a set runs (`aria-orientation`): a slider's
/// track, a separator, a tab list, a toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Orientation {
    /// Left to right (or right to left).
    Horizontal,
    /// Top to bottom.
    Vertical,
}

/// What kind of popup a control opens (`aria-haspopup`): a menu
/// button's menu, a select's or combobox's listbox, a dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Popup {
    /// A menu (`menu`, what `aria-haspopup="true"` means).
    Menu,
    /// A listbox (`listbox`).
    Listbox,
    /// A tree (`tree`).
    Tree,
    /// A grid (`grid`).
    Grid,
    /// A dialog (`dialog`).
    Dialog,
}

impl Popup {
    /// Its ARIA value: `menu`, `listbox`, `tree`, `grid` or `dialog`.
    pub fn aria(self) -> &'static str {
        match self {
            Popup::Menu => "menu",
            Popup::Listbox => "listbox",
            Popup::Tree => "tree",
            Popup::Grid => "grid",
            Popup::Dialog => "dialog",
        }
    }
}

impl Orientation {
    /// Its ARIA value: `horizontal` or `vertical`.
    pub fn aria(self) -> &'static str {
        match self {
            Orientation::Horizontal => "horizontal",
            Orientation::Vertical => "vertical",
        }
    }
}

/// How an editable combobox completes its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Autocomplete {
    /// Suggestions in a list.
    List,
    /// Completion inline in the field.
    Inline,
    /// Both a list and an inline completion.
    Both,
}

impl Autocomplete {
    /// Its ARIA token.
    pub fn aria(self) -> &'static str {
        match self { Self::List => "list", Self::Inline => "inline", Self::Both => "both" }
    }
}

/// What the current item represents (ARIA current).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CurrentKind {
    /// The page shown by a set of navigation links.
    #[default]
    Page,
    /// The active step in a process such as a checkout.
    Step,
    /// Today's date in a calendar.
    Date,
    /// The current time in a schedule.
    Time,
    /// The current position within a context such as a map or a document.
    Location,
    /// A current item with no more specific kind (`aria-current="true"`).
    Item,
}

impl CurrentKind {
    /// The token to expose as `aria-current` when the item is current.
    pub fn aria(self) -> &'static str { match self { Self::Page => "page", Self::Step => "step", Self::Date => "date", Self::Time => "time", Self::Location => "location", Self::Item => "true" } }
}

/// What an element declares about itself once, when it is built, beyond
/// its role and name: which way it runs, its level, its value's step, its
/// place in its set, and why it declines focus. Each is `None` until a
/// builder sets it (`Element::aria_orientation`, `aria_level`,
/// `aria_value_step`, `aria_set_position`, `not_focusable`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Declared {
    /// Which way it runs (`aria-orientation`).
    pub orientation: Option<Orientation>,
    /// More than one item can be selected at once (`aria-multiselectable`).
    pub multiselectable: bool,
    /// This portal remains in the accessibility tree above a modal.
    pub top_layer: bool,
    /// Expose this input hint while the current pointer interaction uses touch.
    pub(crate) touch_only: bool,
    /// Restrict accessibility to an open overlay and, when needed, its trigger.
    pub(crate) isolate_overlay: Option<OverlayAccessibility>,
    /// Tab treats this toolbar as one stop, remembering its last control.
    pub(crate) toolbar_tab_stop: bool,
    /// Its level in a hierarchy (`aria-level`): a tree item's depth, a
    /// nested list's; a heading's is its role's.
    pub level: Option<usize>,
    /// How far one step moves its value (a slider's arrow key).
    pub value_step: Option<f32>,
    /// Its place in its set and the set's size, counted from 1
    /// (`aria-posinset`, `aria-setsize`), when the tree cannot count them
    /// from its siblings (a virtualized list shows a window of its rows).
    pub set_position: Option<(usize, usize)>,
    /// Why a control a keyboard operates does not take focus
    /// (`Element::not_focusable`): a decision, not an omission.
    pub focus_declined: Option<&'static str>,
    /// The kind of popup it opens (`aria-haspopup`).
    pub has_popup: Option<Popup>,
    /// How an editable combobox completes text.
    pub autocomplete: Option<Autocomplete>,
    /// An editable numeric text field, rather than a segmented spin button.
    pub editable_text: bool,
    /// The autofill purpose of a protected field. The value stays masked.
    pub password: Option<crate::editing::PasswordKind>,
    /// Its popup and expanded states are the first control's inside it
    /// (a menu's trigger, the app's button): it is not exposed for them.
    pub lends: bool,
    /// Where it stands in a tree or a grid (`Element::aria_structure_with`).
    pub structure: Structure,
    /// The element whose words come first in its name, before its own
    /// (`aria-labelledby` naming another element and itself): the last
    /// segment of that element's id.
    pub labelled_by: Option<crate::name::NameId>,
    /// Keep the element's own name before the name of its referenced label.
    pub label_source_keeps_own: bool,
    /// A live region interrupts instead of waiting for speech to finish.
    pub live_assertive: bool,
    /// While it is invalid, it holds back the submit of the form it is in
    /// (native validation), which then focuses it.
    pub blocks_submit: bool,
    /// Its click submits the form it is in.
    pub submits: bool,
    /// What it clips comes into view a page at a time (a carousel's slides).
    pub pages: bool,
    /// With no name of its own, named by the words of the element it is
    /// anchored to (a popover or a hover card by its trigger).
    pub named_by_anchor: bool,
    /// Named by the exposed control that references this element.
    pub named_by_controller: bool,
    /// What its Current state represents.
    pub current_kind: CurrentKind,
    /// An anchored overlay that closes (is dismissed) when a scroll moves
    /// what it is anchored to (a tooltip, a popover).
    pub closes_on_scroll: bool,
    /// An overlay that belongs to a menu tree and dismisses its open branches together.
    pub menu_dismissal: Option<MenuDismissal>,
    /// This menu item accepts a mouse release from its trigger or menu.
    pub menu_release_item: bool,
    /// Tab enters each run of unchecked radios from the direction of travel.
    pub roving_radios: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverlayAccessibility {
    Panel,
    PanelAndTrigger,
}

/// How a menu tree handles presses outside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuDismissal {
    /// A menu opened by a button, or its submenu.
    Menu,
    /// A context menu also closes when a secondary press is outside it.
    Context,
}

/// Which way a column's rows are sorted (`aria-sort`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    /// Smallest first.
    Ascending,
    /// Largest first.
    Descending,
    /// Some other order.
    Other,
}

impl Sort {
    /// Its ARIA token.
    pub fn aria(self) -> &'static str {
        match self { Sort::Ascending => "ascending", Sort::Descending => "descending", Sort::Other => "other" }
    }
}

/// Where an element stands in a tree or a grid, counted from 1, when the
/// tree cannot count it from its siblings: a tree item's level, a row's
/// place among all a table's rows and their count (a windowed table shows
/// a few), a cell's column and span, the column count, and how a column header
/// sorts (`aria-level`, `aria-rowindex`, `aria-rowcount`, `aria-colindex`,
/// `aria-colcount`, `aria-colspan`, `aria-sort`). Each is `None` until declared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Structure {
    /// Its level in a hierarchy (`aria-level`), over a level declared once.
    pub level: Option<usize>,
    /// Its row's place among all the rows, the header's included.
    pub row_index: Option<usize>,
    /// How many rows there are, the header's included.
    pub row_count: Option<usize>,
    /// Its column's place.
    pub col_index: Option<usize>,
    /// How many columns there are.
    pub col_count: Option<usize>,
    /// How many columns this cell covers, including its starting column.
    pub col_span: Option<usize>,
    /// How its column sorts the rows.
    pub sort: Option<Sort>,
}

impl core::fmt::Display for Structure {
    /// As a test reads it: `row 2 of 5, column 3, sorted ascending`.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut parts: Vec<String> = Vec::new();
        if let Some(l) = self.level { parts.push(alloc::format!("level {l}")); }
        match (self.row_index, self.row_count) {
            (Some(i), Some(n)) => parts.push(alloc::format!("row {i} of {n}")),
            (Some(i), None) => parts.push(alloc::format!("row {i}")),
            (None, Some(n)) => parts.push(alloc::format!("{n} rows")),
            _ => {}
        }
        match (self.col_index, self.col_count) {
            (Some(i), Some(n)) => parts.push(alloc::format!("column {i} of {n}")),
            (Some(i), None) => parts.push(alloc::format!("column {i}")),
            (None, Some(n)) => parts.push(alloc::format!("{n} columns")),
            _ => {}
        }
        if let Some(span) = self.col_span { parts.push(alloc::format!("spans {span} columns")); }
        if let Some(s) = self.sort { parts.push(alloc::format!("sorted {}", s.aria())); }
        f.write_str(&parts.join(", "))
    }
}

/// An element's declared semantics.
#[derive(Debug, Default, PartialEq)]
pub struct Semantics {
    /// What it is to assistive technology; `None` is the default for its kind.
    pub role: Option<Role>,
    pub(crate) label: Option<crate::graph::ElementText>,
    /// The message the label came from (`aria_label` with a message).
    pub(crate) label_message: Option<crate::name::NameId>,
    pub(crate) href: Option<crate::graph::ElementText>,
    /// Whether it is checked (`aria-checked`); `None` for an element that is
    /// not a checkbox, radio or switch.
    pub checked: Option<bool>,
    /// The chosen tab, option or row (`aria-selected`).
    pub selected: Option<bool>,
    /// Whether what it controls is shown (`aria-expanded`).
    pub expanded: Option<bool>,
    /// Shown but not usable (`aria-disabled`).
    pub disabled: bool,
    /// Its value is not accepted (`aria-invalid`).
    pub invalid: bool,
    /// Its value cannot be changed (`aria-readonly`).
    pub read_only: bool,
    /// A form needs its value (`aria-required`).
    pub required: bool,
    /// A range's value, minimum and maximum (`aria-valuenow`, `-min`,
    /// `-max`).
    pub value: Option<[f32; 3]>,
    /// The value as text (`aria-valuetext`), as a select's chosen option.
    pub(crate) value_text: Option<crate::graph::ElementText>,
    /// A description beyond the name (`aria-description`).
    pub(crate) description: Option<crate::graph::ElementText>,
    /// Neither checked nor unchecked (`aria-checked="mixed"`): some of a
    /// group (`State::Indeterminate`).
    pub mixed: bool,
    /// A text field that takes several lines (`aria-multiline`,
    /// `State::Multiline`).
    pub multiline: bool,
    /// It is its composite's active descendant (`State::ActiveDescendant`).
    pub active_descendant: bool,
    /// The mounted element this control operates.
    pub(crate) controls: Option<crate::view::ElementRef>,
    /// The mounted element that supplies this node's accessible name.
    pub(crate) label_source: [Option<crate::view::ElementRef>; 2],
    pub(crate) description_source: [Option<crate::view::ElementRef>; 2],
    pub(crate) details_source: Option<crate::view::ElementRef>,
    /// Its content is loading (`aria-busy`, `State::Busy`).
    pub busy: bool,
    /// The current item of its set (`aria-current="page"`,
    /// `State::Current`).
    pub current: bool,
    /// What kind of thing it is, in words, over its role's
    /// (`aria-roledescription`): "drop indicator".
    pub(crate) role_description: Option<crate::graph::ElementText>,
    /// What it declares once: orientation, level, step, place in its set,
    /// why it declines focus.
    pub declared: Declared,
}

pub use crate::graph::TextContrast;

/// One node of the accessibility tree.
#[derive(Clone, Debug, PartialEq)]
pub struct A11yNode {
    /// Stable while the element lives.
    pub id: u64,
    /// The nearest exposed ancestor.
    pub parent: Option<u64>,
    /// What it is: a button, a link, a heading.
    pub role: Role,
    /// Its accessible name, as a screen reader reads it.
    pub name: String,
    /// A description beyond the name; empty when it has none.
    pub description: String,
    /// Where it is drawn, in logical pixels.
    pub bounds: Bounds,
    /// Whether it can take keyboard focus.
    pub focusable: bool,
    /// Focusable, but Tab passes over it.
    pub skip_tab: bool,
    /// Whether it has focus now.
    pub focused: bool,
    /// Checked or not; `None` when it cannot be checked.
    pub checked: Option<bool>,
    /// Neither checked nor unchecked (`aria-checked="mixed"`, AccessKit's
    /// `Toggled::Mixed`): some of a group. It overrides `checked`.
    pub mixed: bool,
    /// The chosen tab, option or row; `None` when it cannot be selected.
    pub selected: Option<bool>,
    /// Whether what it controls is shown; `None` when it controls nothing.
    pub expanded: Option<bool>,
    /// Shown but not usable.
    pub disabled: bool,
    /// Its value is not accepted.
    pub invalid: bool,
    /// Its value cannot be changed.
    pub read_only: bool,
    /// A form needs its value.
    pub required: bool,
    /// A text field that takes several lines (`aria-multiline`).
    pub multiline: bool,
    /// Value, minimum, maximum.
    pub value: Option<[f32; 3]>,
    /// How far one step moves the value; `None` when it does not say.
    pub value_step: Option<f32>,
    /// The value as text, as a select's chosen option.
    pub value_text: Option<String>,
    /// Which way it runs (`aria-orientation`); `None` when it does not say.
    pub orientation: Option<Orientation>,
    /// Its level in a hierarchy (`aria-level`): a heading's (its role's),
    /// a tree item's or a nested list item's when declared.
    pub level: Option<usize>,
    /// Its place in its set, counted from 1 (`aria-posinset`): counted
    /// among its siblings of the same role for the roles that make sets
    /// ([`Role::in_a_set`]), as browsers count it, unless declared
    /// (`Element::aria_set_position`).
    pub pos_in_set: Option<usize>,
    /// The size of its set (`aria-setsize`), with `pos_in_set`.
    pub size_of_set: Option<usize>,
    /// It is its composite's active descendant: the option a combobox
    /// highlights while focus stays in its field (`State::ActiveDescendant`).
    pub is_active_descendant: bool,
    /// The node that is its active descendant (`aria-activedescendant`),
    /// on the node that holds focus when the claimant is in a composite with
    /// it, else on the claimant's nearest composite
    /// ([`Role::owns_active_descendant`]).
    pub active_descendant: Option<u64>,
    /// It has a click listener of its own: activating it (AccessKit's
    /// `Click`, `WebApp::a11y_action(id, 0)`) does something.
    pub clickable: bool,
    /// Why it does not take focus, when it is a control a keyboard operates
    /// that declined it (`Element::not_focusable`).
    pub focus_declined: Option<&'static str>,
    /// The kind of popup it opens (`aria-haspopup`).
    pub has_popup: Option<Popup>,
    /// The exposed node this control operates (aria-controls).
    pub controls: Option<u64>,
    /// The exposed node supplying this popup's name (aria-labelledby).
    pub labelled_by: Option<u64>,
    /// The second element ID in this node's accessible name, when present.
    pub also_labelled_by: Option<u64>,
    /// The element's own name when it comes before a referenced label.
    pub own_label: Option<String>,
    /// A live region uses assertive announcements.
    pub live_assertive: bool,
    /// The exposed node supplying this element's description (aria-describedby).
    pub described_by: Option<u64>,
    /// A second exposed node supplying this element's description in reading order.
    pub also_described_by: Option<u64>,
    /// The exposed node with structured supplemental information (aria-details).
    pub details: Option<u64>,
    /// How an editable combobox completes text.
    pub autocomplete: Option<Autocomplete>,
    /// An editable numeric text field, rather than a segmented spin button.
    pub editable_text: bool,
    /// The autofill purpose of a protected field. The value stays masked.
    pub password: Option<crate::editing::PasswordKind>,
    /// Whether it lays out right to left: its reading order runs from
    /// the right (the focus-order audit's).
    pub rtl: bool,
    /// A link's target.
    pub href: Option<String>,
    /// The element, its id, and the message its name came from.
    pub(crate) element: crate::graph::El,
    pub(crate) element_id: Option<crate::name::Id>,
    pub(crate) label_message: Option<crate::name::NameId>,
    /// A live region: its changes are announced (`Element::live`).
    pub live: bool,
    /// A scroll container's offset, in logical pixels; `None` for an
    /// element that does not scroll.
    pub scroll: Option<(f32, f32)>,
    /// Where it stands in a grid (its row and column, their counts, its
    /// sort), as declared (`Element::aria_structure_with`); its level is
    /// `level`.
    pub structure: Structure,
    /// Its content is loading (`aria-busy`).
    pub busy: bool,
    /// More than one item can be selected at once (`aria-multiselectable`).
    pub multiselectable: bool,
    /// Whether this item is current within its set.
    pub current: bool,
    /// What the item represents when [`current`](Self::current) is true.
    pub current_kind: CurrentKind,
    /// What kind of thing it is, in words (`aria-roledescription`); empty
    /// when its role says.
    pub role_description: String,
}

impl A11yNode {
    /// The typed message naming this control, when supplied by the application.
    pub fn label_message<M: crate::name::Message>(&self) -> Option<M> {
        crate::name::message_as(self.label_message?).ok()
    }


    /// Its element's id in its text form, as scripts and the web mirror's
    /// `data-testid` write it (`Arg::Size`, `Page::Issues / Issues::Row(42)`),
    /// if it has one.
    pub fn key(&self) -> Option<alloc::string::String> { self.element_id.map(|id| alloc::format!("{id}")) }
}

/// What the tree works out from relations between its nodes, once they are
/// all there (`nodes` parents first): each set item's place in its set, and
/// where each active descendant is declared.
///
/// A set is the siblings (children of one node) of one role that makes
/// sets ([`Role::in_a_set`]), counted in reading order, as browsers count
/// `aria-posinset` and `aria-setsize`; a node that declared its place keeps
/// it. An item that claims to be its composite's active descendant is
/// pointed at from the node that holds focus, when both are in one
/// composite ([`Role::owns_active_descendant`]): a combobox's field points at
/// its highlighted option. With focus outside, its nearest composite
/// points at it.
pub(crate) fn relate(nodes: &mut [A11yNode]) {
    let mut sets: hashbrown::HashMap<(Option<u64>, &'static str), usize> = hashbrown::HashMap::new();
    let mut claims = Vec::new();
    let mut places = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        if node.is_active_descendant && !node.focused {
            claims.push(i);
        }
        if node.role.in_a_set() {
            let count = sets.entry((node.parent, node.role.aria())).or_insert(0);
            *count += 1;
            if node.pos_in_set.is_none() {
                places.push((i, *count));
            }
        }
    }
    for (i, place) in places {
        let node = &mut nodes[i];
        node.pos_in_set = Some(place);
        node.size_of_set = sets.get(&(node.parent, node.role.aria())).copied();
    }
    // Only an active descendant needs the ancestor index.
    if claims.is_empty() { return; }
    let index: hashbrown::HashMap<u64, usize> = nodes.iter().enumerate().map(|(i, node)| (node.id, i)).collect();
    // `i`'s ancestors, nearest first.
    let ancestors = |nodes: &[A11yNode], i: usize| -> Vec<usize> {
        let mut out = Vec::new();
        let mut at = nodes[i].parent.and_then(|p| index.get(&p).copied());
        while let Some(here) = at {
            out.push(here);
            at = nodes[here].parent.and_then(|p| index.get(&p).copied());
        }
        out
    };
    let focused = nodes.iter().position(|node| node.focused);
    let around_focus = focused.map(|f| ancestors(nodes, f)).unwrap_or_default();
    for claim in claims {
        let composites: Vec<usize> = ancestors(nodes, claim).into_iter().filter(|&a| nodes[a].role.owns_active_descendant()).collect();
        // An item that has the focus itself (a drop indicator in a
        // keyboard drag) points at no other item.
        let holds = focused.filter(|&f| !matches!(nodes[f].role, Role::Option | Role::Row | Role::TreeItem | Role::Cell | Role::GridCell));
        // A searchbox stays associated with its own item even while a
        // submenu or subdialog temporarily takes keyboard focus.
        let controller = composites.iter().copied().filter(|&c| nodes[c].role == Role::Menu).find_map(|c| {
            nodes.iter().position(|node| node.role == Role::Searchbox && node.controls == Some(nodes[c].id))
        });
        let holder = controller
            .or_else(|| holds.filter(|&f| composites.iter().any(|&c| c == f || around_focus.contains(&c) || nodes[f].controls == Some(nodes[c].id))))
            .or(composites.first().copied());
        if let Some(holder) = holder {
            nodes[holder].active_descendant = Some(nodes[claim].id);
        }
    }
}

/// A state an element is in: what styles ask about (`.when(state, ..)`), and,
/// for checked, indeterminate, selected, expanded, disabled, invalid, read
/// only, required, multiline and active descendant, what assistive
/// technology reads. The pointer and focus states are the graph's; the others are set
/// on the element (`.checked(…)`, `.state(State::Invalid, …)`).
#[open_enum]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    /// Checked or on.
    Checked,
    /// Selected.
    Selected,
    /// Expanded: what it controls is shown.
    Expanded,
    /// Disabled: it does not respond to input.
    Disabled,
    /// The pointer is over it.
    Hover,
    /// A pointer press is on it.
    Pressed,
    /// It has keyboard focus.
    Focus,
    /// Focus that came from the keyboard: it shows a ring.
    FocusVisible,
    /// Focus is on it or inside it.
    FocusWithin,
    /// Neither on nor off (some of a group): assistive technology reads
    /// it as mixed (`aria-checked="mixed"`).
    Indeterminate,
    /// A popup it controls is open.
    Open,
    /// Its value is not accepted.
    Invalid,
    /// An empty field showing its placeholder.
    Placeholder,
    /// Being dragged.
    Dragging,
    /// Its value can be read, selected and copied, not changed
    /// (`aria-readonly`).
    ReadOnly,
    /// A form can't be sent without its value (`aria-required`).
    Required,
    /// A text field that takes several lines (`aria-multiline`).
    Multiline,
    /// Its content is loading or changing (`aria-busy`): a list waiting
    /// for its next page.
    Busy,
    /// The item its composite announces as highlighted while focus stays
    /// elsewhere in it (`aria-activedescendant`): a combobox's highlighted
    /// option. One item of a composite holds it at a time.
    ActiveDescendant,
    /// The current item of a set (`aria-current="page"`): the link to the
    /// page shown, the step a person is on.
    Current,
    /// The controls inside it are out of Tab's order, reached by the
    /// arrow keys (a grid's row, whose controls Left and Right reach):
    /// Tab stops at it, if it is a stop, and passes over them.
    ArrowsOnly,
}

impl State {
    /// Its bit in the element's state (`crate::graph`).
    pub(crate) fn bit(self) -> u32 {
        use crate::graph as g;
        match self.into_exhaustive() {
            state_views::Owned::Checked => g::CHECKED,
            state_views::Owned::Selected => g::SELECTED,
            state_views::Owned::Expanded => g::EXPANDED,
            state_views::Owned::Disabled => g::DISABLED,
            state_views::Owned::Hover => g::HOVER,
            state_views::Owned::Pressed => g::ACTIVE,
            state_views::Owned::Focus => g::FOCUS,
            state_views::Owned::FocusVisible => g::FOCUS_VISIBLE,
            state_views::Owned::FocusWithin => g::FOCUS_WITHIN,
            state_views::Owned::Indeterminate => g::INDETERMINATE,
            state_views::Owned::Open => g::OPEN,
            state_views::Owned::Invalid => g::INVALID,
            state_views::Owned::Placeholder => g::PLACEHOLDER_SHOWN,
            state_views::Owned::Dragging => g::DRAGGING,
            state_views::Owned::ReadOnly => g::READ_ONLY,
            state_views::Owned::Required => g::REQUIRED,
            state_views::Owned::Multiline => g::MULTILINE,
            state_views::Owned::ActiveDescendant => g::ACTIVE_DESCENDANT,
            state_views::Owned::Busy => g::BUSY,
            state_views::Owned::Current => g::CURRENT,
            state_views::Owned::ArrowsOnly => g::ARROWS_ONLY,
        }
    }

    /// Whether assistive technology reads it.
    pub(crate) fn is_semantic(self) -> bool {
        matches!(
            self,
            State::Checked
                | State::Indeterminate
                | State::Selected
                | State::Expanded
                | State::Disabled
                | State::Invalid
                | State::ReadOnly
                | State::Required
                | State::Multiline
                | State::ActiveDescendant
                | State::Busy
                | State::Current
        )
    }
}

impl crate::name::Names<crate::name::kind::State> for State {}

impl Semantics {
    pub(crate) fn set(&mut self, state: State, on: bool) {
        match state {
            State::Checked => self.checked = Some(on),
            State::Selected => self.selected = Some(on),
            State::Expanded => self.expanded = Some(on),
            State::Disabled => self.disabled = on,
            State::Invalid => self.invalid = on,
            State::ReadOnly => self.read_only = on,
            State::Required => self.required = on,
            State::Indeterminate => self.mixed = on,
            State::Multiline => self.multiline = on,
            State::ActiveDescendant => self.active_descendant = on,
            State::Busy => self.busy = on,
            State::Current => self.current = on,
            _ => {}
        }
    }
}

pub(crate) fn escape(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&alloc::format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The tree as JSON, for the web host and test tools: every node, bounds
/// in window coordinates. Besides role, name and bounds a node carries what
/// it has of `level`, `checked` (`true`, `false` or `"mixed"`), `selected`,
/// `expanded`, `hasPopup`, `value`, `valueStep`, `valueText`, `orientation`,
/// `posInSet` with `setSize`, `activeDescendant` (a node id), `multiline`,
/// `disabled`, `invalid`, `readOnly`, `required`, `busy`, `roleDescription`,
/// `href` and `scroll`; in a grid or tree, `rowIndex`, `rowCount`,
/// `colIndex`, `colCount`, `colSpan` and `sort`.
pub fn to_json(nodes: &[A11yNode]) -> String {
    let mut out = String::from("[");
    for (i, node) in nodes.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        node_json(&mut out, node, None);
    }
    out.push(']');
    out
}

/// One node as a JSON object; with `children` (a retained update) its
/// child ids too.
fn node_json(out: &mut String, node: &A11yNode, children: Option<&[u64]>) {
    out.push_str(&alloc::format!("{{\"id\":{},\"parent\":", node.id));
    match node.parent {
        Some(parent) => out.push_str(&alloc::format!("{parent}")),
        None => out.push_str("null"),
    }
    out.push_str(",\"role\":");
    escape(out, node.role.aria());
    if let Some(level) = node.level {
        out.push_str(&alloc::format!(",\"level\":{level}"));
    }
    let s = node.structure;
    for (key, v) in [("rowIndex", s.row_index), ("rowCount", s.row_count), ("colIndex", s.col_index), ("colCount", s.col_count), ("colSpan", s.col_span)] {
        if let Some(v) = v { out.push_str(&alloc::format!(",\"{key}\":{v}")); }
    }
    if let Some(sort) = s.sort {
        out.push_str(",\"sort\":");
        escape(out, sort.aria());
    }
    out.push_str(",\"name\":");
    escape(out, &node.name);
    if !node.description.is_empty() {
        out.push_str(",\"description\":");
        escape(out, &node.description);
    }
    let b = node.bounds;
    out.push_str(&alloc::format!(",\"x\":{},\"y\":{},\"w\":{},\"h\":{}", b.x, b.y, b.width, b.height));
    out.push_str(&alloc::format!(",\"focusable\":{},\"focused\":{}", node.focusable, node.focused));
    if node.live {
        out.push_str(if node.live_assertive { ",\"live\":\"assertive\"" } else { ",\"live\":\"polite\"" });
    }
    if node.mixed {
        out.push_str(",\"checked\":\"mixed\"");
    } else if let Some(checked) = node.checked {
        out.push_str(&alloc::format!(",\"checked\":{checked}"));
    }
    if let Some(selected) = node.selected {
        out.push_str(&alloc::format!(",\"selected\":{selected}"));
    }
    if let Some(expanded) = node.expanded {
        out.push_str(&alloc::format!(",\"expanded\":{expanded}"));
    }
    if let Some(popup) = node.has_popup {
        out.push_str(",\"hasPopup\":");
        escape(out, popup.aria());
    }
    if let Some(id) = node.controls { out.push_str(&alloc::format!(",\"controls\":{id}")); }
    if let Some(id) = node.labelled_by { out.push_str(&alloc::format!(",\"labelledBy\":{id}")); }
    if let Some(id) = node.also_labelled_by { out.push_str(&alloc::format!(",\"alsoLabelledBy\":{id}")); }
    if let Some(name) = &node.own_label { out.push_str(",\"ownLabel\":"); escape(out, name); }
    if let Some(id) = node.described_by { out.push_str(&alloc::format!(",\"describedBy\":{id}")); }
    if let Some(id) = node.also_described_by { out.push_str(&alloc::format!(",\"alsoDescribedBy\":{id}")); }
    if let Some(id) = node.details { out.push_str(&alloc::format!(",\"details\":{id}")); }
    if let Some(kind) = node.password {
        out.push_str(match kind {
            crate::editing::PasswordKind::Current => ",\"password\":\"current-password\"",
            crate::editing::PasswordKind::New => ",\"password\":\"new-password\"",
        });
    }
    if node.editable_text { out.push_str(",\"editableText\":true"); }
    if let Some(a) = node.autocomplete {
        out.push_str(",\"autocomplete\":");
        escape(out, a.aria());
    }
    if let Some([now, min, max]) = node.value {
        out.push_str(&alloc::format!(",\"value\":[{now},{min},{max}]"));
    }
    if let Some(step) = node.value_step {
        out.push_str(&alloc::format!(",\"valueStep\":{step}"));
    }
    if let Some(text) = &node.value_text {
        out.push_str(",\"valueText\":");
        escape(out, text);
    }
    if let Some(orientation) = node.orientation {
        out.push_str(",\"orientation\":");
        escape(out, orientation.aria());
    }
    if let (Some(pos), Some(size)) = (node.pos_in_set, node.size_of_set) {
        out.push_str(&alloc::format!(",\"posInSet\":{pos},\"setSize\":{size}"));
    }
    if let Some(id) = node.active_descendant {
        out.push_str(&alloc::format!(",\"activeDescendant\":{id}"));
    }
    if node.multiline {
        out.push_str(",\"multiline\":true");
    }
    if node.skip_tab {
        out.push_str(",\"skipTab\":true");
    }
    if node.disabled {
        out.push_str(",\"disabled\":true");
    }
    if node.invalid {
        out.push_str(",\"invalid\":true");
    }
    if node.read_only {
        out.push_str(",\"readOnly\":true");
    }
    if node.required {
        out.push_str(",\"required\":true");
    }
    if node.busy {
        out.push_str(",\"busy\":true");
    }
    if node.multiselectable {
        out.push_str(",\"multiselectable\":true");
    }
    if node.current {
        out.push_str(",\"current\":true,\"currentKind\":");
        escape(out, node.current_kind.aria());
    }
    if !node.role_description.is_empty() {
        out.push_str(",\"roleDescription\":");
        escape(out, &node.role_description);
    }
    if let Some(href) = &node.href {
        out.push_str(",\"href\":");
        escape(out, href);
    }
    if let Some(id) = node.element_id {
        out.push_str(",\"key\":");
        escape(out, &alloc::format!("{id}"));
    }
    if let Some((x, y)) = node.scroll {
        out.push_str(&alloc::format!(",\"scroll\":[{x},{y}]"));
    }
    if let Some(children) = children {
        ids_json(out, "children", children);
    }
    out.push('}');
}

fn ids_json(out: &mut String, key: &str, ids: &[u64]) {
    out.push_str(&alloc::format!(",\"{key}\":["));
    for (i, id) in ids.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&alloc::format!("{id}"));
    }
    out.push(']');
}

/// The id of the tree's root: the window itself, parent of every node
/// whose `parent` is `None`. Element ids start at 1.
pub const ROOT: u64 = 0;

/// A node as a retained update carries it: bounds relative to its
/// parent's content (the parent's top-left, moved by the parent's scroll
/// offset), and its children in reading order.
#[derive(Clone, Debug, PartialEq)]
pub struct UpdateNode {
    /// The node, its `bounds` relative to its parent's content.
    pub node: A11yNode,
    /// Its children's ids, in reading order.
    pub children: Vec<u64>,
}

/// What changed in the accessibility tree since the last update, shaped
/// as AccessKit's `TreeUpdate`: every node that is new or differs (its
/// properties, relative bounds or children), the root's children (the
/// window, `ROOT`) when they change; the nodes no longer there; and where
/// focus is. A node absent from every children list is gone, as in AccessKit;
/// `removed` lists them for hosts that keep their own map.
///
/// Bounds relative to the parent make updates local: a moved panel
/// changes one node, not its subtree, and a scroll changes only the
/// scroll container's `scroll`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeUpdate {
    /// The top-level nodes, when they changed (always in the first update).
    pub root: Option<Vec<u64>>,
    /// New and changed nodes, parents before children.
    pub nodes: Vec<UpdateNode>,
    /// Nodes that were in the tree and no longer are.
    pub removed: Vec<u64>,
    /// The focused node, if any.
    pub focus: Option<u64>,
}

impl TreeUpdate {
    /// Whether nothing changed.
    pub fn is_empty(&self) -> bool {
        self.root.is_none() && self.nodes.is_empty() && self.removed.is_empty()
    }

    /// The update as JSON for the web host (`craft_a11y_update`):
    /// `{"nodes":[{...,"children":[..]}],"removed":[..],"focus":id|null}`;
    /// the root is `{"id":0,"children":[..]}`.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out, &[]);
        out
    }

    fn write_json(&self, out: &mut String, geometry: &[(u64, Bounds)]) {
        out.push_str("{\"nodes\":[");
        if let Some(children) = &self.root {
            out.push_str("{\"id\":0");
            ids_json(out, "children", children);
            out.push('}');
        }
        for (i, entry) in self.nodes.iter().enumerate() {
            if i > 0 || self.root.is_some() {
                out.push(',');
            }
            node_json(out, &entry.node, Some(&entry.children));
        }
        out.push(']');
        if !geometry.is_empty() {
            out.push_str(",\"geometry\":[");
            for (i, (id, b)) in geometry.iter().enumerate() {
                if i > 0 { out.push(','); }
                let _ = write!(out, "{id},{},{},{},{}", b.x, b.y, b.width, b.height);
            }
            out.push(']');
        }
        ids_json(out, "removed", &self.removed);
        match self.focus {
            Some(id) => { let _ = write!(out, ",\"focus\":{id}}}"); }
            None => out.push_str(",\"focus\":null}"),
        }
    }
}

/// The accessibility tree as last sent, to send only what changes
/// (`Retained::update`). Hosts that push the tree to the platform (the web
/// mirror, AccessKit) keep one per window and update it after each frame.
#[derive(Default)]
pub struct Retained {
    nodes: Vec<A11yNode>,
    links: Vec<Links>,
    root: Option<Vec<u64>>,
}

/// The relationships implied by the ordered (id, parent) pairs. Parent
/// indices point backward, children are IDs in reading order.
struct Links {
    parent: Option<usize>,
    children: Vec<u64>,
}

impl Retained {
    /// Nothing sent yet: the next update carries the whole tree.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forget what was sent: the next update carries the whole tree (a
    /// host that rebuilt its mirror).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// What changed between the tree last sent and `nodes` (the
    /// accessibility list, parents first, bounds in window coordinates),
    /// which becomes the tree sent. Only the changed nodes are copied.
    pub fn update(&mut self, nodes: Vec<A11yNode>) -> TreeUpdate {
        self.diff(nodes, None)
    }

    /// The web mirror can move and size a known node without replacing its
    /// semantics or rebuilding its children. Keep the legacy update intact
    /// for hosts that have not opted into this representation.
    pub(crate) fn write_patch(&mut self, nodes: Vec<A11yNode>, out: &mut String) {
        out.clear();
        let mut geometry = Vec::new();
        let update = self.diff(nodes, Some(&mut geometry));
        if !update.is_empty() || !geometry.is_empty() {
            update.write_json(out, &geometry);
        }
    }

    fn diff(&mut self, mut nodes: Vec<A11yNode>, mut geometry: Option<&mut Vec<(u64, Bounds)>>) -> TreeUpdate {
        let mut update = TreeUpdate::default();
        // A resize or scroll usually leaves every edge in place. Matching
        // both IDs and parents in order also verifies sibling order.
        let same_tree = self.root.is_some() && self.nodes.len() == nodes.len()
            && self.nodes.iter().zip(&nodes).all(|(a, b)| a.id == b.id && a.parent == b.parent);
        let previous = if same_tree {
            None
        } else {
            let mut index = hashbrown::HashMap::<u64, usize>::with_capacity(nodes.len());
            let mut links: Vec<Links> = Vec::with_capacity(nodes.len());
            let mut root = Vec::new();
            for (i, node) in nodes.iter().enumerate() {
                let parent = node.parent.and_then(|id| index.get(&id).copied());
                match parent {
                    Some(p) => links[p].children.push(node.id),
                    None => root.push(node.id),
                }
                links.push(Links { parent, children: Vec::new() });
                index.insert(node.id, i);
            }
            if self.root.as_ref() != Some(&root) {
                update.root = Some(root.clone());
                self.root = Some(root);
            }
            // After a structural edit only compare against an old node
            // with the same ID and unchanged child list.
            let mut matching = alloc::vec![None; nodes.len()];
            for (old, node) in self.nodes.iter().enumerate() {
                match index.get(&node.id) {
                    Some(&i) if self.links[old].children == links[i].children => matching[i] = Some(old),
                    Some(_) => {}
                    None => update.removed.push(node.id),
                }
            }
            update.removed.sort_unstable();
            self.links = links;
            Some(matching)
        };
        // Convert children before parents, while the latter still carry
        // their absolute content origins. This also covers nested scrolls.
        for i in (0..nodes.len()).rev() {
            if let Some(p) = self.links[i].parent {
                let parent = &nodes[p];
                let (sx, sy) = parent.scroll.unwrap_or_default();
                let (ox, oy) = (parent.bounds.x - sx, parent.bounds.y - sy);
                nodes[i].bounds.x -= ox;
                nodes[i].bounds.y -= oy;
            }
        }
        for (i, node) in nodes.iter().enumerate() {
            if node.focused { update.focus = Some(node.id); }
            if let Some(old) = previous.as_ref().map_or(Some(i), |matching| matching[i]) {
                let old = &mut self.nodes[old];
                // Compare every other field, including scroll and focus.
                // The old list is discarded below.
                let moved = old.bounds != node.bounds;
                old.bounds = node.bounds;
                if old == node {
                    if !moved { continue; }
                    if let Some(changes) = &mut geometry {
                        changes.push((node.id, node.bounds));
                        continue;
                    }
                }
            }
            update.nodes.push(UpdateNode { node: node.clone(), children: self.links[i].children.clone() });
        }
        self.nodes = nodes;
        update
    }
}

/// An element's headless identity: its id, role, label and states, the same
/// in every locale and with nothing rendered (`docs/history/STYLING.md` §4.10). `M` is
/// the app's message type; labels from its messages come back typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Semantic<M> {
    /// Its id, when the app gave it one.
    pub id: Option<crate::name::Id>,
    /// What it is: a button, a link, a heading.
    pub role: Role,
    /// What it is called.
    pub label: Label<M>,
    /// Its states: focus, checked, selected and the rest.
    pub states: States,
    /// The exposed elements inside it, in reading order.
    pub children: Vec<Semantic<M>>,
}

/// The states assistive technology reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct States {
    /// Whether it can take keyboard focus.
    pub focusable: bool,
    /// Whether it has focus now.
    pub focused: bool,
    /// Checked or not; `None` when it cannot be checked.
    pub checked: Option<bool>,
    /// Neither checked nor unchecked: some of a group.
    pub mixed: bool,
    /// The chosen tab, option or row; `None` when it cannot be selected.
    pub selected: Option<bool>,
    /// Whether what it controls is shown; `None` when it controls nothing.
    pub expanded: Option<bool>,
    /// Shown but not usable.
    pub disabled: bool,
    /// Its value is not accepted.
    pub invalid: bool,
    /// Its value cannot be changed.
    pub read_only: bool,
    /// A form needs its value.
    pub required: bool,
    /// A text field that takes several lines.
    pub multiline: bool,
    /// Value, minimum, maximum.
    pub value: Option<[f32; 3]>,
    /// How far one step moves the value.
    pub value_step: Option<f32>,
    /// The value as text, as a select's chosen option.
    pub value_text: Option<String>,
    /// Which way it runs.
    pub orientation: Option<Orientation>,
    /// Its level in a hierarchy.
    pub level: Option<usize>,
    /// Its place in its set and the set's size, counted from 1.
    pub set_position: Option<(usize, usize)>,
    /// It is its composite's active descendant.
    pub active_descendant: bool,
    /// A description beyond the name.
    pub description: Option<String>,
    /// A link's target.
    pub href: Option<String>,
}

/// What an element is called. Typed as far as it can be: a message of the
/// app's type, else text that never went through a message, or a message
/// key this build doesn't know. Non-exhaustive across versions, so a script
/// built against an older app sees `Unknown` rather than a wrong match.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Label<M> {
    /// A message of the app's type.
    Message(M),
    /// Free text: user data, or a literal that never went through a message.
    Text(String),
    /// A message of another type, by its key.
    Unknown(MessageKey),
    /// No name.
    None,
}

/// A message by its text form (`IssueMsg::NewIssue`), when it has no typed
/// form here.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MessageKey(pub String);

/// What a [`Label`] is when it is not typed.
#[derive(Clone, Debug, PartialEq)]
pub enum Untyped {
    /// Free text: user data, or a literal that never went through a message.
    Text(String),
    /// A message of another type, by its key.
    Unknown(MessageKey),
}

/// A label matched exhaustively: a message, or none. Exempt from semver.
#[derive(Clone, Debug, PartialEq)]
pub enum ExhaustiveLabel<M> {
    /// A message of the app's type.
    Message(M),
    /// No name.
    None,
}

impl<M> Label<M> {
    /// The typed label, or what it is instead: lists the literals that
    /// never went through a message.
    pub fn try_into_exhaustive(self) -> Result<ExhaustiveLabel<M>, Untyped> {
        match self {
            Label::Message(message) => Ok(ExhaustiveLabel::Message(message)),
            Label::None => Ok(ExhaustiveLabel::None),
            Label::Text(text) => Err(Untyped::Text(text)),
            Label::Unknown(key) => Err(Untyped::Unknown(key)),
        }
    }

    /// The message it came from, when it is one of the app's type.
    pub fn message(&self) -> Option<&M> {
        match self {
            Label::Message(message) => Some(message),
            _ => None,
        }
    }
}

impl<M> Semantic<M> {
    /// This node and its descendants, in reading order.
    pub fn walk(&self) -> impl Iterator<Item = &Semantic<M>> {
        let mut stack = alloc::vec![self];
        core::iter::from_fn(move || {
            let node = stack.pop()?;
            stack.extend(node.children.iter().rev());
            Some(node)
        })
    }

    /// The first node in reading order that `matches`.
    pub fn find(&self, mut matches: impl FnMut(&Semantic<M>) -> bool) -> Option<&Semantic<M>> {
        self.walk().find(|node| matches(node))
    }
}

/// The tree of `nodes` (the accessibility list, parents first), under a
/// root standing for the window.
pub(crate) fn semantic_tree<M: crate::name::Message>(nodes: &[A11yNode]) -> Semantic<M> {
    fn build<M: crate::name::Message>(nodes: &[A11yNode], parent: Option<u64>) -> Vec<Semantic<M>> {
        nodes
            .iter()
            .filter(|node| node.parent == parent)
            .map(|node| Semantic {
                id: node.element_id,
                role: node.role,
                label: label(node),
                states: States {
                    focusable: node.focusable,
                    focused: node.focused,
                    checked: node.checked,
                    mixed: node.mixed,
                    selected: node.selected,
                    expanded: node.expanded,
                    disabled: node.disabled,
                    invalid: node.invalid,
                    read_only: node.read_only,
                    required: node.required,
                    multiline: node.multiline,
                    value: node.value,
                    value_step: node.value_step,
                    value_text: node.value_text.clone(),
                    orientation: node.orientation,
                    level: node.level,
                    set_position: node.pos_in_set.zip(node.size_of_set),
                    active_descendant: node.is_active_descendant,
                    description: (!node.description.is_empty()).then(|| node.description.clone()),
                    href: node.href.clone(),
                },
                children: build(nodes, Some(node.id)),
            })
            .collect()
    }
    fn label<M: crate::name::Message>(node: &A11yNode) -> Label<M> {
        match node.label_message {
            Some(name) => match crate::name::message_as::<M>(name) {
                Ok(message) => Label::Message(message),
                Err(key) => Label::Unknown(MessageKey(key)),
            },
            None if node.name.is_empty() => Label::None,
            None => Label::Text(node.name.clone()),
        }
    }
    Semantic { id: None, role: Role::Group, label: Label::None, states: States::default(), children: build(nodes, None) }
}
