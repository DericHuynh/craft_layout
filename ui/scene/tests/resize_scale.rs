//! A moving pane's unchanged children may need different snapped rectangles.
use craft_flat::declare::{Arrange, Axis, ChildrenLayout, Factor, LayoutParams, Lu, PixelScale, Size, Xy};
use craft_scene::{El, Grammar, Lent, ROOT, Scene};

struct Panels;

impl Grammar for Panels {
    type Style = LayoutParams;
    type Content = ();
    type Inherited = ();

    fn shifts(&self) -> bool { true }
    fn step(&self, _: &(), _: &LayoutParams) {}
    fn params<'a>(&self, style: &'a LayoutParams, _: Option<&()>, _: &'a ()) -> Lent<'a> {
        Lent::Borrowed(style)
    }
    fn measure(&self, _: &(), _: &(), _: Option<Lu>) -> Xy<Lu> {
        unreachable!("no text to measure")
    }
}

fn row(width: f64) -> LayoutParams {
    let mut style = LayoutParams::DEFAULT;
    style.rules.size = Xy::new(Size::Pixels(Lu::from_px(width)), Size::Pixels(Lu::px(48)));
    style.layout.arrangement = ChildrenLayout::Sequence {
        arrange: Arrange::Start, axis: Axis::X, spacing: Lu::ZERO, lines: None,
    };
    style
}

fn panels(scale: f64, width: f64, count: usize) -> (Scene<Panels>, El) {
    let mut scene = Scene::new(Panels, row(1024.), (), Xy::new(Lu::px(1024), Lu::px(48)));
    scene.set_scale(Some(PixelScale::new(Factor::from_f64(scale)).unwrap()));
    // Keep the resize local to a fixed-size ancestor, as in a dock.
    let dock = scene.add(ROOT, row(1024.), None);
    let sidebar = scene.add(dock, row(width), None);
    for _ in 0..count {
        let pane = scene.add(dock, row(12.), None);
        scene.add(pane, row(1.), None);
    }
    (scene, sidebar)
}

#[test]
fn resizing_a_sidebar_snaps_unchanged_panes_as_in_a_fresh_layout() {
    // 3 logical px at 1.5x is 4.5 physical px. The 1px marker beside the
    // sidebar then spans one physical pixel where it used to span two.
    // Exercise both single subtrees and a long stack shifted together.
    for count in [1, 40] {
        for scale in [1.5, 1.25, 2., 1.] {
            let (mut scene, sidebar) = panels(scale, 240., count);
            scene.lay_out();
            for width in [243., 240., 241.25, 242., 241., 240.] {
                scene.set_style(sidebar, row(width));
                let (mut fresh, _) = panels(scale, width, count);
                let order = scene.preorder();
                assert_eq!(order, fresh.preorder());
                for el in order {
                    assert_eq!(scene.local_bounds_of(el), fresh.local_bounds_of(el),
                        "local {el:?}, pane count {count}, {width}px at {scale}x");
                    assert_eq!(scene.bounds_of(el), fresh.bounds_of(el),
                        "absolute {el:?}, pane count {count}, {width}px at {scale}x");
                }
                assert_eq!(scene.last_run().added, 0, "resizing should reuse the tree");
            }
        }
    }
}

#[test]
fn root_pane_resizes_reuse_unchanged_branches_but_resnap_fractional_moves() {
    let build = |width| {
        let mut scene = Scene::new(Panels, row(1024.), (), Xy::new(Lu::px(1024), Lu::px(48)));
        scene.set_scale(PixelScale::new(Factor::from_f64(1.25)));
        let stationary = scene.add(ROOT, row(320.), None);
        let grip = scene.add(ROOT, row(width), None);
        let translated = scene.add(ROOT, row(320.), None);
        for panel in [stationary, translated] {
            for _ in 0..80 { scene.add(panel, row(4.), None); }
        }
        (scene, grip)
    };
    let (mut scene, grip) = build(240.);
    scene.lay_out();
    let mut previous = 240.;
    for width in [244., 245., 249., 240.] {
        scene.set_style(grip, row(width));
        scene.lay_out();
        let run = scene.last_run();
        // A four-pixel drag translates the right pane by five physical
        // pixels. A one-pixel drag changes the phase of its child edges.
        if (width - previous).abs() == 4. {
            assert_eq!(run.visited, 4, "should stop at both pane roots");
        } else {
            assert!(run.visited <= 84, "stationary pane was visited: {run:?}");
        }
        let (mut fresh, _) = build(width);
        for el in scene.preorder() {
            assert_eq!(scene.local_bounds_of(el), fresh.local_bounds_of(el), "local {el:?}, width {width}");
            assert_eq!(scene.bounds_of(el), fresh.bounds_of(el), "global {el:?}, width {width}");
        }
        previous = width;
    }
}

#[test]
fn a_marker_crossing_the_origin_resnaps_on_whole_pixel_moves() {
    use craft_flat::declare::{Anchor, Pos};

    // A marker extending to the left of a pane crosses from -0.5 to
    // +0.5 device pixels. Snapping ties away from zero moves its left
    // edge by two physical pixels while its containing pane moves by one.
    for count in [1, 40] {
        for scale in [1., 1.5, 2.] {
            let build = |width: f64| {
                let (mut scene, sidebar) = panels(scale, width, count);
                let dock = scene.parent(sidebar).unwrap();
                let pane = scene.children(dock)[1];
                let mut marker = row(1.);
                marker.item.free_placement = true;
                marker.item.position.x = Pos::Pixels(Lu::from_px(-240. - if scale == 1.5 { 1. } else { 0.5 / scale }));
                marker.item.anchor.x = Anchor::Start;
                let marker = scene.add(pane, marker, None);
                (scene, sidebar, marker)
            };
            let (mut scene, sidebar, marker) = build(240.);
            scene.lay_out();
            let offset = if scale == 1.5 { 2. } else { 1. / scale };
            for width in [240. + offset, 240.] {
                scene.set_style(sidebar, row(width));
                let (mut fresh, _, new) = build(width);
                assert_eq!(scene.local_bounds_of(marker), fresh.local_bounds_of(new),
                    "marker with {count} panes at {scale}x, sidebar {width}");
            }
        }
    }
}
