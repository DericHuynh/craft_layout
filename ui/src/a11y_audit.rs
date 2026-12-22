//! The accessibility audit: checks over the accessibility tree and the
//! text contrast of a frame, as [`Finding`]s, and those findings as SARIF
//! 2.1.0 ([`to_sarif`]), the format code scanning reads (GitHub, GitLab,
//! VS Code's SARIF viewer).
//!
//! Rule ids are axe-core's where axe has the rule (`button-name`,
//! `color-contrast`), so a finding reads as a browser audit's would, and
//! each rule carries its WCAG success criterion as a tag (`wcag412`).
//!
//! What the checks look at is the frame as drawn: [`tree`] takes the nodes
//! `Harness::accessibility` gives, [`contrast`] the texts
//! `Harness::text_contrasts` gives; `Harness::audit` runs both. A check that
//! needs input (pressing Tab through a page) is the test's own, and reports
//! with [`Finding::new`].

#[allow(unused_imports)]
use crate::alloc_prelude::*;
use crate::paint::Bounds;

use super::{escape, A11yNode, Role, TextContrast};

/// What a finding breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rule {
    /// A button with no accessible name.
    ButtonName,
    /// A link with no accessible name.
    LinkName,
    /// A field (text input, combobox, slider, spin button, listbox) or a
    /// splitter (a separator that takes focus) with no accessible name.
    Label,
    /// A checkbox, switch or radio with no accessible name.
    ToggleName,
    /// A tab, menu item, option or tree item with no accessible name.
    CommandName,
    /// A progress bar with no accessible name: a quantity of nothing.
    ProgressBarName,
    /// A dialog or alert dialog with no accessible name: what arriving in
    /// it announces.
    DialogName,
    /// An image with no accessible name (its alternative text); a
    /// decoration is `Role::Presentation` instead.
    ImageAlt,
    /// A control a keyboard operates ([`Role::operated_by_keyboard`]) that
    /// takes no focus and does not say why (`Element::not_focusable`).
    KeyboardFocus,
    /// An element Tab stops at that has no control's role.
    FocusRole,
    /// Tab goes against reading order.
    FocusOrder,
    /// Text below WCAG 2 AA contrast (4.5, or 3 for large text).
    ColorContrast,
    /// Landmarks of one role that a name does not tell apart: two
    /// navigations unnamed, or named alike.
    LandmarkUnique,
}

impl Rule {
    /// Every rule, in the order SARIF lists them.
    pub const ALL: [Rule; 13] = [
        Rule::ButtonName,
        Rule::LinkName,
        Rule::Label,
        Rule::ToggleName,
        Rule::CommandName,
        Rule::ProgressBarName,
        Rule::DialogName,
        Rule::ImageAlt,
        Rule::KeyboardFocus,
        Rule::FocusRole,
        Rule::FocusOrder,
        Rule::ColorContrast,
        Rule::LandmarkUnique,
    ];

