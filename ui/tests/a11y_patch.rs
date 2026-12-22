//! Bounds-only updates to the web mirror must preserve the semantic tree.
use craft_ui::a11y::{Retained, Role};
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::web::WebApp;

#[messages]
enum Caption {
    #[text("Save")]
    Save,
}

#[test]
fn content_names_preserve_visible_order_and_only_single_message_identity() {
    let mut app = WebApp::rx(400., 200., |_| {
        column()
            .child(rx::button()
                .child(row().hidden().child(Text::untranslated("Ignored")))
                .child(row().child(label(Caption::Save)))
                .child(Text::untranslated("")))
            .child(rx::button()
                .child(row().child(label(Caption::Save)).child(Text::untranslated("all")))
                .child(Text::untranslated("files")))
            .into()
    });
    let tree = app.harness().accessibility();
    let mut controls = tree.iter().filter(|node| node.role == Role::Button);
    let first = controls.next().unwrap();
    assert_eq!(first.name, "Save");
    assert_eq!(first.label_message::<Caption>(), Some(Caption::Save));
    let second = controls.next().unwrap();
    assert_eq!(second.name, "Save all files");
    assert!(second.label_message::<Caption>().is_none());
}

fn panels() -> WebApp {
    WebApp::rx(400., 200., |_| {
        column()
            .role(Role::Group)
            .aria_label(Text::untranslated("Panel"))
            .size_full()
            .child(rx::button().h_8().w_full().child(Text::untranslated("One")))
            .child(rx::button().h_8().w_full().child(Text::untranslated("Two")))
            .into()
    })
}

#[test]
fn a_one_pixel_resize_uses_geometry_and_shares_the_legacy_baseline() {
    let mut app = panels();
    app.frame(0.);
    let mut patch = String::new();
    let mut reference = Retained::new();
    let first = reference.update(app.harness().accessibility());
    app.write_accessibility_patch(true, &mut patch);
    assert_eq!(patch, first.to_json());
    assert_eq!(first.nodes.len(), 3);

    app.resize(401., 200.);
    app.frame(16.);
    let resized = reference.update(app.harness().accessibility());
    let mut packed = Vec::new();
    for entry in &resized.nodes {
        let b = entry.node.bounds;
        assert_eq!(b.width, 401.);
        packed.push(format!("{},{},{},{},{}", entry.node.id, b.x, b.y, b.width, b.height));
    }
    assert_eq!(packed.len(), 3);
    app.write_accessibility_patch(false, &mut patch);
    assert_eq!(patch, format!(r#"{{"nodes":[],"geometry":[{}],"removed":[],"focus":null}}"#, packed.join(",")));
    assert!(app.accessibility_update(false).is_empty());

    app.resize(402., 200.);
    app.frame(32.);
    let legacy = app.accessibility_update(false);
    assert_eq!(legacy, reference.update(app.harness().accessibility()).to_json());
    assert!(legacy.contains("\"name\":\"One\""));
    app.write_accessibility_patch(false, &mut patch);
    assert!(patch.is_empty());

    // Focus and bounds change together. Only untouched semantics may
    // take the compact path, even when sibling geometry also changes.
    let first_button = first.nodes[1].node.id;
    app.a11y_action(first_button, 1);
    app.resize(403., 200.);
    app.frame(48.);
    app.write_accessibility_patch(false, &mut patch);
    assert!(patch.contains(&format!("\"focus\":{first_button}")));
    assert!(patch.contains("\"name\":\"One\""));
    assert!(!patch.contains("\"name\":\"Two\""));
    assert!(patch.contains("\"geometry\":["));
    app.write_accessibility_patch(true, &mut patch);
    assert_eq!(patch, Retained::new().update(app.harness().accessibility()).to_json());
}

#[test]
fn retained_edges_follow_reordering_reparenting_and_nested_scrolls() {
    let mut app = panels();
    let mut nodes = app.harness().accessibility();
    let mut retained = Retained::new();
    let (panel, one, two) = (nodes[0].id, nodes[1].id, nodes[2].id);
    retained.update(nodes.clone());
    nodes.swap(1, 2);
    let reordered = retained.update(nodes.clone());
    assert_eq!(reordered.nodes.len(), 1);
    assert_eq!(reordered.nodes[0].children, [two, one]);

    nodes[2].parent = Some(two);
    nodes[0].bounds.y = 40.;
    nodes[0].scroll = Some((0., 10.));
    nodes[1].bounds.y = 45.;
    nodes[1].scroll = Some((0., 12.5));
    nodes[2].bounds.y = 60.;
    let changed = retained.update(nodes.clone());
    assert_eq!(changed.nodes[0].children, [two]);
    assert_eq!(changed.nodes[1].children, [one]);
    assert_eq!(changed.nodes[1].node.bounds.y, 15.);
    assert_eq!(changed.nodes[2].node.bounds.y, 27.5);
    for node in &mut nodes { node.bounds.y += 1.; }
    let moved = retained.update(nodes.clone());
    assert_eq!(moved.nodes.len(), 1);
    assert_eq!(moved.nodes[0].node.id, panel);

    // Returning to the empty tree removes all IDs exactly once.
    let cleared = retained.update(Vec::new());
    assert_eq!(cleared.root, Some(Vec::new()));
    let mut ids = vec![one, two, panel];
    ids.sort_unstable();
    assert_eq!(cleared.removed, ids);
    assert!(retained.update(Vec::new()).is_empty());
}
