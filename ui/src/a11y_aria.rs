//! ARIA snapshots: the accessibility tree as Playwright's `ariaSnapshot()`
//! YAML, and its templates (`toMatchAriaSnapshot`) checked against a tree.
//!
//! [`snapshot`] gives, for a frame, the YAML Playwright gives for the web
//! host's mirror of it (`applyAccessibility` in `craft-canvas.js`), line for
//! line, so one template checks the app in a headless test
//! (`Harness::assert_aria_snapshot`) and in a browser
//! (`expect(page.locator('[role=application]').first()).toMatchAriaSnapshot(..)`):
//!
//! ```yaml
//! - heading "Settings" [level=1]
//! - checkbox "Mentions" [checked]
//! - checkbox "All" [checked=mixed]
//! - link "Docs":
//!   - /url: https://example.com
//! - text: saved 2
//! ```
//!
//! It follows the mirror's DOM where the DOM differs from the tree: text
//! runs between controls merge into one `text:` line, a button's or a
//! link's or a text box's children follow it (those elements hold no
//! others), and `presentation` nodes leave only their children.
//!
//! [`matches()`] checks a template as Playwright does: each list in the
//! template is found, in order, among a node's children, with others
//! between allowed; a node in the template without a name, or without a
//! state, matches any. Names and texts in `/slashes/` are regular
//! expressions in Playwright; here they are refused, with the reason.

#[allow(unused_imports)]
use crate::alloc_prelude::*;

use super::{A11yNode, Role};

/// A node of the snapshot: an element with a role, or text.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Text(String),
    Node(Node),
}

/// A checkbox's state as Playwright reads it: `aria-checked` is `true`,
/// `false` or `mixed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Checked {
    False,
    True,
    Mixed,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Node {
    role: &'static str,
    name: String,
    checked: Option<Checked>,
    /// A toggle button's state (`aria-pressed`).
    pressed: Option<Checked>,
    disabled: Option<bool>,
    expanded: Option<bool>,
    level: Option<u8>,
    selected: Option<bool>,
    url: Option<String>,
    children: Vec<Item>,
}

const CHECKED: &[&str] = &["checkbox", "menuitemcheckbox", "option", "radio", "switch", "menuitemradio", "treeitem"];
const DISABLED: &[&str] = &[
    "application", "button", "composite", "gridcell", "group", "input", "link", "menuitem", "scrollbar", "separator", "tab", "checkbox", "columnheader",
    "combobox", "grid", "listbox", "menu", "menubar", "menuitemcheckbox", "menuitemradio", "option", "radio", "radiogroup", "row", "rowheader", "searchbox",
    "select", "slider", "spinbutton", "switch", "tablist", "textbox", "toolbar", "tree", "treegrid", "treeitem",
];
const EXPANDED: &[&str] = &[
    "application", "button", "checkbox", "combobox", "gridcell", "link", "listbox", "menuitem", "row", "rowheader", "tab", "treeitem", "columnheader",
    "menuitemcheckbox", "menuitemradio", "switch",
];
const SELECTED: &[&str] = &["gridcell", "option", "row", "tab", "rowheader", "columnheader", "treeitem"];
/// Roles whose `aria-level` Playwright reports (a heading's from its role).
const LEVEL: &[&str] = &["listitem", "row", "treeitem"];

/// Roles named by their content when nothing else names them (ARIA's
/// "name from content").
const NAMED_BY_CONTENT: &[&str] = &[
    "button", "cell", "checkbox", "columnheader", "gridcell", "heading", "link", "menuitem", "menuitemcheckbox", "menuitemradio", "option", "radio",
    "row", "rowheader", "switch", "tab", "tooltip", "treeitem",
];

/// The text of the elements inside `nodes[i]`'s element, as the browser
/// names an element from its content (accname 1.2, as Playwright computes
/// it): each one's name, a field's value, the text of those that take
/// their name from content, joined by spaces (the mirror's elements are
/// blocks).
fn content(nodes: &[A11yNode], kids: &hashbrown::HashMap<Option<u64>, Vec<usize>>, i: usize) -> String {
    let n = &nodes[i];
    let mut out = String::new();
    // Elements named by their text hold it.
    if matches!(n.role, Role::Button | Role::Link | Role::Heading(_) | Role::Text) {
        out.push_str(&n.name);
    }
    if holds(n) {
        let mut inside = Vec::new();
        dom_children(nodes, kids, i, &mut inside);
        for j in inside {
            out.push(' ');
            out.push_str(&descendant(nodes, kids, j));
        }
    }
    out
}

