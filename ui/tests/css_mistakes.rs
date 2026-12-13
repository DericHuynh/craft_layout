//! The CSS Working Group's "Incomplete List of Mistakes in the Design of
//! CSS" (<https://wiki.csswg.org/ideas/mistakes>, 50 items): each one that
//! craft's model could repeat is checked here, by number. `docs/history/STYLING.md` §5a
//! has the whole list and where every item stands (several do not apply:
//! craft has no stylesheet syntax, selectors or vertical text).

use craft_ui::render::PaintOp;
use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { A, B, C, Parent, Text, Child }
impl Names<kind::Id> for Ids {}

/// 1 and 3: line wrapping is one setting of its own (`text_wrap`,
/// `text_balance`, `text_pretty`, `text_no_wrap`), the last call winning:
/// not part of whitespace handling, and no second "overflow wrap" setting.
#[test]
fn m01_m03_wrapping_is_one_setting() {
    let prose = "words that will not fit on one line of this box";
    let app = Harness::rx(400.0, 300.0, move |_| {
        column().w(px(120.0))
            .child(label(Text::untranslated(prose)).id(Ids::A).text_no_wrap())
            .child(label(Text::untranslated(prose)).id(Ids::B).text_no_wrap().text_wrap())
            .child(label(Text::untranslated(prose)).id(Ids::C).text_no_wrap().text_balance())
            .into()
    });
    let line = app.bounds(Ids::A).height;
    assert!(app.bounds(Ids::B).height > line, "text_wrap after text_no_wrap wraps");
    assert!(app.bounds(Ids::C).height > line, "text_balance after text_no_wrap wraps");
}

/// 2: a share of a content-sized parent is not "undefined": the parent's
/// size is solved for (fixed ÷ (1 − Σ shares)).
#[test]
fn m02_a_share_of_a_content_sized_parent_resolves() {
    let app = Harness::rx(400.0, 600.0, |_| {
        row().child(column().id(Ids::Parent)
            .child(column().h(px(100.0)).w(px(10.0)))
            .child(column().id(Ids::Child).h(relative(0.5)).w(px(10.0))))
            .into()
    });
    assert_eq!(app.bounds(Ids::Child).height, 100.0, "half of the parent");
    assert_eq!(app.bounds(Ids::Parent).height, 200.0, "the parent fits both");
}

/// 15 and 16: vertical margins never collapse; adjacent margins add up.
#[test]
fn m15_m16_margins_do_not_collapse() {
    let app = Harness::rx(400.0, 400.0, |_| {
        column()
            .item(column().id(Ids::A).h(px(20.0)), |it| it.mb(px(10.0)))
            .item(column().id(Ids::B).h(px(20.0)), |it| it.mt(px(20.0)))
            .into()
    });
    assert_eq!(app.bounds(Ids::B).y - (app.bounds(Ids::A).y + 20.0), 30.0, "10 + 20, not max(10, 20)");
}

/// 18, 24 and 39: stacking order (`z_order`, not "z-index") works on every
/// element, positioned or not, and every element is its own stacking
/// context.
#[test]
fn m18_m24_m39_z_order_works_on_any_element() {
    let mut app = Harness::rx(200.0, 200.0, |cx| {
        let hit = cx.input("none");
        grid().grid_cols(1)
            .item(column().id(Ids::A).size(Axes::BOTH, px(100.0)).bg(rgb(0xff0000)).z_order(1).on(Click, move |cx, _| cx[hit] = "first"), |it| it.grid_cell(1, 1))
            .item(column().id(Ids::B).size(Axes::BOTH, px(100.0)).bg(rgb(0x0000ff)).on(Click, move |cx, _| cx[hit] = "second"), |it| it.grid_cell(1, 1))
            .child(text(move |cx| Text::data(cx[hit].to_string())).id(Ids::Text))
            .into()
    });
    app.click((50.0, 50.0));
    assert_eq!(app.text(Ids::Text), "first", "the raised element, though earlier in source order and not positioned, is on top");
    let scene = app.paint();
    let quads: Vec<_> = scene.ops.iter().filter_map(|op| match op { PaintOp::Quad { background: Some(craft_ui::style::Background::Solid(c)), .. } => Some(*c), _ => None }).collect();
    assert_eq!(quads.last(), Some(&rgb(0xff0000).into()), "and painted last");
}

/// 36: an ellipsis applies whenever it is set, with or without a clip.
#[test]
fn m36_an_ellipsis_does_not_depend_on_clipping() {
    let prose = "a single line far too long for this narrow box";
    let glyphs = |ellipsis: bool| {
        let app = Harness::rx(400.0, 100.0, move |_| {
            let t = label(Text::untranslated(prose)).text_no_wrap();
            column().w(px(80.0)).child(if ellipsis { t.text_ellipsis() } else { t }).into()
        });
        app.paint().glyphs.ids.len()
    };
    assert!(glyphs(true) < glyphs(false), "cut with an ellipsis, no clip asked for");
}