    /// Its id: axe-core's where axe has the rule.
    pub fn id(self) -> &'static str {
        match self {
            Rule::ButtonName => "button-name",
            Rule::LinkName => "link-name",
            Rule::Label => "label",
            Rule::ToggleName => "aria-toggle-field-name",
            Rule::CommandName => "aria-command-name",
            Rule::ProgressBarName => "aria-progressbar-name",
            Rule::DialogName => "aria-dialog-name",
            Rule::ImageAlt => "role-img-alt",
            Rule::KeyboardFocus => "keyboard-focusable",
            Rule::FocusRole => "focus-order-semantics",
            Rule::FocusOrder => "focus-order",
            Rule::ColorContrast => "color-contrast",
            Rule::LandmarkUnique => "landmark-unique",
        }
    }

    /// What it asks, in a line.
    pub fn description(self) -> &'static str {
        match self {
            Rule::ButtonName => "Buttons must have an accessible name",
            Rule::LinkName => "Links must have an accessible name",
            Rule::Label => "Form fields must have an accessible name",
            Rule::ToggleName => "Checkboxes, switches and radios must have an accessible name",
            Rule::CommandName => "Tabs, menu items, options and tree items must have an accessible name",
            Rule::ProgressBarName => "Progress bars must have an accessible name",
            Rule::DialogName => "Dialogs must have an accessible name",
            Rule::ImageAlt => "Images must have alternative text",
            Rule::KeyboardFocus => "Controls a keyboard operates must take focus, or declare why not",
            Rule::FocusRole => "Elements that take focus must have a control's role",
            Rule::FocusOrder => "Tab must move through controls in reading order",
            Rule::ColorContrast => "Text must meet WCAG 2 AA contrast (4.5:1, or 3:1 when large)",
            Rule::LandmarkUnique => "Landmarks of one role must have names that tell them apart",
        }
    }

    /// Its tags: the WCAG level and success criterion, as axe tags them.
    pub fn tags(self) -> &'static [&'static str] {
        match self {
            Rule::ButtonName | Rule::LinkName | Rule::ToggleName | Rule::CommandName => &["accessibility", "wcag2a", "wcag412"],
            Rule::Label => &["accessibility", "wcag2a", "wcag412", "wcag131"],
            Rule::ProgressBarName | Rule::ImageAlt => &["accessibility", "wcag2a", "wcag111"],
            Rule::KeyboardFocus => &["accessibility", "wcag2a", "wcag211"],
            Rule::FocusRole | Rule::DialogName | Rule::LandmarkUnique => &["accessibility", "best-practice"],
            Rule::FocusOrder => &["accessibility", "wcag2a", "wcag243"],
            Rule::ColorContrast => &["accessibility", "wcag2aa", "wcag143"],
        }
    }

    /// Where it is explained.
    pub fn help_uri(self) -> String {
        match self {
            Rule::FocusOrder => String::from("https://www.w3.org/WAI/WCAG22/Understanding/focus-order.html"),
            Rule::KeyboardFocus => String::from("https://www.w3.org/WAI/WCAG22/Understanding/keyboard.html"),
            rule => alloc::format!("https://dequeuniversity.com/rules/axe/4.10/{}", rule.id()),
        }
    }

    /// The rule an element of `role` breaks when it has no name; `None`
    /// for roles that need none, which are named by what they contain (a
    /// region, a group, a list).
    ///
    /// The roles that are nothing without one: a single control, whose
    /// whole announcement is name, role and state; an item of a composite,
    /// which must say which one it is; a value field, whose content is the
    /// value rather than the label; a number (a slider, a progress bar),
    /// which without a name measures nothing; a dialog, whose name is what
    /// arriving in it announces; an image, whose name is its alternative
    /// text; and a splitter, which has no text to borrow one from.
    ///
    /// A separator needs one only when it is a splitter (takes focus), as
    /// ARIA has it: [`tree`] asks it of those alone. A listbox needs one, as
    /// ARIA requires (a select's names its trigger's).
    pub fn unnamed(role: Role) -> Option<Rule> {
        match role {
            Role::Button => Some(Rule::ButtonName),
            Role::Link => Some(Rule::LinkName),
            Role::TextInput | Role::Searchbox | Role::Combobox | Role::Slider | Role::SpinButton | Role::Listbox | Role::Separator => Some(Rule::Label),
            Role::Checkbox | Role::Switch | Role::Radio => Some(Rule::ToggleName),
            Role::Tab | Role::MenuItem | Role::MenuItemCheckbox | Role::MenuItemRadio | Role::Option | Role::TreeItem => Some(Rule::CommandName),
            Role::ProgressBar | Role::Meter => Some(Rule::ProgressBarName),
            Role::Dialog | Role::AlertDialog => Some(Rule::DialogName),
            Role::Image => Some(Rule::ImageAlt),
            _ => None,
        }
    }
}

/// One thing the audit found.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// The rule it breaks.
    pub rule: Rule,
    /// What is wrong, naming the element.
    pub message: String,
    /// Where in the app: a page, a story, a theme (`Finding::at`).
    pub context: String,
    /// The element's id (`Ids::Save`), when it has one.
    pub key: Option<String>,
    /// Where it is drawn.
    pub bounds: Option<Bounds>,
}

