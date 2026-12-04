//! Scoped layout rules (`with_layout`) and design bundles (`env::refine(env::Design, ..)`):
//! a subtree's rules and tokens, the nearest scope winning per part.

use craft_ui::design::Design;
use craft_ui::prelude::*;
use craft_ui::theme::Theme;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    A(u8),
    B(u8),
    Probe,
}
impl Names<kind::Id> for Ids {}

/// A 200-wide row of two content-sized items, 300 and 100 wide.
/// Two items in a row too narrow for them, which may shrink past their
/// content (`min_w_0`), so the row shows which shrink rule is in force.
fn narrow_row<'a>(n: u8) -> View<'a> {
    let item = |id: Ids, width: f32| column().id(id).h(px(10.0)).min_w_0().item(column().w(px(width)).h(px(10.0)), |it| it.flex_shrink_0());
    row().items_center().w(px(200.0)).child(item(Ids::A(n), 300.0)).child(item(Ids::B(n), 100.0)).into()
}

fn widths(app: &Harness, n: u8) -> [f32; 2] {
    [app.bounds(Ids::A(n)).width, app.bounds(Ids::B(n)).width]
}

const EQUAL: LayoutDefaults = LayoutDefaults { row_items: Shrink::Equal, ..LayoutDefaults::CRAFT };
const NONE: LayoutDefaults = LayoutDefaults { row_items: Shrink::None, ..LayoutDefaults::CRAFT };

#[test]
fn with_layout_changes_its_subtree_and_the_nearest_scope_wins() {
    {
        let seen = std::rc::Rc::new(std::cell::Cell::new(None));
        let probe = seen.clone();
        let app = Harness::rx(1000.0, 200.0, move |cx| {
                let view: View<'_> = column()
            .child(narrow_row(0))
            .child(env::provide(env::Layout, EQUAL, move |_| {
                column()
                    .child(narrow_row(1))
                    .child(env::provide(env::Layout, NONE, move |_| {
                        probe.set(Some(layout_defaults()));
                        narrow_row(2)
                    }))
                    .into()
            }))
            .into();
                view
        });
        assert_eq!(widths(&app, 0), [150.0, 50.0], "outside: the window's rules");
        assert_eq!(widths(&app, 1), [100.0, 100.0], "equal shares in the scope");
        assert_eq!(widths(&app, 2), [300.0, 100.0], "the inner scope wins");
        assert_eq!(seen.get(), Some(NONE), "layout_defaults reads the nearest scope");
        assert_eq!(layout_defaults(), LayoutDefaults::CRAFT, "and the window's outside");
    }
}

#[test]
fn a_design_bundles_tokens_and_rules_and_parts_can_be_overridden() {
    {
        let dark = std::rc::Rc::new(std::cell::Cell::new(false));
        let probe = dark.clone();
        let brand = Design::new().theme(Theme::dark).layout(EQUAL);
        let app = Harness::rx(1000.0, 200.0, move |cx| {
                let view: View<'_> = env::refine(env::Design, brand, move |_| {
            probe.set(craft_ui::theme::theme().dark);
            column()
                .child(narrow_row(0))
                .child(env::provide(env::Layout, NONE, |_| narrow_row(1)))
                .into()
        });
                view
        });
        assert!(dark.get(), "the design's tokens");
        assert_eq!(widths(&app, 0), [100.0, 100.0], "the design's rules");
        assert_eq!(widths(&app, 1), [300.0, 100.0], "an inner scope overrides one part");
        let _ = Ids::Probe;
    }
}

/// `narrow_row(n)` whose items receive `edit` from it.
fn row_editing<'a>(n: u8, edit: LayoutEdit) -> View<'a> {
    let item = |id: Ids, width: f32| column().id(id).h(px(10.0)).min_w_0().item(column().w(px(width)).h(px(10.0)), |it| it.flex_shrink_0());
    row().items_center().w(px(200.0)).with_child_layout_edits(edit).child(item(Ids::A(n), 300.0)).child(item(Ids::B(n), 100.0)).into()
}

const NO: Shrink = Shrink::None;

#[test]
fn layout_rules_pass_down_the_tree_and_parents_edit_what_children_get() {
    {
        let app = Harness::rx(1000.0, 200.0, move |cx| {
                let view: View<'_> = column()
            // Equal shares here and below (the default mode cascades).
            .with_layout_edits(LayoutEdit::new().row_items(Shrink::Equal))
            .child(narrow_row(0))
            // A row that tells its own items not to shrink.
            .child(row_editing(2, LayoutEdit::new().row_items(NO)))
            // A column whose children start again from the window's rules
            // (and so do theirs: the mode passes down).
            .child(column().with_child_layout_edits(LayoutEdit::new().inherit(Inherit::From(Terminal::Root))).child(narrow_row(1)))
            .into();
                view
        });
        assert_eq!(widths(&app, 0), [100.0, 100.0], "inherited from an ancestor");
        assert_eq!(widths(&app, 2), [300.0, 100.0], "the parent's edit for its children");
        assert_eq!(widths(&app, 1), [150.0, 50.0], "from the root: the window's rules");
    }
}

