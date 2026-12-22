//! Exercise the actual collection drag portals, from press through paint
//! and hit testing to release, through the public preview trait.
use craft_ui::render::PaintOp;
use craft_ui::prelude::*;
use craft_ui::rx::components::{GridList, List, Listbox, Table, Tree, TreeItem};
use craft_ui::rx::drag::DragAndDrop;
use std::cell::RefCell;
use std::rc::Rc;

const ITEMS: [&str; 3] = ["Amber", "Blue", "Green"];
const PREVIEW: &str = "Moving selected swatches";
type Builds = Rc<RefCell<Vec<Vec<&'static str>>>>;

// One generic template for all collection APIs, including List, whose
// underlying Listbox is indexed by position instead of the user's values.
fn decorate<'b, C: DragPreview<'b, Item = &'static str>>(source: C, builds: Option<Builds>) -> C {
    let Some(builds) = builds else { return source };
    source.drag_preview(move |_, items| {
        builds.borrow_mut().push(items.to_vec());
        // Even content with semantics and handlers must stay decorative.
        div().w(px(288.0)).h(px(40.0))
            .role(Role::Button).aria_label(Text::untranslated(PREVIEW)).focusable()
            .on(Click, |_, _| panic!("the preview intercepted input"))
            .child(label(Text::untranslated(PREVIEW)))
            .into()
    })
}

#[derive(Clone, Copy, Debug)]
enum Source { Listbox, GridList, Table, Tree, List }

const SOURCES: [Source; 5] = [Source::Listbox, Source::GridList, Source::Table, Source::Tree, Source::List];

fn collection(source: Source, builds: Option<Builds>) -> Harness {
    Harness::rx(640.0, 400.0, move |cx| {
        let root = column().w(px(288.0)).h(px(300.0));
        let root = match source {
            Source::Listbox => root.child(decorate(Listbox::new().items(ITEMS).on_reorder(|_, _| {}), builds)),
            Source::GridList => root.child(decorate(GridList::new().items(ITEMS.to_vec()), builds)
                .drag_and_drop(DragAndDrop::new().on_reorder(|_, _| {}))),
            Source::Table => {
                let rows = cx.keyed::<&str, &str>();
                for item in ITEMS { cx.insert(rows, item, item); }
                root.child(decorate(Table::new(rows)
                    .row_label(|_, value| Text::data(*value))
                    .column(|c| c.text(Text::untranslated("Color"), |_, value| Text::data(*value)))
                    .on_reorder(|_, _| {}), builds))
            }
            Source::Tree => root.child(decorate(Tree::new(None, |_| {
                ITEMS.map(|item| TreeItem::new(item, Text::data(item))).to_vec()
            }).on_move(|_, _| {}), builds)),
            Source::List => root.child(decorate(List::new(None).items(ITEMS).on_reorder(|_, _| {}), builds)),
        };
        root.into()
    })
}

// Check both quads in the resolved scene. A label in the tree alone does
// not establish that the portal is painted or follows the pointer.
fn cards(app: &Harness) -> Vec<Bounds> {
    let scene = app.paint();
    scene.ops.iter().filter_map(|op| match op {
        PaintOp::Quad { bounds, shadows, opacity, .. }
            if *opacity > 0.0 && shadows.iter().any(|s| !s.inset && s.blur > 0.0 && s.color.a > 0.0) => {
                assert!(scene.ops.iter().any(|outline| matches!(outline,
                    PaintOp::Quad { bounds: edge, background: None, border, border_color, opacity, .. }
                    if edge == bounds && *border == [1.0; 4] && *opacity > 0.0
                        && border_color.iter().all(|color| color.a > 0.0)
                )), "missing preview outline at {bounds:?}");
                Some(*bounds)
            }
        _ => None,
    }).collect()
}

fn assert_gone(app: &Harness) {
    assert!(cards(app).is_empty());
    assert!(!app.texts().iter().any(|name| name == PREVIEW));
    assert!(!app.accessibility().iter().any(|node| node.name == PREVIEW || node.role_description == "drop indicator"));
}

#[test]
fn every_collection_paints_a_default_card_only_while_dragging() {
    for source in SOURCES {
        let mut app = collection(source, None);
        let at = app.bounds("Amber").center();
        app.pointer_down(at).pointer_move((at.0 + 1.0, at.1), true);
        assert_gone(&app);
        let to = (300.0, 160.0);
        app.pointer_move(to, true);
        let preview = cards(&app);
        assert_eq!(preview.len(), 1, "{source:?}");
        assert!(preview[0].contains(to.0, to.1), "{source:?}: {preview:?}");
        assert_eq!(app.texts().iter().filter(|s| *s == "Amber").count(), 2, "{source:?}");
        app.pointer_up(to);
        assert_gone(&app);
        assert_eq!(app.texts().iter().filter(|s| *s == "Amber").count(), 1, "{source:?}");
    }
}

