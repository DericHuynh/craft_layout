//! Claims about how craft_ui avoids the layout, styling and binding
//! problems web engines are known for, each checked against the framework
//! rather than taken on faith.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::prelude::*;
use craft_ui::web::WebApp;
use std::sync::mpsc;
use std::time::Duration;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    A,
    B,
    T,
    Row,
    C,
    Menu,
    One,
    Two,
    Header,
    List,
    Tall,
    Full,
    Block,
    P1,
    P2,
    Flex,
    F1,
    F2,
    Low,
    Deep,
    High,
    Plain,
    Outside,
    Inside,
    Bar,
    Cards,
    Page,
    Go,
}

impl Names<kind::Id> for Ids {}


/// Every damage rectangle lies inside `area`, in device pixels at scale 1.
fn damage_within(frame: &craft_ui::render::Frame, area: Bounds) -> bool {
    frame.damage.iter().all(|r| {
        r.x0 as f32 >= area.x.floor() - 1.0
            && r.y0 as f32 >= area.y.floor() - 1.0
            && r.x1 as f32 <= (area.x + area.width).ceil() + 1.0
            && r.y1 as f32 <= (area.y + area.height).ceil() + 1.0
    })
}

fn meets(frame: &craft_ui::render::Frame, area: Bounds) -> bool {
    frame.damage.iter().any(|r| {
        (r.x0 as f32) < area.x + area.width && (r.x1 as f32) > area.x && (r.y0 as f32) < area.y + area.height && (r.y1 as f32) > area.y
    })
}

/// Style that only paints (a fill) repaints the element alone: no layout,
/// unlike a property that moves things (no "layout trigger" surprises).
#[test]
fn a_paint_only_change_damages_only_its_element() {
    {
        let red = HostCell::new(false);
        let red_in = red.clone();
        let mut app = Harness::rx(400.0, 300.0, move |cx| {
                let view: View<'_> = column()
            .child(column().id(Ids::A).w_16().h_8().style_with(move |cx, s| if red_in.get(cx) { s.bg(rgb(0xff0000)) } else { s.bg(rgb(0x0000ff)) }))
            .child(column().id(Ids::B).w_16().h_8().bg(rgb(0x00ff00)))
            .into();
                view
        });
        app.frame();
        let a = app.bounds(Ids::A);
        let b = app.bounds(Ids::B);
        red.set(true);
        let frame = app.frame();
        assert!(!frame.full && !frame.damage.is_empty());
        assert!(damage_within(&frame, a), "{:?} outside {a:?}", frame.damage);
        assert!(!meets(&frame, b), "the sibling repainted: {:?}", frame.damage);
        assert_eq!(app.bounds(Ids::B), b, "nothing moved");
    }
}

/// A change that moves siblings repaints them too.
#[test]
fn a_layout_change_damages_what_moves() {
    {
        let tall = HostCell::new(false);
        let tall_in = tall.clone();
        let mut app = Harness::rx(400.0, 300.0, move |cx| {
                let view: View<'_> = column()
            .child(column().id(Ids::A).w_16().bg(rgb(0x0000ff)).style_with(move |cx, s| if tall_in.get(cx) { s.h_16() } else { s.h_8() }))
            .child(column().id(Ids::B).w_16().h_8().bg(rgb(0x00ff00)))
            .into();
                view
        });
        app.frame();
        let b = app.bounds(Ids::B);
        tall.set(true);
        let frame = app.frame();
        let moved = app.bounds(Ids::B);
        assert!(moved.y > b.y, "b moved down");
        assert!(meets(&frame, b) && meets(&frame, moved), "old and new places of b repaint: {:?}", frame.damage);
    }
}

