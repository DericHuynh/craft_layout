//! A box's shape: `paint::corner_radii` is the one definition of the radii
//! a box is drawn with (and so hit on), and `paint::within_corners` tests
//! a point against them.

use craft_ui::render::{corner_radii, within_corners};

#[test]
fn radii_stop_at_half_the_shorter_side() {
    assert_eq!(corner_radii(100.0, 20.0, [9999.0; 4]), [10.0; 4], "a pill");
    assert_eq!(corner_radii(40.0, 40.0, [9999.0; 4]), [20.0; 4], "a circle");
    assert_eq!(corner_radii(100.0, 40.0, [6.0, 0.0, 30.0, 8.0]), [6.0, 0.0, 20.0, 8.0], "each corner on its own");
    assert_eq!(corner_radii(100.0, 40.0, [-3.0, f32::NAN, 4.0, 0.0]), [0.0, 0.0, 4.0, 0.0], "negative or NaN is no radius");
    assert_eq!(corner_radii(-5.0, 40.0, [4.0; 4]), [0.0; 4], "a box with no width has no corners");
    for (w, h, r) in [(100.0, 20.0, [9999.0; 4]), (33.3, 17.1, [1.0, 50.0, 8.5, 0.0])] {
        let once = corner_radii(w, h, r);
        assert_eq!(corner_radii(w, h, once), once, "applying it again changes nothing");
    }
}

#[test]
fn a_point_is_within_corners_where_their_circles_reach() {
    let rect = [10.0, 10.0, 100.0, 20.0];
    let radii = corner_radii(100.0, 20.0, [9999.0; 4]);
    assert!(within_corners(rect, radii, 60.0, 20.0), "the middle: in no corner's square");
    assert!(within_corners(rect, radii, 20.0, 20.0), "a corner circle's center");
    assert!(!within_corners(rect, radii, 11.0, 11.0), "the square corner, outside the round end");
    assert!(!within_corners(rect, radii, 109.0, 29.0), "and the opposite one");
    assert!(within_corners(rect, [0.0; 4], 10.5, 10.5), "square corners hold their corner");
}