#[test]
fn terminals_are_the_root_or_a_value() {
    {
        let app = Harness::rx(1000.0, 200.0, move |cx| {
                let view: View<'_> = column()
            .child(narrow_row(0))
            // The built-in rules are a value: injected, not a source.
            .child(env::provide(env::Layout, LayoutDefaults::CRAFT, |_| narrow_row(1)))
            .child(column().with_layout_edits(Inherit::From(Terminal::Value(LayoutDefaults::NONE))).child(narrow_row(2)))
            .into();
                view
        });
        env::set(env::Layout, LayoutDefaults { row_items: Shrink::Equal, ..LayoutDefaults::CRAFT });
        assert_eq!(widths(&app, 0), [100.0, 100.0], "the window's (Root)");
        assert_eq!(widths(&app, 1), [150.0, 50.0], "craft's built-in rules, whatever the window says");
        assert_eq!(widths(&app, 2), [300.0, 100.0], "no implicit rule: items keep their size");
        env::set(env::Layout, LayoutDefaults::CRAFT);
    }
}

#[test]
fn lookups_find_scopes_offering_nodes_and_parents() {
    {
        let app = Harness::rx(1000.0, 200.0, move |cx| {
                let view: View<'_> = env::provide(env::Layout, EQUAL, |_| {
            column()
                // Inside the scope an element edits its subtree...
                .with_layout_edits(LayoutEdit::new().row_items(NO))
                .child(narrow_row(0))
                // ...and a node that looks up the scope skips that edit.
                .child(column().with_layout_edits(Inherit::Nearest(Lookup::Scope, Terminal::Root)).child(narrow_row(1)))
                // A column that does not offer its rules is skipped.
                .child(column().with_layout_edits(LayoutEdit::new().row_items(Shrink::Proportional).offers(false)).child(narrow_row(2)))
                // A parent that does not offer: `Parent` falls back.
                .child(column().with_layout_edits(LayoutEdit::new().offers(false)).with_child_layout_edits(Inherit::Nearest(Lookup::Parent, Terminal::Value(LayoutDefaults::NONE))).child(narrow_row(3)))
                .into()
        });
                view
        });
        assert_eq!(widths(&app, 0), [300.0, 100.0], "the element's edit inside the scope");
        assert_eq!(widths(&app, 1), [100.0, 100.0], "the scope's rules, past the edit");
        assert_eq!(widths(&app, 2), [300.0, 100.0], "past the column that does not offer, to its parent");
        assert_eq!(widths(&app, 3), [300.0, 100.0], "Parent found nothing: the fallback value");
    }
}

#[test]
fn a_childs_own_mode_overrides_its_parents_edit() {
    {
        let app = Harness::rx(1000.0, 200.0, move |cx| {
                let view: View<'_> = column()
            .with_layout_edits(LayoutEdit::new().row_items(Shrink::Equal))
            .with_child_layout_edits(Inherit::From(Terminal::Value(LayoutDefaults::NONE)))
            // This child says otherwise: it cascades from its parent again.
            .child(column().with_layout_edits(Inherit::DEFAULT).child(narrow_row(0)))
            .child(column().child(narrow_row(1)))
            .into();
                view
        });
        assert_eq!(widths(&app, 0), [100.0, 100.0], "its own mode wins: the parent's rules");
        assert_eq!(widths(&app, 1), [300.0, 100.0], "the parent's edit: no rules");
    }
}

#[test]
fn inside_a_scope_parents_still_edit_what_children_get() {
    {
        let app = Harness::rx(1000.0, 200.0, move |cx| {
                let view: View<'_> = env::provide(env::Layout, EQUAL, |_| row_editing(0, LayoutEdit::new().row_items(NO)));
                view
        });
        assert_eq!(widths(&app, 0), [300.0, 100.0]);
    }
}

#[test]
fn changing_an_edit_relays_the_subtree() {
    {
        let off = HostCell::new(false);
        let off_in = off.clone();
        let app = Harness::rx(1000.0, 200.0, move |cx| {
                let view: View<'_> = column()
            .style_with(move |cx, s| if off_in.get(cx) { s.with_layout_edits(LayoutEdit::new().row_items(Shrink::None)) } else { s })
            .child(column().child(narrow_row(0)))
            .into();
                view
        });
        assert_eq!(widths(&app, 0), [150.0, 50.0]);
        off.set(true);
        assert_eq!(widths(&app, 0), [300.0, 100.0], "two levels down, laid out again");
        off.set(false);
        assert_eq!(widths(&app, 0), [150.0, 50.0]);
    }
}

#[test]
fn a_full_rule_set_is_an_edit_and_edits_compose() {
    let full = LayoutEdit::from(LayoutDefaults { row_items: Shrink::Equal, ..LayoutDefaults::NONE });
    assert_eq!(full.apply(LayoutDefaults::CRAFT), LayoutDefaults { row_items: Shrink::Equal, ..LayoutDefaults::NONE }, "a full set sets every rule");
    let edit = LayoutEdit::new().row_items(Shrink::None).then(LayoutEdit::new().inherit(Inherit::From(Terminal::Root)));
    assert_eq!((edit.apply(LayoutDefaults::CRAFT).row_items, edit.inherit), (Shrink::None, Some(Inherit::From(Terminal::Root))));
    assert_eq!(LayoutEdit::new().apply(LayoutDefaults::CRAFT), LayoutDefaults::CRAFT, "no edit, no change");
    assert_eq!(Inherit::<LayoutDefaults>::default(), Inherit::Nearest(Lookup::Offering, Terminal::Root));
}
