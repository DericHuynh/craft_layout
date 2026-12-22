//! The 2D canvas host's layer stream (`web::encode_layers`): with
//! compositing on and clips that cut shapes (`set_clips_cut`), a scrolling
//! page's frames carry its layers, every frame inside the stream keeps the
//! frame grammar, and the stream reads to its end as `drawLayers` in
//! `web/craft-headless.js` reads it.

use craft_ui::prelude::*;
use craft_ui::web::{WebApp, frame_valid};

/// Read the stream as the host does: the layers' ids, kinds and frames.
fn read(u: &[u32]) -> (Vec<(u32, u32)>, usize) {
    let mut i = 0;
    let mut layers = Vec::new();
    let n = u[i];
    i += 1;
    for _ in 0..n {
        let id = u[i];
        i += 8;
        let kind = u[i];
        i += 1;
        match kind {
            0 => {
                i += 1;
                let transformed = u[i];
                i += 1;
                if transformed == 1 {
                    i += 6;
                }
            }
            1 => i += 6,
            2 => {}
            other => panic!("unknown composite {other}"),
        }
        for _ in 0..2 {
            let tiles = u[i] as usize;
            i += 1 + 2 * tiles;
        }
        let raster = u[i] as usize;
        i += 1;
        if raster > 0 {
            assert!(frame_valid(&u[i..i + raster]), "layer {id}'s raster frame keeps the grammar");
        }
        i += raster;
        if kind == 2 {
            let interior = u[i] as usize;
            i += 1 + 4 * interior;
            let rim = u[i] as usize;
            i += 1;
            if rim > 0 {
                assert!(frame_valid(&u[i..i + rim]), "layer {id}'s rim frame keeps the grammar");
            }
            i += rim;
        }
        layers.push((id, kind));
    }
    let retired = u[i] as usize;
    i += 1 + retired;
    let composite = u[i] as usize;
    i += 1 + 4 * composite;
    assert_eq!(i, u.len(), "the stream ends after the composite rectangles");
    (layers, composite)
}

#[test]
fn a_scrolling_page_sends_its_layers_to_the_canvas_host() {
    craft_ui::debug::set_clips_cut(true);
    craft_ui::debug::set_compositing(true);
    let mut app = WebApp::rx(420.0, 700.0, |_| {
        column().size_full()
            .child(column().size_full().overflow_y_scroll().bg(rgb(0xf5f5f5))
                .child(column().p_4().gap_2().children((0..60).map(|i| row().h(px(40.0)).px_3().items_center().rounded_md().shadow_sm().bg(rgb(0xffffff)).child(Text::data(format!("Row {i}")))))))
            .child(row().px_4().h(px(48.0)).items_center().rounded_full().bg(rgb(0x2255cc)).text_color(rgb(0xffffff)).child(Text::untranslated("New item")).place(At::overlay(|at| at.right(px(16.0)).bottom(px(16.0)))))
            .into()
    });
    app.set_pixel_scale(2.0);
    let mut now = 0.0;
    let mut kinds = Vec::new();
    for step in 0..12 {
        if step > 2 {
            app.wheel(210.0, 350.0, 0.0, if step % 4 == 0 { -90.0 } else { 130.0 }, Default::default());
        }
        now += 16.0;
        let Some(words) = app.frame(now).map(<[u32]>::to_vec) else { continue };
        assert!(frame_valid(&words), "step {step}: the root's frame keeps the grammar");
        let (layers, _) = read(app.layers());
        kinds.extend(layers.into_iter().map(|l| l.1));
    }
    assert!(kinds.contains(&0), "the list composites as a scroll layer: {kinds:?}");
    assert!(kinds.contains(&2), "the button composites settled, replayed whole: {kinds:?}");
    craft_ui::debug::set_compositing(false);
    craft_ui::debug::set_clips_cut(false);
}

