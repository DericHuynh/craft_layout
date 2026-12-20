//! A view takes the style helpers as an element does (`impl Styled for
//! View`): its style goes to the elements it puts in its parent, over their
//! own. A component's to the element it returns, a region's to each row's
//! top elements (rows mounted later too), a branch's to whichever shows.
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;
use craft_ui::rx::{Row, View};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Row(u32) }
impl Names<kind::Id> for Ids {}

fn width(app: &Harness, text: &str) -> f32 { app.bounds(text).width }

#[test]
fn a_components_style_goes_to_its_element_over_its_own() {
    let app = Harness::rx(400.0, 200.0, |_| {
        column().items_start()
            .child(view(|_| label(Text::untranslated("own")).w(px(50.0))).w(px(80.0)))
            // The caller's, written last, over the inner component's.
            .child(view(|_| view(|_| label(Text::untranslated("nested"))).w(px(40.0))).w(px(60.0)))
            .into()
    });
    assert_eq!(width(&app, "own"), 80.0);
    assert_eq!(width(&app, "nested"), 60.0);
}

#[test]
fn a_regions_style_goes_to_each_rows_top_elements_not_their_children() {
    let mut app = Harness::rx(400.0, 400.0, |cx| {
        let n = cx.input(2u32);
        column().items_start()
            .child(Button::new(Text::untranslated("more")).on_click(move |cx| cx[n] += 1))
            .child(for_each(move |cx| 0..cx[n]).key(|i| *i).row(|Row { cx, item, .. }| {
                row().id(Ids::Row(cx[item])).child(label(Text::data(format!("row {}", cx[item])))).into()
            }).w(px(90.0)))
            .child(label(Text::untranslated("after")))
            .into()
    });
    for i in 0..2 {
        assert_eq!(app.bounds(Ids::Row(i)).width, 90.0);
        assert!(width(&app, &format!("row {i}")) < 90.0, "a row's child keeps its own width");
    }
    assert!(width(&app, "after") != 90.0, "a sibling after the region keeps its own");
    app.click("more");
    assert_eq!(app.bounds(Ids::Row(2)).width, 90.0, "a row mounted later takes it too");
}

#[test]
fn a_branchs_style_goes_to_whichever_branch_shows() {
    let mut app = Harness::rx(400.0, 200.0, |cx| {
        let on = cx.input(true);
        column().items_start()
            .child(Button::new(Text::untranslated("flip")).on_click(move |cx| cx[on] = !cx[on]))
            .child(show(move |cx| cx[on])
                .then(|_| label(Text::untranslated("then")).into())
                .otherwise(|_| label(Text::untranslated("otherwise")).into())
                .w(px(70.0)))
            .into()
    });
    assert_eq!(width(&app, "then"), 70.0);
    app.click("flip");
    assert_eq!(width(&app, "otherwise"), 70.0);
}

#[test]
fn a_templates_style_goes_to_each_rows_site() {
    let app = Harness::rx(400.0, 400.0, |cx| {
        let items = cx.keyed::<u32, u32>();
        for k in 0..3 { cx.insert(items, k, k); }
        column().items_start()
            .child(for_each_in(items).template(|Template { item, .. }| text(move |cx| Text::data(format!("t {}", cx[item]))).into()).w(px(70.0)))
            .into()
    });
    for i in 0..3 { assert_eq!(width(&app, &format!("t {i}")), 70.0); }
}
