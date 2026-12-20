//! A lookup shared with `craft_ui_script`'s scripts (`ui/script/tests`),
//! here in-process.

use craft_ui::web::WebApp;
use craft_ui_gallery::{GalleryMessage, lookups};

#[test]
fn the_airplane_switch_is_found_and_toggled_in_process() {
    let mut app = WebApp::rx(1280.0, 820.0, craft_ui_gallery::app);
    app.frame(0.0);
    app.harness().click("#Page::Controls");
    let tree = app.harness().semantics::<GalleryMessage>();
    let switch = lookups::airplane_switch(&tree).expect("the switch");
    assert_eq!(switch.states.checked, Some(false));
    app.harness().click(craft_ui::a11y::Role::Switch.named(craft_ui_gallery::ControlsMsg::Airplane));
    let tree = app.harness().semantics::<GalleryMessage>();
    assert_eq!(lookups::airplane_switch(&tree).and_then(|node| node.states.checked), Some(true));
}
