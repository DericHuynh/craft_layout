//! Focus follows a range's stable thumb order, even on an upward track.
use craft_ui::a11y::{
    A11yNode, Orientation,
    audit::{self, Rule},
};
use craft_ui::prelude::*;
use craft_ui::rx::components::RangeSlider;

fn track() -> Harness {
    Harness::rx(400., 400., |_| {
        column()
            .child(
                RangeSlider::new(
                    [20., 50., 80.],
                    ["Low", "Middle", "High"].map(Text::untranslated),
                )
                .label(Text::untranslated("Range"))
                .orientation(Orientation::Vertical),
            )
            .into()
    })
}

fn order_errors(nodes: &[A11yNode]) -> usize {
    audit::tree(nodes)
        .iter()
        .filter(|f| f.rule == Rule::FocusOrder)
        .count()
}

#[test]
fn tab_visits_vertical_thumbs_in_stable_order_even_when_they_coincide() {
    let mut app = track();
    let low = Role::Slider.labeled("Low");
    let middle = Role::Slider.labeled("Middle");
    let high = Role::Slider.labeled("High");
    assert!(app.bounds(low).y > app.bounds(middle).y);
    assert!(app.bounds(middle).y > app.bounds(high).y);
    assert_eq!(order_errors(&app.accessibility()), 0);
    app.press(Key::Tab);
    assert!(app.is_focused(low));
    app.press(Key::End);
    assert_eq!(app.bounds(low).y, app.bounds(middle).y);
    app.press(Key::Tab);
    assert!(app.is_focused(middle));
    app.press(Key::Tab);
    assert!(app.is_focused(high));
    assert_eq!(order_errors(&app.accessibility()), 0);
}

#[test]
fn independent_sliders_in_reverse_order_still_report_both_backwards_steps() {
    let mut nodes = track().accessibility();
    for node in nodes.iter_mut().filter(|n| n.role == Role::Slider) {
        let [value, _, _] = node.value.unwrap();
        node.value = Some([value, 0., 100.]);
    }
    assert_eq!(order_errors(&nodes), 2);
    let mut other_groups = track().accessibility();
    for node in other_groups.iter_mut().filter(|n| n.role == Role::Slider) {
        node.parent = None;
    }
    assert_eq!(order_errors(&other_groups), 2);
}
