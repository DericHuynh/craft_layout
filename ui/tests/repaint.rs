//! Incremental frames against full repaints. Every frame here runs with
//! `check_frames`, which checks the premises of `ui/proofs/repaint.rs`
//! against a fresh full paint: cached segments are current, every pixel
//! outside the damage has the same stack of units in both frames, and each
//! damage rectangle replays everything that shows in it. With those, the
//! proof's theorem says the canvas equals a full repaint at every pixel.
//!
//! The UI covers what incremental frames reason about: text edits (glyph
//! diffs), solid fills resized and moved (only the strips outside both
//! interiors repaint), changes under an opaque cover (occluded), scrolling,
//! reorders, clips, inherited styles and hover.

use craft_ui::components::*;
use craft_ui::prelude::*;
use craft_ui::web::{WebApp, op};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[derive(Clone, Copy)]
struct State<'a> {
    count: &'a Signal<i32>,
    rows: &'a Signal<Vec<(u32, String)>>,
    accent: &'a Signal<bool>,
    wide: &'a Signal<bool>,
    hidden: &'a Signal<bool>,
    /// Overlapping layers: reordering changes paint order, not rectangles.
    layers: &'a Signal<Vec<usize>>,
    raised: &'a Signal<bool>,
    clipped: &'a Signal<bool>,
    faded: &'a Signal<bool>,
    tinted: &'a Signal<bool>,
    wave: &'a Signal<i32>,
    /// An opaque cover over content that keeps changing.
    cover: &'a Signal<bool>,
    ticker: &'a Signal<i32>,
    /// A solid bar's width and a solid box's offset.
    bar: &'a Signal<i32>,
}

const LAYER_COLORS: [u32; 4] = [0xef4444, 0x22c55e, 0x3b82f6, 0xeab308];

