//! Claims about how craft_ui avoids the layout, styling and binding
//! problems web engines are known for, each checked against the framework
//! rather than taken on faith.

use craft_ui::prelude::*;
use craft_ui::web::WebApp;
use std::sync::mpsc;
use std::time::Duration;

/// Every damage rectangle lies inside `area`, in device pixels at scale 1.
fn damage_within(frame: &craft_ui::Frame, area: Bounds) -> bool {
    frame.damage.iter().all(|r| {
        r.x0 as f32 >= area.x.floor() - 1.0
            && r.y0 as f32 >= area.y.floor() - 1.0
            && r.x1 as f32 <= (area.x + area.width).ceil() + 1.0
            && r.y1 as f32 <= (area.y + area.height).ceil() + 1.0
    })
}

fn meets(frame: &craft_ui::Frame, area: Bounds) -> bool {
    frame.damage.iter().any(|r| {
        (r.x0 as f32) < area.x + area.width && (r.x1 as f32) > area.x && (r.y0 as f32) < area.y + area.height && (r.y1 as f32) > area.y
    })
}

/// Style that only paints (a fill) repaints the element alone: no layout,
/// unlike a property that moves things (no "layout trigger" surprises).
#[test]
fn a_paint_only_change_damages_only_its_element() {
    let (_root, ()) = root(|cx| {
        let red = cx.signal(false);
        let view = v_flex()
            .child(div().id("a").w_16().h_8().reactive(move |s| if red.get() { s.bg(rgb(0xff0000)) } else { s.bg(rgb(0x0000ff)) }))
            .child(div().id("b").w_16().h_8().bg(rgb(0x00ff00)))
            .into_view();
        let mut app = Harness::mount(cx, 400.0, 300.0, view);
        app.frame();
        let a = app.bounds("#a");
        let b = app.bounds("#b");
        red.set(true);
        let frame = app.frame();
        assert!(!frame.full && !frame.damage.is_empty());
        assert!(damage_within(&frame, a), "{:?} outside {a:?}", frame.damage);
        assert!(!meets(&frame, b), "the sibling repainted: {:?}", frame.damage);
        assert_eq!(app.bounds("#b"), b, "nothing moved");
    });
}

/// A change that moves siblings repaints them too.
#[test]
fn a_layout_change_damages_what_moves() {
    let (_root, ()) = root(|cx| {
        let tall = cx.signal(false);
        let view = v_flex()
            .child(div().id("a").w_16().bg(rgb(0x0000ff)).reactive(move |s| if tall.get() { s.h_16() } else { s.h_8() }))
            .child(div().id("b").w_16().h_8().bg(rgb(0x00ff00)))
            .into_view();
        let mut app = Harness::mount(cx, 400.0, 300.0, view);
        app.frame();
        let b = app.bounds("#b");
        tall.set(true);
        let frame = app.frame();
        let moved = app.bounds("#b");
        assert!(moved.y > b.y, "b moved down");
        assert!(meets(&frame, b) && meets(&frame, moved), "old and new places of b repaint: {:?}", frame.damage);
    });
}

/// Interleaved writes and geometry reads cost one layout, not one per read
/// (no forced synchronous layout, the web's "layout thrashing"): writes
/// queue, and the bounds a read sees change only after the next layout.
#[test]
fn geometry_reads_inside_writes_do_not_force_layout() {
    let (_root, ()) = root(|cx| {
        let width = cx.signal(10.0f32);
        let slot = cx.node_ref();
        let app = Harness::mount(cx, 400.0, 300.0, v_flex().child(div().id("a").h_8().node_ref(slot).reactive(move |s| s.w(px(width.get())))).into_view());
        let el = slot.get().expect("mounted");
        assert_eq!(el.bounds().width, 10.0);
        let mut seen = Vec::new();
        for w in [20.0, 30.0, 40.0] {
            width.set(w);
            seen.push(el.bounds().width);
        }
        settle();
        assert!(seen.iter().all(|&w| w == 10.0), "a read saw a layout that ran mid-batch: {seen:?}");
        assert_eq!(app.bounds("#a").width, 40.0, "the frame lays out once, with the last write");
    });
}

