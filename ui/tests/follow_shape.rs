//! Text that follows its element's outline (`Styled::follow_shape`,
//! `GEOMETRY.md` §6). Every frame is checked against a full repaint.

use craft_ui::prelude::*;
use craft_ui::web::WebApp;

const WORDS: &str = "Text that follows a shape takes each line's width from the band of the shape it sits in, so a round badge reads as a round block of words.";

fn ink(shaped: bool) -> (Bounds, Bounds) {
    let mut app = WebApp::rx(400.0, 400.0, move |_| {
        let el = label(craft_ui::rx::Text::data(WORDS)).w(px(240.0)).h(px(240.0)).p(px(8.0)).rounded_full().bg(rgb(0xfde68a));
        column().child(if shaped { el.follow_shape() } else { el }).into()
    });
    app.check_frames();
    app.frame(0.0);
    let inks = app.harness().text_inks();
    let (_, ink) = inks.into_iter().find(|(t, _)| t == WORDS).expect("the text");
    (ink, Bounds::new(0.0, 0.0, 240.0, 240.0))
}

#[test]
fn text_in_a_round_element_takes_the_rounds_rows() {
    let (plain, _) = ink(false);
    let (shaped, circle) = ink(true);
    assert!(shaped.height > plain.height, "narrower rows take more of them: {} vs {}", shaped.height, plain.height);
    // The first row sits inside the circle's top band: its ink starts in.
    assert!(shaped.x >= circle.x + 8.0 - 0.01 && shaped.right() <= circle.right() - 8.0 + 0.01, "{shaped:?}");
}

const SALE: &str = "Summer sale: half price";

/// `follow_shape_center`: a round sticker's words sit centred down the
/// circle, where `follow_shape` starts them at its top and leaves its lower
/// rows empty. (Centring never fits more text: a later start only moves
/// lines down.)
#[test]
fn a_round_stickers_words_are_centred_inside_it() {
    let sticker = |centred: bool| {
        let mut app = WebApp::rx(300.0, 300.0, move |_| {
            let el = label(craft_ui::rx::Text::data(SALE)).w(px(140.0)).h(px(140.0)).p(px(4.0)).rounded_full().text_center().bg(rgb(0xdc2626)).text_color(rgb(0xffffff));
            column().p(px(16.0)).child(if centred { el.follow_shape_center() } else { el.follow_shape() }).into()
        });
        app.check_frames();
        app.frame(0.0);
        let inks = app.harness().text_inks();
        inks.into_iter().find(|(t, _)| t == SALE).expect("the text").1
    };
    let (top, centred) = (sticker(false), sticker(true));
    let circle = (16.0f32, 16.0f32, 156.0f32, 156.0f32);
    let balance = |ink: Bounds| (ink.y - circle.1) - (circle.3 - ink.bottom());
    assert!(balance(top) < -40.0, "from the top it leaves the lower rows empty: {top:?}");
    assert!(centred.y >= circle.1 && centred.bottom() <= circle.3, "centred, it stays inside: {centred:?}");
    assert!(balance(centred).abs() <= 20.0 + 1e-3, "centred to within a line: {centred:?}");
}

const LONG: &str = "Summer sale: everything half price this weekend only, in every store";

/// Text too long for its shape: with `text_ellipsis` it ends on the shape's
/// last row, cut with an ellipsis, where without it the text runs past.
#[test]
fn text_too_long_for_its_shape_ends_inside_it_with_an_ellipsis() {
    let ink = |cut: bool| {
        let mut app = WebApp::rx(300.0, 300.0, move |_| {
            let el = label(craft_ui::rx::Text::data(LONG)).w(px(120.0)).h(px(120.0)).p(px(4.0)).rounded_full().text_center().follow_shape_center().bg(rgb(0xdc2626)).text_color(rgb(0xffffff));
            column().p(px(16.0)).child(if cut { el.text_ellipsis() } else { el }).into()
        });
        app.check_frames();
        app.frame(0.0);
        let inks = app.harness().text_inks();
        inks.into_iter().find(|(t, _)| t == LONG).expect("the text").1
    };
    let (open, cut) = (ink(false), ink(true));
    let (top, bottom) = (16.0f32, 136.0f32);
    assert!(open.bottom() > bottom, "uncut, it runs past the circle: {open:?}");
    assert!(cut.y >= top && cut.bottom() <= bottom, "cut, it ends inside: {cut:?}");
    assert!(cut.height > 20.0, "more than one line shows: {cut:?}");
}