fn ui<'a>(state: State<'a>) -> View<'a> {
    let State { count, rows, accent, wide, hidden, layers, raised, clipped, faded, tinted, wave, cover, ticker, bar } = state;
    column()
        .p_4()
        .gap_3()
        .child(
            row().items_center()
                .gap_2()
                .child(Button::new().id(Ids::Dec).icon(IconName::Minus).outline().on_click(move |_| count.update(|c| *c -= 1)))
                .child(column().id(Ids::Count).w_16().text_center().text_xl().font_bold().child(text(move || format!("{}", count.get()))))
                .child(Button::new().id(Ids::Inc).label("Add").primary().on_click(move |_| count.update(|c| *c += 1))),
        )
        .child(
            column()
                .p_2()
                .rounded_md()
                .border_1()
                .reactive(move |s| if accent.get() { s.bg(rgb(0xdbeafe)).border_color(rgb(0x2563eb)).shadow_md() } else { s.bg(rgb(0xffffff)) })
                .reactive(move |s| if wide.get() { s.w_full() } else { s.w_64() })
                .child(text(move || format!("Accent {} wide {}", accent.get(), wide.get())).text_sm()),
        )
        .child(show(move || !hidden.get(), |_| column().id(Ids::Panel).p_2().bg(rgb(0xfef3c7)).child("A panel that comes and goes").into_view()))
        .child(
            column()
                .id(Ids::Layers)
                .h_24()
                .w_64()
                .border_1()
                .reactive(move |s| if clipped.get() { s.overflow_hidden() } else { s })
                // Under the layers until raised above them.
                .overlay(column().w_24().h_8().bg(rgb(0x111827)).reactive(move |s| if raised.get() { s.z_index(5) } else { s }), |at| at.top(px(30.0)).left(px(40.0)))
                .child(for_each(
                    move || layers.get(),
                    |layer| *layer,
                    |_, layer, _| {
                        let layer = layer.get();
                        out_of_flow(column().size_16().rounded_md().border_1().bg(rgb(LAYER_COLORS[layer])), |at| at.top(px(10.0 * layer as f32)).left(px(24.0 * layer as f32)))
                    },
                )))
        .child(
            row().items_center()
                .gap_2()
                .reactive(move |s| {
                    let s = s.opacity(if faded.get() { 0.5 } else { 1.0 });
                    if tinted.get() { s.text_color(rgb(0xdc2626)) } else { s.text_color(rgb(0x111827)) }
                })
                .child(Icon::new(IconName::Star))
                .child("Inherits color and opacity"),
        )
        .child(
            column()
                .id(Ids::Covered)
                .h_16()
                .w_64()
                .child(text(move || format!("Under the cover {}", ticker.get())).text_sm())
                .child(column().size_6().reactive(move |s| s.bg(rgb(LAYER_COLORS[ticker.get().rem_euclid(4) as usize]))))
                .overlay(show(move || cover.get(), |_| column().w_32().h_16().rounded_md().bg(rgb(0x334155)).into_view()), |at| at.top(px(0.0)).left(px(24.0))))
        .child(
            column()
                .gap_1()
                .child(column().id(Ids::Bar).h_3().rounded_md().bg(rgb(0x16a34a)).reactive(move |s| s.w(px(40.0 + 13.0 * bar.get() as f32))))
                .child(column().h_4().border_2().border_color(rgb(0x1e293b)).bg(rgb(0x9333ea)).reactive(move |s| s.w(px(30.0 + 9.0 * bar.get() as f32))))
                .item(column().h_3().w_12().bg(rgb(0x9333ea)), |it| it.reactive(move |it| it.ml(px(7.0 * bar.get() as f32))))
                // Text overflowing a narrow box: its ancestors' extents grow.
                .child(column().w_8().whitespace_no_wrap().text_xs().child(text(move || "=".repeat(1 + 3 * bar.get() as usize)))),
        )
        .child(canvas(move |c, b| {
            let v = wave.get() as f32;
            c.move_to(0.0, 10.0).line_to(b.width * 0.5, 10.0 + v * 3.0).line_to(b.width, 10.0).stroke(rgb(0x2563eb), 2.0);
        }).h_8().w_48())
        .child(
            column()
                .id(Ids::List)
                .h_48()
                .overflow_y_scroll()
                .border_1()
                .child(for_each(
                    move || rows.get(),
                    |row| row.0,
                    |_, row, _| {
                        craft_ui::view::row().items_center()
                            .id(Ids::Row(row.with_untracked(|row| row.0) as u32))
                            .h_8()
                            .px_2()
                            .gap_2()
                            .hover(|s| s.bg(rgb(0xf4f4f5)))
                            .item(column().child(move || row.with(|row| row.1.clone())), |it| it.flex_1())
                            .child(Tag::info().child("tag"))
                            .into_view()
                    },
                )),
        )
        .into_view()
}

fn new_state<'a>(cx: Cx<'a>) -> State<'a> {
    State {
        count: cx.signal(0),
        rows: cx.signal((0..12).map(|i| (i, format!("Row {i}"))).collect()),
        accent: cx.signal(false),
        wide: cx.signal(false),
        hidden: cx.signal(false),
        layers: cx.signal(vec![0, 1, 2, 3]),
        raised: cx.signal(false),
        clipped: cx.signal(false),
        faded: cx.signal(false),
        tinted: cx.signal(false),
        wave: cx.signal(0),
        cover: cx.signal(true),
        ticker: cx.signal(0),
        bar: cx.signal(3),
    }
}

