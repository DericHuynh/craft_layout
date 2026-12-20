//! The accessibility tree as AccessKit sees it: a [`TreeUpdate`] of craft_ui
//! becomes an `accesskit::TreeUpdate` for a platform adapter (UI
//! Automation, AT-SPI, NSAccessibility through `accesskit_winit`).
//!
//! Each node's place is a translation from its parent's content, as
//! craft_ui's updates give it, so a moved panel or a scroll changes one
//! node here too: a scroll container's transform moves by its offset, and
//! its own box moves back by the same amount, while its children's
//! transforms stay as they were. The window node scales logical pixels to
//! the physical ones AccessKit expects.

use super::{Orientation, ROOT, Role, TreeUpdate};
use accesskit::{Affine, Node, NodeId, Rect, Toggled, TreeId, TreeInfo};
#[allow(unused_imports)]
use crate::alloc_prelude::*;

/// What assistive technology asked a node to do, for
/// `WebApp::a11y_action`: activate it or focus it. `None` for actions
/// craft_ui does not take yet.
pub fn accesskit_action(request: &accesskit::ActionRequest) -> Option<(u64, u32)> {
    let action = match request.action {
        accesskit::Action::Click => 0,
        accesskit::Action::Focus => 1,
        _ => return None,
    };
    Some((request.target_node.0, action))
}