impl Finding {
    /// A finding for a check the caller made.
    pub fn new(rule: Rule, message: impl Into<String>) -> Finding {
        Finding { rule, message: message.into(), context: String::new(), key: None, bounds: None }
    }

    fn of(rule: Rule, message: String, node: &A11yNode) -> Finding {
        Finding { rule, message, context: String::new(), key: node.element_id.map(|id| alloc::format!("{id}")), bounds: Some(node.bounds) }
    }

    /// A human-readable report with the offending control and an actionable
    /// remedy. The stable audit message and SARIF representation stay intact.
    pub fn diagnostic(&self) -> String {
        let mut report = alloc::format!("{self}");
        if let Some(key) = &self.key {
            report.push_str(&alloc::format!(" ({key})"));
        } else if let Some(b) = self.bounds {
            report.push_str(&alloc::format!(" at ({:.0}, {:.0})", b.x, b.y));
        }
        report.push_str(". ");
        report.push_str(match self.rule {
            Rule::ButtonName => "Give the button a message or use IconButton::new(action) or Button::custom(name, content).",
            Rule::Label | Rule::ToggleName => "Use Field::labelled(name).control(widget) or .accessibility_label(name).",
            Rule::DialogName => "Give the dialog a .title(message).",
            Rule::FocusRole => "Use a control with built-in keyboard handling such as Button::custom(name, content).",
            Rule::KeyboardFocus => "Make the control focusable or declare why it declines focus with .not_focusable(why).",
            Rule::LinkName | Rule::CommandName | Rule::ProgressBarName => "Provide a visible label or an accessible name.",
            Rule::LandmarkUnique => "Give each landmark a distinct accessible name.",
            Rule::ImageAlt => "Describe the image or mark decorative images as presentation.",
            Rule::FocusOrder => "Arrange controls in reading order.",
            Rule::ColorContrast => "Increase the contrast between text and its background.",
        });
        report
    }

    /// Where in the app it was found: "Controls", "dark/Controls".
    pub fn at(mut self, context: impl Into<String>) -> Finding {
        self.context = context.into();
        self
    }
}

impl core::fmt::Display for Finding {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if !self.context.is_empty() {
            write!(f, "{}: ", self.context)?;
        }
        write!(f, "{} [{}]", self.message, self.rule.id())
    }
}

/// A node as a finding names it: role, name, and where it is.
pub fn describe(node: &A11yNode) -> String {
    let b = node.bounds;
    alloc::format!("{} {:?} @{:.0},{:.0} {:.0}x{:.0}", node.role.aria(), node.name, b.x, b.y, b.width, b.height)
}

/// Whether Tab stops at it.
pub fn tab_stop(node: &A11yNode) -> bool {
    node.focusable && !node.skip_tab && !node.disabled && node.bounds.width > 0.0 && node.bounds.height > 0.0
}

/// The tree's findings: elements without the names their roles need,
/// controls a keyboard operates that take no focus and say nothing about
/// it, focus on elements that are not controls, and Tab stops whose tree
/// order goes against reading order (top to bottom, left to right, or
/// right to left where the layout runs that way, a column at a time).
pub fn tree(nodes: &[A11yNode]) -> Vec<Finding> {
    let mut out = Vec::new();
    for node in nodes {
        let splitter = node.role != Role::Separator || node.focusable;
        if let Some(rule) = Rule::unnamed(node.role).filter(|_| splitter) {
            if node.name.trim().is_empty() && !node.disabled {
                out.push(Finding::of(rule, alloc::format!("a {} has no name", node.role.aria()), node));
            }
        }
        // A disabled control declines focus by being disabled.
        if node.role.operated_by_keyboard() && !node.focusable && !node.disabled && node.focus_declined.is_none() {
            let message = alloc::format!("{} takes no keyboard focus and says nothing about it (`not_focusable(why)`)", describe(node));
            out.push(Finding::of(Rule::KeyboardFocus, message, node));
        }
        if tab_stop(node) && matches!(node.role, Role::Presentation | Role::Group | Role::Text) {
            out.push(Finding::of(Rule::FocusRole, alloc::format!("{} takes focus but has no control's role", describe(node)), node));
        }
    }
    // Landmarks of a role are told apart by their names (a region is one
    // only when named).
    let landmarks: Vec<&A11yNode> = nodes.iter().filter(|n| n.role.is_landmark() && (n.role != Role::Region || !n.name.trim().is_empty())).collect();
    for node in &landmarks {
        let alike = landmarks.iter().filter(|m| m.role.aria() == node.role.aria() && m.name.trim() == node.name.trim()).count();
        if alike > 1 {
            let named = if node.name.trim().is_empty() { String::from("no name") } else { alloc::format!("the name {:?}", node.name.trim()) };
            out.push(Finding::of(Rule::LandmarkUnique, alloc::format!("{alike} {} landmarks have {named}", node.role.aria()), node));
        }
    }
    let stops: Vec<&A11yNode> = nodes.iter().filter(|n| tab_stop(n)).collect();
    for pair in stops.windows(2) {
        let rtl = pair[0].rtl && pair[1].rtl;
        if !reads_after(shown(pair[0], pair[1], nodes), shown(pair[1], pair[0], nodes), rtl)
            && !vertical_range_order(pair[0], pair[1], nodes)
        {
            let message = alloc::format!("Tab goes from {} to {}, which reads before it", describe(pair[0]), describe(pair[1]));
            out.push(Finding::of(Rule::FocusOrder, message, pair[1]));
        }
    }
    out
}