#[test]
fn scripted_edits_repaint_exactly() {
    let (_root, ()) = root(|cx| {
    let state = new_state(cx);
    let mut app = WebApp::mount(cx, 480.0, 720.0, ui(state));
    app.set_pixel_scale(2.0);
    app.check_frames();
    let mut now = 0.0;
    let mut frame = |app: &mut WebApp| {
        now += 16.0;
        app.frame(now).map(<[u32]>::len)
    };
    frame(&mut app);
    // Text, styles, shadows, visibility, list edits, reorders, hover, scroll,
    // theme and resize, each followed by a checked frame.
    state.count.set(5);
    frame(&mut app);
    state.accent.set(true);
    frame(&mut app);
    state.wide.set(true);
    frame(&mut app);
    state.hidden.set(true);
    frame(&mut app);
    state.hidden.set(false);
    frame(&mut app);
    state.rows.update(|rows| rows.retain(|row| row.0 % 3 != 0));
    frame(&mut app);
    state.rows.update(|rows| rows.reverse());
    frame(&mut app);
    state.rows.update(|rows| rows.insert(2, (99, "Inserted".into())));
    frame(&mut app);
    app.harness().hover(Ids::Row(99));
    frame(&mut app);
    app.harness().scroll(Ids::List, 40.0);
    frame(&mut app);
    app.harness().click(Ids::Inc);
    frame(&mut app);
    craft_ui::theme::toggle_dark();
    frame(&mut app);
    craft_ui::theme::toggle_dark();
    frame(&mut app);
    state.layers.update(|layers| layers.reverse());
    frame(&mut app);
    state.raised.set(true);
    frame(&mut app);
    state.clipped.set(true);
    frame(&mut app);
    state.faded.set(true);
    frame(&mut app);
    state.tinted.set(true);
    frame(&mut app);
    state.wave.set(3);
    frame(&mut app);
    state.ticker.set(1);
    frame(&mut app);
    state.cover.set(false);
    frame(&mut app);
    state.ticker.set(2);
    frame(&mut app);
    state.cover.set(true);
    frame(&mut app);
    state.bar.set(7);
    frame(&mut app);
    state.bar.set(2);
    frame(&mut app);
    app.resize(520.0, 560.0);
    frame(&mut app);
    assert!(frame(&mut app).is_none(), "idle");
    });
}

#[test]
fn random_edits_repaint_exactly() {
    for seed in 1..=6u64 {
        random_edits(seed, |_| {});
    }
}

/// Random edits from `seed`, each batch followed by a checked frame, which
/// goes to `sink`.
fn random_edits(seed: u64, mut sink: impl FnMut(&[u32])) {
    let (_root, ()) = root(|cx| {
        let state = new_state(cx);
        let mut app = WebApp::mount(cx, 480.0, 720.0, ui(state));
        app.set_pixel_scale([1.0, 1.5, 2.0][seed as usize % 3]);
        app.check_frames();
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut now = 0.0;
        let mut next_id = 100;
        for _ in 0..120 {
            // One to three edits, then a checked frame.
            for _ in 0..1 + rng.below(3) {
                match rng.below(20) {
                    0 => state.count.update(|c| *c += rng.below(7) as i32 - 3),
                    1 => state.accent.update(|a| *a = !*a),
                    2 => state.wide.update(|w| *w = !*w),
                    3 => state.hidden.update(|h| *h = !*h),
                    4 => {
                        let id = next_id;
                        next_id += 1;
                        let at = rng.below(4) as usize;
                        state.rows.update(|rows| rows.insert(at.min(rows.len()), (id, format!("Row {id}"))));
                    }
                    5 => {
                        let at = rng.below(8) as usize;
                        state.rows.update(|rows| {
                            if at < rows.len() {
                                rows.remove(at);
                            }
                        });
                    }
                    6 => state.rows.update(|rows| {
                        let shift = 1.min(rows.len());
                        rows.rotate_left(shift);
                    }),
                    7 => {
                        let at = rng.below(8) as usize;
                        state.rows.update(|rows| {
                            if let Some(row) = rows.get_mut(at) {
                                row.1.push('!');
                            }
                        });
                    }
                    8 => {
                        let y = 200.0 + rng.below(160) as f32;
                        app.pointer_move(40.0, y, Default::default());
                    }
                    9 => {
                        let dy = rng.below(81) as f32 - 40.0;
                        app.wheel(100.0, 300.0, 0.0, dy, Default::default());
                    }
                    11 => {
                        let shift = rng.below(4) as usize;
                        state.layers.update(|layers| layers.rotate_left(shift));
                    }
                    12 => state.raised.update(|r| *r = !*r),
                    13 => state.clipped.update(|c| *c = !*c),
                    14 => state.faded.update(|f| *f = !*f),
                    15 => state.tinted.update(|t| *t = !*t),
                    16 => state.wave.update(|w| *w = rng.below(7) as i32 - 3),
                    17 => state.ticker.update(|t| *t += 1),
                    18 => state.cover.update(|c| *c = !*c),
                    19 => state.bar.set(rng.below(12) as i32),
                    _ => {
                        let (x, y) = (rng.below(480) as f32, rng.below(600) as f32);
                        app.pointer_down(x, y, Default::default(), Default::default());
                        app.pointer_up(x, y, Default::default(), Default::default());
                    }
                }
            }
            now += 16.0;
            if let Some(words) = app.frame(now) {
                sink(words);
            }
        }
    });
}