#[test]
fn custom_previews_receive_values_once_and_follow_the_pointer_without_remounting() {
    for source in SOURCES {
        let builds = Builds::default();
        let mut app = collection(source, Some(builds.clone()));
        let at = app.bounds("Blue").center();
        assert!(builds.borrow().is_empty());
        app.pointer_down(at).pointer_move((300.0, 160.0), true);
        let first = cards(&app);
        assert_eq!(first.len(), 1, "{source:?}");
        assert!(app.texts().iter().any(|s| s == PREVIEW));
        assert!(!app.accessibility().iter().any(|n| n.name == PREVIEW), "{source:?}");
        app.pointer_move((333.0, 185.0), true);
        let moved = cards(&app);
        assert_eq!(moved.len(), 1, "{source:?}");
        assert!((moved[0].x - first[0].x - 33.0).abs() < 1.0, "{source:?}: {first:?} -> {moved:?}");
        assert!((moved[0].y - first[0].y - 25.0).abs() < 1.0, "{source:?}: {first:?} -> {moved:?}");
        assert_eq!(*builds.borrow(), [vec!["Blue"]], "{source:?}");
        app.pointer_up((333.0, 185.0));
        assert_gone(&app);
    }
}

#[test]
fn escape_cancels_and_a_new_drag_reaches_the_row_under_the_preview() {
    let builds = Builds::default();
    let dropped = Builds::default();
    let (built, received) = (builds.clone(), dropped.clone());
    let mut app = Harness::rx(560.0, 400.0, move |_| {
        column().w(px(288.0)).child(decorate(Listbox::new().items(ITEMS)
            .selection(vec!["Amber", "Blue"]).select_on_press_up(true)
            .on_reorder(move |_, change| received.borrow_mut().push(change.keys.clone())), Some(built))).into()
    });
    let origin = app.bounds(Role::Option.labeled("Amber"));
    let target = app.bounds(Role::Option.labeled("Green"));
    let from = (origin.x + 38.0, origin.y + 12.0);
    let to = (target.x + 38.0, target.bottom() - 2.0);
    app.pointer_down(from).pointer_move(to, true);
    let card = cards(&app);
    assert_eq!(card.len(), 1);
    assert!((card[0].x - (to.0 - 38.0)).abs() <= 1.0 && (card[0].y - (to.1 - 12.0)).abs() <= 1.0,
        "grab point must stay under the pointer: {card:?} at {to:?}");
    assert_eq!(*builds.borrow(), [vec!["Amber", "Blue"]]);
    app.press(Key::Escape);
    assert_gone(&app);
    app.pointer_up(to);
    assert!(dropped.borrow().is_empty());
    app.pointer_down(from).pointer_move(to, true);
    assert_eq!(builds.borrow().len(), 2);
    assert!(cards(&app)[0].contains(to.0, to.1));
    app.pointer_up(to);
    assert_eq!(*dropped.borrow(), [vec!["Amber", "Blue"]]);
    assert_gone(&app);
}

#[test]
fn a_cancelled_column_drag_restores_the_width_without_committing_it() {
    use craft_ui::a11y::State;
    let changes = Rc::new(RefCell::new(Vec::new()));
    let observer = changes.clone();
    let mut app = Harness::rx(360.0, 200.0, move |cx| {
        let rows = cx.keyed::<u8, u8>();
        cx.insert(rows, 0, 1);
        Table::new(rows)
            .label(Text::untranslated("Inventory"))
            .on_width_change(move |_, _, width| observer.borrow_mut().push(width))
            .column(|c| c.text(Text::untranslated("Size"), |_, _| Text::data("A"))
                .key("size").width(px(90.0)).width_range(px(70.0), px(150.0)))
            .column(|c| c.text(Text::untranslated("Name"), |_, _| Text::data("B")).width(px(100.0)))
            .into()
    });
    let grip = Role::Slider.labeled("Size");
    let start = app.bounds(grip).center();
    let moved = (start.0 + 20.0, start.1);
    app.pointer_down(start).pointer_move(moved, true);
    assert_eq!(app.in_state(grip, State::Dragging), Some(true));
    assert!(app.paint_of(grip).ops.iter().any(|op|
        matches!(op, PaintOp::Quad { shadows, .. } if !shadows.is_empty())));
    assert_eq!(app.bounds(grip).center(), moved);
    app.press(Key::Escape).pointer_up(moved);
    assert_eq!(app.in_state(grip, State::Dragging), Some(false));
    assert_eq!(app.bounds(grip).center(), start);
    assert!(changes.borrow().is_empty());
    app.pointer_down(start).pointer_move(moved, true).pointer_up(moved);
    assert_eq!(&*changes.borrow(), &[110.0]);
}
