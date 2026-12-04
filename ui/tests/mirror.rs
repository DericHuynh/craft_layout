//! Phase H: mirrored layout (`Dir::Rtl`). Rows, grids and alignment start at
//! the right; padding, margins, borders, corners, insets and text alignment
//! trade sides; arrows and chevrons point the other way; text runs right to
//! left; hit testing follows; every frame equals a full repaint.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::components::{IconKey, IconName};
use craft_ui::render::PaintOp;
use craft_ui::prelude::*;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    A,
    B,
    C,
    Boxed,
    Pushed,
    Placed,
    Cell(u8),
    Label,
}
impl Names<kind::Id> for Ids {}

fn app(dir: Dir, view: impl for<'b> FnOnce(&mut Ui<'b>) -> View<'b> + 'static) -> WebApp {
    let mut app = WebApp::rx(300.0, 300.0, move |cx| column().size_full().dir(dir).child(view(cx)).into());
    app.check_frames();
    app.frame(0.0);
    app
}

fn x(app: &mut WebApp, id: Ids) -> f32 {
    app.harness().bounds(id).x
}

fn rows<'a>() -> View<'a> {
    column()
        .w(px(300.0))
        .child(row().items_center().child(column().id(Ids::A).w(px(50.0)).h(px(10.0))).child(column().id(Ids::B).w(px(50.0)).h(px(10.0))).child(column().id(Ids::C).w(px(50.0)).h(px(10.0))))
        .child(row().items_center().pl(px(12.0)).child(column().id(Ids::Boxed).w(px(40.0)).h(px(10.0))))
        .child(column().items_start().child(column().id(Ids::Pushed).w(px(30.0)).h(px(10.0))))
        .child(column().h(px(40.0)).overlay(column().id(Ids::Placed).w(px(20.0)).h(px(10.0)), |at| at.left(px(7.0)).top(px(0.0))))
        .child(grid().grid_cols(3u16).w(px(300.0)).child(column().id(Ids::Cell(0)).h(px(10.0))).child(column().id(Ids::Cell(1)).h(px(10.0))))
        .into()
}

#[test]
fn right_to_left_mirrors_rows_padding_alignment_insets_and_grids() {
    let measure = |dir: Dir| {
        let mut app = app(dir, |_| rows());
        let all = [Ids::A, Ids::B, Ids::C, Ids::Boxed, Ids::Pushed, Ids::Placed, Ids::Cell(0), Ids::Cell(1)].map(|id| x(&mut app, id));
        app.frame(16.0);
        all
    };
    let [a, b, c, boxed, pushed, placed, cell0, cell1] = measure(Dir::Ltr);
    assert_eq!([a, b, c, boxed, pushed, placed, cell0, cell1], [0.0, 50.0, 100.0, 12.0, 0.0, 7.0, 0.0, 100.0]);
    let [a, b, c, boxed, pushed, placed, cell0, cell1] = measure(Dir::Rtl);
    assert_eq!([a, b, c], [250.0, 200.0, 150.0], "a row starts at the right");
    assert_eq!(boxed, 300.0 - 12.0 - 40.0, "padding on the start side");
    assert_eq!(pushed, 270.0, "a column's start is the right");
    assert_eq!(placed, 300.0 - 7.0 - 20.0, "an inset from the start");
    assert_eq!((cell0, cell1), (200.0, 100.0), "grid columns from the right");
}

fn boxes<'a>(seen: std::rc::Rc<std::cell::Cell<u32>>) -> View<'a> {
    row().items_center()
        .child(column().id(Ids::A).w(px(60.0)).h(px(40.0)).border_l(px(3.0)).rounded_tl_sm().bg(rgb(0xff0000)).on_click(move |_| seen.set(seen.get() + 1)))
        .child(craft_ui::rx::icon(IconName::ChevronRight))
        .into()
}

fn label<'b>(_: &mut Ui<'b>) -> View<'b> {
    column().w(px(300.0)).child(column().id(Ids::Label).child(craft_ui::rx::Text::fixed("Short"))).into()
}

#[test]
fn right_to_left_draws_sides_corners_and_icons_mirrored_and_is_hit_where_it_shows() {
    let clicked = std::rc::Rc::new(std::cell::Cell::new(0));
    let quad = |app: &mut WebApp| {
        app.harness().paint().ops.iter().find_map(|op| match op {
            PaintOp::Quad { bounds, border, radius, .. } if bounds.width == 60.0 => Some((bounds.x, *border, *radius)),
            _ => None,
        }).expect("the box")
    };
    let icon = |app: &mut WebApp| app.harness().paint().ops.iter().find_map(|op| match op { PaintOp::Icon { data, .. } => Some(*data), _ => None }).expect("the icon");
    {
        let mut ltr = app(Dir::Ltr, { let seen = clicked.clone(); move |_| boxes(seen) });
        assert_eq!(quad(&mut ltr), (0.0, [0.0, 0.0, 0.0, 3.0], [4.0, 0.0, 0.0, 0.0]));
        assert_eq!(icon(&mut ltr), IconName::ChevronRight.path());
    }
    let mut rtl = app(Dir::Rtl, { let seen = clicked.clone(); move |_| boxes(seen) });
    assert_eq!(quad(&mut rtl), (240.0, [0.0, 3.0, 0.0, 0.0], [0.0, 4.0, 0.0, 0.0]), "the left border and corner are on the right");
    assert_eq!(icon(&mut rtl), IconKey::path(&IconName::ChevronLeft), "a chevron points the other way");
    rtl.harness().click((270.0, 20.0));
    assert_eq!(clicked.get(), 1, "hit where it shows, at the right");
    rtl.harness().click((30.0, 20.0));
    assert_eq!(clicked.get(), 1, "not where it would be left to right");
}

#[test]
fn right_to_left_text_starts_at_the_right_and_a_scope_can_turn_back() {
    let ink = |app: &mut WebApp| app.harness().text_inks().into_iter().find(|(text, _)| text == "Short").expect("drawn").1;
    let l = ink(&mut app(Dir::Ltr, label));
    let r = ink(&mut app(Dir::Rtl, label));
    assert_eq!(l.x, 0.0);
    assert!((r.x + r.width - 300.0).abs() < 0.5, "right to left, its line ends at the right: {r:?}");
    let mut back = app(Dir::Rtl, |_| column().dir(Dir::Ltr).w(px(300.0)).child(column().id(Ids::Label).child(craft_ui::rx::Text::fixed("Short"))).into());
    assert_eq!(ink(&mut back).x, 0.0, "a left-to-right scope inside runs left to right");
}