// The browser demo's UI, driven like wasm-demo/www/pixels.html drives it.
extern crate alloc;
#[path = "../wasm-demo/src/showcase.rs"]
mod showcase;
use showcase::showcase as demo_showcase;

/// The ids this file names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Ids {
    Dec,
    Inc,
    B,
    Count,
    Panel,
    Layers,
    Covered,
    Bar,
    List,
    Long,
    Row(u32),
}

impl craft_ui::name::IdKey for Ids {}


#[test]
fn the_demo_interactions_repaint_exactly() {
    demo_interactions(|_| {});
}

/// The demo, hovered, clicked and scrolled, with checked frames going to
/// `sink`.
fn demo_interactions(mut sink: impl FnMut(&[u32])) {
    let mut app = WebApp::new(1400.0, 673.0, demo_showcase);
    app.check_frames();
    let mut now = 0.0;
    let mut frame = |app: &mut WebApp| {
        now += 16.0;
        if let Some(words) = app.frame(now) {
            sink(words);
        }
    };
    frame(&mut app);
    for x in [72.0, 177.0, 409.0, 507.0, 604.0, 685.0, 773.0, 177.0, 72.0] {
        app.pointer_move(x, 201.0, Default::default());
        frame(&mut app);
    }
    for x in [177.0, 177.0, 177.0, 177.0, 72.0] {
        app.pointer_down(x, 201.0, Default::default(), Default::default());
        app.pointer_up(x, 201.0, Default::default(), Default::default());
        frame(&mut app);
    }
    for x in [300.0, 500.0, 700.0, 900.0] {
        app.pointer_move(x, 320.0, Default::default());
        frame(&mut app);
    }
    for (x, y) in [(284.0, 470.0), (284.0, 470.0), (284.0, 470.0), (355.0, 470.0), (284.0, 470.0), (355.0, 470.0)] {
        app.pointer_down(x, y, Default::default(), Default::default());
        app.pointer_up(x, y, Default::default(), Default::default());
        frame(&mut app);
    }
    for dy in [40.0, 40.0, -20.0, 100.0, 300.0, -500.0] {
        app.wheel(600.0, 550.0, 0.0, dy, Default::default());
        frame(&mut app);
    }
    app.pointer_move(1300.0, 700.0, Default::default());
    frame(&mut app);
}