/// The elements the mirror puts inside `nodes[i]`'s: its children, each
/// followed by the children of those that hold none.
fn dom_children(nodes: &[A11yNode], kids: &hashbrown::HashMap<Option<u64>, Vec<usize>>, i: usize, out: &mut Vec<usize>) {
    for &c in kids.get(&Some(nodes[i].id)).map_or(&[][..], Vec::as_slice) {
        out.push(c);
        if !holds(&nodes[c]) {
            dom_children(nodes, kids, c, out);
        }
    }
}

/// What `nodes[j]` gives to the name of an element around it.
fn descendant(nodes: &[A11yNode], kids: &hashbrown::HashMap<Option<u64>, Vec<usize>>, j: usize) -> String {
    let n = &nodes[j];
    match n.role {
        Role::Text => n.name.clone(),
        // A field gives its value; the mirror's text boxes and menus show none.
        Role::TextInput | Role::Searchbox | Role::Combobox | Role::Listbox | Role::Menu => String::new(),
        Role::Slider | Role::SpinButton | Role::ProgressBar | Role::Meter => match (&n.value_text, n.value) {
            (Some(text), _) => text.clone(),
            (None, Some([now, ..])) => alloc::format!("{now}"),
            (None, None) => String::new(),
        },
        _ if !n.name.trim().is_empty() => n.name.clone(),
        Role::Presentation | Role::Region | Role::ScrollRegion | Role::List | Role::ListItem | Role::Row | Role::Table | Role::RowGroup => content(nodes, kids, j),
        role if NAMED_BY_CONTENT.contains(&role.aria()) => content(nodes, kids, j),
        _ => String::new(),
    }
}

/// Whether the mirror's element for `role` holds its children (a button,
/// a link, text and inputs do not: theirs follow them).
fn holds(n: &A11yNode) -> bool {
    !matches!(n.role, Role::Button | Role::Link | Role::Text | Role::TextInput | Role::Searchbox | Role::Checkbox)
        && !(n.role == Role::Combobox && n.autocomplete.is_some()) && !n.editable_text && n.href.is_none()
}

/// The tree as Playwright's ARIA snapshot YAML of the web mirror.
pub fn snapshot(nodes: &[A11yNode]) -> String {
    render(&tree(nodes))
}

/// Whether the tree matches `template` (ARIA snapshot YAML) as Playwright's
/// `toMatchAriaSnapshot` matches: `Err` says why not, with the snapshot.
pub fn matches(nodes: &[A11yNode], template: &str) -> Result<(), String> {
    let wanted = parse(template)?;
    let root = Node { role: "fragment", children: tree(nodes), ..Node::default() };
    let template = Template { role: Some(String::from("fragment")), children: wanted, ..Template::default() };
    if found(&Item::Node(root.clone()), &template) {
        Ok(())
    } else {
        Err(alloc::format!("the tree does not match the template; its snapshot is:\n{}", render(&root.children)))
    }
}

fn tree(nodes: &[A11yNode]) -> Vec<Item> {
    let mut kids: hashbrown::HashMap<Option<u64>, Vec<usize>> = hashbrown::HashMap::new();
    let ids: hashbrown::HashSet<u64> = nodes.iter().map(|n| n.id).collect();
    for (i, n) in nodes.iter().enumerate() {
        // A parent outside the list (the window) is the root.
        let parent = n.parent.filter(|p| ids.contains(p));
        kids.entry(parent).or_default().push(i);
    }
    let mut root = Vec::new();
    for &i in kids.get(&None).map_or(&[][..], Vec::as_slice) {
        visit(nodes, &kids, i, &mut root, false);
    }
    merge(&mut root, "");
    root
}

