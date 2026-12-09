//! Elements styled alike share one computed style (the graph interns
//! styles). An edit to one is a new style for that one alone: the others
//! keep theirs, in layout and in paint, and what each derives from its
//! style (concentric corners) stays its own.

use craft_ui::render::PaintOp;
use craft_ui::prelude::*;
use craft_ui::web::WebApp;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { A, B, C, CardA, CardB, ImageA, ImageB }
impl Names<kind::Id> for Ids {}

/// How many distinct styles the live elements hold (the census's count).
fn distinct_styles() -> usize {
    let census = craft_ui::__element_census().expect("an app is mounted");
    let line = census.lines().find(|l| l.contains("distinct styles:")).expect("the census counts styles");
    line.rsplit(':').next().unwrap().trim().parse().unwrap()
}

/// A box like its siblings: the same width, height and color.
fn boxed<'b>(id: Ids) -> craft_ui::rx::Element<'b> {
    column().id(id).w(px(50.0)).h(px(20.0)).bg(rgb(0x336699))
}

/// The background `id` is painted with (as written out).
fn painted_color(app: &mut Harness, id: Ids) -> String {
    let b = app.bounds(id);
    app.paint().ops.iter().find_map(|op| match op {
        PaintOp::Quad { bounds, background: Some(bg), .. } if (bounds.x - b.x).abs() < 0.01 && (bounds.y - b.y).abs() < 0.01 && (bounds.width - b.width).abs() < 0.01 && (bounds.height - b.height).abs() < 0.01 => Some(format!("{bg:?}")),
        _ => None,
    }).expect("a painted quad")
}

/// One of three alike boxes restyled (a reactive height and color): it
/// alone changes, and back as it was, it is alike again.
#[test]
fn an_edit_to_one_of_alike_elements_is_its_own() {
    let tall = HostCell::new(false);
    let t = tall.clone();
    let mut app = Harness::rx(300.0, 300.0, move |_| {
        column()
            .child(boxed(Ids::A).style_with(move |cx, s| if t.get(cx) { s.h(px(40.0)).bg(rgb(0xcc0000)) } else { s }))
            .child(boxed(Ids::B))
            .child(boxed(Ids::C))
            .into()
    });
    let before = distinct_styles();
    let color = painted_color(&mut app, Ids::B);
    for id in [Ids::A, Ids::B, Ids::C] { assert_eq!(app.bounds(id).height, 20.0, "{id:?}"); }
    assert_eq!(painted_color(&mut app, Ids::A), color);

    tall.set(true);
    assert_eq!(app.bounds(Ids::A).height, 40.0, "the edited box");
    assert_ne!(painted_color(&mut app, Ids::A), color, "the edited box's color");
    for id in [Ids::B, Ids::C] {
        assert_eq!(app.bounds(id).height, 20.0, "{id:?} keeps its height");
        assert_eq!(painted_color(&mut app, id), color, "{id:?} keeps its color");
    }
    assert_eq!(distinct_styles(), before + 1, "the edited box alone has a style of its own");

    tall.set(false);
    for id in [Ids::A, Ids::B, Ids::C] {
        assert_eq!(app.bounds(id).height, 20.0, "{id:?}");
        assert_eq!(painted_color(&mut app, id), color, "{id:?}");
    }
    assert_eq!(distinct_styles(), before, "alike again, shared again");
}

/// A state style (`when`) on one of three alike boxes: the others, with
/// the same style, stay as they were.
#[test]
fn a_state_on_one_of_alike_elements_is_its_own() {
    let checked = HostCell::new(false);
    let c = checked.clone();
    let app = Harness::rx(300.0, 300.0, move |_| {
        let alike = |id| boxed(id).when(State::Checked, |s| s.h(px(30.0)));
        column()
            .child(alike(Ids::A).checked(move |cx| c.get(cx)))
            .child(alike(Ids::B))
            .child(alike(Ids::C))
            .into()
    });
    checked.set(true);
    assert_eq!(app.bounds(Ids::A).height, 30.0);
    assert_eq!(app.bounds(Ids::B).height, 20.0);
    assert_eq!(app.bounds(Ids::C).height, 20.0);
    checked.set(false);
    for id in [Ids::A, Ids::B, Ids::C] { assert_eq!(app.bounds(id).height, 20.0, "{id:?}"); }
}

/// The corner radii `id`'s background is painted with.
fn painted_radii(app: &mut WebApp, id: Ids) -> [f32; 4] {
    let b = app.harness().bounds(id);
    let scene = app.harness().paint();
    scene.ops.iter().find_map(|op| match op {
        PaintOp::Quad { bounds, radius, background: Some(_), .. } if (bounds.x - b.x).abs() < 0.01 && (bounds.y - b.y).abs() < 0.01 && (bounds.width - b.width).abs() < 0.01 => Some(*radius),
        _ => None,
    }).expect("a painted quad")
}

/// Two alike images under cards with different padding: each follows its
/// own card's corners, though both hold one style; then one card changes.
#[test]
fn alike_concentric_elements_keep_their_own_corners() {
    let padding = HostCell::new(8.0f32);
    let p = padding.clone();
    let mut app = WebApp::rx(500.0, 300.0, move |_| {
        let image = |id| column().id(id).size_full().bg(rgb(0x3366ff)).rounded_concentric();
        row()
            .child(column().id(Ids::CardA).w(px(200.0)).h(px(120.0)).rounded(px(24.0)).style_with(move |cx, s| s.p(px(p.get(cx)))).child(image(Ids::ImageA)))
            .child(column().id(Ids::CardB).w(px(200.0)).h(px(120.0)).rounded(px(24.0)).p(px(4.0)).child(image(Ids::ImageB)))
            .into()
    });
    app.check_frames();
    app.frame(0.0);
    assert_eq!(painted_radii(&mut app, Ids::ImageA), [16.0; 4]);
    assert_eq!(painted_radii(&mut app, Ids::ImageB), [20.0; 4]);
    padding.set(12.0);
    app.frame(16.0);
    assert_eq!(painted_radii(&mut app, Ids::ImageA), [12.0; 4], "its card's padding changed");
    assert_eq!(painted_radii(&mut app, Ids::ImageB), [20.0; 4], "the other keeps its corners");
}