/// `www/pixels.html`'s randomized checkpoints, replayed with checked frames.
#[test]
fn the_demo_random_checkpoints_repaint_exactly() {
    let (width, height) = (1400.0, 673.0);
    let mut app = WebApp::new(width, height, demo_showcase);
    app.check_frames();
    let mut now = 0.0;
    app.frame(now);
    // The page's xorshift32, so both visit the same points.
    let mut seed: u32 = 12345;
    let mut random = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        u64::from(seed) % n
    };
    for _ in 0..40 {
        for _ in 0..25 {
            let click = |app: &mut WebApp, x: u64, y: u64| {
                app.pointer_down(x as f32, y as f32, Default::default(), Default::default());
                app.pointer_up(x as f32, y as f32, Default::default(), Default::default());
            };
            let (x, y) = match random(8) {
                0 | 1 => {
                    let (x, y) = (random(width as u64), random(height as u64));
                    app.pointer_move(x as f32, y as f32, Default::default());
                    (x, y)
                }
                2 | 3 => {
                    let (x, y) = (30 + random(800), 185 + random(70));
                    if random(4) == 0 {
                        click(&mut app, x, y);
                    } else {
                        app.pointer_move(x as f32, y as f32, Default::default());
                    }
                    (x, y)
                }
                4 => {
                    let (x, y) = (276 + random(16), 462 + random(16));
                    click(&mut app, x, y);
                    (x, y)
                }
                5 => {
                    if random(3) == 0 {
                        let (x, y) = (345 + random(20), 462 + random(16));
                        click(&mut app, x, y);
                        (x, y)
                    } else {
                        let (x, y) = (470 + random(260), 495 + random(120));
                        app.pointer_move(x as f32, y as f32, Default::default());
                        (x, y)
                    }
                }
                6 => {
                    let (x, y) = (470 + random(260), 495 + random(120));
                    let dy = random(161) as f32 - 80.0;
                    app.wheel(x as f32, y as f32, 0.0, dy, Default::default());
                    (x, y)
                }
                _ => {
                    let (x, y) = (470 + random(260), 495 + random(120));
                    app.pointer_move(x as f32, y as f32, Default::default());
                    (x, y)
                }
            };
            now += 16.0;
            // Only a full repaint covers the whole canvas (the `full` flag).
            if let Some(words) = app.frame(now) {
                assert_eq!(words[0], craft_ui::web::op::DAMAGE);
                assert!(words[2] == 0 && words[3] > 0, "an incremental frame at ({x}, {y}) repaints the whole canvas");
            }
        }
        app.repaint_all();
        let words = app.frame(now).expect("a full repaint draws");
        assert_eq!(words[2], 1, "a full repaint");
    }
}

/// Clicking "Ghost" changes no pixel: its frame has no damage, and must not
/// reach the canvas as a whole-canvas repaint (`n = 0`) with nothing drawn.
#[test]
fn a_click_that_changes_nothing_sends_no_frame() {
    let mut app = WebApp::new(1400.0, 673.0, demo_showcase);
    app.check_frames();
    let mut now = 0.0;
    assert_eq!(app.frame(now).expect("the first frame draws")[2], 1);
    for (x, y) in [(656.0, 197.0), (688.0, 202.0)] {
        app.pointer_move(100.0, 500.0, Default::default());
        now += 16.0;
        app.frame(now);
        app.pointer_down(x, y, Default::default(), Default::default());
        app.pointer_up(x, y, Default::default(), Default::default());
        now += 16.0;
        if let Some(words) = app.frame(now) {
            assert!(words[2] == 0 && words[3] > 0, "a click at ({x}, {y}) repaints the whole canvas with nothing");
        }
    }
}

/// A frame's damage rectangles and the words each pass replays.
fn passes(words: &[u32]) -> Vec<([i32; 4], usize)> {
    assert_eq!(words[0], craft_ui::web::op::DAMAGE);
    let mut out = Vec::new();
    let mut at = 4;
    for _ in 0..words[3] {
        let rect = [0, 1, 2, 3].map(|i| words[at + i] as i32);
        let len = words[at + 4] as usize;
        out.push((rect, len));
        at += 5 + len;
    }
    assert_eq!(at, words.len());
    out
}

fn area(passes: &[([i32; 4], usize)]) -> i32 {
    passes.iter().map(|([x0, y0, x1, y1], _)| (x1 - x0) * (y1 - y0)).sum()
}