/// 37: an explicit width is inflexible (it does not shrink with its line
/// unless asked); an auto width shrinks, down to its longest word.
#[test]
fn m37_an_explicit_width_is_inflexible() {
    let app = Harness::rx(400.0, 100.0, |_| {
        column()
            .child(row().w(px(100.0)).child(column().id(Ids::A).w(px(80.0)).h(px(10.0))).child(column().w(px(80.0)).h(px(10.0))))
            .child(row().w(px(100.0)).child(label(Text::untranslated("auto width text here")).id(Ids::B)).child(column().w(px(80.0)).h(px(10.0))))
            .child(row().child(label(Text::untranslated("width")).id(Ids::C)))
            .into()
    });
    assert_eq!(app.bounds(Ids::A).width, 80.0, "an explicit width keeps its size");
    let b = app.bounds(Ids::B).width;
    assert!(b < 60.0, "an auto width shrinks: {b}");
    assert!(b >= app.bounds(Ids::C).width - 0.5, "but not inside a word: {b}");
}

/// 41: sizes are border boxes: padding and borders are inside the width.
#[test]
fn m41_sizes_are_border_boxes() {
    let app = Harness::rx(400.0, 100.0, |_| row().child(column().id(Ids::A).w(px(100.0)).h(px(40.0)).p(px(10.0)).border_2()).into());
    assert_eq!(app.bounds(Ids::A).width, 100.0);
    assert_eq!(app.bounds(Ids::A).height, 40.0);
}

/// 43: a one-value size or scale sets both axes.
#[test]
fn m43_one_value_sets_both_axes() {
    let app = Harness::rx(400.0, 200.0, |_| row().child(column().id(Ids::A).size(Axes::BOTH, px(30.0)).visual_scale(2.0)).into());
    // Its drawn footprint, scaled the same along both axes.
    assert_eq!((app.bounds(Ids::A).width, app.bounds(Ids::A).height), (60.0, 60.0));
    let t = app.computed_style(Ids::A).transform.expect("a scale");
    assert_eq!(t.scale[0], t.scale[1], "both axes scaled");
}

/// 46: an out-of-flow element with both opposite insets stretches between
/// them, whatever it holds.
#[test]
fn m46_opposite_insets_stretch() {
    let app = Harness::rx(400.0, 200.0, |_| {
        row().child(column().id(Ids::Parent).w(px(200.0)).h(px(100.0))
            .child(column().id(Ids::A).bg(rgb(0x00ff00)).place(At::overlay(|at| at.top(px(10.0)).bottom(px(10.0)).left(px(20.0)).right(px(20.0))))))
            .into()
    });
    let (parent, a) = (app.bounds(Ids::Parent), app.bounds(Ids::A));
    assert_eq!((a.width, a.height), (160.0, 80.0), "stretched between the insets: {a:?} in {parent:?}");
}

/// 48: horizontal and vertical alignment can be said whatever the direction
/// (`align_x`, `align_y`), not only relative to it (`justify_*`, `items_*`).
#[test]
fn m48_alignment_by_axis_whatever_the_direction() {
    let app = Harness::rx(400.0, 400.0, |_| {
        column()
            .child(row().id(Ids::A).w(px(200.0)).h(px(100.0)).align_x(Align::Center).align_y(Align::End).child(column().id(Ids::B).size(Axes::BOTH, px(20.0))))
            .child(column().id(Ids::Parent).w(px(200.0)).h(px(100.0)).align_x(Align::Center).align_y(Align::End).child(column().id(Ids::C).size(Axes::BOTH, px(20.0))))
            .into()
    });
    let (row_box, in_row) = (app.bounds(Ids::A), app.bounds(Ids::B));
    let (col_box, in_col) = (app.bounds(Ids::Parent), app.bounds(Ids::C));
    assert_eq!((in_row.x - row_box.x, in_row.y - row_box.y), (90.0, 80.0), "a row: centered across x, at the end of y");
    assert_eq!((in_col.x - col_box.x, in_col.y - col_box.y), (90.0, 80.0), "a column: the same, though its main axis is y");
}

/// 49: a relative line height inherits as a ratio, not as the parent's
/// computed length: a bigger child text gets proportionally taller lines.
#[test]
fn m49_relative_line_height_inherits_as_a_ratio() {
    let app = Harness::rx(400.0, 200.0, |_| {
        column().text_sm().leading_tight()
            .child(label(Text::untranslated("small")).id(Ids::A))
            .child(label(Text::untranslated("large")).id(Ids::B).text_2xl())
            .into()
    });
    let (small, large) = (app.bounds(Ids::A).height, app.bounds(Ids::B).height);
    assert!(large > small * 1.5, "the large text's lines scale with its size: {small} vs {large}");
}