/// `update` as AccessKit's tree update. `scale` is the window's physical
/// pixels per logical pixel; `first` marks the update that starts the
/// tree (it carries the tree's root and toolkit).
pub fn to_accesskit(update: &TreeUpdate, scale: f32, first: bool) -> accesskit::TreeUpdate {
    let mut nodes = Vec::with_capacity(update.nodes.len() + 1);
    if let Some(children) = &update.root {
        let mut window = Node::new(accesskit::Role::Window);
        window.set_children(children.iter().map(|&id| NodeId(id)).collect::<Vec<_>>());
        if scale != 1.0 {
            window.set_transform(Affine::scale(f64::from(scale)));
        }
        nodes.push((NodeId(ROOT), window));
    }
    for entry in &update.nodes {
        let n = &entry.node;
        let mut node = Node::new(if n.password.is_some() { accesskit::Role::PasswordInput } else if n.role == Role::TextInput && n.multiline { accesskit::Role::MultilineTextInput } else if n.role == Role::Combobox && n.autocomplete.is_some() { accesskit::Role::EditableComboBox } else { role(n.role) });
        let (sx, sy) = n.scroll.unwrap_or((0.0, 0.0));
        let (x, y) = (f64::from(n.bounds.x - sx), f64::from(n.bounds.y - sy));
        if x != 0.0 || y != 0.0 {
            node.set_transform(Affine::translate((x, y)));
        }
        let (sx, sy) = (f64::from(sx), f64::from(sy));
        node.set_bounds(Rect::new(sx, sy, sx + f64::from(n.bounds.width), sy + f64::from(n.bounds.height)));
        if let Some((x, y)) = n.scroll {
            node.set_scroll_x(f64::from(x));
            node.set_scroll_y(f64::from(y));
        }
        if !entry.children.is_empty() {
            node.set_children(entry.children.iter().map(|&id| NodeId(id)).collect::<Vec<_>>());
        }
        // A text's words are its value; everything else has a label.
        if !n.name.is_empty() {
            if n.role == Role::Text { node.set_value(n.name.as_str()) } else { node.set_label(n.name.as_str()) }
        }
        if let Some(id) = n.described_by {
            node.set_described_by([Some(id), n.also_described_by].into_iter().flatten().map(NodeId).collect::<Vec<_>>());
        }
        if let Some(id) = n.details {
            node.set_details(alloc::vec![NodeId(id)]);
        } else if !n.description.is_empty() {
            node.set_description(n.description.as_str());
        }
        if let Some(level) = n.level {
            node.set_level(level.max(1));
        }
        if n.mixed {
            node.set_toggled(Toggled::Mixed);
        } else if let Some(checked) = n.checked {
            node.set_toggled(if checked { Toggled::True } else { Toggled::False });
        }
        if let Some(orientation) = n.orientation {
            node.set_orientation(match orientation {
                Orientation::Horizontal => accesskit::Orientation::Horizontal,
                Orientation::Vertical => accesskit::Orientation::Vertical,
            });
        }
        // AccessKit counts rows and columns from 0, ARIA from 1.
        let s = n.structure;
        if let Some(i) = s.row_index { node.set_row_index(i.saturating_sub(1)); }
        if let Some(c) = s.row_count { node.set_row_count(c); }
        if let Some(i) = s.col_index { node.set_column_index(i.saturating_sub(1)); }
        if let Some(c) = s.col_count { node.set_column_count(c); }
        if let Some(span) = s.col_span { node.set_column_span(span); }
        if let Some(sort) = s.sort {
            node.set_sort_direction(match sort {
                crate::a11y::Sort::Ascending => accesskit::SortDirection::Ascending,
                crate::a11y::Sort::Descending => accesskit::SortDirection::Descending,
                crate::a11y::Sort::Other => accesskit::SortDirection::Other,
            });
        }
        if let (Some(pos), Some(size)) = (n.pos_in_set, n.size_of_set) {
            node.set_position_in_set(pos);
            node.set_size_of_set(size);
        }
        if let Some(id) = n.active_descendant {
            node.set_active_descendant(NodeId(id));
        }
        if let Some(id) = n.controls { node.set_controls(alloc::vec![NodeId(id)]); }
        if let Some(id) = n.labelled_by {
            node.set_labelled_by(core::iter::once(id).chain(n.also_labelled_by).map(NodeId).collect::<Vec<_>>());
        }
        if let Some(a) = n.autocomplete {
            use crate::a11y::Autocomplete;
            node.set_auto_complete(match a {
                Autocomplete::List => accesskit::AutoComplete::List,
                Autocomplete::Inline => accesskit::AutoComplete::Inline,
                Autocomplete::Both => accesskit::AutoComplete::Both,
            });
        }
        if let Some(selected) = n.selected {
            node.set_selected(selected);
        }
        if let Some(popup) = n.has_popup {
            node.set_has_popup(match popup {
                crate::a11y::Popup::Menu => accesskit::HasPopup::Menu,
                crate::a11y::Popup::Listbox => accesskit::HasPopup::Listbox,
                crate::a11y::Popup::Tree => accesskit::HasPopup::Tree,
                crate::a11y::Popup::Grid => accesskit::HasPopup::Grid,
                crate::a11y::Popup::Dialog => accesskit::HasPopup::Dialog,
            });
        }
        if let Some(expanded) = n.expanded {
            node.set_expanded(expanded);
        }
        if n.disabled {
            node.set_disabled();
        }
        if n.invalid {
            node.set_invalid(accesskit::Invalid::True);
        }
        if n.read_only {
            node.set_read_only();
        }
        if n.required {
            node.set_required();
        }
        if n.busy {
            node.set_busy();
        }
        if n.multiselectable {
            node.set_multiselectable();
        }
        if n.current {
            node.set_aria_current(match n.current_kind {
                super::CurrentKind::Page => accesskit::AriaCurrent::Page,
                super::CurrentKind::Step => accesskit::AriaCurrent::Step,
                super::CurrentKind::Date => accesskit::AriaCurrent::Date,
                super::CurrentKind::Time => accesskit::AriaCurrent::Time,
                super::CurrentKind::Location => accesskit::AriaCurrent::Location,
                super::CurrentKind::Item => accesskit::AriaCurrent::True,
            });
        }
        if !n.role_description.is_empty() {
            node.set_role_description(n.role_description.as_str());
        }
        if let Some([now, min, max]) = n.value {
            node.set_numeric_value(f64::from(now));
            node.set_min_numeric_value(f64::from(min));
            node.set_max_numeric_value(f64::from(max));
        }
        if let Some(step) = n.value_step {
            node.set_numeric_value_step(f64::from(step));
        }
        if let Some(text) = &n.value_text {
            node.set_value(text.as_str());
        }
        if let Some(href) = &n.href {
            node.set_url(href.as_str());
        }
        if n.live {
            node.set_live(if n.live_assertive { accesskit::Live::Assertive } else { accesskit::Live::Polite });
        }
        if let Some(id) = n.element_id {
            node.set_author_id(alloc::format!("{id}"));
        }
        if n.focusable && !n.disabled {
            node.add_action(accesskit::Action::Focus);
        }
        // A click listener is what activation reaches: a role alone does
        // nothing when activated.
        if n.clickable && !n.disabled {
            node.add_action(accesskit::Action::Click);
        }
        nodes.push((NodeId(n.id), node));
    }
    accesskit::TreeUpdate {
        nodes,
        tree: first.then(|| {
            let mut tree = TreeInfo::new(NodeId(ROOT));
            tree.toolkit_name = Some(String::from("craft_ui"));
            tree
        }),
        tree_id: TreeId::ROOT,
        focus: NodeId(update.focus.unwrap_or(ROOT)),
    }
}