/// What frames repaint, case by case: each smaller than the element that
/// changed, and still checked against a full repaint.
#[test]
fn frames_repaint_only_what_shows_a_change() {
    let (_root, ()) = root(|cx| {
    let ticker = cx.signal(0i32);
    let width = cx.signal(60.0f32);
    let label = cx.signal(9);
    let mut app = WebApp::mount(cx, 400.0, 300.0, {
        column()
            .p_4()
            .gap_4()
            .bg(rgb(0xffffff))
            .child(
                // Content under an opaque cover that hides all of it.
                column()
                    .w_32()
                    .h_16()
                    .child(text(move || format!("Ticker {}", ticker.get())))
                    .child(column().size_6().reactive(move |s| s.bg(rgb(LAYER_COLORS[ticker.get().rem_euclid(4) as usize]))))
                    .overlay(column().w_full().h_full().bg(rgb(0x334155)), |at| at.top(px(0.0)).left(px(0.0))))
            .child(column().h_8().bg(rgb(0x16a34a)).reactive(move |s| s.w(px(width.get()))))
            .child(column().p_4().rounded_lg().bg(rgb(0xf4f4f5)).child(Button::new().id(Ids::B).label("Hover me").outline()))
            .child(text(move || format!("Total: {}", label.get())))
            .into_view()
    });
    app.check_frames();
    let mut now = 0.0;
    let mut frame = |app: &mut WebApp| {
        now += 16.0;
        app.frame(now).map(passes)
    };
    frame(&mut app).expect("the first frame");
    // Everything that changed is under the cover: nothing shows.
    ticker.set(1);
    assert_eq!(frame(&mut app), None, "a change hidden by an opaque cover");
    // A solid bar 60 px wide grows by 20 px: the strip it gained repaints,
    // not the whole bar. (A rounded bar repaints whole: a rectangle cutting
    // its antialiased corners would rasterize them differently.)
    width.set(80.0);
    let grown = frame(&mut app).expect("the bar grew");
    assert!(area(&grown) < 80 * 32 / 2, "the bar's damage {} px for {grown:?}", area(&grown));
    // "Total: 9" to "Total: 10": the digits repaint, not the line.
    label.set(10);
    let digits = frame(&mut app).expect("the label changed");
    let [x0, _, x1, _] = digits.iter().fold([i32::MAX, 0, i32::MIN, 0], |[a, _, b, _], ([x0, _, x1, _], _)| [a.min(*x0), 0, b.max(*x1), 0]);
    assert!(x1 - x0 < 30, "damage {x0}..{x1} for {digits:?}");
    // Hovering the button repaints it; the gray card under it paints the
    // whole rectangle opaquely, so the pass starts there, not at the page.
    let hover = app.harness().bounds(Ids::B);
    app.pointer_move(hover.x + 4.0, hover.y + 4.0, Default::default());
    let hovered = frame(&mut app).expect("the hover");
    assert!(hovered.iter().all(|(_, words)| *words < 200), "{hovered:?}");
    });
}

/// A list long enough that frames find its children through the index
/// (from 64 children), under edits, moves, scrolling and hover.
#[test]
fn long_lists_repaint_exactly() {
    let (_root, ()) = root(|cx| {
    let rows = cx.signal((0..300u32).map(|i| (i, format!("Row {i}"))).collect::<Vec<_>>());
    // One taller row: the rows after it move, and nothing else changes.
    let tall = cx.signal(5u32);
    let mut app = WebApp::mount(cx, 420.0, 600.0, {
        column()
            .p_2()
            .child(column().id(Ids::Long).h(px(560.0)).overflow_y_scroll().border_1().child(for_each(
                move || rows.get(),
                |row| row.0,
                move |_, row, _| {
                    let id = row.with_untracked(|row| row.0);
                    craft_ui::view::row().items_center()
                        .reactive(move |s| if tall.get() == id { s.h_12() } else { s.h_6() })
                        .px_2()
                        .border_b_1()
                        .hover(|s| s.bg(rgb(0xf4f4f5)))
                        .item(column().child(move || row.with(|row| row.1.clone())), |it| it.flex_1())
                        .child(column().w_8().h_3().bg(rgb(0x2563eb)))
                        .into_view()
                },
            )))
            .into_view()
    });
    app.set_pixel_scale(1.5);
    app.check_frames();
    let mut rng = Rng(0x5eed);
    let mut now = 0.0;
    let mut next = 1000;
    for _ in 0..160 {
        match rng.below(8) {
            0 => {
                let at = rng.below(40) as usize;
                rows.update(|rows| {
                    if let Some(row) = rows.get_mut(at) {
                        row.1.push('+');
                    }
                });
            }
            7 => tall.set(rng.below(40) as u32),
            1 => {
                let at = rng.below(40) as usize;
                next += 1;
                rows.update(|rows| rows.insert(at.min(rows.len()), (next, format!("New {next}"))));
            }
            2 => {
                let at = rng.below(40) as usize;
                rows.update(|rows| {
                    if at < rows.len() {
                        rows.remove(at);
                    }
                });
            }
            3 => rows.update(|rows| rows.swap(rng.below(30) as usize, rng.below(30) as usize)),
            4 => app.wheel(200.0, 300.0, 0.0, rng.below(200) as f32 - 80.0, Default::default()),
            _ => app.pointer_move(20.0 + rng.below(380) as f32, 20.0 + rng.below(560) as f32, Default::default()),
        }
        now += 16.0;
        app.frame(now);
    }
    });
}