/// Puts `nodes[i]` into `out` as the mirror puts its element into its
/// container; `disabled` is whether an element around it in the DOM is.
fn visit(nodes: &[A11yNode], kids: &hashbrown::HashMap<Option<u64>, Vec<usize>>, i: usize, out: &mut Vec<Item>, disabled: bool) {
    let n = &nodes[i];
    let children = kids.get(&Some(n.id)).map_or(&[][..], Vec::as_slice);
    let into_children = |into: &mut Vec<Item>, disabled: bool| {
        for &c in children {
            visit(nodes, kids, c, into, disabled);
        }
    };
    match n.role {
        Role::Presentation => into_children(out, disabled),
        Role::Text => {
            out.push(Item::Text(n.name.clone()));
            into_children(out, disabled);
        }
        role => {
            let aria = role.aria();
            let disabled_here = disabled || n.disabled;
            let mut name = normalize(&n.name);
            if name.is_empty() && NAMED_BY_CONTENT.contains(&aria) {
                name = normalize(&content(nodes, kids, i));
            }
            let mut node = Node { role: aria, name, ..Node::default() };
            if CHECKED.contains(&aria) {
                node.checked = Some(match (n.mixed, n.checked) {
                    (true, _) => Checked::Mixed,
                    (false, Some(true)) => Checked::True,
                    (false, _) => Checked::False,
                });
            }
            // A button that is checked is a toggle button: pressed.
            if aria == "button" && (n.checked.is_some() || n.mixed) {
                node.pressed = Some(match (n.mixed, n.checked) {
                    (true, _) => Checked::Mixed,
                    (false, Some(true)) => Checked::True,
                    (false, _) => Checked::False,
                });
            }
            if DISABLED.contains(&aria) {
                node.disabled = Some(disabled_here);
            }
            if EXPANDED.contains(&aria) {
                node.expanded = Some(n.expanded == Some(true));
            }
            if SELECTED.contains(&aria) {
                node.selected = Some(n.selected == Some(true));
            }
            if let Role::Heading(level) = role {
                node.level = Some(if level == 0 { 2 } else { level.min(6) });
            } else if LEVEL.contains(&aria) {
                node.level = n.level.filter(|&level| level > 0).map(|level| level.min(usize::from(u8::MAX)) as u8);
            }
            if role == Role::Link {
                node.url = n.href.clone();
            }
            // Elements named by their text hold it.
            if matches!(role, Role::Button | Role::Link | Role::Heading(_)) {
                node.children.push(Item::Text(n.name.clone()));
            }
            if holds(n) {
                into_children(&mut node.children, disabled_here);
                merge(&mut node.children, &node.name);
                out.push(Item::Node(node));
            } else {
                merge(&mut node.children, &node.name);
                out.push(Item::Node(node));
                into_children(out, disabled);
            }
        }
    }
}

/// Playwright's text merge: adjacent texts join (the mirror's elements are
/// blocks, so with a space), whitespace collapses, empty texts go, and a
/// lone text that repeats the name goes.
fn merge(items: &mut Vec<Item>, name: &str) {
    let mut out = Vec::with_capacity(items.len());
    let mut run: Option<String> = None;
    for item in items.drain(..) {
        match item {
            Item::Text(t) => {
                let r = run.get_or_insert_with(String::new);
                r.push(' ');
                r.push_str(&t);
            }
            node => {
                if let Some(t) = run.take().map(|t| normalize(&t)).filter(|t| !t.is_empty()) {
                    out.push(Item::Text(t));
                }
                out.push(node);
            }
        }
    }
    if let Some(t) = run.take().map(|t| normalize(&t)).filter(|t| !t.is_empty()) {
        out.push(Item::Text(t));
    }
    if matches!(out.as_slice(), [Item::Text(t)] if t == name) {
        out.clear();
    }
    *items = out;
}

