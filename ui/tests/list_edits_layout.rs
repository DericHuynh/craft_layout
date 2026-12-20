//! Rows close up when a row leaves a long list. A stack of 32 or more
//! children keeps them in runs that shift together, and the walk stops at
//! the first child that moved as the rest would (`WalkStep::Rest`); a
//! removed or moved row left no change of its own behind, so the rows
//! after it kept their places, leaving a gap. Found by the layout check
//! (`CRAFT_SCENE_STYLE=check`: incremental layout equals a fresh one).

use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::web::WebApp;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: u64) -> u64 { self.next() % n }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Long, Row(u32) }
impl Names<kind::Id> for Ids {}

fn list(order: &rx::HostCell<Vec<u32>>, gap: f32) -> WebApp {
    let o = order.clone();
    WebApp::rx(320.0, 480.0, move |_| {
        column().id(Ids::Long).w(px(300.0)).h(px(480.0)).overflow_y_scroll().gap(Axes::BOTH, px(gap)).p(px(3.5))
            .child(for_each(move |cx| o.get(cx)).key(|id: &u32| *id).row(|rx::Row { cx, item, .. }| {
                let id = cx[item];
                rx::row().id(Ids::Row(id)).h(px(17.0 + (id % 4) as f32 * 0.75)).into()
            }))
            .into()
    })
}

/// Consecutive rows touch, but for the gap.
fn contiguous(app: &mut WebApp, rows: &[u32], gap: f32) -> Result<(), String> {
    let h = app.harness();
    for w in rows.windows(2) {
        let (a, b) = (h.bounds(Ids::Row(w[0])), h.bounds(Ids::Row(w[1])));
        let between = b.y - (a.y + a.height);
        if (between - gap).abs() >= 0.75 { return Err(format!("{between} between rows {} ({a:?}) and {} ({b:?})", w[0], w[1])); }
    }
    Ok(())
}

#[test]
fn a_row_removed_from_the_middle_closes_up() {
    for n in [30u32, 40, 100, 300] {
        for scale in [1.0f32, 1.5] {
            let order = rx::HostCell::new((0..n).collect::<Vec<_>>());
            let mut app = list(&order, 2.0);
            app.set_pixel_scale(scale);
            let _ = app.frame(0.0);
            let mut rows = order.peek();
            rows.remove(n as usize / 2);
            order.set(rows.clone());
            let _ = app.frame(16.0);
            contiguous(&mut app, &rows, 2.0).unwrap_or_else(|e| panic!("{n} rows at {scale}: {e}"));
        }
    }
}

#[test]
fn rows_removed_at_two_places_close_up() {
    let order = rx::HostCell::new((0..120u32).collect::<Vec<_>>());
    let mut app = list(&order, 2.0);
    let _ = app.frame(0.0);
    let mut rows = order.peek();
    // A row whose text changed above, two removed below it, one frame.
    rows.remove(80);
    rows.remove(20);
    order.set(rows.clone());
    let _ = app.frame(16.0);
    contiguous(&mut app, &rows, 2.0).unwrap();
}

#[test]
fn rows_stay_contiguous_through_random_edits() {
    for (seed, scale) in [(11u64, 1.0f32), (13, 1.5), (17, 2.0), (19, 2.25)] {
        let order = rx::HostCell::new((0..200u32).collect::<Vec<_>>());
        let mut app = list(&order, 2.0);
        app.set_pixel_scale(scale);
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut now = 0.0;
        let _ = app.frame(now);
        let mut next = 1000u32;
        for step in 0..60 {
            let mut rows = order.peek();
            match rng.below(7) {
                0 | 1 => { rows.insert(0, next); next += 1; }
                2 => { if !rows.is_empty() { rows.remove(0); } }
                3 => { let at = rng.below(rows.len() as u64 + 1) as usize; rows.insert(at, next); next += 1; }
                4 => { if !rows.is_empty() { let at = rng.below(rows.len() as u64) as usize; rows.remove(at); } }
                5 => { let (a, b) = (rng.below(rows.len() as u64) as usize, rng.below(rows.len() as u64) as usize); rows.swap(a, b); }
                _ => { rows.splice(0..0, (0..20).map(|k| next + k)); next += 20; }
            }
            order.set(rows.clone());
            if step % 5 == 4 { app.harness().scroll(Ids::Long, if rng.below(3) == 0 { -900.0 } else { 700.0 }); }
            now += 16.0;
            let _ = app.frame(now);
            contiguous(&mut app, &rows, 2.0).unwrap_or_else(|e| panic!("seed {seed} step {step}: {e}"));
        }
    }
}