/// A UI drawing every command the frame format has: gradients, shadows,
/// dashed and uneven borders, rings, glyphs, every path command, icons and
/// clips.
fn every_command<'a>(step: &'a Signal<i32>) -> View<'a> {
    column()
        .p_4()
        .gap_2()
        .child(
            column()
                .w_32()
                .h_12()
                .rounded_md()
                .shadow_md()
                .border_1()
                .border_dashed()
                .reactive(move |s| s.bg(linear_gradient(30.0 + 15.0 * step.get() as f32, rgb(0x2563eb), rgb(0xdb2777)))),
        )
        .child(column().w_24().h_6().border_t_2().border_l_4().bg(rgb(0xf1f5f9)))
        .child(button().p_1().rounded_md().reactive(move |s| if step.get() >= 3 { s.ring(2.0, rgb(0x2563eb)) } else { s }).child("Focus me"))
        .child(Icon::new(IconName::Star))
        .child(text(move || format!("Step {}", step.get())))
        .child(
            column().rounded_lg().overflow_hidden().w_48().h_16().child(canvas(move |c, b| {
                let v = step.get() as f32;
                c.move_to(0.0, 0.0)
                    .line_to(b.width, 4.0 + v)
                    .quad_to(b.width, b.height, b.width * 0.5, b.height)
                    .cubic_to(10.0, b.height, 0.0, 20.0, 4.0, 10.0)
                    .arc_to(6.0, 6.0, v as i32 % 2 == 0, true, 0.0, 0.0)
                    .close()
                    .fill(rgb(0xfde68a))
                    .stroke(rgb(0x92400e), 1.5);
            })),
        )
        .into_view()
}

/// Frames Rust writes, with corrupted copies, for `tests/wire.mjs`.
fn wire_corpus() -> Vec<(Vec<u32>, bool)> {
    let mut frames = Vec::new();
    random_edits(3, |words| frames.push(words.to_vec()));
    demo_interactions(|words| frames.push(words.to_vec()));
    let (_root, ()) = root(|cx| {
        let step = cx.signal(0);
        let mut app = WebApp::mount(cx, 320.0, 400.0, every_command(step));
        app.check_frames();
        let mut now = 0.0;
        for i in 0..8 {
            now += 16.0;
            if let Some(words) = app.frame(now) {
                frames.push(words.to_vec());
            }
            step.set(i);
            if i == 3 {
                app.key_down(Key::Tab, Default::default());
            }
        }
    });
    let mut corpus: Vec<(Vec<u32>, bool)> = Vec::new();
    let mut rng = Rng(0x5eed_f00d);
    for words in &frames {
        assert!(craft_ui::web::frame_valid(words), "a frame Rust wrote is invalid");
        corpus.push((words.clone(), true));
        // Corruptions: a word changed, dropped or added.
        for _ in 0..6 {
            let mut bad = words.clone();
            let at = rng.below(bad.len() as u64) as usize;
            match rng.below(4) {
                0 => bad[at] = rng.below(10) as u32,
                1 => bad[at] = rng.next() as u32,
                2 => {
                    bad.remove(at);
                }
                _ => bad.insert(at, rng.below(10) as u32),
            }
            let ok = craft_ui::web::frame_valid(&bad);
            corpus.push((bad, ok));
        }
        corpus.extend(targeted_corruptions(words).into_iter().map(|bad| {
            assert!(!craft_ui::web::frame_valid(&bad), "a targeted corruption is valid");
            (bad, false)
        }));
    }
    // A pass whose last command runs into the next pass's header, which
    // then reads as an empty pass: only the pass's own end catches it.
    let icon = [0.0f32, 0.0, 4.0, 4.0].map(f32::to_bits);
    let mut overrun = vec![op::DAMAGE, 0xffff_ffff, 0, 2, 0, 0, 8, 8, 6, op::ICON];
    overrun.extend(icon);
    overrun.extend([0x0000_00ff, 1.0f32.to_bits(), 0, 1.0f32.to_bits(), 0]);
    assert!(!craft_ui::web::frame_valid(&overrun));
    corpus.push((overrun, false));
    corpus
}