#[test]
fn overlapping_header_contents_composite_as_one_group_above_a_scroller() {
    craft_ui::debug::set_clips_cut(true);
    craft_ui::debug::set_compositing(true);
    let mut app = WebApp::rx(390.0, 844.0, |_| {
        column().size_full().bg(rgb(0xf3f3f3))
            .child(row().h_14().flex_shrink_0().items_center().z_order(1).bg(rgb(0xffffff))
                .child(row().size(Axes::BOTH, px(32.0)).rounded_md().shadow_lg().bg(rgb(0x2255cc)))
                .child(row().size(Axes::BOTH, px(32.0)).bg(rgb(0xeeeeee))))
            .child(column().min_h_0().flex_1().scroll_y()
                .child(column().p_4().gap_2().children((0..60).map(|i| row().h_10().child(Text::data(format!("Row {i}")))))))
            .into()
    });
    app.set_pixel_scale(2.0);
    app.check_frames();
    app.frame(0.0);
    app.wheel(175.0, 230.0, 0.0, 24.0, Default::default());
    app.frame(16.0);
    let (layers, _) = read(app.layers());
    let kinds: Vec<_> = layers.into_iter().map(|(_, kind)| kind).collect();
    assert_eq!(kinds, [0, 2], "the layer for the header keeps its internal paint order above the scroller");
    craft_ui::debug::set_compositing(false);
    craft_ui::debug::set_clips_cut(false);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Sheeted { Open, Pick }
impl Names<kind::Id> for Sheeted {}

/// A select opened inside an open sheet: its list is a portal, painted
/// after the sheet and over it, and mounted with no ink when the frame
/// chose its layers. Composited over the list, the sheet's layer (its
/// opaque interior copied from tiles) would hide it; the choice made again
/// from the frame's segments drops it.
#[test]
fn a_list_opened_in_a_sheet_is_not_composited_under_it() {
    use craft_ui::components::Edge;
    use craft_ui::rx::components::{Button, Select, Sheet};
    craft_ui::debug::set_compositing(true);
    let mut app = WebApp::rx(390.0, 700.0, |_| craft_ui::rx::view(|cx| {
        let open = cx.input(false);
        let value = cx.input(None::<&'static str>);
        column().size_full()
            .child(Button::new(Text::untranslated("Browse")).id(Sheeted::Open).on_click(move |cx| cx[open] = true))
            .child(Sheet::new(open).edge(Edge::Bottom).size(px(500.0)).title(Text::untranslated("Browse"))
                .content(move |_| Select::new(value).id(Sheeted::Pick).items(vec!["Apple", "Banana", "Cherry"]).into()))
    }).into());
    app.check_frames();
    let mut now = 0.0;
    let mut step = |app: &mut WebApp, frames: usize| {
        for _ in 0..frames {
            now += 16.7;
            app.frame(now);
        }
    };
    step(&mut app, 2);
    app.harness().click(Sheeted::Open);
    step(&mut app, 40);
    assert!(read(app.layers()).0.iter().any(|l| l.1 != 0), "the open sheet composites as an effect layer");
    app.harness().click(Sheeted::Pick);
    step(&mut app, 1);
    let (layers, _) = read(app.layers());
    assert!(layers.iter().all(|l| l.1 == 0), "no effect layer over the open list: {layers:?}");
    craft_ui::debug::set_compositing(false);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Rechosen { Add }
impl Names<kind::Id> for Rechosen {}

/// A frame that appends a row to a composited list while a scroll
/// container before it turns composited (its gradient backdrop goes
/// solid, which only this frame's segments show): the layers chosen again
/// take new indices, and the row's damage stays with the list's layer.
#[test]
fn a_row_added_as_a_layer_joins_before_its_list_repaints_in_its_layer() {
    craft_ui::debug::set_compositing(true);
    let mut app = WebApp::rx(800.0, 600.0, |_| craft_ui::rx::view(|cx| {
        let rows = cx.input(7usize);
        let solid = cx.input(false);
        column().size_full()
            .child(craft_ui::rx::button().id(Rechosen::Add).h(px(30.0)).child(Text::untranslated("Add")).on(Click, move |cx, _| { cx[rows] += 1; cx[solid] = true; }))
            .child(column().h(px(200.0)).flex_shrink_0().scroll_y()
                .style_with(move |cx, s| if cx[solid] { s.bg(rgb(0xffffff)) } else { s.bg(linear_gradient(90.0, rgb(0xffffff), rgb(0xeeeeee))) })
                .child(column().h(px(2000.0))))
            .child(column().gap_0p5().max_h(px(160.0)).scroll_y()
                .child(craft_ui::rx::for_each(move |cx| (0..cx[rows]).collect::<Vec<_>>()).key(|i: &usize| *i)
                    .row(|craft_ui::rx::Row { cx, item, .. }| row().px_2().py_1().child(Text::data(format!("Row {}", cx.untracked(item)))).into())))
    }).into());
    app.check_frames();
    let mut now = 0.0;
    for _ in 0..3 {
        now += 16.7;
        app.frame(now);
    }
    app.harness().click(Rechosen::Add);
    for _ in 0..3 {
        now += 16.7;
        app.frame(now);
    }
    craft_ui::debug::set_compositing(false);
}
