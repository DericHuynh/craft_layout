//! Sheet row 78, "Give embedded targets a realistic rendering path": an
//! updating touch screen drawn by the software renderer (`craft_ui::render::soft`)
//! a line at a time into a one-line buffer, within a small memory budget.

use craft_ui::rx::components::Button;
use craft_ui::prelude::*;
use craft_ui::render::soft::{self, Glyphs, rgb565};
use craft_ui::web::WebApp;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, Ordering};

struct Counting;
static LIVE: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicIsize = AtomicIsize::new(0);
thread_local! {
    /// Only the drawing thread counts: the test harness's and any pool
    /// threads' allocations are not the renderer's.
    static COUNTED: Cell<bool> = const { Cell::new(false) };
}
fn counted() -> bool { COUNTED.try_with(Cell::get).unwrap_or(false) }
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if counted() {
            let now = LIVE.fetch_add(layout.size() as isize, Ordering::Relaxed) + layout.size() as isize;
            PEAK.fetch_max(now, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if counted() { LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed); }
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static A: Counting = Counting;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Header, Plus, Count }
impl Names<kind::Id> for Ids {}

/// The display, as RGB565 rows a driver would push (kept here only to
/// check them).
fn draw(web: &mut WebApp, glyphs: &mut Glyphs) -> (Vec<Vec<u16>>, isize) {
    let scene = web.harness().paint();
    let background = web.harness().background();
    let mut line = vec![background; 320];
    let mut rows = Vec::with_capacity(240);
    for _ in 0..240 { rows.push(vec![0u16; 320]); }
    let mut outline = |font: u32, glyph: u32| -> Rc<[f32]> { Rc::from(web.glyph_outline(font, glyph).to_vec()) };
    let before = LIVE.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);
    COUNTED.with(|c| c.set(true));
    soft::render_lines(&scene, 320, 240, background, glyphs, &mut outline, &mut line, |y, pixels| {
        for (out, p) in rows[y].iter_mut().zip(pixels) { *out = rgb565(*p); }
    });
    COUNTED.with(|c| c.set(false));
    (rows, PEAK.load(Ordering::Relaxed) - before)
}

#[test]
fn row78_a_touch_screen_drawn_line_by_line_within_budget() {
    let mut web = WebApp::rx(320.0, 240.0, |cx| {
        let count = cx.input(0u32);
        column().size_full()
            .child(row().id(Ids::Header).h(px(40.0)).bg(rgb(0x1e3a8a)).px(px(12.0)).items_center().child(label(Text::untranslated("Thermostat")).text_color(rgb(0xffffff))))
            .child(column().p(px(16.0)).gap_3()
                .child(text(move |cx| Text::data(format!("Setpoint {} C", 18 + cx[count]))).id(Ids::Count).text_xl())
                .child(Button::new(Text::untranslated("+")).primary().id(Ids::Plus).w(px(80.0)).on_click(move |cx| cx[count] += 1)))
            .into()
    });
    web.frame(0.0);
    let mut glyphs = Glyphs::new();
    let (first, peak) = draw(&mut web, &mut glyphs);
    assert!(peak < 96 * 1024, "drawing the screen took {peak} bytes besides the one-line buffer (glyph records included)");
    let header = web.harness().bounds(Ids::Header);
    assert_eq!(first[(header.y + 20.0) as usize][300], rgb565(rgb(0x1e3a8a).into()), "the header bar");
    let plus = web.harness().bounds(Ids::Plus);
    let primary = craft_ui::theme::Theme::light().color(craft_ui::theme::ColorToken::Primary);
    assert_eq!(first[(plus.y + 4.0) as usize][(plus.x + 6.0) as usize], rgb565(primary), "the button's fill");
    let count = web.harness().bounds(Ids::Count);
    let ink = |rows: &Vec<Vec<u16>>| (count.y as usize..count.bottom() as usize).flat_map(|y| rows[y][count.x as usize..count.right() as usize].iter().copied().collect::<Vec<_>>()).filter(|p| *p < 0x4000).count();
    assert!(ink(&first) > 40, "the setpoint's text is drawn");
    let white_on_header = (header.y as usize..header.bottom() as usize).flat_map(|y| first[y][..160].to_vec()).filter(|p| *p == 0xffff).count();
    assert!(white_on_header > 20, "the header's white title is drawn");
    // A tap updates the screen; it is drawn again, line by line.
    web.harness().click(Ids::Plus);
    web.frame(16.0);
    let first_peak = peak;
    let (second, peak) = draw(&mut web, &mut glyphs);
    // Only the new digit's glyph record is built: the rest are reused.
    assert!(peak <= first_peak, "a redraw costs no more than the first draw: {peak} vs {first_peak} bytes");
    let changed = (count.y as usize..count.bottom() as usize).any(|y| first[y] != second[y]);
    assert!(changed, "the new setpoint shows");
    assert_eq!(web.harness().text(Ids::Count), "Setpoint 19 C");
}
