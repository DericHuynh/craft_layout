//! The accessibility tree through AccessKit, as the desktop runner gives it
//! to screen readers: each update applies to the tree the platform adapter
//! keeps (accesskit_consumer, which rejects a malformed one), and every
//! node then shows where craft_ui draws it, with its name.

use accesskit_consumer::{NodeRef, Tree, TreeChangeHandler};
use craft_ui::a11y::{A11yNode, Retained, Role, to_accesskit};
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::web::WebApp;

#[derive(Default)]
struct Changes {
    added: usize,
    updated: usize,
    removed: usize,
}

impl TreeChangeHandler for Changes {
    fn node_added(&mut self, _: &NodeRef) { self.added += 1 }
    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) { self.updated += 1 }
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) { self.removed += 1 }
}

/// Every node of `tree` is in the AccessKit tree at its bounds (physical
/// pixels at `scale`), named as craft_ui names it.
fn agrees(kit: &Tree, tree: &[A11yNode], scale: f64) {
    let mut found = std::collections::HashMap::new();
    let mut stack = vec![kit.state().root()];
    while let Some(node) = stack.pop() {
        found.insert(node.locate().0.0, (node.bounding_box(), node.label().or_else(|| node.value())));
        stack.extend(node.children());
    }
    assert_eq!(found.len(), tree.len() + 1, "the window and one node per element");
    for node in tree {
        let (rect, name) = found.get(&node.id).unwrap_or_else(|| panic!("{} {:?} missing", node.role.aria(), node.name));
        let rect = rect.unwrap_or_else(|| panic!("{:?} has no box", node.name));
        let b = node.bounds;
        let want = [b.x, b.y, b.x + b.width, b.y + b.height].map(|v| f64::from(v) * scale);
        let got = [rect.x0, rect.y0, rect.x1, rect.y1];
        assert!(want.iter().zip(got).all(|(w, g)| (w - g).abs() < 0.01), "{:?} at {got:?}, drawn at {want:?}", node.name);
        if !node.name.is_empty() {
            assert_eq!(name.as_deref(), Some(node.name.as_str()));
        }
    }
}

#[test]
fn updates_keep_the_accesskit_tree_where_the_app_draws() {
    let mut web = WebApp::rx(400.0, 300.0, |cx| {
        let count = cx.input(0);
        let shown = cx.input(false);
        column()
            .child(rx::button().w_16().h_8().on(Click, move |cx, _| cx[count] += 1).child(Text::untranslated("Add")))
            .child(rx::button().w_16().h_8().on(Click, move |cx, _| cx[shown] = !cx[shown]).child(Text::untranslated("Toggle")))
            .child(text(move |cx| Text::data(format!("count {}", cx[count]))))
            .child(show(move |cx| cx[shown]).then(|_| column().role(Role::Region).aria_label(Text::untranslated("More")).child(Text::untranslated("Shown")).into()))
            .child(column().h(px(100.0)).overflow_y_scroll().children((0..20).map(|i| rx::button().h(px(20.0)).child(Text::data(format!("row {i}"))))))
            .into()
    });
    let scale = 2.0;
    web.frame(0.0);
    let mut retained = Retained::new();
    let tree = web.harness().accessibility();
    let mut kit = Tree::new(to_accesskit(&retained.update(tree.clone()), scale, true), true);
    agrees(&kit, &tree, f64::from(scale));
    let mut step = |web: &mut WebApp, kit: &mut Tree| {
        let tree = web.harness().accessibility();
        let mut changes = Changes::default();
        kit.update_and_process_changes(to_accesskit(&retained.update(tree.clone()), scale, false), &mut changes);
        agrees(kit, &tree, f64::from(scale));
        (tree, changes)
    };
    let add = tree.iter().find(|n| n.name == "Add").unwrap().id;
    let toggle = tree.iter().find(|n| n.name == "Toggle").unwrap().id;
    let list = tree.iter().find(|n| n.scroll.is_some()).unwrap().clone();

    web.a11y_action(add, 0);
    web.frame(16.0);
    let (_, changes) = step(&mut web, &mut kit);
    assert_eq!((changes.added, changes.updated, changes.removed), (0, 1, 0), "a click changes one text");

    web.wheel(list.bounds.x + 10.0, list.bounds.y + 10.0, 0.0, 30.0, Modifiers::default());
    web.frame(32.0);
    let (_, changes) = step(&mut web, &mut kit);
    assert_eq!((changes.added, changes.updated, changes.removed), (0, 1, 0), "a scroll changes the scroll container alone");

    web.a11y_action(toggle, 0);
    web.frame(48.0);
    let (_, changes) = step(&mut web, &mut kit);
    assert!(changes.added >= 2 && changes.removed == 0, "the region and its text appear");
    web.a11y_action(toggle, 0);
    web.frame(64.0);
    let (_, changes) = step(&mut web, &mut kit);
    assert!(changes.removed >= 2, "and go");

    web.a11y_action(add, 1);
    web.frame(80.0);
    step(&mut web, &mut kit);
    assert_eq!(kit.state().focus().map(|node| node.locate().0.0), Some(add));
}

#[test]
fn an_editable_combobox_projects_popup_and_virtual_focus_to_accesskit() {
    use craft_ui::rx::components::Combobox;
    let mut web = WebApp::rx(300.0, 300.0, |cx| {
        let value = cx.input(None::<String>);
        Combobox::new(value).items(["One".to_string(), "Two".to_string()]).accessibility_label(Text::untranslated("Choice")).into()
    });
    web.frame(0.0);
    let mut retained = Retained::new();
    let tree = web.harness().accessibility();
    let id = tree.iter().find(|n| n.role == Role::Combobox).unwrap().id;
    let mut kit = Tree::new(to_accesskit(&retained.update(tree), 1.0, true), true);
    web.a11y_action(id, 1);
    web.key_down(Key::Down, Modifiers::default());
    web.frame(16.0);
    let tree = web.harness().accessibility();
    let list = tree.iter().find(|n| n.role == Role::Listbox).unwrap().id;
    let field = tree.iter().find(|n| n.id == id).unwrap();
    let active = field.active_descendant.unwrap();
    let update = to_accesskit(&retained.update(tree), 1.0, false);
    let node = &update.nodes.iter().find(|(key, _)| key.0 == id).unwrap().1;
    assert_eq!(node.role(), accesskit::Role::EditableComboBox);
    assert_eq!(node.controls(), &[accesskit::NodeId(list)]);
    assert_eq!(node.active_descendant(), Some(accesskit::NodeId(active)));
    assert_eq!(node.auto_complete(), Some(accesskit::AutoComplete::List));
    kit.update_and_process_changes(update, &mut Changes::default());
    web.key_down(Key::Escape, Modifiers::default());
    web.frame(32.0);
    let update = to_accesskit(&retained.update(web.harness().accessibility()), 1.0, false);
    let node = &update.nodes.iter().find(|(key, _)| key.0 == id).unwrap().1;
    assert!(node.controls().is_empty() && node.active_descendant().is_none());
    kit.update_and_process_changes(update, &mut Changes::default());
}