/// Interleaved writes and geometry reads cost one layout, not one per read
/// (no forced synchronous layout, the web's "layout thrashing"): writes
/// queue, and the bounds a read sees change only after the next layout.
#[test]
fn geometry_reads_inside_writes_do_not_force_layout() {
    {
        let width = HostCell::new(10.0f32);
        let w = width.clone();
        let app = Harness::rx(400.0, 300.0, move |_| column().child(column().id(Ids::A).h_8().style_with(move |cx, s| s.w(px(w.get(cx))))).into());
        let el = app.element(Ids::A).expect("mounted");
        assert_eq!(el.bounds().width, 10.0);
        let mut seen = Vec::new();
        for w in [20.0, 30.0, 40.0] {
            width.set(w);
            seen.push(el.bounds().width);
        }
        settle();
        assert!(seen.iter().all(|&w| w == 10.0), "a read saw a layout that ran mid-batch: {seen:?}");
        assert_eq!(app.bounds(Ids::A).width, 40.0, "the frame lays out once, with the last write");
    }
}

/// A binding that sizes an element from its own measured bounds (the web's
/// ResizeObserver loop) cannot hang the frame: layout reads are not
/// delayed, so it runs round after round in the frame's flushes, each
/// stopping at its round limit, and the frame ends.
#[test]
fn a_bounds_feedback_loop_does_not_hang() {
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        {
            // Its width follows its own measured bounds.
            let mut app = Harness::rx(4000.0, 300.0, |cx| {
                let size = cx.bounds_cell();
                column().id(Ids::A).h_8().bounds(size).style_with(move |cx, s| s.w(px(if cx[size].width > 0.0 { cx[size].width + 10.0 } else { 10.0 }))).into()
            });
            let start = app.bounds(Ids::A).width;
            app.advance(16.0);
            let one = app.bounds(Ids::A).width;
            app.advance(16.0);
            done.send((start, one, app.bounds(Ids::A).width)).unwrap();
        }
    });
    let (start, one, two) = finished.recv_timeout(Duration::from_secs(20)).expect("a feedback loop through bounds hung");
    // Bounded: each frame's flushes stop at their round limit (64 rounds
    // each, the pipeline's 64 passes at most), and each frame grows it as
    // much as the one before.
    assert!(one - start <= 10.0 * 64.0 * 64.0, "grew {start} -> {one} -> {two}");
    assert!(two > one && one > start, "the binding still runs: {start} -> {one} -> {two}");
    assert_eq!(two - one, one - start, "each frame takes the same bounded number of steps");
}

/// At a fractional device pixel ratio, element edges land on whole device
/// pixels, so borders stay crisp.
#[test]
fn edges_snap_to_device_pixels_at_fractional_scales() {
    let mut web = WebApp::rx(400.0, 300.0, |_| {
        column().p(px(3.3)).item(column().id(Ids::A).w(px(33.3)).h(px(10.7)).border_1().bg(rgb(0xff0000)), |it| it.ml(px(1.1))).into()
    });
    web.set_pixel_scale(1.5);
    web.frame(0.0);
    let a = web.harness().bounds(Ids::A);
    for edge in [a.x, a.y, a.x + a.width, a.y + a.height] {
        let device = edge * 1.5;
        assert!((device - device.round()).abs() < 1e-3, "edge {edge} is {device} device pixels");
    }
}

/// Text is measured with its real font on the first frame and never
/// re-laid out when a web font "arrives" (no font-swap layout shift).
#[test]
fn text_has_its_final_size_on_the_first_frame() {
    let mut app = Harness::rx(400.0, 300.0, |_| column().child(column().id(Ids::T).child(Text::fixed("Hello, world"))).into());
    let first = app.bounds(Ids::T);
    assert!(first.width > 0.0 && first.height > 0.0);
    app.advance(5000.0);
    assert_eq!(app.bounds(Ids::T), first);
}

