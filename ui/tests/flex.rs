//! Phase G (`docs/history/STYLING.md` §4.4): items shrink in proportion to their size,
//! `flex_shrink`/`flex_shrink_0` opt in and out, `flex_basis` sets where an
//! item starts, and `min_w_content` keeps words whole.

use craft_ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids {
    A,
    B,
    Word,
    Long,
    Label,
}
impl Names<kind::Id> for Ids {}

fn widths(app: &Harness) -> [f32; 2] {
    [app.bounds(Ids::A).width, app.bounds(Ids::B).width]
}

#[track_caller]
fn close(actual: [f32; 2], expected: [f32; 2], why: &str) {
    assert!(actual.iter().zip(expected).all(|(a, e)| (a - e).abs() < 0.01), "{why}: expected {expected:?}, got {actual:?}");
}

/// A content-sized item `content` wide that may shrink past its content
/// (`min_w_0`; by default an item stops at content that cannot give way).
fn item<'b>(id: Ids, content: f32) -> Element<'b> {
    column().id(id).h(px(10.0)).min_w_0().item(column().w(px(content)).h(px(10.0)), |it| it.flex_shrink_0())
}

#[test]
fn content_sized_items_shrink_in_proportion() {
    {
        let width = HostCell::new(200.0f32);
        let width_in = width.clone();
        let app = Harness::rx(1000.0, 200.0, move |cx| {
                let view: View<'_> = row().items_center().style_with(move |cx, s| s.w(px(width_in.get(cx)))).child(item(Ids::A, 300.0)).child(item(Ids::B, 100.0)).into();
                view
        });
        close(widths(&app), [150.0, 50.0], "three to one, as CSS shrinks");
        width.set(500.0);
        close(widths(&app), [300.0, 100.0], "room for both: their content");
    }
}

#[test]
fn flex_shrink_0_keeps_an_item_whole_and_flex_shrink_opts_in_a_fixed_one() {
    {
        let app = Harness::rx(1000.0, 200.0, |cx| {
                let view: View<'_> = row().items_center().w(px(200.0)).item(item(Ids::A, 300.0), |it| it.flex_shrink_0()).child(item(Ids::B, 100.0)).into();
                view
        });
        close(widths(&app), [300.0, 0.0], "the whole one keeps its size; the other has no room left");
    }
    {
        let app = Harness::rx(1000.0, 200.0, |cx| {
                let view: View<'_> = row().items_center()
            .w(px(200.0))
            .item(column().id(Ids::A).w(px(300.0)).h(px(10.0)), |it| it.flex_shrink())
            .item(column().id(Ids::B).w(px(100.0)).h(px(10.0)), |it| it.flex_shrink())
            .into();
                view
        });
        close(widths(&app), [150.0, 50.0], "explicit widths shrink when asked");
    }
    {
        let app = Harness::rx(1000.0, 200.0, |cx| {
                let view: View<'_> = row().items_center().w(px(200.0)).child(column().id(Ids::A).w(px(300.0)).h(px(10.0))).child(column().id(Ids::B).w(px(100.0)).h(px(10.0))).into();
                view
        });
        close(widths(&app), [300.0, 100.0], "and keep their size by default");
    }
}

#[test]
fn flex_basis_sets_where_an_item_starts() {
    {
        let width = HostCell::new(400.0f32);
        let width_in = width.clone();
        let app = Harness::rx(1000.0, 200.0, move |cx| {
                let view: View<'_> = row().items_center()
            .style_with(move |cx, s| s.w(px(width_in.get(cx))))
            .item(column().id(Ids::A).h(px(10.0)), |it| it.flex_basis(px(120.0)))
            .child(item(Ids::B, 40.0))
            .into();
                view
        });
        close(widths(&app), [120.0, 40.0], "its basis, as if it were its width");
        width.set(80.0);
        close(widths(&app), [60.0, 20.0], "and it shrinks from it");
    }
    {
        let width = HostCell::new(200.0f32);
        let width_in = width.clone();
        let app = Harness::rx(1000.0, 200.0, move |cx| {
                let view: View<'_> = row().items_center()
            .style_with(move |cx, s| s.w(px(width_in.get(cx))))
            .item(column().id(Ids::A).h(px(10.0)), |it| it.flex_1().flex_basis(px(150.0)))
            .item(column().id(Ids::B).h(px(10.0)), |it| it.flex_1())
            .into();
                view
        });
        close(widths(&app), [150.0, 50.0], "a growing item takes at least its basis");
        width.set(400.0);
        close(widths(&app), [200.0, 200.0], "and its share when that is more");
    }
}

