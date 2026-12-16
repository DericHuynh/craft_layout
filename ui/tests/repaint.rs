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

use craft_ui::components::IconName;
use craft_ui::prelude::{Key, linear_gradient};
use craft_ui::rx::components::{Button, Tag};
use craft_ui::prelude::*;
use craft_ui::rx::{self, button};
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

/// What the tests change from outside the app.
#[derive(Clone)]
struct State {
    /// Added to the count the buttons keep.
    count: HostCell<i32>,
    rows: HostCell<Vec<(u32, String)>>,
    accent: HostCell<bool>,
    wide: HostCell<bool>,
    hidden: HostCell<bool>,
    /// Overlapping layers: reordering changes paint order, not rectangles.
    layers: HostCell<Vec<usize>>,
    raised: HostCell<bool>,
    clipped: HostCell<bool>,
    faded: HostCell<bool>,
    tinted: HostCell<bool>,
    wave: HostCell<i32>,
    /// An opaque cover over content that keeps changing.
    cover: HostCell<bool>,
    ticker: HostCell<i32>,
    /// A solid bar's width and a solid box's offset.
    bar: HostCell<i32>,
}

const LAYER_COLORS: [u32; 4] = [0xef4444, 0x22c55e, 0x3b82f6, 0xeab308];

fn ui<'b>(cx: &mut Ui<'b>, state: State) -> View<'b> {
    let State { count, rows, accent, wide, hidden, layers, raised, clipped, faded, tinted, wave, cover, ticker, bar } = state;
    // Read once each, as cells, so rules share them.
    let pressed = cx.input(0i32);
    let count = cx.derive(move |cx| count.get(cx) + cx[pressed]);
    let accent = cx.derive(move |cx| accent.get(cx));
    let wide = cx.derive(move |cx| wide.get(cx));
    let hidden = cx.derive(move |cx| hidden.get(cx));
    let raised = cx.derive(move |cx| raised.get(cx));
    let clipped = cx.derive(move |cx| clipped.get(cx));
    let faded = cx.derive(move |cx| faded.get(cx));
    let tinted = cx.derive(move |cx| tinted.get(cx));
    let wave = cx.derive(move |cx| wave.get(cx));
    let cover = cx.derive(move |cx| cover.get(cx));
    let ticker = cx.derive(move |cx| ticker.get(cx));
    let bar = cx.derive(move |cx| bar.get(cx));
    column()
        .p_4()
        .gap_3()
        .child(
            row().items_center()
                .gap_2()
                .child(Button::new(Text::untranslated("")).id(Ids::Dec).icon(IconName::Minus).outline().on_click(move |cx| cx[pressed] -= 1))
                .child(column().id(Ids::Count).w_16().text_center().text_xl().font_bold().child(text(move |cx| Text::data(format!("{}", cx[count])))))
                .child(Button::new(Text::untranslated("Add")).id(Ids::Inc).primary().on_click(move |cx| cx[pressed] += 1)),
        )
        .child(
            column()
                .p_2()
                .rounded_md()
                .border_1()
                .style_with(move |cx, s| if cx[accent] { s.bg(rgb(0xdbeafe)).border_color(Sides::ALL, rgb(0x2563eb)).shadow_md() } else { s.bg(rgb(0xffffff)) })
                .style_with(move |cx, s| if cx[wide] { s.w_full() } else { s.w_64() })
                .child(text(move |cx| Text::data(format!("Accent {} wide {}", cx[accent], cx[wide]))).text_sm()),
        )
        .child(show(move |cx| !cx[hidden]).then(|_| column().id(Ids::Panel).p_2().bg(rgb(0xfef3c7)).child(Text::untranslated("A panel that comes and goes")).into()))
        .child(
            column()
                .id(Ids::Layers)
                .h_24()
                .w_64()
                .border_1()
                .style_with(move |cx, s| if cx[clipped] { s.overflow_hidden() } else { s })
                // Under the layers until raised above them.
                .child(column().w_24().h_8().bg(rgb(0x111827)).style_with(move |cx, s| if cx[raised] { s.z_order(5) } else { s }).place(At::overlay(|at| at.top(px(30.0)).left(px(40.0)))))
                .child(for_each(move |cx| layers.get(cx)).key(|layer: &usize| *layer).row(|row| {
                    let layer = row.cx[row.item];
                    column().size_16().rounded_md().border_1().bg(rgb(LAYER_COLORS[layer])).place(At::overlay(|at| at.top(px(10.0 * layer as f32)).left(px(24.0 * layer as f32)))).into()
                })))
        .child(
            row().items_center()
                .gap_2()
                .style_with(move |cx, s| {
                    let s = s.opacity(if cx[faded] { 0.5 } else { 1.0 });
                    if cx[tinted] { s.text_color(rgb(0xdc2626)) } else { s.text_color(rgb(0x111827)) }
                })
                .child(rx::icon(IconName::Star))
                .child(Text::untranslated("Inherits color and opacity")),
        )
        .child(
            column()
                .id(Ids::Covered)
                .h_16()
                .w_64()
                .child(text(move |cx| Text::data(format!("Under the cover {}", cx[ticker]))).text_sm())
                .child(column().size_6().style_with(move |cx, s| s.bg(rgb(LAYER_COLORS[cx[ticker].rem_euclid(4) as usize]))))
                .child(show(move |cx| cx[cover]).then(|_| column().w_32().h_16().rounded_md().bg(rgb(0x334155)).place(At::overlay(|at| at.top(px(0.0)).left(px(24.0)))).into())))
        .child(
            column()
                .gap_1()
                .child(column().id(Ids::Bar).h_3().rounded_md().bg(rgb(0x16a34a)).style_with(move |cx, s| s.w(px(40.0 + 13.0 * cx[bar] as f32))))
                .child(column().h_4().border_2().border_color(Sides::ALL, rgb(0x1e293b)).bg(rgb(0x9333ea)).style_with(move |cx, s| s.w(px(30.0 + 9.0 * cx[bar] as f32))))
                // A solid box moved (by a wrapper's padding).
                .child(column().style_with(move |cx, s| s.pl(px(7.0 * cx[bar] as f32))).child(column().h_3().w_12().bg(rgb(0x9333ea))))
                // Text overflowing a narrow box: its ancestors' extents grow.
                .child(column().w_8().text_no_wrap().text_xs().child(text(move |cx| Text::data("=".repeat(1 + 3 * cx[bar] as usize))))),
        )
        .child(div().paint(move |cx, c, b| {
            let v = cx[wave] as f32;
            c.move_to(0.0, 10.0).line_to(b.width * 0.5, 10.0 + v * 3.0).line_to(b.width, 10.0).stroke(rgb(0x2563eb), 2.0);
        }).h_8().w_48())
        .child(
            column()
                .id(Ids::List)
                .h_48()
                .overflow_y_scroll()
                .border_1()
                .child(for_each(move |cx| rows.get(cx).into_iter().map(|row| (row.0, row))).pairs().row(|row| {
                    let item = row.item;
                    let id = row.cx[item].0;
                    rx::row().items_center()
                        .id(Ids::Row(id))
                        .h_8()
                        .px_2()
                        .gap_2()
                        .when(craft_ui::a11y::State::Hover, |s| s.bg(rgb(0xf4f4f5)))
                        .child(column().child(text(move |cx| Text::data(cx[item].1.clone()))).flex_1())
                        .child(Tag::new(Text::untranslated("tag")).info())
                        .into()
                })),
        )
        .into()
}