/// Hover restyles repaint the hovered element without moving anything.
#[test]
fn hover_restyles_only_the_hovered_element() {
    let mut app = Harness::rx(400.0, 300.0, |_| {
        column()
            .child(column().id(Ids::A).w_16().h_8().bg(rgb(0x0000ff)).when(State::Hover, |s| s.bg(rgb(0xff0000))))
            .child(column().id(Ids::B).w_16().h_8().bg(rgb(0x00ff00))).into()
    });
    app.frame();
    let a = app.bounds(Ids::A);
    let b = app.bounds(Ids::B);
    app.hover(Ids::A);
    let frame = app.frame();
    assert!(!frame.damage.is_empty() && damage_within(&frame, a), "{:?}", frame.damage);
    assert!(!meets(&frame, b));
}

/// Switching the theme repaints everything once.
#[test]
fn a_theme_switch_repaints_the_whole_canvas() {
    let mut app = Harness::rx(200.0, 100.0, |_| column().id(Ids::A).child(Text::fixed("text")).into());
    app.frame();
    env::set(env::Theme, Theme::dark().into());
    assert!(app.frame().full);
    assert!(!app.frame().full && app.frame().damage.is_empty(), "then idle frames send nothing");
}

// Defaults the web gets wrong, and what craft_ui does.

/// Padding is inside the declared size (CSS's `box-sizing: border-box`,
/// which CSS's own designers list as the default it should have had).
#[test]
fn sizes_include_padding_and_border() {
    let app = Harness::rx(400.0, 300.0, |_| column().child(column().id(Ids::A).w_16().h_16().p_4().border_2()).into());
    let a = app.bounds(Ids::A);
    assert_eq!((a.width, a.height), (64.0, 64.0));
}

/// A long word in a fixed-width row stays whole, as CSS's `min-width:
/// auto` keeps it; `min_w_0()` lets its item shrink past it instead, so the
/// sibling stays in the row.
#[test]
fn a_long_word_stays_whole_unless_its_item_says_min_w_0() {
    for squeeze in [false, true] {
        let app = Harness::rx(400.0, 300.0, move |_| {
            let t = column().id(Ids::T).child(Text::fixed("Supercalifragilisticexpialidocious"));
            let t = if squeeze { t.min_w_0().overflow_hidden() } else { t };
            row().items_center().id(Ids::Row).w(px(100.0)).child(t).child(column().id(Ids::B).w_4().h_4()).into()
        });
        let row = app.bounds(Ids::Row);
        let b = app.bounds(Ids::B);
        assert_eq!(row.width, 100.0);
        let inside = b.x + b.width <= row.x + row.width + 0.01;
        assert_eq!(inside, squeeze, "squeeze {squeeze}: {b:?} in {row:?}");
        if !squeeze { assert!(app.bounds(Ids::T).width > 100.0, "the word is whole"); }
    }
}

/// Text in a row item wraps at the item's share of the row.
#[test]
fn text_in_a_row_wraps_to_fit() {
    let app = Harness::rx(400.0, 300.0, |_| {
        row().items_center().id(Ids::Row).w(px(100.0))
            .child(column().id(Ids::A).child(Text::fixed("alpha beta gamma")))
            .child(column().id(Ids::B).child(Text::fixed("delta epsilon zeta"))).into()
    });
    let (a, b, row) = (app.bounds(Ids::A), app.bounds(Ids::B), app.bounds(Ids::Row));
    assert!(a.x + a.width <= b.x + 0.01 && b.x + b.width <= row.x + row.width + 0.01, "{a:?} {b:?} in {row:?}");
    assert!(a.height > 20.0 && b.height > 20.0, "the text wraps: {a:?} {b:?}");
}

/// Items that fit keep their content widths: shrinking only takes what is
/// needed.
#[test]
fn items_that_fit_keep_their_widths() {
    let app = Harness::rx(400.0, 300.0, |_| {
        row().items_center().w(px(300.0)).child(column().id(Ids::A).w_8().h_4()).child(column().id(Ids::T).child(Text::fixed("short"))).child(column().id(Ids::C).w_16().h_4()).into()
    });
    assert_eq!(app.bounds(Ids::A).width, 32.0);
    assert_eq!(app.bounds(Ids::C).width, 64.0);
    let t = app.bounds(Ids::T);
    assert!(t.width > 20.0 && t.height <= 20.0, "{t:?}");
}

