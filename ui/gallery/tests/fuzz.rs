//! Random input on every page, each frame checked against a full repaint,
//! with compositing off and on: clicks, drags, wheel scrolls, keys and
//! typing at random places, from a fixed seed.
//!
//! `FUZZ_SEED=<n>` picks another seed; `FUZZ_STEPS=<n>` sets the events a
//! page gets (a long run: `FUZZ_STEPS=5000`). A failure names the seed,
//! the page and the events that led to it.

use craft_ui::events::{Key, Modifiers, MouseButton};
use craft_ui::web::WebApp;
use craft_ui_gallery::app as gallery;

const WIDTH: f32 = 1280.0;
const HEIGHT: f32 = 820.0;

/// xorshift64*: small, and the same everywhere.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: u64) -> u64 { self.next() % n }
    fn unit(&mut self) -> f32 { (self.next() >> 40) as f32 / (1u64 << 24) as f32 }
    fn point(&mut self) -> (f32, f32) { (self.unit() * WIDTH, self.unit() * HEIGHT) }
}

const KEYS: [Key; 14] = [Key::Tab, Key::Enter, Key::Escape, Key::Space, Key::Left, Key::Right, Key::Up, Key::Down, Key::Home, Key::End, Key::PageDown, Key::PageUp, Key::Backspace, Key::Delete];
const WORDS: [&str; 4] = ["a", "fuzz", "12", "Grace"];

/// One random event, sent; what it was, for the failure's account.
fn event(app: &mut WebApp, rng: &mut Rng) -> String {
    let none = Modifiers::default();
    match rng.below(10) {
        0..=2 => {
            let (x, y) = rng.point();
            app.pointer_move(x, y, none);
            app.pointer_down(x, y, MouseButton::Left, none);
            app.pointer_up(x, y, MouseButton::Left, none);
            format!("click {x:.0},{y:.0}")
        }
        3 => {
            let (x, y) = rng.point();
            app.pointer_move(x, y, none);
            format!("move {x:.0},{y:.0}")
        }
        4 => {
            let (x, y) = rng.point();
            let (dx, dy) = ((rng.unit() - 0.5) * 120.0, (rng.unit() - 0.5) * 120.0);
            app.pointer_move(x, y, none);
            app.pointer_down(x, y, MouseButton::Left, none);
            for k in 1..=4 {
                let t = k as f32 / 4.0;
                app.pointer_move(x + dx * t, y + dy * t, none);
            }
            app.pointer_up(x + dx, y + dy, MouseButton::Left, none);
            format!("drag {x:.0},{y:.0} by {dx:.0},{dy:.0}")
        }
        5 => {
            let (x, y) = rng.point();
            let dy = (rng.unit() - 0.3) * 400.0;
            app.wheel(x, y, 0.0, dy, none);
            format!("wheel {x:.0},{y:.0} by {dy:.0}")
        }
        6..=8 => {
            let key = KEYS[rng.below(KEYS.len() as u64) as usize].clone();
            let shift = rng.below(4) == 0;
            app.key_down(key.clone(), Modifiers { shift, ..none });
            format!("key {key:?}{}", if shift { " shift" } else { "" })
        }
        _ => {
            let word = WORDS[rng.below(WORDS.len() as u64) as usize];
            app.type_text(word);
            format!("type {word:?}")
        }
    }
}

/// `steps` random events on `page`, on a fresh app, from its own seed (the
/// run's `seed` mixed with the page's index). `flashes`: update flashes on
/// for the window, and the checker also checks that they cover every pixel
/// that changed.
fn fuzz_page(seed: u64, steps: usize, composited: bool, flashes: bool, page: craft_ui_gallery::Page) {
    craft_ui::debug::set_compositing(composited);
    craft_ui::debug::set_flash_updates(flashes);
    let mut app = WebApp::rx(WIDTH, HEIGHT, gallery);
    app.check_frames();
    app.frame(0.0);
    let index = craft_ui_gallery::Page::ALL.iter().position(|&p| p == page).unwrap() as u64;
    let mut rng = Rng((seed ^ (index + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)).max(1));
    let mut now = 0.0;
    let mut trail: Vec<String> = Vec::new();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // Escape first: a menu or dialog left open would hide the nav.
        app.key_down(Key::Escape, Modifiers::default());
        app.harness().click(page);
        for _ in 0..steps {
            trail.push(event(&mut app, &mut rng));
            // Now and then time passes: animations run and land.
            let ms = if rng.below(4) == 0 { 400.0 } else { 16.0 };
            now += ms;
            app.harness().advance(ms);
            app.frame(now);
            craft_ui::debug::take_updates();
        }
    }));
    craft_ui::debug::set_compositing(false);
    craft_ui::debug::set_flash_updates(false);
    if let Err(cause) = result {
        let cause = cause.downcast_ref::<String>().cloned().or_else(|| cause.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
        let last: Vec<_> = trail.iter().rev().take(12).rev().cloned().collect();
        panic!("seed {seed}, page {page:?}, compositing {composited}, flashes {flashes}, after {} events (last: {last:?}): {cause}", trail.len());
    }
}

