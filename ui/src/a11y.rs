//! Accessibility: the element graph as assistive technology sees it.
//!
//! craft_ui draws everything into one canvas, which screen readers cannot
//! read. So the graph also describes itself as an accessibility tree
//! (`Graph::accessibility`): every element with meaning, its role, its
//! accessible name, where it is, and whether it is focusable or focused.
//! The web host mirrors that tree into an invisible DOM over the canvas
//! (`web/craft-canvas.js`, `syncAccessibility`), as Google Docs and Flutter
//! do, and routes the DOM's focus and activation back (`WebApp::a11y_action`).
//!
//! Roles are inferred where they are clear (a focusable box with a click
//! handler is a button, a scroll container a scroll region, text is text)
//! and set with `.role(..)` and `.aria_label(..)` otherwise.

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::paint::Bounds;

/// What an element is, for assistive technology.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    Link,
    Heading(u8),
    Text,
    TextInput,
    Checkbox,
    Switch,
    List,
    ListItem,
    Image,
    Dialog,
    AlertDialog,
    Alert,
    Radio,
    RadioGroup,
    Slider,
    ProgressBar,
    Tab,
    TabList,
    TabPanel,
    Navigation,
    Menu,
    MenuItem,
    Listbox,
    Option,
    Combobox,
    Table,
    Row,
    Cell,
    Tree,
    TreeItem,
    Separator,
    Region,
    ScrollRegion,
    Group,
    /// Present only for its children: not exposed itself.
    Presentation,
}

impl Role {
    /// Whether it takes its name from its text (ARIA's "name from
    /// content"), which then is not read again as separate text.
    pub fn named_by_content(self) -> bool {
        matches!(
            self,
            Role::Button | Role::Link | Role::Heading(_) | Role::Checkbox | Role::Switch | Role::Radio | Role::Tab | Role::MenuItem | Role::Option | Role::TreeItem | Role::Cell
        )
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
            Role::Radio => "radio",
            Role::RadioGroup => "radiogroup",
            Role::Slider => "slider",
            Role::ProgressBar => "progressbar",
            Role::Tab => "tab",
            Role::TabList => "tablist",
            Role::TabPanel => "tabpanel",
            Role::Navigation => "navigation",
            Role::Menu => "menu",
            Role::MenuItem => "menuitem",
            Role::Listbox => "listbox",
            Role::Option => "option",
            Role::Combobox => "combobox",
            Role::Table => "table",
            Role::Row => "row",
            Role::Cell => "cell",
            Role::Tree => "tree",
            Role::TreeItem => "treeitem",
            Role::Separator => "separator",
            Role::Region => "region",
            Role::ScrollRegion => "region",
            Role::Group => "group",
            Role::Presentation => "presentation",
        }
    }
}

/// An element's declared semantics.
#[derive(Debug, Default, PartialEq)]
pub struct Semantics {
    pub role: Option<Role>,
    pub(crate) label: Option<crate::graph::ElementText>,
    pub(crate) href: Option<crate::graph::ElementText>,
    pub checked: Option<bool>,
    /// The chosen tab, option or row (`aria-selected`).
    pub selected: Option<bool>,
    /// Whether what it controls is shown (`aria-expanded`).
    pub expanded: Option<bool>,
    /// Shown but not usable (`aria-disabled`).
    pub disabled: bool,
    /// A range's value, minimum and maximum (`aria-valuenow`, `-min`,
    /// `-max`).
    pub value: Option<[f32; 3]>,
    /// The value as text (`aria-valuetext`), as a select's chosen option.
    pub(crate) value_text: Option<crate::graph::ElementText>,
    /// A description beyond the name (`aria-description`).
    pub(crate) description: Option<crate::graph::ElementText>,
}

/// One node of the accessibility tree.
#[derive(Clone, Debug, PartialEq)]
pub struct A11yNode {
    /// Stable while the element lives.
    pub id: u64,
    /// The nearest exposed ancestor.
    pub parent: Option<u64>,
    pub role: Role,
    pub name: String,
    pub description: String,
    /// Where it is drawn, in logical pixels.
    pub bounds: Bounds,
    pub focusable: bool,
    /// Focusable, but Tab passes over it.
    pub skip_tab: bool,
    pub focused: bool,
    pub checked: Option<bool>,
    pub selected: Option<bool>,
    pub expanded: Option<bool>,
    pub disabled: bool,
    /// Value, minimum, maximum.
    pub value: Option<[f32; 3]>,
    pub value_text: Option<String>,
    pub href: Option<String>,
}

/// A state assistive technology reads from an element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Checked,
    Selected,
    Expanded,
    Disabled,
}

impl Semantics {
    pub(crate) fn set(&mut self, state: State, on: bool) {
        match state {
            State::Checked => self.checked = Some(on),
            State::Selected => self.selected = Some(on),
            State::Expanded => self.expanded = Some(on),
            State::Disabled => self.disabled = on,
        }
    }
}

fn escape(out: &mut String, s: &str) {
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

/// The tree as JSON, for the web host.
pub fn to_json(nodes: &[A11yNode]) -> String {
    let mut out = String::from("[");
    for (i, node) in nodes.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&alloc::format!("{{\"id\":{},\"parent\":", node.id));
        match node.parent {
            Some(parent) => out.push_str(&alloc::format!("{parent}")),
            None => out.push_str("null"),
        }
        out.push_str(",\"role\":");
        escape(&mut out, node.role.aria());
        if let Role::Heading(level) = node.role {
            out.push_str(&alloc::format!(",\"level\":{level}"));
        }
        out.push_str(",\"name\":");
        escape(&mut out, &node.name);
        if !node.description.is_empty() {
            out.push_str(",\"description\":");
            escape(&mut out, &node.description);
        }
        let b = node.bounds;
        out.push_str(&alloc::format!(",\"x\":{},\"y\":{},\"w\":{},\"h\":{}", b.x, b.y, b.width, b.height));
        out.push_str(&alloc::format!(",\"focusable\":{},\"focused\":{}", node.focusable, node.focused));
        if let Some(checked) = node.checked {
            out.push_str(&alloc::format!(",\"checked\":{checked}"));
        }
        if let Some(selected) = node.selected {
            out.push_str(&alloc::format!(",\"selected\":{selected}"));
        }
        if let Some(expanded) = node.expanded {
            out.push_str(&alloc::format!(",\"expanded\":{expanded}"));
        }
        if let Some([now, min, max]) = node.value {
            out.push_str(&alloc::format!(",\"value\":[{now},{min},{max}]"));
        }
        if let Some(text) = &node.value_text {
            out.push_str(",\"valueText\":");
            escape(&mut out, text);
        }
        if node.skip_tab {
            out.push_str(",\"skipTab\":true");
        }
        if node.disabled {
            out.push_str(",\"disabled\":true");
        }
        if let Some(href) = &node.href {
            out.push_str(",\"href\":");
            escape(&mut out, href);
        }
        out.push('}');
    }
    out.push(']');
    out
}