/// Stretched children of a content-sized column still take the widest
/// child's width, as CSS stretch does in a shrink-to-fit box.
#[test]
fn stretch_still_equalizes_widths_in_a_content_sized_column() {
    let app = Harness::rx(400.0, 300.0, |_| {
        row().items_center().child(
            column().id(Ids::Menu).items_stretch()
                .child(column().id(Ids::One).bg(rgb(0xff0000)).child(Text::fixed("A")))
                .child(column().id(Ids::Two).bg(rgb(0x00ff00)).child(Text::fixed("Much longer item"))),
        ).into()
    });
    let (one, two, menu) = (app.bounds(Ids::One), app.bounds(Ids::Two), app.bounds(Ids::Menu));
    assert_eq!(one.width, two.width);
    assert_eq!(menu.width, two.width);
    assert!(two.width > 60.0);
}

/// A scrolling list in a fixed-height column takes the remaining space and
/// scrolls (no CSS `min-h-0` trap).
#[test]
fn a_scrolling_list_takes_the_remaining_space_and_scrolls() {
    let mut app = Harness::rx(400.0, 300.0, |_| {
        column().h(px(200.0))
            .child(column().id(Ids::Header).h(px(40.0)))
            .child(column().id(Ids::List).overflow_y_scroll().children((0..30).map(|i| column().h(px(20.0)).child(Text::data(format!("row {i}")))))).into()
    });
    assert_eq!(app.bounds(Ids::List).height, 160.0);
    let before = app.bounds("row 5").y;
    app.scroll(Ids::List, 100.0);
    assert_eq!(app.bounds("row 5").y, before - 100.0);
}

/// The focus outlines drawn: border-only quads in the ring color.
fn rings(app: &Harness) -> usize {
    let ring = craft_ui::theme::Theme::light().color(craft_ui::theme::ColorToken::Ring);
    app.paint().ops.iter().filter(|op| matches!(op, craft_ui::render::PaintOp::Quad { background: None, border_color, .. } if border_color[0] == ring)).count()
}

/// Keyboard focus shows a ring; focus from a click does not
/// (focus-visible).
#[test]
fn keyboard_focus_shows_a_ring_and_pointer_focus_does_not() {
    let mut app = Harness::rx(400.0, 300.0, |_| column().child(craft_ui::rx::button().id(Ids::B).w_16().h_8().child(Text::fixed("Go"))).into());
    assert_eq!(rings(&app), 0);
    app.press(Key::Tab);
    assert_eq!(rings(&app), 1, "keyboard focus shows a ring");
    app.click(Ids::B);
    assert_eq!(rings(&app), 0, "pointer focus hides it");
}

/// `h_full` inside a parent with no fixed height still resolves (CSS's
/// percentage height against an auto-height parent computes to auto).
#[test]
fn full_height_resolves_inside_a_content_sized_parent() {
    let app = Harness::rx(400.0, 300.0, |_| {
        row().items_center().id(Ids::Row).child(column().id(Ids::Tall).w_4().h(px(80.0))).child(column().id(Ids::Full).w_4().h_full()).into()
    });
    assert_eq!(app.bounds(Ids::Full).height, app.bounds(Ids::Row).height);
}

/// Vertical margins never collapse: `block()` (the default display) lays
/// children out as a vertical stack, unlike CSS flow, where adjoining
/// margins collapse. The engine has CSS block flow; craft_ui does not use it.
#[test]
fn margins_never_collapse() {
    let app = Harness::rx(400.0, 300.0, |_| {
        column()
            .child(column().id(Ids::Block).item(column().id(Ids::P1).h_4(), |it| it.mb(px(10.0))).item(column().id(Ids::P2).h_4(), |it| it.mt(px(20.0))))
            .child(column().id(Ids::Flex).item(column().id(Ids::F1).h_4(), |it| it.mb(px(10.0))).item(column().id(Ids::F2).h_4(), |it| it.mt(px(20.0)))).into()
    });
    let gap = |a: Ids, b: Ids| {
        let (a, b) = (app.bounds(a), app.bounds(b));
        b.y - (a.y + a.height)
    };
    assert_eq!(gap(Ids::P1, Ids::P2), 30.0, "block margins add");
    assert_eq!(gap(Ids::F1, Ids::F2), 30.0, "flex margins add");
}