/// A binding that sizes an element from its own measured bounds (the web's
/// ResizeObserver loop) cannot hang the frame: each change waits for the
/// next layout.
#[test]
fn a_bounds_feedback_loop_does_not_hang() {
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        let (_root, ()) = root(|cx| {
            let width = cx.signal(10.0f32);
            let slot = cx.node_ref();
            let mut app = Harness::mount(cx, 4000.0, 300.0, div().id("a").h_8().node_ref(slot).reactive(move |s| s.w(px(width.get()))).into_view());
            cx.effect(move || slot.get().map(|el| el.bounds().width).unwrap_or(0.0), move |w, _| width.set(*w + 10.0));
            let start = app.bounds("#a").width;
            app.advance(16.0);
            let one = app.bounds("#a").width;
            app.advance(16.0);
            done.send((start, one, app.bounds("#a").width)).unwrap();
        });
    });
    let (start, one, two) = finished.recv_timeout(Duration::from_secs(20)).expect("a feedback loop through bounds hung");
    // The element sits two levels deep: a frame runs at most depth + 1
    // notification rounds (`notify_rounds::rounds_are_bounded`), so the
    // binding takes at most a few steps per frame, not 64.
    assert!(one - start <= 40.0 && two - one <= 40.0, "grew {start} -> {one} -> {two}");
    assert!(two > start, "the binding still runs, a frame at a time");
}

/// At a fractional device pixel ratio, element edges land on whole device
/// pixels, so borders stay crisp.
#[test]
fn edges_snap_to_device_pixels_at_fractional_scales() {
    let mut web = WebApp::new(400.0, 300.0, |_| {
        v_flex().p(px(3.3)).child(div().id("a").w(px(33.3)).h(px(10.7)).ml(px(1.1)).border_1().bg(rgb(0xff0000))).into_view()
    });
    web.set_pixel_scale(1.5);
    web.frame(0.0);
    let a = web.harness().bounds("#a");
    for edge in [a.x, a.y, a.x + a.width, a.y + a.height] {
        let device = edge * 1.5;
        assert!((device - device.round()).abs() < 1e-3, "edge {edge} is {device} device pixels");
    }
}

/// Text is measured with its real font on the first frame and never
/// re-laid out when a web font "arrives" (no font-swap layout shift).
#[test]
fn text_has_its_final_size_on_the_first_frame() {
    let mut app = Harness::new(400.0, 300.0, |_| v_flex().child(div().id("t").child("Hello, world")).into_view());
    let first = app.bounds("#t");
    assert!(first.width > 0.0 && first.height > 0.0);
    app.advance(5000.0);
    assert_eq!(app.bounds("#t"), first);
}

/// Hover restyles repaint the hovered element without moving anything.
#[test]
fn hover_restyles_only_the_hovered_element() {
    let mut app = Harness::new(400.0, 300.0, |_| {
        v_flex()
            .child(div().id("a").w_16().h_8().bg(rgb(0x0000ff)).hover(|s| s.bg(rgb(0xff0000))))
            .child(div().id("b").w_16().h_8().bg(rgb(0x00ff00))).into_view()
    });
    app.frame();
    let a = app.bounds("#a");
    let b = app.bounds("#b");
    app.hover("#a");
    let frame = app.frame();
    assert!(!frame.damage.is_empty() && damage_within(&frame, a), "{:?}", frame.damage);
    assert!(!meets(&frame, b));
}

/// Switching the theme repaints everything once.
#[test]
fn a_theme_switch_repaints_the_whole_canvas() {
    let mut app = Harness::new(200.0, 100.0, |_| div().id("a").child("text").into_view());
    app.frame();
    craft_ui::theme::toggle_dark();
    assert!(app.frame().full);
    assert!(!app.frame().full && app.frame().damage.is_empty(), "then idle frames send nothing");
}

// Defaults the web gets wrong, and what craft_ui does.

/// Padding is inside the declared size (CSS's `box-sizing: border-box`,
/// which CSS's own designers list as the default it should have had).
#[test]
fn sizes_include_padding_and_border() {
    let app = Harness::new(400.0, 300.0, |_| v_flex().child(div().id("a").w_16().h_16().p_4().border_2()).into_view());
    let a = app.bounds("#a");
    assert_eq!((a.width, a.height), (64.0, 64.0));
}

