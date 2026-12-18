//! What a wheel turn or a finger scrolls. The wheel scrolls what is under
//! the pointer now (`events::wheel`): an inner scroll container moved by
//! its outer one takes the wheel where it is, not where it was, however
//! many turns come between frames. A finger pans what it went down on, to
//! the end of the pan and its fling, while the content (and whatever
//! scrolls in it) moves under it. Each test drives a page against a model
//! of its three offsets.
use craft_ui::prelude::*;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Outer, Inner, InnerContent, Second, SecondContent }
impl Names<kind::Id> for Ids {}

const VIEW: f32 = 400.0;
const OUTER_MAX: f32 = 300.0 + 100.0 + 100.0 + 2000.0 - VIEW;
const INNER_MAX: f32 = 1000.0 - 100.0;

/// An outer scroller holding, 300 px down, two inner ones stacked.
fn page() -> WebApp {
    // Rows of text in every part: what the pointer is over is a row, and
    // its scroll container an ancestor.
    let mut web = WebApp::rx(400.0, VIEW, move |_| column().id(Ids::Outer).h(px(VIEW)).overflow_y_scroll()
        .child(rows(12, "above"))
        .child(column().id(Ids::Inner).h(px(100.0)).overflow_y_scroll().child(rows(40, "inner").id(Ids::InnerContent)))
        .child(column().id(Ids::Second).h(px(100.0)).overflow_y_scroll().child(rows(40, "second").id(Ids::SecondContent)))
        .child(rows(80, "below"))
        .into());
    web.frame(0.0);
    web
}

#[view]
fn rows(n: u32, tag: &'static str) -> craft_ui::rx::Element {
    column().children((0..n).map(move |i| column().h(px(25.0)).px_2().child(Text::data(format!("{tag} {i}")))))
}

/// The offsets: outer, inner, second.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Model([f32; 3]);

impl Model {
    /// A turn by `dy` with the pointer at `y`: the innermost container
    /// under the pointer that can move takes it.
    fn turn(&mut self, y: f32, dy: f32) {
        let o = self.0[0];
        for (i, top) in [(1, 300.0 - o), (2, 400.0 - o)] {
            if y >= top && y < top + 100.0 {
                let next = (self.0[i] + dy).clamp(0.0, INNER_MAX);
                if next != self.0[i] { self.0[i] = next; return; }
            }
        }
        self.0[0] = (o + dy).clamp(0.0, OUTER_MAX);
    }
}

fn offsets(web: &mut WebApp) -> Model {
    let h = web.harness();
    let (inner, second) = (h.bounds(Ids::Inner).y, h.bounds(Ids::Second).y);
    Model([300.0 - inner, inner - h.bounds(Ids::InnerContent).y, second - h.bounds(Ids::SecondContent).y])
}

/// Turns `(y, dy)`, a frame after every `per_frame` of them; the page
/// against the model at each frame.
fn drive(turns: &[(f32, f32)], per_frame: usize, what: &str) {
    let mut web = page();
    let mut model = Model([0.0; 3]);
    let mut t = 16.0;
    for (i, &(y, dy)) in turns.iter().enumerate() {
        web.wheel(200.0, y, 0.0, dy, Modifiers::default());
        model.turn(y, dy);
        if (i + 1) % per_frame == 0 || i + 1 == turns.len() {
            web.frame(t);
            t += 16.0;
            assert_eq!(offsets(&mut web), model, "{what}, {per_frame} turns a frame, after turn {i}");
        }
    }
}

#[test]
fn scrolling_down_toward_an_inner_scroller() {
    // The pointer above the inner scroller; the outer brings it up under
    // the pointer, which then scrolls it to its end, then the outer again.
    let turns = vec![(100.0, 40.0); 60];
    for per_frame in [1, 3, 8] { drive(&turns, per_frame, "down"); }
}

#[test]
fn scrolling_up_toward_an_inner_scroller() {
    let mut turns = vec![(350.0, 100.0); 30];
    turns.extend(vec![(350.0, -40.0); 80]);
    for per_frame in [1, 3, 8] { drive(&turns, per_frame, "up"); }
}

#[test]
fn stacked_scrollers_take_the_wheel_only_under_the_pointer() {
    let mut s = 0x9e3779b97f4a7c15u64;
    let mut next = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s };
    let turns: Vec<(f32, f32)> = (0..300).map(|_| ((next() % 400) as f32, [-120.0, -35.0, 35.0, 120.0][(next() % 4) as usize])).collect();
    for per_frame in [1, 2, 5, 13] { drive(&turns, per_frame, "random"); }
}

/// A pan: down at `(200, from)`, moved to `to` in `steps`, a frame after
/// each move, then lifted (`fling`: fast enough to coast). The model after.
fn pan(web: &mut WebApp, from: f32, to: f32, steps: usize, t: &mut f64) {
    web.touch(1, 200.0, from, *t);
    for step in 1..=steps {
        *t += 16.0;
        web.touch(0, 200.0, from + (to - from) * step as f32 / steps as f32, *t);
        web.frame(*t);
    }
    web.touch(2, 200.0, to, *t + 1.0);
}

#[test]
fn a_finger_pans_the_page_past_where_an_inner_scroller_was() {
    // Down above the inner scroller (on the rows above it), the finger
    // moves up 250 px: the page follows it, and the inner scroller, which
    // comes up through the point where the finger went down, stays.
    let mut web = page();
    let mut t = 0.0;
    pan(&mut web, 280.0, 30.0, 25, &mut t);
    assert_eq!(offsets(&mut web).0, [250.0, 0.0, 0.0], "the page moved with the finger, nothing else");
    // Then a quick flick in the same place, after which it coasts.
    let mut web = page();
    let mut t = 0.0;
    pan(&mut web, 280.0, 130.0, 3, &mut t);
    for _ in 0..60 { t += 16.0; web.frame(t); }
    let m = offsets(&mut web).0;
    assert!(m[0] > 150.0, "the page coasted on: {m:?}");
    assert_eq!((m[1], m[2]), (0.0, 0.0), "the scrollers passing under the finger's start stay: {m:?}");
}

#[test]
fn a_finger_pans_the_page_up_past_stacked_scrollers() {
    // The page scrolled down first, so both inner scrollers are above the
    // window; the finger, below where they come, drags down: they come
    // down through its starting point and stay.
    let mut web = page();
    let mut t = 16.0;
    // Each inner scroller part way down its content (so it could scroll
    // up), then the page scrolled down past both.
    web.wheel(200.0, 350.0, 0.0, 500.0, Modifiers::default());
    web.wheel(200.0, 50.0, 0.0, 100.0, Modifiers::default());
    web.wheel(200.0, 350.0, 0.0, 500.0, Modifiers::default());
    web.wheel(200.0, 50.0, 0.0, 500.0, Modifiers::default());
    web.frame(t);
    assert_eq!(offsets(&mut web).0, [600.0, 500.0, 500.0]);
    pan(&mut web, 20.0, 380.0, 30, &mut t);
    assert_eq!(offsets(&mut web).0, [240.0, 500.0, 500.0], "the page moved down with the finger, the scrollers did not");
}

#[test]
fn a_finger_on_an_inner_scroller_pans_it() {
    // Down on the inner scroller: it scrolls, not the page.
    let mut web = page();
    let mut t = 0.0;
    pan(&mut web, 350.0, 250.0, 10, &mut t);
    assert_eq!(offsets(&mut web).0, [0.0, 100.0, 0.0]);
}