/// `z_index` works on any element (CSS ignores it unless positioned), and
/// orders it among its siblings with its whole subtree: a raised child of
/// a low sibling never paints above a higher sibling.
#[test]
fn z_index_orders_siblings_and_never_escapes_the_parent() {
    let app = Harness::rx(200.0, 200.0, |_| {
        column()
            .child(column().id(Ids::Low).size_16().bg(rgb(0xff0000)).z_order(1)
                .child(column().id(Ids::Deep).size_8().bg(rgb(0x0000ff)).z_order(100).place(At::overlay(|at| at.top(px(0.0)).left(px(0.0))))).place(At::overlay(|at| at.top(px(0.0)).left(px(0.0)))))
            .child(column().id(Ids::High).size_16().bg(rgb(0x00ff00)).z_order(2).place(At::overlay(|at| at.top(px(0.0)).left(px(0.0)))))
            .child(column().id(Ids::Plain).size_4().bg(rgb(0x111111)).z_order(3)).into()
    });
    let fills: Vec<String> = app.paint().ops.iter().map(|op| format!("{op:?}")).collect();
    let at = |hex: &str| fills.iter().position(|op| op.contains(hex)).unwrap_or_else(|| panic!("no fill {hex}"));
    let (red, blue, green, plain) = (at("r: 1.0, g: 0.0, b: 0.0"), at("r: 0.0, g: 0.0, b: 1.0"), at("r: 0.0, g: 1.0, b: 0.0"), at("r: 0.06"));
    assert!(red < blue && blue < green, "the deep child stays in its parent's layer");
    assert!(green < plain, "z works without positioning");
}

/// A virtual list of 10,000 rows mounts only the rows near its viewport,
/// and scrolling brings the right rows in.
#[test]
fn a_virtual_list_mounts_only_what_shows() {
    let mut app = Harness::rx(300.0, 200.0, |cx| {
        let list = for_each(|_| 0..10_000).virtualized(cx, 20.0, |row| { let i = row.cx[row.item]; column().h(px(20.0)).child(Text::data(format!("item {i}"))).into() }).id(Ids::List).h(px(200.0));
        column().h(px(200.0)).child(list).into()
    });
    let mounted = app.element_count();
    assert!(mounted < 200, "mounted {mounted} elements for 10,000 rows");
    assert!(app.exists("item 0") && !app.exists("item 500"));
    app.scroll(Ids::List, 10_000.0);
    assert!(app.exists("item 500") && !app.exists("item 0"), "the window follows the scroll");
    let item = app.bounds("item 500");
    assert!(item.y >= 0.0 && item.y < 200.0, "{item:?}");
}

/// Rows above the viewport growing (as they get measured) do not move the
/// row the reader is looking at.
#[test]
fn a_virtual_list_keeps_the_visible_row_in_place() {
    {
        let tall = HostCell::new(false);
        let tall_in = tall.clone();
        let mut app = Harness::rx(300.0, 200.0, move |cx| {
            let list = for_each(|_| 0..1000).virtualized(cx, 20.0, move |row| {
                let i = row.cx[row.item];
                let tall_in = tall_in.clone();
                column().style_with(move |cx, s| if tall_in.get(cx) && i < 50 { s.h(px(40.0)) } else { s.h(px(20.0)) }).child(Text::data(format!("item {i}"))).into()
            }).id(Ids::List).h(px(200.0));
            column().h(px(200.0)).child(list).into()
        });
        app.scroll(Ids::List, 2000.0);
        let before = app.bounds("item 100").y;
        tall.set(true);
        settle();
        app.advance(16.0);
        let after = app.bounds("item 100").y;
        assert!((after - before).abs() < 1.0, "the visible row moved from {before} to {after}");
    }
}