fn role(role: Role) -> accesskit::Role {
    use accesskit::Role as A;
    match role {
        Role::Button => A::Button,
        Role::Link => A::Link,
        Role::Heading(_) => A::Heading,
        Role::Text => A::Label,
        Role::TextInput => A::TextInput,
        Role::Checkbox => A::CheckBox,
        Role::Switch => A::Switch,
        Role::List => A::List,
        Role::ListItem => A::ListItem,
        Role::Image => A::Image,
        Role::Dialog => A::Dialog,
        Role::AlertDialog => A::AlertDialog,
        Role::Alert => A::Alert,
        Role::Status => A::Status,
        Role::Log => A::Log,
        Role::MenuBar => A::MenuBar,
        Role::Toolbar => A::Toolbar,
        Role::Searchbox => A::SearchInput,
        Role::Tooltip => A::Tooltip,
        Role::Radio => A::RadioButton,
        Role::RadioGroup => A::RadioGroup,
        Role::Slider => A::Slider,
        Role::SpinButton => A::SpinButton,
        Role::ProgressBar => A::ProgressIndicator,
        Role::Meter => A::Meter,
        Role::Tab => A::Tab,
        Role::TabList => A::TabList,
        Role::TabPanel => A::TabPanel,
        Role::Navigation => A::Navigation,
        Role::Main => A::Main,
        Role::Banner => A::Banner,
        Role::ContentInfo => A::ContentInfo,
        Role::Complementary => A::Complementary,
        Role::Form => A::Form,
        Role::Search => A::Search,
        Role::Menu => A::Menu,
        Role::MenuItem => A::MenuItem,
        Role::MenuItemCheckbox => A::MenuItemCheckBox,
        Role::MenuItemRadio => A::MenuItemRadio,
        Role::Listbox => A::ListBox,
        Role::Option => A::ListBoxOption,
        Role::Combobox => A::ComboBox,
        Role::Table => A::Table,
        Role::Row => A::Row,
        Role::ColumnHeader => A::ColumnHeader,
        Role::Cell => A::Cell,
        Role::Grid => A::Grid,
        Role::GridCell => A::GridCell,
        Role::TreeGrid => A::TreeGrid,
        Role::RowGroup => A::RowGroup,
        Role::RowHeader => A::RowHeader,
        Role::Insertion => A::ContentInsertion,
        Role::Deletion => A::ContentDeletion,
        Role::Tree => A::Tree,
        Role::TreeItem => A::TreeItem,
        Role::Separator => A::Splitter,
        Role::Region => A::Region,
        Role::ScrollRegion => A::ScrollView,
        Role::Group => A::Group,
        Role::Application => A::Application,
        Role::Presentation => A::GenericContainer,
    }
}