/// The APG multi-thumb slider pattern keeps Tab order stable as thumbs move.
/// On a vertical track, increasing values run upward. Identify adjacent
/// thumbs by their shared group and reciprocal value limits (each position
/// is precisely the other's constraint). Other sliders still use page order.
fn vertical_range_order(low: &A11yNode, high: &A11yNode, nodes: &[A11yNode]) -> bool {
    use super::Orientation::Vertical;
    if low.role != Role::Slider || high.role != Role::Slider
        || low.orientation != Some(Vertical) || high.orientation != Some(Vertical)
        || low.parent != high.parent || low.bounds.y <= high.bounds.y
    {
        return false;
    }
    let (Some(group), Some([a, _, ceiling]), Some([b, floor, _])) = (low.parent, low.value, high.value)
        else { return false };
    a < b && a == floor && b == ceiling
        && nodes.iter().any(|node| node.id == group && node.role == Role::Group)
}

/// The texts below WCAG 2 AA contrast.
pub fn contrast(texts: &[TextContrast]) -> Vec<Finding> {
    texts
        .iter()
        .filter(|c| !c.meets_aa())
        .map(|c| {
            let large = if c.large { ", large" } else { "" };
            Finding::new(Rule::ColorContrast, alloc::format!("{:?} is {} on {} ({:.2}{large})", c.text, c.color.hex(), c.background.hex(), c.ratio))
        })
        .collect()
}

/// The scroll regions `node` is in, innermost first.
fn scrollers<'n>(node: &A11yNode, nodes: &'n [A11yNode]) -> Vec<&'n A11yNode> {
    let mut out = Vec::new();
    let mut at = node.parent;
    while let Some(up) = at.and_then(|id| nodes.iter().find(|n| n.id == id)) {
        if up.role == Role::ScrollRegion {
            out.push(up)
        }
        at = up.parent;
    }
    out
}

/// Where `node` shows beside `other`: its bounds held inside each scroll
/// region it is in that `other` is not (a stop scrolled out of a list
/// reads where the list ends; two stops in one scrolled page compare as
/// laid out).
fn shown(node: &A11yNode, other: &A11yNode, nodes: &[A11yNode]) -> Bounds {
    let theirs = scrollers(other, nodes);
    let mut b = node.bounds;
    for up in scrollers(node, nodes).into_iter().filter(|up| !theirs.iter().any(|t| t.id == up.id)) {
        let r = up.bounds;
        b.x = b.x.clamp(r.x, (r.x + r.width - b.width).max(r.x));
        b.y = b.y.clamp(r.y, (r.y + r.height - b.height).max(r.y));
    }
    b
}