#[test]
fn min_w_content_keeps_the_longest_word_whole() {
    {
        let app = Harness::rx(1000.0, 400.0, |cx| {
                let view: View<'_> = column()
            .child(row().items_center().child(column().id(Ids::Word).child(Text::untranslated("Supercalifragilistic"))))
            .child(
                row().items_center()
                    .w(px(30.0))
                    .child(column().id(Ids::A).child(column().id(Ids::Label).child(Text::untranslated("ab Supercalifragilistic cd"))).min_w_content())
                    .child(column().id(Ids::B).child(Text::untranslated("ab Supercalifragilistic cd"))),
            )
            .into();
                view
        });
        let word = app.bounds(Ids::Word).width;
        let floored = app.bounds(Ids::A).width;
        assert!(word > 60.0, "the word is wide: {word}");
        assert!((floored - word).abs() < 0.5, "the floored item is as wide as its longest word: {floored} vs {word}");
        assert!((app.bounds(Ids::Label).width - word).abs() < 0.5, "and so is the label inside it, which takes the floor");
        let b = app.bounds(Ids::B).width;
        assert!((b - word).abs() < 0.5, "a shrinking row item keeps its longest word anyway: {b} vs {word}");
        assert!(app.bounds(Ids::Label).height > app.bounds(Ids::Word).height * 2.5, "the label wraps around the long word");
    }
}

#[test]
fn min_w_content_keeps_stretched_children_stretched() {
    {
        let width = HostCell::new(30.0f32);
        let width_in = width.clone();
        let app = Harness::rx(1000.0, 400.0, move |cx| {
                let view: View<'_> = row().items_center()
            .style_with(move |cx, s| s.w(px(width_in.get(cx))))
            .child(
                column()
                    .id(Ids::A)
                    .min_w_content()
                    .child(column().id(Ids::Label).child(Text::untranslated("ab")))
                    .child(column().id(Ids::B).child(Text::untranslated("ab Supercalifragilistic cd"))),
            )
            .into();
                view
        });
        let item = app.bounds(Ids::A).width;
        assert!(item > 60.0, "floored at the long word: {item}");
        assert_eq!(app.bounds(Ids::Label).width, item, "the short label stretches to the item");
        assert_eq!(app.bounds(Ids::B).width, item, "and so does the long one");
        width.set(600.0);
        let item = app.bounds(Ids::A).width;
        assert!(item > app.bounds(Ids::Label).height * 5.0, "with room the item fits the long label on one line: {item}");
        assert_eq!(app.bounds(Ids::Label).width, item, "and the short label still stretches to it");
    }
}