/// Each pass's header: where its words start and the index of its word
/// count.
fn pass_headers(words: &[u32]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 4;
    for _ in 0..words[3] {
        out.push((at + 5, at + 4));
        at += 5 + words[at + 4] as usize;
    }
    out
}

/// Corruptions of a valid frame that keep every count consistent: a clip
/// closed but never opened, a clip left open, both, an unknown path
/// command.
fn targeted_corruptions(words: &[u32]) -> Vec<Vec<u32>> {
    let mut out = Vec::new();
    let commands = craft_ui::web::frame_commands(words).unwrap();
    for (pass, (start, count)) in commands.iter().zip(pass_headers(words)) {
        // A POP_CLIP first.
        let mut bad = words.to_vec();
        bad.insert(start, op::POP_CLIP);
        bad[count] += 1;
        out.push(bad);
        // A PUSH_CLIP last, never closed.
        let end = start + words[count] as usize;
        let mut bad = words.to_vec();
        bad.splice(end..end, [op::PUSH_CLIP, 0, 0, 0, 0, 0, 0, 0, 0]);
        bad[count] += 9;
        out.push(bad);
        // A POP_CLIP first and a PUSH_CLIP last: balanced in count, but the
        // pop closes nothing.
        let mut bad = words.to_vec();
        bad.splice(end..end, [op::PUSH_CLIP, 0, 0, 0, 0, 0, 0, 0, 0]);
        bad.insert(start, op::POP_CLIP);
        bad[count] += 10;
        out.push(bad);
        // A path's close command (one word) turned into an unknown one.
        for &(code, at) in pass {
            if code != op::PATH {
                continue;
            }
            let mut i = at + 5;
            i += if words[i] == 1 { 2 } else { 1 };
            i += if words[i] == 1 { 3 } else { 1 };
            let n = words[i];
            i += 1;
            for _ in 0..n {
                let len = match words[i] {
                    0 | 1 => 3,
                    2 => 5,
                    3 | 5 => 7,
                    _ => 1,
                };
                if words[i] == 4 {
                    let mut bad = words.to_vec();
                    bad[i] = 6;
                    out.push(bad);
                }
                i += len;
            }
        }
    }
    out
}

#[test]
fn the_js_decoder_reads_frames_as_the_grammar_does() {
    let corpus = wire_corpus();
    let ops = |words: &[u32]| craft_ui::web::frame_commands(words);
    let has = |code: u32| corpus.iter().any(|(words, ok)| *ok && ops(words).unwrap().iter().flatten().any(|&(c, _)| c == code));
    for code in [2, 4, 5, 6, 7, 8, 9] {
        assert!(has(code), "no frame has command {code}");
    }
    let mut json = String::from("[");
    for (n, (words, ok)) in corpus.iter().enumerate() {
        let commands: Vec<String> = match ops(words) {
            Some(passes) => passes.iter().flatten().map(|(code, at)| format!("[{code},{at}]")).collect(),
            None => Vec::new(),
        };
        let words: Vec<String> = words.iter().map(u32::to_string).collect();
        json += &format!("{}{{\"ok\":{ok},\"words\":[{}],\"commands\":[{}]}}", if n > 0 { "," } else { "" }, words.join(","), commands.join(","));
    }
    json += "]";
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("wire-corpus.json");
    std::fs::write(&path, json).unwrap();
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wire.mjs");
    match std::process::Command::new("node").arg(&script).arg(&path).output() {
        Ok(out) => assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        Err(error) => eprintln!("skipping the JS decoder check: no node ({error})"),
    }
}
