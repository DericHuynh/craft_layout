//! Exercise the production shell through accessible names across locales.
use craft_ui::prelude::*;
use craft_ui::testing::Device;
use craft_ui_gallery::{ShellMsg, app as gallery};

#[ui_test]
#[devices(phone, desktop)]
#[locales(en, es, ar, ja)]
fn navigation(app: &mut TestApp) {
    app.mount(gallery);
    let toggle = ShellMsg::ToggleNavigation;
    if app.device == Device::Phone {
        app.sidebar_named(ShellMsg::Navigation).expect_collapsed();
        app.button(toggle.clone()).click();
        app.sidebar_named(ShellMsg::Navigation).expect_width(272);
    } else {
        app.watch("width", |h| {
            h.bounds(Role::Navigation.named(ShellMsg::Navigation)).width
        });
        let trace = app.trace_updates(|app| {
            app.sidebar_named(ShellMsg::Navigation)
                .resize_to(288)
                .expect_width(288);
        });
        assert_eq!(trace.changed.len(), 1, "{trace:?}");
    }
    app.button(toggle.clone()).click();
    app.sidebar_named(ShellMsg::Navigation).expect_collapsed();
    if app.device == Device::Desktop {
        app.button(toggle).click();
        app.sidebar_named(ShellMsg::Navigation).expect_width(288);
    }
    app.advance(600.);
    app.expect_no_text_overlap();
}