fn space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// Whitespace as Playwright normalizes it: zero-width spaces and soft
/// hyphens dropped, runs of space one space, the ends trimmed.
fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut gap = false;
    for c in s.chars().filter(|&c| c != '\u{200b}' && c != '\u{ad}') {
        if space(c) {
            gap = true;
        } else {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    out
}

fn render(items: &[Item]) -> String {
    let mut lines = Vec::new();
    for item in items {
        match item {
            Item::Text(t) => text_line(&mut lines, t, 0),
            Item::Node(n) => node_lines(&mut lines, n, 0),
        }
    }
    lines.join("\n")
}

fn indent(depth: usize) -> String {
    "  ".repeat(depth)
}

fn text_line(lines: &mut Vec<String>, text: &str, depth: usize) {
    lines.push(alloc::format!("{}- text: {}", indent(depth), yaml_value(text)));
}

fn key(n: &Node) -> String {
    let mut key = String::from(n.role);
    if !n.name.is_empty() && n.name.encode_utf16().count() <= 900 {
        key.push(' ');
        key.push_str(&json_string(&n.name));
    }
    match n.checked {
        Some(Checked::True) => key.push_str(" [checked]"),
        Some(Checked::Mixed) => key.push_str(" [checked=mixed]"),
        _ => {}
    }
    if n.disabled == Some(true) {
        key.push_str(" [disabled]");
    }
    match n.pressed {
        Some(Checked::True) => key.push_str(" [pressed]"),
        Some(Checked::Mixed) => key.push_str(" [pressed=mixed]"),
        _ => {}
    }
    if n.expanded == Some(true) {
        key.push_str(" [expanded]");
    }
    if let Some(level) = n.level {
        key.push_str(&alloc::format!(" [level={level}]"));
    }
    if n.selected == Some(true) {
        key.push_str(" [selected]");
    }
    key
}

fn node_lines(lines: &mut Vec<String>, n: &Node, depth: usize) {
    let head = alloc::format!("{}- {}", indent(depth), yaml_key(&key(n)));
    match (n.children.as_slice(), &n.url) {
        ([], None) => lines.push(head),
        ([Item::Text(t)], None) => lines.push(alloc::format!("{head}: {}", yaml_value(t))),
        (children, url) => {
            lines.push(alloc::format!("{head}:"));
            if let Some(url) = url {
                lines.push(alloc::format!("{}- /url: {}", indent(depth + 1), yaml_value(url)));
            }
            for child in children {
                match child {
                    Item::Text(t) => text_line(lines, t, depth + 1),
                    Item::Node(c) => node_lines(lines, c, depth + 1),
                }
            }
        }
    }
}

/// `JSON.stringify` of a string.
fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&alloc::format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Whether YAML would read `s` as something other than the plain string
/// (Playwright's `yamlStringNeedsQuotes`).
fn needs_quotes(s: &str) -> bool {
    let first = s.chars().next();
    let last = s.chars().last();
    let control = |c: char| matches!(c as u32, 0..=8 | 0xb | 0xc | 0xe..=0x1f | 0x7f..=0x9f);
    let chars: Vec<char> = s.chars().collect();
    let colon_gap = chars.iter().enumerate().any(|(i, &c)| (c == '\n' || c == ':') && chars.get(i + 1).is_none_or(|&n| space(n)));
    let space_hash = chars.windows(2).any(|w| space(w[0]) && w[1] == '#');
    s.is_empty()
        || first.is_some_and(space)
        || last.is_some_and(space)
        || s.chars().any(control)
        || s.starts_with('-')
        || colon_gap
        || space_hash
        || s.contains(['\n', '\r'])
        || first.is_some_and(|c| "&*],?!>|@\"'#%".contains(c))
        || s.contains(['{', '}', '`'])
        || s.starts_with('[')
        || js_number(s)
        || ["y", "n", "yes", "no", "true", "false", "on", "off", "null"].contains(&s.to_lowercase().as_str())
}

/// Whether JavaScript's `Number(s)` is a number (not `NaN`).
fn js_number(s: &str) -> bool {
    let t = s.trim_matches(space);
    if t.is_empty() {
        return true;
    }
    let lower = t.to_ascii_lowercase();
    for (prefix, radix) in [("0x", 16), ("0b", 2), ("0o", 8)] {
        if let Some(digits) = lower.strip_prefix(prefix) {
            return !digits.is_empty() && digits.chars().all(|c| c.is_digit(radix));
        }
    }
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    if body == "Infinity" {
        return true;
    }
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(at) => (&body[..at], Some(&body[at + 1..])),
        None => (body, None),
    };
    let digits = |d: &str| d.chars().all(|c| c.is_ascii_digit());
    let mantissa_ok = match mantissa.split_once('.') {
        Some((a, b)) => (!a.is_empty() || !b.is_empty()) && digits(a) && digits(b),
        None => !mantissa.is_empty() && digits(mantissa),
    };
    let exponent_ok = exponent.is_none_or(|e| {
        let e = e.strip_prefix(['+', '-']).unwrap_or(e);
        !e.is_empty() && digits(e)
    });
    mantissa_ok && exponent_ok
}