#[test]
fn grid_cols_take_a_track_template() {
    {
        let app = Harness::rx(1000.0, 200.0, |cx| {
        let tracks = GridTemplate::list(&[Track::px(craft_layout::Lu::px(100)), Track::fr(craft_layout::Factor::ONE), Track::fr(craft_layout::Factor::whole(3))]).unwrap();
                let view: View<'_> = grid()
            .w(px(500.0))
            .gap(Axes::BOTH, px(10.0))
            .grid_cols(tracks)
            .child(column().id(Ids::A).h(px(10.0)))
            .child(column().id(Ids::B).h(px(10.0)))
            .child(column().id(Ids::Word).h(px(10.0)))
            .into();
                view
        });
        // 480 for tracks after two 10 gaps: 100, then 380 shared 1:3.
        let cells = [Ids::A, Ids::B, Ids::Word].map(|id| { let b = app.bounds(id); (b.x, b.width) });
        assert_eq!(cells, [(0.0, 100.0), (110.0, 95.0), (215.0, 285.0)]);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Items {
    Row,
    Item(u8),
}
impl Names<kind::Id> for Items {}

#[test]
fn order_moves_the_layout_and_keeps_reading_in_source_order() {
    {
        let visual = HostCell::new(false);
        let visual_in = visual.clone();
        let mut app = Harness::rx(200.0, 100.0, move |cx| {
                let view: View<'_> = row().items_center()
            .id(Items::Row)
            .style_with(move |cx, s| if visual_in.get(cx) { s.reading_order(ReadingOrder::Visual) } else { s })
            .map(|row| (0..3u8).fold(row, |row, n| {
                let item = column().id(Items::Item(n)).w(px(10.0)).h(px(10.0)).focusable().aria_label(Text::data(&format!("item {n}")));
                // The first item goes last.
                row.item(item, |it| it.when(n == 0, |it| it.order(1)))
            }))
            .into();
                view
        });
        let xs = |app: &Harness| (0..3u8).map(|n| app.bounds(Items::Item(n)).x).collect::<Vec<_>>();
        assert_eq!(xs(&app), [20.0, 0.0, 10.0], "laid out by order");
        let focused = |app: &Harness| app.accessibility().into_iter().find(|node| node.focused).map(|node| node.name);
        let read = |app: &Harness| app.accessibility().into_iter().filter(|node| node.name.starts_with("item")).map(|node| node.name).collect::<Vec<_>>();
        assert_eq!(read(&app), ["item 0", "item 1", "item 2"], "read in source order");
        let mut tabbed = Vec::new();
        for _ in 0..3 { app.press(Key::Tab); tabbed.push(focused(&app)); }
        assert_eq!(tabbed, [Some("item 0".into()), Some("item 1".into()), Some("item 2".into())], "tabbed in source order");
        visual.set(true);
        assert_eq!(read(&app), ["item 1", "item 2", "item 0"], "visual reading order");
        // Removing and re-adding keeps both orders consistent.
        assert_eq!(xs(&app), [20.0, 0.0, 10.0]);
    }
}

#[test]
fn layout_defaults_are_explicit_and_replaceable() {
    {
        let app = Harness::rx(1000.0, 200.0, |cx| {
                let view: View<'_> = column()
            .child(row().items_center().w(px(200.0)).child(item(Ids::A, 300.0)).child(item(Ids::B, 100.0)))
            .child(row().items_center().child(column().id(Ids::Word).child(column().id(Ids::Label).child(column().h(px(5.0)).w(px(40.0)))).child(column().h(px(5.0)).w(px(20.0)))))
            .into();
                view
        });
        assert_eq!(layout_defaults(), LayoutDefaults::CRAFT);
        close(widths(&app), [150.0, 50.0], "proportional by default");
        env::set(env::Layout, LayoutDefaults { row_items: Shrink::Equal, ..LayoutDefaults::CRAFT });
        close(widths(&app), [100.0, 100.0], "equal shares");
        env::set(env::Layout, LayoutDefaults { row_items: Shrink::None, ..LayoutDefaults::CRAFT });
        close(widths(&app), [300.0, 100.0], "no shrinking: the row overflows");
        // A content-sized column's stretched child counts its 40 toward the
        // column; off, the column sizes by its other child (20) alone.
        env::set(env::Layout, LayoutDefaults::CRAFT);
        assert_eq!([app.bounds(Ids::Word).width, app.bounds(Ids::Label).width], [40.0, 40.0]);
        // (With items keeping their content, the column would still stop
        // at the stretched child's 40, which it cannot give up.)
        env::set(env::Layout, LayoutDefaults { stretch_in_fitted_parent: false, row_items_keep_content: false, ..LayoutDefaults::CRAFT });
        assert_eq!([app.bounds(Ids::Word).width, app.bounds(Ids::Label).width], [20.0, 20.0], "plain Fill");
        env::set(env::Layout, LayoutDefaults::CRAFT);
    }
}

/// By default a shrinking row item stops at what its content cannot give
/// up, so nothing it holds spills over its neighbor: a box that does not
/// shrink keeps its width, a line that does not wrap stays whole, and
/// wrapping text gives up all but its longest word. Off
/// (`row_items_keep_content(false)`), the items shrink past their content.
#[test]
fn shrinking_items_keep_what_their_content_cannot_give_up() {
    {
        let app = Harness::rx(1000.0, 400.0, |cx| {
                let view: View<'_> = column()
            .child(row().items_center().child(column().id(Ids::Word).child(Text::untranslated("Previous"))))
            .child(row().items_center().child(column().id(Ids::Long).child(Text::untranslated("Supercalifragilistic"))))
            .child(
                row().items_center()
                    .w(px(40.0))
                    .child(column().id(Ids::A).h(px(10.0)).item(column().w(px(30.0)).h(px(10.0)), |it| it.flex_shrink_0()))
                    .child(column().id(Ids::B).text_no_wrap().child(Text::untranslated("Previous")))
                    .child(column().id(Ids::Label).child(Text::untranslated("ab Supercalifragilistic cd"))),
            )
            .into();
                view
        });
        let line = app.bounds(Ids::Word).width;
        assert_eq!(app.bounds(Ids::A).width, 30.0, "a box that does not shrink keeps its width");
        assert!((app.bounds(Ids::B).width - line).abs() < 0.5, "a line that does not wrap stays whole: {} vs {line}", app.bounds(Ids::B).width);
        let label = app.bounds(Ids::Label).width;
        let long = app.bounds(Ids::Long).width;
        assert!((label - long).abs() < 0.5, "wrapping text keeps its longest word: {label} vs {long}");
        let a = app.bounds(Ids::A);
        let b = app.bounds(Ids::B);
        assert!(a.x + a.width <= b.x + 0.01, "nothing overlaps its neighbor");
    }
    {
        let app = Harness::rx(1000.0, 400.0, |cx| {
                let view: View<'_> = row().items_center()
            .w(px(40.0))
            .with_layout_edits(LayoutEdit::new().row_items_keep_content(false))
            .child(column().id(Ids::A).h(px(10.0)).item(column().w(px(30.0)).h(px(10.0)), |it| it.flex_shrink_0()))
            .child(column().id(Ids::B).text_no_wrap().child(Text::untranslated("Previous")))
            .into();
                view
        });
        assert!(app.bounds(Ids::A).width < 30.0, "off: an item shrinks past its content ({})", app.bounds(Ids::A).width);
    }
}

/// A growing item with a basis and a minimum of its own still grows into
/// its line (CSS: `clamp(min, basis + share, max)`), wrapped or not, and a
/// content minimum keeps its words whole while it does.
#[test]
fn a_growing_item_with_its_own_minimum_still_grows() {
    for wrap in [false, true] {
        let app = Harness::rx(300.0, 300.0, move |_| {
            let r = row().w(px(300.0));
            let r = if wrap { r.flex_wrap() } else { r };
            r.item(div().id(Ids::A).h(px(10.0)).min_w(px(260.0)), |it| it.grow(1.0).flex_basis(px(150.0))).into()
        });
        assert_eq!(app.bounds(Ids::A).width, 300.0, "wrap {wrap}: past its minimum to the line");
    }
    let app = Harness::rx(300.0, 300.0, |_| {
        row().w(px(300.0)).flex_wrap()
            .item(div().id(Ids::A).min_w_content().child(label(Text::untranslated("Supercalifragilisticexpialidocious and more"))), |it| it.grow(1.0).flex_basis(relative(0.5)))
            .item(div().id(Ids::B).min_w_content().child(label(Text::untranslated("Unbelievably-long-hyphenless-word"))), |it| it.grow(1.0).flex_basis(relative(0.5)))
            .into()
    });
    let (a, b) = (app.bounds(Ids::A), app.bounds(Ids::B));
    assert!(b.y >= a.bottom(), "the two do not fit side by side, so they wrap: {a:?} {b:?}");
    assert_eq!((a.width, b.width), (300.0, 300.0), "each fills its own line");
}

/// An item whose basis is wider than its line shrinks to the line (CSS:
/// `flex-shrink: 1` applies on every line; an item alone on a line too
/// narrow for it shrinks to fit). A scroll container's automatic minimum is
/// 0, so it shrinks past its content.
#[test]
fn an_item_wider_than_its_line_shrinks_to_it() {
    for (wrap, grow) in [(false, 0.0), (true, 0.0), (true, 4.0)] {
        let app = Harness::rx(300.0, 300.0, move |_| {
            let r = row().w(px(300.0));
            let r = if wrap { r.flex_wrap() } else { r };
            r.item(div().id(Ids::B).h(px(10.0)), |it| it.flex_basis(px(100.0)).grow(1.0))
                .item(div().id(Ids::A).h(px(10.0)).min_w_0().overflow_scroll().child(div().w(px(500.0)).h(px(10.0))), move |it| it.flex_basis(px(440.0)).grow(grow))
                .into()
        });
        let (a, b) = (app.bounds(Ids::A), app.bounds(Ids::B));
        if wrap {
            assert_eq!(a.width, 300.0, "wrap, grow {grow}: alone on its line, it fits the line: {a:?}");
            assert!(a.y >= b.bottom(), "it wrapped: {a:?} {b:?}");
        } else {
            assert!(a.right() <= 300.0 + 0.01, "no wrap, grow {grow}: the two share the line: {a:?} {b:?}");
        }
    }
}

/// A growing item in a parent sized by its content has no space to grow
/// into: it is its content's size, as CSS's flex base size is, whether it
/// scrolls or not (it used to be nothing, and a scrolling one clipped all
/// it held).
#[test]
fn a_growing_item_in_a_content_sized_parent_is_its_content() {
    for scrolls in [false, true] {
        let app = Harness::rx(400.0, 300.0, move |_| {
            let mut grows = column().id(Ids::A).child(column().w(px(40.0)).h(px(32.0)));
            if scrolls { grows = grows.scroll_y().min_h_0(); }
            row().child(column().id(Ids::B).item(grows, |it| it.flex_1())).into()
        });
        assert_eq!(app.bounds(Ids::A).height, 32.0, "scrolls: {scrolls}");
        assert_eq!(app.bounds(Ids::B).height, 32.0, "and its column with it");
    }
    // With a height, the column has space and the item takes it.
    let app = Harness::rx(400.0, 300.0, |_| {
        row().child(column().h(px(200.0)).item(column().id(Ids::A).child(column().w(px(40.0)).h(px(32.0))), |it| it.flex_1())).into()
    });
    assert_eq!(app.bounds(Ids::A).height, 200.0);
}
