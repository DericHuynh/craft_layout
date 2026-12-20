//! Chart exploration uses the same data source for the marks, current
//! reading, accessible summary, and keyboard-navigable detail table.

use craft_ui::a11y::Role;
use craft_ui::events::Modifiers;
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, Chart, ChartScale, ChartWindow, Sankey};
use craft_ui::web::WebApp;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Id {
    Plot,
    Next,
    Details,
}
impl Names<kind::Id> for Id {}

const POINTS: [(&str, f32); 4] = [("A", 10.0), ("B", 22.0), ("C", 33.0), ("D", 45.0)];

fn summary(app: &Harness) -> String {
    let image = app
        .accessibility()
        .into_iter()
        .find(|n| n.role == Role::Image)
        .unwrap();
    let value = image.value_text.unwrap();
    assert_eq!(
        value, image.description,
        "web descriptions mirror the native summary"
    );
    value
}

#[test]
fn typing_and_pointing_share_one_tooltip_and_announce_the_focused_value() {
    let mut app = Harness::rx(420.0, 380.0, |_| {
        column()
            .child(
                div()
                    .w(px(400.0))
                    .h(px(240.0))
                    .child(Chart::bars(|_| POINTS.to_vec()).id(Id::Plot)),
            )
            .child(Button::new(Text::untranslated("Continue")).id(Id::Next))
            .into()
    });
    app.press(Key::Tab);
    assert!(app.is_focused(Id::Plot));
    app.press(Key::Home);
    assert!(app.exists("10"));
    app.announcements();
    app.press(Key::Right);
    assert!(app.announcements().iter().any(|s| s.contains("B 22")));
    assert!(app.exists("22") && !app.exists("10"));
    app.hover(Target::Point(260.0, 110.0));
    assert!(app.exists("33") && !app.exists("22"));
    app.hover(Target::Point(410.0, 300.0));
    assert!(app.exists("22"));
    app.press(Key::End);
    assert!(app.exists("45"));
    app.press(Key::Escape);
    assert!(!app.exists("45"));
    app.press(Key::Tab);
    assert!(app.is_focused(Id::Next));
}

#[test]
fn a_touch_tap_pins_the_reading_after_release() {
    let mut app = WebApp::rx(400.0, 240.0, |_| {
        Chart::lines(|_| POINTS.to_vec()).id(Id::Plot).into()
    });
    app.frame(0.0);
    app.touch(1, 260.0, 110.0, 0.0);
    app.touch(2, 260.0, 110.0, 60.0);
    app.frame(120.0);
    assert!(app.harness().exists("33"), "{:?}", app.harness().texts());
    app.touch(1, 80.0, 110.0, 150.0);
    app.touch(2, 80.0, 110.0, 200.0);
    app.frame(240.0);
    assert!(app.harness().exists("10") && !app.harness().exists("33"));
}