fn yaml_key(s: &str) -> String {
    if needs_quotes(s) { alloc::format!("'{}'", s.replace('\'', "''")) } else { String::from(s) }
}

fn yaml_value(s: &str) -> String {
    if !needs_quotes(s) {
        return String::from(s);
    }
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if matches!(c as u32, 0..=0x1f | 0x7f..=0x9f) => out.push_str(&alloc::format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// How a template's children are compared with a node's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Mode {
    /// In order, others between allowed.
    #[default]
    Contain,
    /// The same list.
    Equal,
    /// The same list, and below it too.
    DeepEqual,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Template {
    /// `None` for a text.
    role: Option<String>,
    name: Option<String>,
    text: Option<String>,
    checked: Option<Checked>,
    disabled: Option<bool>,
    expanded: Option<bool>,
    level: Option<u8>,
    selected: Option<bool>,
    url: Option<String>,
    mode: Mode,
    children: Vec<Template>,
}

fn found(item: &Item, t: &Template) -> bool {
    if fits(item, t, false) {
        return true;
    }
    match item {
        Item::Node(n) => n.children.iter().any(|c| found(c, t)),
        Item::Text(_) => false,
    }
}

fn fits(item: &Item, t: &Template, deep: bool) -> bool {
    match (item, &t.role) {
        (Item::Text(s), None) => t.text.as_deref().is_none_or(|want| normalize(want) == *s || want == s),
        (Item::Node(n), Some(role)) => {
            (role == "fragment" || role == n.role)
                && (t.checked.is_none() || t.checked == Some(n.checked.unwrap_or(Checked::False)))
                && (t.disabled.is_none() || t.disabled == Some(n.disabled == Some(true)))
                && (t.expanded.is_none() || t.expanded == Some(n.expanded == Some(true)))
                && (t.level.is_none() || t.level == n.level)
                && (t.selected.is_none() || t.selected == Some(n.selected == Some(true)))
                && t.name.as_deref().is_none_or(|want| want == n.name)
                && t.url.as_deref().is_none_or(|want| n.url.as_deref() == Some(want))
                && match (t.mode, deep) {
                    (Mode::DeepEqual, _) | (_, true) => same_list(&n.children, &t.children, true),
                    (Mode::Equal, false) => same_list(&n.children, &t.children, false),
                    (Mode::Contain, false) => contains(&n.children, &t.children),
                }
        }
        _ => false,
    }
}

fn same_list(items: &[Item], ts: &[Template], deep: bool) -> bool {
    items.len() == ts.len() && items.iter().zip(ts).all(|(i, t)| fits(i, t, deep))
}

fn contains(items: &[Item], ts: &[Template]) -> bool {
    let mut rest = items.iter();
    ts.iter().all(|t| rest.any(|i| fits(i, t, false)))
}

/// Reads a template: a YAML list of `- role "name" [state]`, `- role: text`,
/// `- text: ...`, `- /url: ...` and `- /children: equal`, nested by indent.
fn parse(text: &str) -> Result<Vec<Template>, String> {
    let mut stack: Vec<(usize, Template)> = vec![(0, Template { role: Some(String::from("fragment")), ..Template::default() })];
    let mut base: Option<usize> = None;
    for (number, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let at = |why: &str| alloc::format!("line {}: {why}: {line:?}", number + 1);
        let column = line.len() - trimmed.len();
        let depth = column - *base.get_or_insert(column);
        let Some(entry) = trimmed.strip_prefix("- ").or_else(|| (trimmed == "-").then_some("")) else {
            return Err(at("each line is a list item (`- ...`)"));
        };
        // Close the nodes this line is not inside.
        while stack.len() > 1 && stack.last().is_some_and(|(d, _)| *d >= depth + 1) {
            close(&mut stack);
        }
        let parent_depth = stack.len() - 1;
        if depth / 2 != parent_depth || depth % 2 != 0 {
            return Err(at("indent by two spaces under the node it belongs to"));
        }
        let (head, value) = split_entry(entry).map_err(|e| at(&e))?;
        if let Some(prop) = head.strip_prefix('/') {
            let value = value.ok_or_else(|| at("a property needs a value"))?;
            let parent = &mut stack.last_mut().expect("the root").1;
            match prop {
                "url" => parent.url = Some(scalar(value).map_err(|e| at(&e))?),
                "children" => {
                    parent.mode = match scalar(value).map_err(|e| at(&e))?.as_str() {
                        "contain" => Mode::Contain,
                        "equal" => Mode::Equal,
                        "deep-equal" => Mode::DeepEqual,
                        other => return Err(at(&alloc::format!("`/children` is contain, equal or deep-equal, not {other:?}"))),
                    }
                }
                other => return Err(at(&alloc::format!("unknown property /{other}"))),
            }
            continue;
        }
        if head == "text" {
            let text = scalar(value.ok_or_else(|| at("`text` needs a value"))?).map_err(|e| at(&e))?;
            refuse_regex(&text).map_err(|e| at(&e))?;
            stack.last_mut().expect("the root").1.children.push(Template { text: Some(text), ..Template::default() });
            continue;
        }
        let mut node = role_key(&unquote_key(head).map_err(|e| at(&e))?).map_err(|e| at(&e))?;
        match value {
            Some("") | None => {}
            Some(v) => {
                let text = scalar(v).map_err(|e| at(&e))?;
                refuse_regex(&text).map_err(|e| at(&e))?;
                node.children.push(Template { text: Some(text), ..Template::default() });
            }
        }
        stack.push((depth + 1, node));
    }
    while stack.len() > 1 {
        close(&mut stack);
    }
    Ok(stack.pop().expect("the root").1.children)
}

fn close(stack: &mut Vec<(usize, Template)>) {
    let (_, node) = stack.pop().expect("a node to close");
    stack.last_mut().expect("the root").1.children.push(node);
}

/// `key: value` split at the colon that ends the key (outside quotes).
fn split_entry(entry: &str) -> Result<(&str, Option<&str>), String> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, c) in entry.char_indices() {
        match quote {
            Some(q) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' && q == '"' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
            }
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == ':' && entry[i + 1..].chars().next().is_none_or(space) => {
                return Ok((entry[..i].trim_end(), Some(entry[i + 1..].trim())));
            }
            None => {}
        }
    }
    if quote.is_some() { Err(String::from("a quote is not closed")) } else { Ok((entry.trim_end(), None)) }
}