fn settings() -> (u64, usize) {
    let var = |name: &str| std::env::var(name).ok().and_then(|v| v.parse().ok());
    (var("FUZZ_SEED").unwrap_or(0x5eed_c0de), var("FUZZ_STEPS").map_or(60, |n: u64| n as usize))
}

/// A module of one test per page, so the pages run in parallel:
/// `run` gives the seed and steps, then compositing and flashes.
macro_rules! every_page {
    ($(#[$doc:meta])* $name:ident, $run:expr, $composited:expr, $flashes:expr) => {
        $(#[$doc])*
        mod $name {
            use craft_ui_gallery::Page;
            fn page(page: Page) {
                let (seed, steps): (u64, usize) = $run;
                super::fuzz_page(seed, steps, $composited, $flashes, page);
            }
            #[test] fn dashboard() { page(Page::Dashboard) }
            #[test] fn tasks() { page(Page::Tasks) }
            #[test] fn notebook() { page(Page::Notebook) }
            #[test] fn design() { page(Page::Design) }
            #[test] fn controls() { page(Page::Controls) }
            #[test] fn data() { page(Page::Data) }
            #[test] fn reactive() { page(Page::Reactive) }
            #[test] fn overlays() { page(Page::Overlays) }
            #[test] fn lists() { page(Page::Lists) }
            #[test] fn secure() { page(Page::Secure) }
            #[test] fn series() { page(Page::Series) }
            #[test] fn patterns() { page(Page::Patterns) }
            #[test] fn grid() { page(Page::Grid) }
            #[test] fn workspace() { page(Page::Workspace) }
            #[test] fn tiles() { page(Page::Tiles) }
            #[test] fn files() { page(Page::Files) }
            #[test] fn pickers() { page(Page::Pickers) }
            #[test] fn rich() { page(Page::Rich) }
            #[test] fn tests() { page(Page::Tests) }
            #[test]
            fn covers_every_page() { assert_eq!(Page::ALL.len(), 19, "add the new page's test above"); }
        }
    };
}

every_page!(
    /// Random input on every page matches a full repaint.
    random_input_matches_a_full_repaint, super::settings(), false, false);

every_page!(
    /// The same, composited.
    random_input_matches_a_full_repaint_composited,
    { let (seed, steps) = super::settings(); (seed ^ 0x9e37_79b9_7f4a_7c15, steps) }, true, false);

every_page!(
    /// Update flashes cover every repaint: under the same random input,
    /// every canvas pixel a frame changes lies under a flash it recorded.
    update_flashes_cover_every_change,
    { let (seed, steps) = super::settings(); (seed ^ 0xf1a5, steps) }, false, true);

every_page!(
    /// Seed 1 (200 events a page) once moved a subtree by a pixel less one
    /// layout unit, which was taken for a whole-pixel carry (`whole_px`).
    /// It ran the pages in one sequence then; each page now has its own
    /// seed, so the events differ from that run.
    seed_that_found_a_bug_1, (1, 200), false, false);

every_page!(
    /// Seed 2, composited (200 events a page), once gave a scroll container
    /// in a scrolled page its own layer without damaging the page's layer
    /// where it had painted. As with seed 1, the events now differ from
    /// that run.
    seed_that_found_a_bug_2, (2 ^ 0x9e37_79b9_7f4a_7c15, 200), true, false);
