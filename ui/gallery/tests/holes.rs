//! The gallery's lists under the hole analysis
//! (`ui/docs/design/HoleComponentRearchictecture.md`, step 1): each page
//! mounted, and each list listed with its holes if it is a template, or,
//! if its rows are each built on their own, whether they could be one.
//! `--nocapture` prints them.
use craft_ui::rx::holes::{record_holes, take_holes};
use craft_ui::web::WebApp;
use craft_ui_gallery::{Page, app as gallery};

#[test]
fn every_list_is_analysed() {
    record_holes(true);
    let mut app = WebApp::rx(1280.0, 820.0, gallery);
    app.frame(0.0);
    let mut lists = 0;
    for (i, &page) in Page::ALL.iter().enumerate() {
        app.harness().click(page);
        app.frame(16.0 * (i + 1) as f64);
        for t in take_holes() {
            lists += 1;
            print!("{page:?}: {}", t.render());
            assert!(t.own_rows.is_some() || t.unshareable.is_some() || !t.sites.is_empty());
        }
    }
    record_holes(false);
    assert!(lists > 0, "the gallery's pages have lists");
}