#[test]
fn shift_range_zoom_pan_and_reset_drive_all_measures_and_the_table() {
    let mut app = Harness::rx(480.0, 560.0, |cx| {
        let window = cx.input(ChartWindow::all());
        let chart = move || {
            Chart::bars(|_| POINTS.to_vec())
                .label(Text::untranslated("Sales"))
                .series_label(Text::untranslated("Gross"))
                .series(Text::untranslated("Refunds"), |r| -r.1 / 2.0)
                .stacked()
                .window(window)
        };
        column()
            .child(div().h(px(220.0)).child(chart().id(Id::Plot)))
            .child(
                div().h(px(260.0)).child(
                    chart()
                        .id(Id::Details)
                        .data_table(Text::untranslated("Item")),
                ),
            )
            .into()
    });
    assert!(
        app.accessibility()
            .iter()
            .any(|node| node.role == Role::Table && node.name == "Sales")
    );
    assert!(app.exists("Gross") && app.exists("Refunds") && app.exists("45"));
    assert!(summary(&app).contains("Refunds -11"));
    app.press(Key::Tab).press(Key::Home).press(Key::Right);
    app.press_with(
        Key::Right,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    app.press(Key::Enter);
    assert!(summary(&app).contains("B Gross 22") && summary(&app).contains("C Gross 33"));
    assert!(!summary(&app).contains("D Gross") && !app.exists("45"));
    app.press(Key::PageDown);
    assert!(summary(&app).contains("D Gross") && app.exists("45"));
    app.press(Key::PageUp).press(Key::Char('+'));
    assert!(!summary(&app).contains("B Gross"));
    app.press(Key::Char('-')).press(Key::Char('0'));
    assert!(summary(&app).contains("A Gross") && app.exists("10"));
}

#[test]
fn radial_and_flow_charts_offer_keyboard_readings_too() {
    for kind in 0..3 {
        let mut app = Harness::rx(440.0, 290.0, move |_| {
            let plot: View<'_> = match kind {
                0 => Chart::pies(|_| POINTS.to_vec()).id(Id::Plot).into(),
                1 => Chart::radars(|_| POINTS.to_vec()).id(Id::Plot).into(),
                _ => Sankey::new(|_| vec![("A", "B", 22.0)], |_, value| Text::data(*value))
                    .id(Id::Plot)
                    .into(),
            };
            div().size_full().child(plot).into()
        });
        app.press(Key::Tab).press(Key::Home);
        app.announcements();
        app.press(Key::Right);
        assert!(app.exists("22"));
        assert!(app.announcements().iter().any(|s| s.contains("B 22")));
    }
}

#[test]
fn scaled_stacked_areas_keep_original_values_in_readouts() {
    let mut app = Harness::rx(400.0, 240.0, |_| {
        Chart::areas(|_| POINTS.to_vec())
            .series_label(Text::untranslated("Total"))
            .series(Text::untranslated("Peak"), |r| 3.0 * r.1)
            .stacked()
            .scale(ChartScale::SymLog)
            .into()
    });
    app.press(Key::Tab).press(Key::End);
    assert!(summary(&app).contains("Peak 135"));
    assert!(app.announcements().iter().any(|s| s.contains("Peak 135")));
}

#[test]
fn windows_tolerate_either_selection_direction_and_replacement_by_shorter_sources() {
    let mut window = ChartWindow::new(7, 6);
    assert_eq!(window.visible(10), 4..10);
    window.select(8, 5);
    assert_eq!(window.selected(10), Some(5..9));
    window.zoom_to_selection(10);
    assert_eq!(window.visible(10), 5..9);
    assert_eq!(window.visible(2), 0..2);
    assert_eq!(window.visible(0), 0..0);
    window.pan(10, isize::MIN);
    assert_eq!(window.visible(10), 0..4);
    window.zoom(10, 3, true);
    assert_eq!(window.visible(10), 2..4);
    window.pan(10, isize::MAX);
    assert_eq!(window.visible(10), 8..10);
    window.zoom(10, 9, false);
    assert_eq!(window.visible(10), 6..10);
}

#[test]
fn replacing_visible_rows_removes_stale_readings_and_keeps_tab_available() {
    let source = HostCell::new(POINTS.to_vec());
    let rows = source.clone();
    let mut app = Harness::rx(420.0, 360.0, move |cx| {
        let window = cx.input(ChartWindow::new(2, 2));
        column()
            .child(
                div().h(px(220.0)).child(
                    Chart::bars(move |cx| rows.get(cx))
                        .id(Id::Plot)
                        .window(window),
                ),
            )
            .child(Button::new(Text::untranslated("Next")).id(Id::Next))
            .into()
    });
    app.press(Key::Tab).press(Key::End);
    assert!(app.exists("45"));
    source.set(vec![("Only", 9.0)]);
    app.advance(0.0);
    assert!(!app.exists("45"));
    app.press(Key::Home);
    assert!(app.exists("Only"));
    source.set(Vec::new());
    app.advance(0.0);
    app.press(Key::Right).press(Key::PageDown).press(Key::Tab);
    assert!(app.is_focused(Id::Next) && !app.exists("Only"));
}