/// A long word in a fixed-width row shrinks with its item instead of
/// pushing the sibling out (no CSS `min-width: auto` floor; no `min-w-0`
/// needed).
#[test]
fn a_long_word_does_not_push_a_sibling_out_of_a_row() {
    let app = Harness::new(400.0, 300.0, |_| {
        h_flex().id("row").w(px(100.0)).child(div().id("t").child("Supercalifragilisticexpialidocious")).child(div().id("b").w_4().h_4()).into_view()
    });
    let row = app.bounds("#row");
    let b = app.bounds("#b");
    assert_eq!(row.width, 100.0);
    assert!(b.x + b.width <= row.x + row.width + 0.01, "the sibling was pushed out: {b:?} in {row:?}");
}

/// Text in a row item wraps at the item's share of the row.
#[test]
fn text_in_a_row_wraps_to_fit() {
    let app = Harness::new(400.0, 300.0, |_| {
        h_flex().id("row").w(px(100.0))
            .child(div().id("a").child("alpha beta gamma"))
            .child(div().id("b").child("delta epsilon zeta")).into_view()
    });
    let (a, b, row) = (app.bounds("#a"), app.bounds("#b"), app.bounds("#row"));
    assert!(a.x + a.width <= b.x + 0.01 && b.x + b.width <= row.x + row.width + 0.01, "{a:?} {b:?} in {row:?}");
    assert!(a.height > 20.0 && b.height > 20.0, "the text wraps: {a:?} {b:?}");
}

/// Items that fit keep their content widths: shrinking only takes what is
/// needed.
#[test]
fn items_that_fit_keep_their_widths() {
    let app = Harness::new(400.0, 300.0, |_| {
        h_flex().w(px(300.0)).child(div().id("a").w_8().h_4()).child(div().id("t").child("short")).child(div().id("c").w_16().h_4()).into_view()
    });
    assert_eq!(app.bounds("#a").width, 32.0);
    assert_eq!(app.bounds("#c").width, 64.0);
    let t = app.bounds("#t");
    assert!(t.width > 20.0 && t.height <= 20.0, "{t:?}");
}

/// Stretched children of a content-sized column still take the widest
/// child's width, as CSS stretch does in a shrink-to-fit box.
#[test]
fn stretch_still_equalizes_widths_in_a_content_sized_column() {
    let app = Harness::new(400.0, 300.0, |_| {
        h_flex().child(
            v_flex().id("menu").items_stretch()
                .child(div().id("one").bg(rgb(0xff0000)).child("A"))
                .child(div().id("two").bg(rgb(0x00ff00)).child("Much longer item")),
        ).into_view()
    });
    let (one, two, menu) = (app.bounds("#one"), app.bounds("#two"), app.bounds("#menu"));
    assert_eq!(one.width, two.width);
    assert_eq!(menu.width, two.width);
    assert!(two.width > 60.0);
}

/// A scrolling list in a fixed-height column takes the remaining space and
/// scrolls (no CSS `min-h-0` trap).
#[test]
fn a_scrolling_list_takes_the_remaining_space_and_scrolls() {
    let mut app = Harness::new(400.0, 300.0, |_| {
        v_flex().h(px(200.0))
            .child(div().id("header").h(px(40.0)))
            .child(v_flex().id("list").overflow_y_scroll().children((0..30).map(|i| div().h(px(20.0)).child(format!("row {i}"))))).into_view()
    });
    assert_eq!(app.bounds("#list").height, 160.0);
    let before = app.bounds("row 5").y;
    app.scroll("#list", 100.0);
    assert_eq!(app.bounds("row 5").y, before - 100.0);
}

/// Keyboard focus shows a ring; focus from a click does not
/// (focus-visible).
#[test]
fn keyboard_focus_shows_a_ring_and_pointer_focus_does_not() {
    let mut app = Harness::new(400.0, 300.0, |_| v_flex().child(button().id("b").w_16().h_8().child("Go")).into_view());
    let rings = |app: &Harness| format!("{:?}", app.paint().ops).matches("Ring").count();
    assert_eq!(rings(&app), 0);
    app.press(Key::Tab);
    assert_eq!(rings(&app), 1, "keyboard focus shows a ring");
    app.click("#b");
    assert_eq!(rings(&app), 0, "pointer focus hides it");
}