/// A theme scope gives its subtree its own theme, and switching it
/// restyles only that subtree.
#[test]
fn a_with_theme_applies_to_its_subtree_only() {
    {
        let dark = HostCell::new(true);
        let dark_in = dark.clone();
        let mut app = Harness::rx(300.0, 200.0, move |cx| {
            let view: View<'_> = column()
        .child(column().id(Ids::Outside).size_8().bg(colors().background))
        // A subtree whose theme follows a cell: a branch per theme.
        .child(for_each(move |cx| { let d = dark_in.get(cx); vec![(d, d)] }).pairs().row(|row| {
            let dark = row.cx[row.item];
            env::provide(env::Theme, (if dark { Theme::dark() } else { Theme::light() }).into(), |_| column().id(Ids::Inside).size_8().bg(colors().background))
        }))
        .into();
            view
        });
    let fill = |app: &Harness, id: Ids| {
        let b = app.bounds(id);
        let ops = app.paint().ops;
        ops.iter().map(|op| format!("{op:?}")).find(|op| op.contains("Quad") && op.contains(&format!("x: {:?}, y: {:?}", b.x, b.y))).unwrap_or_default()
    };
    let (outside, inside) = (fill(&app, Ids::Outside), fill(&app, Ids::Inside));
    assert_ne!(outside, "");
    assert_ne!(outside.replace(&format!("{:?}", app.bounds(Ids::Outside).y), ""), inside.replace(&format!("{:?}", app.bounds(Ids::Inside).y), ""), "the scope's subtree uses its own theme");
    app.frame();
    dark.set(false);
    let frame = app.frame();
    let inside_box = app.bounds(Ids::Inside);
    assert!(!frame.full, "a scope switch is not a full repaint");
    assert!(damage_within(&frame, inside_box), "{:?} outside {inside_box:?}", frame.damage);
    }
}

/// A transition eases toward its target, never overshoots, lands exactly,
/// and relays out only while it moves.
#[test]
fn a_transition_eases_and_lands_exactly() {
    {
    let open = HostCell::new(false);
    let o = open.clone();
    let mut app = Harness::rx(400.0, 100.0, move |cx| {
        let width = cx.animated(move |cx| if o.get(cx) { 200.0 } else { 0.0 }, 300.0);
        column().child(column().id(Ids::Bar).h_4().bg(rgb(0x2563eb)).style_with(move |cx, s| s.w(px(cx[width])))).into()
    });
    assert_eq!(app.bounds(Ids::Bar).width, 0.0);
    open.set(true);
    let mut last = 0.0;
    for _ in 0..10 {
        app.advance(25.0);
        let w = app.bounds(Ids::Bar).width;
        assert!(w >= last && w <= 200.0, "{last} -> {w}");
        last = w;
    }
    assert!(last > 0.0 && last < 200.0, "midway at {last}");
    app.advance(500.0);
    assert_eq!(app.bounds(Ids::Bar).width, 200.0, "lands exactly");
    app.frame();
    app.advance(100.0);
    assert!(app.frame().damage.is_empty(), "a landed transition does nothing");
    }
}

