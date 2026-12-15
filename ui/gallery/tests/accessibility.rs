//! The accessibility gate, on every page: each control has a role and a
//! name, and Tab goes through the controls in reading order (top to
//! bottom, left to right, a column at a time). Contrast has its own gate
//! (`contrast.rs`).

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::prelude::Bounds;
use craft_ui::prelude::Key;
use craft_ui::web::WebApp;
use craft_ui_gallery::app as gallery;

/// The roles a person acts on: each needs a name to be told apart.
fn acted_on(role: Role) -> bool {
    matches!(
        role,
        Role::Button | Role::Link | Role::TextInput | Role::Checkbox | Role::Switch | Role::Radio | Role::Slider | Role::SpinButton
            | Role::Tab | Role::MenuItem | Role::Option | Role::Combobox | Role::TreeItem | Role::Listbox
    )
}

/// Whether Tab stops at it.
fn tab_stop(node: &A11yNode) -> bool {
    node.focusable && !node.skip_tab && !node.disabled && node.bounds.width > 0.0 && node.bounds.height > 0.0
}

fn label(node: &A11yNode) -> String {
    format!("{:?} {:?} @{:.0},{:.0} {:.0}x{:.0}", node.role, node.name, node.bounds.x, node.bounds.y, node.bounds.width, node.bounds.height)
}

/// The scroll regions `node` is in, innermost first.
fn scrollers<'n>(node: &A11yNode, nodes: &'n [A11yNode]) -> Vec<&'n A11yNode> {
    let mut out = Vec::new();
    let mut at = node.parent;
    while let Some(up) = at.and_then(|id| nodes.iter().find(|n| n.id == id)) {
        if up.role == Role::ScrollRegion { out.push(up) }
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
fn reads_after(a: Bounds, b: Bounds) -> bool {
    let same_column = b.x < a.x + a.width - 0.5 && a.x < b.x + b.width - 0.5;
    let back_up = same_column && b.y + b.height <= a.y + 0.5;
    let (ca, cb) = (a.y + a.height / 2.0, b.y + b.height / 2.0);
    let same_line = (ca - cb).abs() < a.height.min(b.height) / 2.0;
    let leftward = same_line && b.x + b.width <= a.x + 0.5;
    !back_up && !leftward
}

fn problems() -> Vec<String> {
    let mut app = WebApp::rx(1280.0, 1100.0, gallery);
    app.frame(0.0);
    let mut now = 0.0;
    let mut out = Vec::new();
    for page in craft_ui_gallery::Page::ALL {
        app.harness().click(page);
        app.harness().advance(600.0);
        now += 600.0;
        app.frame(now);
        let nodes = app.harness().accessibility();
        for node in &nodes {
            if acted_on(node.role) && node.name.trim().is_empty() && !node.disabled {
                out.push(format!("{page:?}: a {:?} has no name", node.role));
            }
            if tab_stop(node) && matches!(node.role, Role::Presentation | Role::Group | Role::Text) {
                out.push(format!("{page:?}: {} takes focus but has no control's role", label(node)));
            }
        }
        // Tab from the page's first stop through all of them, in order.
        let stops: Vec<&A11yNode> = nodes.iter().filter(|n| tab_stop(n)).collect();
        for pair in stops.windows(2) {
            if !reads_after(shown(pair[0], pair[1], &nodes), shown(pair[1], pair[0], &nodes)) {
                out.push(format!("{page:?}: Tab goes from {} to {}, which reads before it", label(pair[0]), label(pair[1])));
            }
        }
        // Tab from where the page's click left focus (its button in the
        // navigation) round to it again: every stop, in that order.
        let expected: Vec<u64> = stops.iter().map(|n| n.id).collect();
        let Some(start) = nodes.iter().find(|n| n.focused).and_then(|n| expected.iter().position(|&id| id == n.id)) else {
            out.push(format!("{page:?}: its navigation button is not focused after a click"));
            continue;
        };
        let mut seen = Vec::new();
        for _ in 0..expected.len() {
            app.harness().press(Key::Tab);
            match app.harness().accessibility().into_iter().find(|n| n.focused) {
                Some(node) => seen.push(node.id),
                None => { seen.push(u64::MAX); break }
            }
        }
        let rotated: Vec<u64> = expected[start + 1..].iter().chain(&expected[..=start]).copied().collect();
        if let Some(at) = seen.iter().zip(&rotated).position(|(a, b)| a != b) {
            let name = |id: u64| nodes.iter().find(|n| n.id == id).map_or_else(|| String::from("nothing"), label);
            out.push(format!("{page:?}: Tab reaches {} where reading order has {}", name(seen[at]), name(rotated[at])));
        }
    }
    out
}

#[test]
fn every_control_has_a_role_and_a_name_and_tab_follows_reading_order() {
    let problems = problems();
    assert!(problems.is_empty(), "{} accessibility problems:\n{}", problems.len(), problems.join("\n"));
}