/// `h_full` inside a parent with no fixed height still resolves (CSS's
/// percentage height against an auto-height parent computes to auto).
#[test]
fn full_height_resolves_inside_a_content_sized_parent() {
    let app = Harness::new(400.0, 300.0, |_| {
        h_flex().id("row").child(div().id("tall").w_4().h(px(80.0))).child(div().id("full").w_4().h_full()).into_view()
    });
    assert_eq!(app.bounds("#full").height, app.bounds("#row").height);
}

/// Vertical margins never collapse: `block()` (the default display) lays
/// children out as a vertical stack, unlike CSS flow, where adjoining
/// margins collapse. The engine has CSS block flow; craft_ui does not use it.
#[test]
fn margins_never_collapse() {
    let app = Harness::new(400.0, 300.0, |_| {
        div()
            .child(div().id("block").child(div().id("p1").h_4().mb(px(10.0))).child(div().id("p2").h_4().mt(px(20.0))))
            .child(v_flex().id("flex").child(div().id("f1").h_4().mb(px(10.0))).child(div().id("f2").h_4().mt(px(20.0)))).into_view()
    });
    let gap = |a: &str, b: &str| {
        let (a, b) = (app.bounds(format!("#{a}").as_str()), app.bounds(format!("#{b}").as_str()));
        b.y - (a.y + a.height)
    };
    assert_eq!(gap("p1", "p2"), 30.0, "block margins add");
    assert_eq!(gap("f1", "f2"), 30.0, "flex margins add");
}