/// A container query restyles an element from its own width: a row of
/// cards stacks into a column when the window narrows.
#[test]
fn a_container_query_follows_the_element_s_width() {
    let mut app = Harness::rx(600.0, 400.0, |cx| {
        // A container query is a rule over its own bounds cell.
        let size = cx.bounds_cell();
        row().id(Ids::Cards).bounds(size).style_with(move |cx, s| if cx[size].width < 400.0 { s.flex_col() } else { s.flex_row() })
            .child(column().id(Ids::A).size_16().bg(rgb(0xff0000)))
            .child(column().id(Ids::B).size_16().bg(rgb(0x00ff00))).into()
    });
    app.advance(16.0);
    let (a, b) = (app.bounds(Ids::A), app.bounds(Ids::B));
    assert!(b.x > a.x && b.y == a.y, "wide: side by side {a:?} {b:?}");
    app.resize(300.0, 400.0);
    app.advance(16.0);
    app.advance(16.0);
    let (a, b) = (app.bounds(Ids::A), app.bounds(Ids::B));
    assert!(b.y > a.y && b.x == a.x, "narrow: stacked {a:?} {b:?}");
}

/// The inspector describes the element under a point and its ancestors.
#[test]
fn the_inspector_describes_an_element() {
    let mut app = Harness::rx(300.0, 200.0, |_| column().id(Ids::Page).p_4().child(craft_ui::rx::button().id(Ids::Go).w_16().h_8().bg(rgb(0x2563eb)).child(Text::fixed("Go"))).into());
    app.hover(Ids::Go);
    let report = app.inspect(Ids::Go);
    for needle in ["Ids::Go", "Ids::Page", "bounds", "layout size", "style display", "hover true", "role button"] {
        assert!(report.contains(needle), "no {needle:?} in\n{report}");
    }
}

/// Adding or removing a subtree damages what it draws, not its layout
/// bounds: a full-screen wrapper that paints nothing (an overlay's root, a
/// transparent backdrop) around one small box costs that box, whatever
/// components put around it (`extent::draws_within`).
#[test]
fn mounting_damages_what_a_subtree_draws_not_its_bounds() {
    let shown = HostCell::new(false);
    let reader = shown.clone();
    let mut app = Harness::rx(400.0, 300.0, move |_| {
        column().size_full()
            .child(show(move |cx| reader.get(cx)).then(|_| {
                column().size_full()
                    .child(column().id(Ids::A).w_16().h_8().bg(rgb(0xff0000)))
                    .child(column().w_full().h_full().opacity(0.0).bg(rgb(0x000000)))
                    .into()
            }))
            .into()
    });
    app.frame();
    shown.set(true);
    let frame = app.frame();
    let a = app.bounds(Ids::A);
    assert!(!frame.full && meets(&frame, a), "the box repaints: {:?}", frame.damage);
    assert!(damage_within(&frame, a), "mounting damaged {:?}, beyond the box {a:?}", frame.damage);
    shown.set(false);
    let frame = app.frame();
    assert!(!frame.full && meets(&frame, a), "the box's place repaints: {:?}", frame.damage);
    assert!(damage_within(&frame, a), "removing damaged {:?}, beyond the box {a:?}", frame.damage);
}

/// Layout reads are not delayed: a rule reading an element's bounds reads
/// the layout as it is now, so feedback that settles does so in the frame
/// that started it, however many times an output changes on the way (a
/// width stepping 10 -> 20 -> 30 from its own bounds, which used to take a
/// frame per step).
#[test]
fn a_layout_read_sees_the_layout_now() {
    let app = Harness::rx(400.0, 300.0, |cx| {
        let size = cx.bounds_cell();
        let seen = cx.input(Vec::<f32>::new());
        cx.effect(move |cx| cx[size].width, move |cx, w| { let cx = cx; cx[seen].push(w); });
        column()
            .child(column().id(Ids::A).h_8().bounds(size).style_with(move |cx, s| s.w(px(match cx[size].width { w if w < 10.0 => 10.0, w if w < 20.0 => 20.0, _ => 30.0 }))))
            .child(text(move |cx| Text::data(format!("{:?}", cx[seen]))).id(Ids::B))
            .into()
    });
    assert_eq!(app.bounds(Ids::A).width, 30.0, "settled in the first frame");
    assert_eq!(app.text(Ids::B), "[0.0, 10.0, 20.0, 30.0]", "each step seen in turn, none skipped or stale");
}
