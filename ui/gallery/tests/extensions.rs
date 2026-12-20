//! Drive the cross-component examples through the same shell as the browser.
use craft_ui::{prelude::*, web::WebApp};
use craft_ui_gallery::{Page, app};

fn open(page: Page) -> WebApp {
    let mut web = WebApp::rx(1280., 1150., app);
    web.check_frames();
    web.frame(0.);
    web.harness().click(page).advance(600.);
    web.frame(600.);
    web
}

#[test]
fn renaming_a_file_updates_the_selected_tree_item_only() {
    let mut web = open(Page::Secure);
    let h = web.harness();
    h.click(Role::Button.labeled("main.rs"));
    h.press_with(
        Key::Char('a'),
        Modifiers {
            control: true,
            ..Default::default()
        },
    )
    .type_text("lib.rs")
    .press(Key::Enter);
    assert!(h.texts().iter().any(|s| s.contains("unique file name")));
    h.press_with(
        Key::Char('a'),
        Modifiers {
            control: true,
            ..Default::default()
        },
    )
    .type_text("model.rs")
    .press(Key::Enter);
    assert!(h.exists(Role::Button.labeled("model.rs")));
    assert!(h.texts().iter().any(|s| s == "lib.rs"));
    assert!(!h.texts().iter().any(|s| s == "main.rs"));
    web.frame(700.);
}

#[test]
fn formatted_clipboard_links_follow_document_undo() {
    let mut web = open(Page::Rich);
    web.harness()
        .focus(Role::TextInput.labeled("Project notes"));
    web.paste(" [Reference](https://example.org)");
    web.frame(700.);
    assert!(web.harness().exists(Role::Link.labeled("Reference")));
    web.harness().click(Role::Button.labeled("Undo"));
    web.frame(800.);
    assert!(!web.harness().exists(Role::Link.labeled("Reference")));
}

#[test]
fn the_tour_can_finish_and_reopen_from_the_beginning() {
    let mut web = open(Page::Patterns);
    let h = web.harness();
    let begin = Role::Button.labeled("Start tour");
    h.click(begin)
        .advance(350.)
        .click(Role::Button.labeled("Next"))
        .click(Role::Button.labeled("Finish"))
        .advance(350.);
    assert!(h.is_focused(begin));
    h.click(begin).advance(350.);
    assert!(h.exists(Role::Button.labeled("Next")));
    h.press(Key::Escape).advance(350.);
    assert!(h.is_focused(begin));
    web.frame(2200.);
}