fn new_state() -> State {
    State {
        count: HostCell::new(0),
        rows: HostCell::new((0..12).map(|i| (i, format!("Row {i}"))).collect()),
        accent: HostCell::new(false),
        wide: HostCell::new(false),
        hidden: HostCell::new(false),
        layers: HostCell::new(vec![0, 1, 2, 3]),
        raised: HostCell::new(false),
        clipped: HostCell::new(false),
        faded: HostCell::new(false),
        tinted: HostCell::new(false),
        wave: HostCell::new(0),
        cover: HostCell::new(true),
        ticker: HostCell::new(0),
        bar: HostCell::new(3),
    }
}

/// The app over `state`.
fn mount(width: f32, height: f32, state: &State) -> WebApp {
    let state = state.clone();
    WebApp::rx(width, height, move |cx| ui(cx, state))
}

#[test]
fn scripted_edits_repaint_exactly() {
    {
    let state = new_state();
    let mut app = mount(480.0, 720.0, &state);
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
    env::set(env::Theme, Theme::dark().into());
    frame(&mut app);
    env::set(env::Theme, Theme::light().into());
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
    }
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
    {
        let state = new_state();
        let mut app = mount(480.0, 720.0, &state);
        app.set_pixel_scale([1.0, 1.5, 2.0][seed as usize % 3]);
        app.check_frames();
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut now = 0.0;
        let mut next_id = 100;
        for _ in 0..120 {
            // One to three edits, then a checked frame.
            for _ in 0..1 + rng.below(3) {
                match rng.below(20) {
                    0 => { let d = rng.below(7) as i32 - 3; state.count.update(|c| *c += d) },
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
                    16 => { let w = rng.below(7) as i32 - 3; state.wave.set(w) },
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
    }
}

// The browser demo's UI, driven like wasm-demo/www/pixels.html drives it.
extern crate alloc;
#[path = "../wasm-demo/src/showcase.rs"]
mod showcase;
use showcase::app as demo_showcase;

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

impl Names<kind::Id> for Ids {}


#[test]
fn the_demo_interactions_repaint_exactly() {
    demo_interactions(|_| {});
}

/// The demo, hovered, clicked and scrolled, with checked frames going to
/// `sink`.
fn demo_interactions(mut sink: impl FnMut(&[u32])) {
    let mut app = WebApp::rx(1400.0, 673.0, demo_showcase);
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
    let mut app = WebApp::rx(width, height, demo_showcase);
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
    let mut app = WebApp::rx(1400.0, 673.0, demo_showcase);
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
    {
    let (ticker, width, label) = (HostCell::new(0i32), HostCell::new(60.0f32), HostCell::new(9));
    let (t, w, l) = (ticker.clone(), width.clone(), label.clone());
    let mut app = WebApp::rx(400.0, 300.0, move |cx| {
        let (ticker, width, label) = (cx.derive(move |cx| t.get(cx)), cx.derive(move |cx| w.get(cx)), cx.derive(move |cx| l.get(cx)));
        column()
            .p_4()
            .gap_4()
            .bg(rgb(0xffffff))
            .child(
                // Content under an opaque cover that hides all of it.
                column()
                    .w_32()
                    .h_16()
                    .child(text(move |cx| Text::data(format!("Ticker {}", cx[ticker]))))
                    .child(column().size_6().style_with(move |cx, s| s.bg(rgb(LAYER_COLORS[cx[ticker].rem_euclid(4) as usize]))))
                    .child(column().w_full().h_full().bg(rgb(0x334155)).place(At::overlay(|at| at.top(px(0.0)).left(px(0.0))))))
            .child(column().h_8().bg(rgb(0x16a34a)).style_with(move |cx, s| s.w(px(cx[width]))))
            .child(column().p_4().rounded_lg().bg(rgb(0xf4f4f5)).child(Button::new(Text::untranslated("Hover me")).id(Ids::B).outline()))
            .child(text(move |cx| Text::data(format!("Total: {}", cx[label]))))
            .into()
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
    }
}

/// A list long enough that frames find its children through the index
/// (from 64 children), under edits, moves, scrolling and hover.
#[test]
fn long_lists_repaint_exactly() {
    {
    let rows = HostCell::new((0..300u32).map(|i| (i, format!("Row {i}"))).collect::<Vec<_>>());
    // One taller row: the rows after it move, and nothing else changes.
    let tall = HostCell::new(5u32);
    let (r, t) = (rows.clone(), tall.clone());
    let mut app = WebApp::rx(420.0, 600.0, move |cx| {
        let tall = cx.derive(move |cx| t.get(cx));
        column()
            .p_2()
            .child(column().id(Ids::Long).h(px(560.0)).overflow_y_scroll().border_1().child(for_each(move |cx| r.get(cx).into_iter().map(|row| (row.0, row))).pairs().row(move |row| {
                let item = row.item;
                let id = row.cx[item].0;
                rx::row().items_center()
                    .style_with(move |cx, s| if cx[tall] == id { s.h_12() } else { s.h_6() })
                    .px_2()
                    .border_b_1()
                    .when(craft_ui::a11y::State::Hover, |s| s.bg(rgb(0xf4f4f5)))
                    .child(column().child(text(move |cx| Text::data(cx[item].1.clone()))).flex_1())
                    .child(column().w_8().h_3().bg(rgb(0x2563eb)))
                    .into()
            })))
            .into()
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
            3 => { let (a, b) = (rng.below(30) as usize, rng.below(30) as usize); rows.update(|rows| rows.swap(a, b)) },
            4 => app.wheel(200.0, 300.0, 0.0, rng.below(200) as f32 - 80.0, Default::default()),
            _ => app.pointer_move(20.0 + rng.below(380) as f32, 20.0 + rng.below(560) as f32, Default::default()),
        }
        now += 16.0;
        app.frame(now);
    }
    }
}

/// Rows far below what shows wait with their subtrees unvisited (paint
/// builds what comes near): edited, restyled, resized and moved while far,
/// then scrolled to by long and short steps, they repaint exactly.
#[test]
fn far_rows_build_when_they_come_near() {
    far_rows(0xfa12);
}

#[test]
fn far_rows_build_when_they_come_near_again() {
    far_rows(0xfa13);
}

/// A hundred random steps from `seed`.
fn far_rows(seed: u64) {
    let rows = HostCell::new((0..600u32).map(|i| (i, format!("Row {i}"))).collect::<Vec<_>>());
    let marked = HostCell::new(Vec::<u32>::new());
    let tall = HostCell::new(500u32);
    let (r, m, t) = (rows.clone(), marked.clone(), tall.clone());
    let mut app = WebApp::rx(420.0, 600.0, move |cx| {
        let tall = cx.derive(move |cx| t.get(cx));
        let marked = cx.derive(move |cx| m.get(cx));
        column()
            .p_2()
            .child(column().id(Ids::Long).h(px(560.0)).overflow_y_scroll().border_1().child(for_each(move |cx| r.get(cx).into_iter().map(|row| (row.0, row))).pairs().row(move |row| {
                let item = row.item;
                let id = row.cx[item].0;
                rx::row().items_center()
                    .style_with(move |cx, s| if cx[tall] == id { s.h_12() } else { s.h_6() })
                    .px_2()
                    .border_b_1()
                    .child(column().child(text(move |cx| Text::data(cx[item].1.clone()))).flex_1())
                    .child(column().w_8().h_3().style_with(move |cx, s| if cx[marked].contains(&id) { s.bg(rgb(0xdc2626)) } else { s.bg(rgb(0x2563eb)) }))
                    .into()
            })))
            .into()
    });
    app.check_frames();
    let mut rng = Rng(seed);
    let mut now = 0.0;
    let mut next = 10_000;
    for _ in 0..100 {
        match rng.below(9) {
            0 => {
                let at = rng.below(600) as usize;
                rows.update(|rows| if let Some(row) = rows.get_mut(at) { row.1.push('+'); });
            }
            1 => {
                let at = rng.below(600) as usize;
                next += 1;
                rows.update(|rows| rows.insert(at.min(rows.len()), (next, format!("New {next}"))));
            }
            2 => {
                let at = rng.below(600) as usize;
                rows.update(|rows| if at < rows.len() { rows.remove(at); });
            }
            3 => marked.update(|m| m.push(rng.below(600) as u32)),
            4 => tall.set(rng.below(600) as u32),
            5 | 6 => app.wheel(200.0, 300.0, 0.0, rng.below(4000) as f32 - 1600.0, Default::default()),
            7 => app.wheel(200.0, 300.0, 0.0, rng.below(200) as f32 - 100.0, Default::default()),
            _ => app.pointer_move(20.0 + rng.below(380) as f32, 20.0 + rng.below(560) as f32, Default::default()),
        }
        now += 16.0;
        app.frame(now);
    }
}

/// A UI drawing every command the frame format has: gradients, shadows,
/// dashed and uneven borders, rings, glyphs, every path command, icons and
/// clips.
fn every_command<'b>(cx: &mut Ui<'b>, step: HostCell<i32>) -> View<'b> {
    let step = cx.derive(move |cx| step.get(cx));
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
                .style_with(move |cx, s| s.bg(linear_gradient(30.0 + 15.0 * cx[step] as f32, rgb(0x2563eb), rgb(0xdb2777)))),
        )
        .child(column().w_24().h_6().border_t_2().border_l_4().bg(rgb(0xf1f5f9)))
        .child(button().p_1().rounded_md().style_with(move |cx, s| if cx[step] >= 3 { s.ring(2.0, rgb(0x2563eb)) } else { s }).child(Text::untranslated("Focus me")))
        .child(rx::icon(IconName::Star))
        // An image (`IMAGE` on the wire).
        .child(div().w_8().h_8().image(craft_ui::image::add(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 128])))
        .child(text(move |cx| Text::data(format!("Step {}", cx[step]))))
        .child(
            column().rounded_lg().overflow_hidden().w_48().h_16().child(div().size_full().paint(move |cx, c, b| {
                let v = cx[step] as f32;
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
        .into()
}

/// Frames Rust writes, with corrupted copies, for `tests/wire.mjs`.
fn wire_corpus() -> Vec<(Vec<u32>, bool)> {
    let mut frames = Vec::new();
    random_edits(3, |words| frames.push(words.to_vec()));
    demo_interactions(|words| frames.push(words.to_vec()));
    {
        let step = HostCell::new(0);
        let s = step.clone();
        let mut app = WebApp::rx(320.0, 400.0, move |cx| every_command(cx, s));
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
    }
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
        bad.splice(end..end, [op::PUSH_CLIP, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        bad[count] += 9;
        out.push(bad);
        // A POP_CLIP first and a PUSH_CLIP last: balanced in count, but the
        // pop closes nothing.
        let mut bad = words.to_vec();
        bad.splice(end..end, [op::PUSH_CLIP, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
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

/// Rows shifted by layout alone, each frame checked: a spacer above them
/// changes height at random, so every row below moves whole (the same size
/// elsewhere, nothing reordered). That damages where each row was and where
/// it is without a unit-by-unit comparison. Fractional pixel scales and
/// fractional shifts included.
#[test]
fn moved_rows_repaint_exactly() {
    for (seed, scale) in [(3u64, 1.0f32), (5, 1.5), (7, 2.25)] {
        // The first item is the spacer, keyed by its height in quarter pixels.
        let order = rx::HostCell::new(core::iter::once(1000u32).chain(0..30).collect::<Vec<_>>());
        let o = order.clone();
        let mut app = WebApp::rx(360.0, 640.0, move |_| {
            column().gap(Axes::BOTH, px(3.0)).p(px(5.5)).child(for_each(move |cx| o.get(cx)).key(|id: &u32| *id).row(|rx::Row { cx, item, .. }| {
                let id = cx[item];
                if id >= 1000 { return rx::row().h(px((id - 1000) as f32 / 4.0)).into(); }
                rx::row().h(px(17.0 + (id % 3) as f32)).px(px(4.0)).bg(rgb(0x306090 + id * 0x050000)).rounded(px(3.0))
                    .child(label(Text::data(format!("Row {id} — moved"))).text_color(rgb(0xffffff)))
                    .into()
            })).into()
        });
        app.set_pixel_scale(scale);
        app.check_frames();
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut now = 0.0;
        for _ in 0..60 {
            // Whole pixels or quarters, up or down.
            let quarters = if rng.below(2) == 0 { rng.below(40) * 4 } else { rng.below(160) };
            order.set(core::iter::once(1000 + quarters as u32).chain(0..30).collect());
            now += 16.0;
            let _ = app.frame(now);
        }
    }
}

/// A long list (docs/history/FAMILIES_UI.md §8, P): rows inserted and removed at its
/// top and middle slide every row below them, which paint moves without
/// visiting them where it can; scrolled between edits, at whole and
/// fractional scales, every frame matches a full repaint.
#[test]
fn long_lists_slide_exactly() {
    for (seed, scale) in [(11u64, 1.0f32), (13, 1.5), (17, 2.0), (19, 2.25)] {
        let order = rx::HostCell::new((0..200u32).collect::<Vec<_>>());
        let o = order.clone();
        let mut app = WebApp::rx(320.0, 480.0, move |_| {
            column().id(Ids::Long).w(px(300.0)).h(px(480.0)).overflow_y_scroll().gap(Axes::BOTH, px(2.0)).p(px(3.5))
                .child(for_each(move |cx| o.get(cx)).key(|id: &u32| *id).row(|rx::Row { cx, item, .. }| {
                    let id = cx[item];
                    rx::row().h(px(17.0 + (id % 4) as f32 * 0.75)).px(px(4.0)).bg(rgb(0x305070 + (id % 50) * 0x030201)).rounded(px(2.0))
                        .child(label(Text::data(format!("Row {id}"))).text_color(rgb(0xffffff)))
                        .into()
                }))
                .into()
        });
        app.set_pixel_scale(scale);
        app.check_frames();
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut now = 0.0;
        let _ = app.frame(now);
        let mut next = 1000u32;
        for step in 0..48 {
            let mut rows = order.peek();
            match rng.below(6) {
                0 | 1 => { rows.insert(0, next); next += 1; }
                2 => { if !rows.is_empty() { rows.remove(0); } }
                3 => { let at = rng.below(rows.len() as u64 + 1) as usize; rows.insert(at, next); next += 1; }
                4 => { if !rows.is_empty() { let at = rng.below(rows.len() as u64) as usize; rows.remove(at); } }
                _ => { rows.splice(0..0, (0..20).map(|k| next + k)); next += 20; }
            }
            order.set(rows);
            if step % 5 == 4 { app.harness().scroll(Ids::Long, if rng.below(3) == 0 { -900.0 } else { 700.0 }); }
            now += 16.0;
            let _ = app.frame(now);
        }
    }
}

/// Demand-driven paint (`docs/history/FRAMEWORK.md` §12): a list six screens long builds
/// the segments of rows near the screen only; scrolling to the bottom in
/// steps builds the others as they come near, and every frame matches a
/// full repaint (rows that waited too long would be missing from it).
#[test]
fn far_rows_paint_when_they_come_near() {
    for scale in [1.0f32, 1.5, 2.25] {
        let mut app = WebApp::rx(300.0, 400.0, |_| {
            column().id(Ids::List).w(px(280.0)).h(px(400.0)).overflow_y_scroll()
                .child(for_each(|_| 0..300u32).key(|i| *i).row(|rx::Row { cx, item, .. }| {
                    let i = cx[item];
                    rx::row().h(px(20.0)).bg(rgb(0x204060 + i * 0x000101)).child(label(Text::data(format!("Row {i}")))).into()
                }))
                .into()
        });
        app.set_pixel_scale(scale);
        app.check_frames();
        let mut now = 0.0;
        let _ = app.frame(now);
        for _ in 0..40 {
            app.harness().scroll(Ids::List, 150.0);
            now += 16.0;
            let _ = app.frame(now);
        }
        for _ in 0..10 {
            app.harness().scroll(Ids::List, -600.0);
            now += 16.0;
            let _ = app.frame(now);
        }
    }
}

/// Local segments (`docs/history/FRAMEWORK.md` §6.4): rows that a taller spacer moves by
/// whole device pixels keep their segments, moved, rather than rebuilding
/// them; every frame still matches a full repaint. A row whose size changed
/// rebuilds its own.
#[test]
fn rows_moved_by_whole_pixels_keep_their_segments() {
    for scale in [1.0f32, 2.0] {
        // The first item is the spacer, keyed by its height in quarter pixels.
        let order = rx::HostCell::new(core::iter::once(1010u32).chain(0..20).collect::<Vec<_>>());
        let tall = rx::HostCell::new(None::<u32>);
        let (o, t) = (order.clone(), tall.clone());
        let mut app = WebApp::rx(360.0, 640.0, move |cx| {
            let tall = cx.derive(move |cx| t.get(cx));
            column().gap(Axes::BOTH, px(3.0)).p(px(4.0)).child(for_each(move |cx| o.get(cx)).key(|id: &u32| *id).row(move |rx::Row { cx, item, .. }| {
                let id = cx[item];
                if id >= 1000 { return rx::row().h(px((id - 1000) as f32 / 4.0)).into(); }
                rx::row().id(Ids::Row(id)).style_with(move |cx, s| if cx[tall] == Some(id) { s.h(px(30.0)) } else { s.h(px(18.0)) }).px(px(4.0)).bg(rgb(0x306090)).rounded(px(3.0))
                    .child(label(Text::data(format!("Row {id}"))).text_color(rgb(0xffffff)))
                    .into()
            })).into()
        });
        app.set_pixel_scale(scale);
        app.check_frames();
        let mut now = 0.0;
        let _ = app.frame(now);
        let _ = app.harness().work();
        // Four whole logical pixels taller: every row moves by whole pixels.
        order.set(core::iter::once(1026u32).chain(0..20).collect());
        now += 16.0;
        let _ = app.frame(now);
        let work = app.harness().work();
        assert!(work.reused >= 20, "scale {scale}: the moved rows keep their segments: {work:?}");
        // A taller row: it rebuilds (its size is part of its segment's key),
        // the rows after it move and keep theirs.
        tall.set(Some(3));
        now += 16.0;
        let _ = app.frame(now);
        let work = app.harness().work();
        // The rows after it are carried whole (`frame::carry`): it and
        // its ancestors are what paints.
        assert!(work.reused >= 15 && work.painted >= 1 && work.painted < work.reused, "scale {scale}: {work:?}");
    }
}

/// A windowed list of template rows: a filter flipped, a sort reversed, a
/// mark and scrolls reuse the mounted rows for other keys (`Cx::rekey_row`).
/// Each frame equals a full repaint, and the rows show, in order, a run of
/// the keys the list holds, each its own value.
#[test]
fn reused_rows_repaint_exactly_and_say_their_keys() {
    let value = |k: u32| ((k * 7) % 10) as i32;
    let cut = HostCell::new(0i32);
    let desc = HostCell::new(false);
    let marked = HostCell::new(Vec::<u32>::new());
    let (c, d, m) = (cut.clone(), desc.clone(), marked.clone());
    let mut app = WebApp::rx(420.0, 600.0, move |cx| {
        let items = cx.keyed::<u32, i32>();
        for k in 0..400u32 { cx.insert(items, k, value(k)); }
        let cut = cx.derive(move |cx| c.get(cx));
        let desc = cx.derive(move |cx| d.get(cx));
        let marked = cx.derive(move |cx| m.get(cx));
        let kept = cx.filter(items, move |cx, v| *v >= cx[cut]);
        let sorted = cx.sort_by(kept, move |cx, v| if cx[desc] { -*v } else { *v });
        let list = for_each_in(sorted).virtualized(24.0).template(cx, move |Template { item, .. }| {
            rx::row().h(px(24.0)).px_2().items_center().border_b_1()
                .style_with(move |cx, s| if cx[marked].contains(&item.key()) { s.bg(rgb(0xfee2e2)) } else if cx[item] % 2 == 0 { s.bg(rgb(0xeff6ff)) } else { s })
                .child(text(move |cx| Text::data(format!("R {}:{}", item.key(), cx[item]))))
                .into()
        }).id(Ids::Long).h(px(560.0));
        column().p_2().child(list).into()
    });
    app.check_frames();
    let mut rng = Rng(0x5eed);
    let mut now = 0.0;
    for step in 0..160 {
        match rng.below(6) {
            0 => cut.set(rng.below(8) as i32),
            1 => desc.update(|d| *d = !*d),
            2 => marked.update(|m| m.push(rng.below(400) as u32)),
            3 => app.wheel(200.0, 300.0, 0.0, rng.below(6000) as f32 - 2000.0, Default::default()),
            _ => app.wheel(200.0, 300.0, 0.0, rng.below(120) as f32 - 60.0, Default::default()),
        }
        now += 16.0;
        app.frame(now);
        // The keys in the list's order: kept by the cut, by value (or its
        // negation), then key.
        let (c, d) = (cut.peek(), desc.peek());
        let mut keys: Vec<u32> = (0..400u32).filter(|&k| value(k) >= c).collect();
        keys.sort_by_key(|&k| (if d { -value(k) } else { value(k) }, k));
        let shown: Vec<String> = app.harness().texts().into_iter().filter(|t| t.starts_with("R ")).collect();
        assert!(!shown.is_empty() || keys.is_empty(), "step {step}: rows show");
        let first: u32 = shown[0][2..].split(':').next().unwrap().parse().unwrap();
        let at = keys.iter().position(|&k| k == first).unwrap_or_else(|| panic!("step {step}: {first} is not in the list"));
        let want: Vec<String> = keys[at..].iter().take(shown.len()).map(|&k| format!("R {k}:{}", value(k))).collect();
        assert_eq!(shown, want, "step {step}: the rows say their keys, in order");
    }
}

/// Pages kept mounted and hidden by style, switched back and forth between
/// frames (the gallery's shell): the page hidden at the end leaves no
/// pixels behind.
#[test]
fn pages_switched_between_frames_repaint_exactly() {
    let page = HostCell::new(0u32);
    let visited = HostCell::new(vec![0u32]);
    let (p, v) = (page.clone(), visited.clone());
    let mut app = WebApp::rx(600.0, 400.0, move |cx| {
        let page = cx.derive(move |cx| p.get(cx));
        let visited = cx.derive(move |cx| v.get(cx));
        let mut content = rx::div();
        for this in 0..3u32 {
            // Mounted when first visited, as the gallery's pages are. A
            // card below others: hidden, its box goes to the page's corner,
            // away from where it showed.
            let shown = rx::show(move |cx| cx[visited].contains(&this)).then(move |Row { cx, .. }| {
                // A container query: columns by the grid's own width (none
                // once hidden), as the gallery's dashboard has.
                let size = cx.bounds_cell();
                let card = rx::div().p_4().rounded_xl().border_1().shadow_sm().bg(rgb(0xffffff)).h(px(200.0 + 40.0 * this as f32))
                    .child(text(move |_| Text::data(format!("Page {this}"))));
                let first = rx::div().p_4().h(px(120.0)).child(text(move |_| Text::data(format!("Head {this}"))));
                let tiles = rx::grid().gap_4().bounds(size).style_with(move |cx, s| s.grid_cols(if cx[size].width > 300.0 { 2 } else { 1 }))
                    .child(rx::div().p_4().h(px(80.0)).rounded_xl().shadow_sm().bg(rgb(0xffffff)).child(text(|_| Text::untranslated("A"))))
                    .child(rx::div().p_4().h(px(80.0)).rounded_xl().shadow_sm().bg(rgb(0xffffff)).child(text(|_| Text::untranslated("B"))));
                rx::div().gap_4().child(first).child(tiles).child(card).into()
            });
            content = content.child(rx::div().style_with(move |cx, s| if cx[page] == this { s } else { s.hidden() }).child(shown));
        }
        rx::row().size_full().bg(rgb(0xf4f4f5)).child(rx::div().w(px(100.0))).child(rx::div().min_h_0().scroll_y().child(content).flex_1()).into()
    });
    app.check_frames();
    app.frame(0.0);
    let mut now = 0.0;
    for seq in [&[1u32][..], &[1, 0, 1], &[2, 0], &[0], &[2, 1, 2], &[0, 0], &[1, 2, 1, 0, 2]] {
        for &to in seq {
            page.set(to);
            visited.update(|v| if !v.contains(&to) { v.push(to) });
            app.harness().advance(0.0);
        }
        now += 16.0;
        app.frame(now);
    }
}

/// A box that both moves and resizes (a count right-aligned in its row,
/// growing and shrinking) carries its children: their old pixels go from
/// where they were.
#[test]
fn moved_and_resized_boxes_repaint_their_children_exactly() {
    let n = HostCell::new(5u32);
    let c = n.clone();
    let mut app = WebApp::rx(500.0, 200.0, move |cx| {
        let n = cx.derive(move |cx| c.get(cx));
        rx::column().p_4().child(
            rx::row().justify_between().items_center().h(px(40.0)).px_3().border_1().rounded_lg()
                .child(text(|_| Text::untranslated("Tickets")))
                .child(rx::div().px_2().child(text(move |cx| Text::data(format!("{} of 10000", cx[n]))))),
        ).into()
    });
    app.check_frames();
    app.frame(0.0);
    let mut now = 0.0;
    for v in [1667u32, 4, 10000, 77, 1, 123456, 9] {
        n.set(v);
        now += 16.0;
        app.frame(now);
    }
}

/// What lies far down a translated box waits by where it shows, not
/// where it is laid out: moved further down, its extent holds its bounds
/// there; moved up into view, it is built.
#[test]
fn far_rows_wait_where_a_transform_shows_them() {
    for by in [400.0, -1000.0] {
        let mut app = WebApp::rx(390.0, 700.0, move |_| {
            column().translate_y(by)
                .child(column().h(px(1600.0)))
                .child(text(|_| Text::untranslated("Far")))
                .into()
        });
        app.check_frames();
        app.frame(0.0);
    }
}