/// A YAML key in single quotes, unquoted.
fn unquote_key(key: &str) -> Result<String, String> {
    match key.strip_prefix('\'') {
        Some(rest) => rest.strip_suffix('\'').map(|s| s.replace("''", "'")).ok_or_else(|| String::from("a quote is not closed")),
        None => Ok(String::from(key)),
    }
}

/// A YAML scalar value: plain, or in double or single quotes.
fn scalar(v: &str) -> Result<String, String> {
    if let Some(rest) = v.strip_prefix('\'') {
        return rest.strip_suffix('\'').map(|s| s.replace("''", "'")).ok_or_else(|| String::from("a quote is not closed"));
    }
    if v.starts_with('"') {
        let (s, rest) = quoted(v)?;
        return if rest.trim().is_empty() { Ok(s) } else { Err(alloc::format!("text after a quoted value: {rest:?}")) };
    }
    Ok(String::from(v))
}

/// A double-quoted string at the start of `s` (JSON's and YAML's escapes),
/// and what follows it.
fn quoted(s: &str) -> Result<(String, &str), String> {
    let mut out = String::new();
    let mut chars = s.char_indices().skip(1);
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Ok((out, &s[i + 1..])),
            '\\' => {
                let (_, e) = chars.next().ok_or_else(|| String::from("an escape at the end"))?;
                match e {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    '0' => out.push('\0'),
                    'x' | 'u' => {
                        let n = if e == 'x' { 2 } else { 4 };
                        let hex: String = (0..n).filter_map(|_| chars.next().map(|(_, c)| c)).collect();
                        let code = u32::from_str_radix(&hex, 16).map_err(|_| alloc::format!("a bad escape \\{e}{hex}"))?;
                        out.push(char::from_u32(code).ok_or_else(|| alloc::format!("a bad escape \\{e}{hex}"))?);
                    }
                    c => out.push(c),
                }
            }
            c => out.push(c),
        }
    }
    Err(String::from("a quote is not closed"))
}