/// `z_index` works on any element (CSS ignores it unless positioned), and
/// orders it among its siblings with its whole subtree: a raised child of
/// a low sibling never paints above a higher sibling.
#[test]
fn z_index_orders_siblings_and_never_escapes_the_parent() {
    let app = Harness::new(200.0, 200.0, |_| {
        div().relative()
            .child(div().id("low").absolute().top(px(0.0)).left(px(0.0)).size_16().bg(rgb(0xff0000)).z_index(1)
                .child(div().id("deep").absolute().top(px(0.0)).left(px(0.0)).size_8().bg(rgb(0x0000ff)).z_index(100)))
            .child(div().id("high").absolute().top(px(0.0)).left(px(0.0)).size_16().bg(rgb(0x00ff00)).z_index(2))
            .child(div().id("plain").size_4().bg(rgb(0x111111)).z_index(3)).into_view()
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
    let mut app = Harness::new(300.0, 200.0, |_| {
        v_flex().h(px(200.0)).child(virtual_list(|| 10_000, 20.0, |_, i| div().h(px(20.0)).child(format!("item {i}")).into_view()).id("list")).into_view()
    });
    let mounted = app.element_count();
    assert!(mounted < 200, "mounted {mounted} elements for 10,000 rows");
    assert!(app.exists("item 0") && !app.exists("item 500"));
    app.scroll("#list", 10_000.0);
    assert!(app.exists("item 500") && !app.exists("item 0"), "the window follows the scroll");
    let item = app.bounds("item 500");
    assert!(item.y >= 0.0 && item.y < 200.0, "{item:?}");
}

/// Rows above the viewport growing (as they get measured) do not move the
/// row the reader is looking at.
#[test]
fn a_virtual_list_keeps_the_visible_row_in_place() {
    let (_root, ()) = root(|cx| {
        let tall = cx.signal(false);
        let view = v_flex()
            .h(px(200.0))
            .child(
                virtual_list(
                    || 1000,
                    20.0,
                    move |_, i| div().reactive(move |s| if tall.get() && i < 50 { s.h(px(40.0)) } else { s.h(px(20.0)) }).child(format!("item {i}")).into_view(),
                )
                .id("list"),
            )
            .into_view();
        let mut app = Harness::mount(cx, 300.0, 200.0, view);
        app.scroll("#list", 2000.0);
        let before = app.bounds("item 100").y;
        tall.set(true);
        settle();
        app.advance(16.0);
        let after = app.bounds("item 100").y;
        assert!((after - before).abs() < 1.0, "the visible row moved from {before} to {after}");
    });
}

/// A theme scope gives its subtree its own theme, and switching it
/// restyles only that subtree.
#[test]
fn a_theme_scope_applies_to_its_subtree_only() {
    let (_root, ()) = root(|cx| {
    let dark = cx.signal(true);
    let view = v_flex()
        .child(div().id("outside").size_8().bg(colors().background))
        .child(theme_scope(move || if dark.get() { Theme::dark() } else { Theme::light() }, |_| div().id("inside").size_8().bg(colors().background).into_view()))
        .into_view();
    let mut app = Harness::mount(cx, 300.0, 200.0, view);
    let fill = |app: &Harness, id: &str| {
        let b = app.bounds(format!("#{id}").as_str());
        let ops = app.paint().ops;
        ops.iter().map(|op| format!("{op:?}")).find(|op| op.contains("Quad") && op.contains(&format!("x: {:?}, y: {:?}", b.x, b.y))).unwrap_or_default()
    };
    let (outside, inside) = (fill(&app, "outside"), fill(&app, "inside"));
    assert_ne!(outside, "");
    assert_ne!(outside.replace(&format!("{:?}", app.bounds("#outside").y), ""), inside.replace(&format!("{:?}", app.bounds("#inside").y), ""), "the scope's subtree uses its own theme");
    app.frame();
    dark.set(false);
    let frame = app.frame();
    let inside_box = app.bounds("#inside");
    assert!(!frame.full, "a scope switch is not a full repaint");
    assert!(damage_within(&frame, inside_box), "{:?} outside {inside_box:?}", frame.damage);
    });
}

/// A transition eases toward its target, never overshoots, lands exactly,
/// and relays out only while it moves.
#[test]
fn a_transition_eases_and_lands_exactly() {
    let (_root, ()) = root(|cx| {
    let open = cx.signal(false);
    let width = cx.animated(move || if open.get() { 200.0 } else { 0.0 }, 300.0);
    let mut app = Harness::mount(cx, 400.0, 100.0, v_flex().child(div().id("bar").h_4().bg(rgb(0x2563eb)).reactive(move |s| s.w(px(width.get())))).into_view());
    assert_eq!(app.bounds("#bar").width, 0.0);
    open.set(true);
    let mut last = 0.0;
    for _ in 0..10 {
        app.advance(25.0);
        let w = app.bounds("#bar").width;
        assert!(w >= last && w <= 200.0, "{last} -> {w}");
        last = w;
    }
    assert!(last > 0.0 && last < 200.0, "midway at {last}");
    app.advance(500.0);
    assert_eq!(app.bounds("#bar").width, 200.0, "lands exactly");
    app.frame();
    app.advance(100.0);
    assert!(app.frame().damage.is_empty(), "a landed transition does nothing");
    });
}

/// A container query restyles an element from its own width: a row of
/// cards stacks into a column when the window narrows.
#[test]
fn a_container_query_follows_the_element_s_width() {
    let mut app = Harness::new(600.0, 400.0, |_| {
        div().id("cards").flex().container_query(|b, s| if b.width < 400.0 { s.flex_col() } else { s.flex_row() })
            .child(div().id("a").size_16().bg(rgb(0xff0000)))
            .child(div().id("b").size_16().bg(rgb(0x00ff00))).into_view()
    });
    app.advance(16.0);
    let (a, b) = (app.bounds("#a"), app.bounds("#b"));
    assert!(b.x > a.x && b.y == a.y, "wide: side by side {a:?} {b:?}");
    app.resize(300.0, 400.0);
    app.advance(16.0);
    app.advance(16.0);
    let (a, b) = (app.bounds("#a"), app.bounds("#b"));
    assert!(b.y > a.y && b.x == a.x, "narrow: stacked {a:?} {b:?}");
}

/// The inspector describes the element under a point and its ancestors.
#[test]
fn the_inspector_describes_an_element() {
    let mut app = Harness::new(300.0, 200.0, |_| v_flex().id("page").p_4().child(button().id("go").w_16().h_8().bg(rgb(0x2563eb)).child("Go")).into_view());
    app.hover("#go");
    let report = app.inspect("#go");
    for needle in ["#go", "#page", "bounds", "layout size", "style display", "hover true", "role button"] {
        assert!(report.contains(needle), "no {needle:?} in\n{report}");
    }
}