/// Whether `b` reads after `a`, as a person scans a page in columns: not
/// back up the column `a` is in, and not leftward along a line. Moving to
/// another column (a card grid's, a masonry lane's) may go up.
/// Right to left, a line reads from its right end.
fn reads_after(a: Bounds, b: Bounds, rtl: bool) -> bool {
    let same_column = b.x < a.x + a.width - 0.5 && a.x < b.x + b.width - 0.5;
    let back_up = same_column && b.y + b.height <= a.y + 0.5;
    let (ca, cb) = (a.y + a.height / 2.0, b.y + b.height / 2.0);
    let same_line = (ca - cb).abs() < a.height.min(b.height) / 2.0;
    let backward = same_line && if rtl { a.x + a.width <= b.x + 0.5 } else { b.x + b.width <= a.x + 0.5 };
    !back_up && !backward
}

/// The findings as a SARIF 2.1.0 log, one run, every rule listed. Each
/// result points at `artifact` (the source the audited app is built from,
/// relative to the repository root), names its element as a logical
/// location (`context/key`), and has a fingerprint that holds while the
/// element and its finding do, so code scanning tracks it across runs.
pub fn to_sarif(findings: &[Finding], artifact: &str) -> String {
    let mut o = String::from("{\"$schema\":\"https://json.schemastore.org/sarif-2.1.0.json\",\"version\":\"2.1.0\",\"runs\":[{\"tool\":{\"driver\":{");
    o.push_str("\"name\":\"craft_ui accessibility audit\",\"informationUri\":\"https://github.com/derichuynh/craft_layout\",\"version\":");
    escape(&mut o, env!("CARGO_PKG_VERSION"));
    o.push_str(",\"rules\":[");
    for (i, rule) in Rule::ALL.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        o.push_str("{\"id\":");
        escape(&mut o, rule.id());
        o.push_str(",\"shortDescription\":{\"text\":");
        escape(&mut o, rule.description());
        o.push_str("},\"helpUri\":");
        escape(&mut o, &rule.help_uri());
        o.push_str(",\"defaultConfiguration\":{\"level\":\"error\"},\"properties\":{\"precision\":\"very-high\",\"problem.severity\":\"error\",\"tags\":[");
        for (j, tag) in rule.tags().iter().enumerate() {
            if j > 0 {
                o.push(',');
            }
            escape(&mut o, tag);
        }
        o.push_str("]}}");
    }
    o.push_str("]}},\"columnKind\":\"unicodeCodePoints\",\"results\":[");
    for (i, f) in findings.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        let index = Rule::ALL.iter().position(|r| *r == f.rule).unwrap_or(0);
        o.push_str("{\"ruleId\":");
        escape(&mut o, f.rule.id());
        o.push_str(&alloc::format!(",\"ruleIndex\":{index},\"level\":\"error\",\"message\":{{\"text\":"));
        escape(&mut o, &f.to_string());
        o.push_str("},\"locations\":[{\"physicalLocation\":{\"artifactLocation\":{\"uri\":");
        escape(&mut o, artifact);
        o.push_str("},\"region\":{\"startLine\":1}}");
        let name = f.key.clone().unwrap_or_else(|| f.message.clone());
        o.push_str(",\"logicalLocations\":[{\"name\":");
        escape(&mut o, &name);
        o.push_str(",\"fullyQualifiedName\":");
        escape(&mut o, &if f.context.is_empty() { name.clone() } else { alloc::format!("{}/{name}", f.context) });
        o.push_str(",\"kind\":\"element\"}]}],\"partialFingerprints\":{\"craftElement/v1\":");
        escape(&mut o, &alloc::format!("{}|{}|{}", f.rule.id(), f.context, f.key.as_deref().unwrap_or(&f.message)));
        o.push('}');
        if let Some(b) = f.bounds {
            o.push_str(&alloc::format!(",\"properties\":{{\"bounds\":[{},{},{},{}]}}", b.x, b.y, b.width, b.height));
        }
        o.push('}');
    }
    o.push_str("]}]}");
    o
}


impl crate::app::Harness {
    /// Audit the current frame and explain how to fix each finding.
    pub fn accessibility_diagnostics(&self) -> Vec<String> {
        self.audit().iter().map(Finding::diagnostic).collect()
    }
}