fn refuse_regex(s: &str) -> Result<(), String> {
    if s.len() > 1 && s.starts_with('/') && s.ends_with('/') {
        Err(alloc::format!("{s} is a regular expression, which craft_ui's matcher does not take; write the text"))
    } else {
        Ok(())
    }
}

/// `role "name" [state] [state=value]`.
fn role_key(key: &str) -> Result<Template, String> {
    let role_end = key.find(|c: char| space(c) || c == '[').unwrap_or(key.len());
    let role = &key[..role_end];
    if role.is_empty() || !role.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(alloc::format!("{role:?} is not a role"));
    }
    let mut t = Template { role: Some(String::from(role)), ..Template::default() };
    let mut rest = key[role_end..].trim_start();
    if rest.starts_with('"') {
        let (name, after) = quoted(rest)?;
        t.name = Some(name);
        rest = after.trim_start();
    } else if rest.starts_with('/') {
        return Err(String::from("a name in /slashes/ is a regular expression, which craft_ui's matcher does not take; write the name"));
    }
    while let Some(after) = rest.strip_prefix('[') {
        let end = after.find(']').ok_or_else(|| String::from("a state is not closed with ]"))?;
        let (attr, value) = match after[..end].split_once('=') {
            Some((a, v)) => (a.trim(), Some(v.trim())),
            None => (after[..end].trim(), None),
        };
        let flag = |v: Option<&str>| match v {
            None | Some("true") => Ok(true),
            Some("false") => Ok(false),
            Some(other) => Err(alloc::format!("[{attr}={other}]: true or false")),
        };
        match attr {
            "checked" => t.checked = Some(if value == Some("mixed") { Checked::Mixed } else if flag(value)? { Checked::True } else { Checked::False }),
            "disabled" => t.disabled = Some(flag(value)?),
            "expanded" => t.expanded = Some(flag(value)?),
            "selected" => t.selected = Some(flag(value)?),
            "level" => t.level = Some(value.and_then(|v| v.parse().ok()).ok_or_else(|| String::from("[level=N] needs a number"))?),
            other => return Err(alloc::format!("[{other}] is not a state craft_ui reports (checked, checked=mixed, disabled, expanded, level, selected)")),
        }
        rest = after[end + 1..].trim_start();
    }
    if !rest.is_empty() {
        return Err(alloc::format!("{rest:?} after the role"));
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_as_playwright_does() {
        for s in ["", " a", "a ", "-x", "a: b", "a:", "x #y", "#x", "[x", "{", "a`b", "12", "1.5", ".5", "1e3", "0x1f", "Infinity", "off", "Yes", "null", "'q", "a\nb"] {
            assert!(needs_quotes(s), "{s:?}");
        }
        for s in ["Save", "a:b", "x#y", "1.2.3", "e5", "Saved Settings are saved.", "40%", "←→"] {
            assert!(!needs_quotes(s), "{s:?}");
        }
        assert_eq!(yaml_value("Off"), "\"Off\"");
        assert_eq!(yaml_key("text \"a: b\""), "'text \"a: b\"'");
    }

    #[test]
    fn normalizes_whitespace() {
        assert_eq!(normalize("  a \n\t b\u{200b}c  "), "a bc");
    }

    #[test]
    fn templates_parse() {
        let t = parse("- heading \"Settings\" [level=1]\n- link \"Docs\":\n  - /url: https://example.com\n- 'button \"a: b\"'\n- list:\n  - listitem: \"one\"\n").unwrap();
        assert_eq!(t.len(), 4);
        assert_eq!(t[0].level, Some(1));
        assert_eq!(t[1].url.as_deref(), Some("https://example.com"));
        assert_eq!(t[2].name.as_deref(), Some("a: b"));
        assert_eq!(t[3].children[0].children[0].text.as_deref(), Some("one"));
        assert!(parse("- button /Sa.e/").is_err());
        assert!(parse("- button [pressed]").is_err());
        assert!(parse("- list:\n   - listitem").is_err());
    }
}
