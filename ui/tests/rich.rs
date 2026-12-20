use craft_ui::{
    prelude::*,
    rx::components::{RichDocument, RichEditor, RichMark},
    web::WebApp,
};
use std::{cell::RefCell, rc::Rc};

#[test]
fn formatted_paste_reuses_markdown_and_validates_links() {
    let d = RichDocument::markdown(
        "- **会議**\n- *mañana*\n- [المزيد](https://example.org)\n- [unsafe](javascript:evil)",
    );
    assert_eq!(d.text(), "• 会議\n• mañana\n• المزيد\n• unsafe");
    assert_eq!(d.marks().len(), 3);
    assert_eq!(d.styled().words(), d.text());
    assert!(
        d.marks()
            .iter()
            .any(|r| matches!(&r.mark,RichMark::Link(url) if url.as_str()=="https://example.org"))
    );
}

#[test]
fn splits_and_shifts_overlapping_marks_on_unicode_boundaries() {
    let mut d = RichDocument::plain("a猫bc");
    assert!(!d.toggle(0..2, RichMark::Bold));
    assert!(!d.replace(2..3, &RichDocument::plain("x")));
    assert!(d.toggle(0..6, RichMark::Bold));
    d.toggle(1..5, RichMark::Italic);
    d.toggle(1..4, RichMark::Bold);
    assert!(d.contains(0..1, &RichMark::Bold));
    assert!(!d.contains(1..4, &RichMark::Bold));
    assert!(d.contains(4..6, &RichMark::Bold));
    assert!(d.replace(1..4, &RichDocument::plain("xyz")));
    assert!(d.contains(1..5, &RichMark::Italic));
    assert_eq!(d.styled().words(), "axyzbc");
}

#[test]
fn field_typing_marks_paste_undo_and_redo_share_one_stack() {
    let observed = Rc::new(RefCell::new(RichDocument::default()));
    let state = observed.clone();
    let mut app = WebApp::rx(450., 250., move |cx| {
        let state = state.clone();
        let editor = RichEditor::new(cx, RichDocument::plain("abcdef"));
        cx.effect(
            move |cx| editor.document(cx).clone(),
            move |_, d| *state.borrow_mut() = d,
        );
        editor.field(Text::data("Notes"), 4).into()
    });
    app.frame(0.);
    app.harness().focus(Role::TextInput.labeled("Notes"));
    let cmd = Modifiers {
        control: true,
        ..Default::default()
    };
    assert!(app.select_text(1, 4));
    app.harness().press_with(Key::Char('b'), cmd);
    assert!(observed.borrow().contains(1..4, &RichMark::Bold));
    app.paste("**猫** and *more*");
    assert_eq!(observed.borrow().text(), "a猫 and moreef");
    assert!(observed.borrow().contains(1..4, &RichMark::Bold));
    assert!(observed.borrow().contains(9..13, &RichMark::Italic));
    app.harness().press_with(Key::Char('z'), cmd);
    assert_eq!(observed.borrow().text(), "abcdef");
    assert!(observed.borrow().contains(1..4, &RichMark::Bold));
    assert_eq!(app.text_input_state().unwrap().selection, (1, 4));
    app.harness().press_with(Key::Char('z'), cmd);
    assert!(observed.borrow().marks().is_empty());
    app.harness().press_with(Key::Char('y'), cmd);
    assert!(observed.borrow().contains(1..4, &RichMark::Bold));
    app.harness().type_text("Y");
    assert_eq!(observed.borrow().text(), "aYef");
    app.harness().press_with(Key::Char('y'), cmd);
    assert_eq!(observed.borrow().text(), "aYef");
}

#[test]
fn list_toggles_as_one_transaction_and_preserves_marks() {
    let _ = Harness::rx(320., 200., |cx| {
        let editor = RichEditor::new(cx, RichDocument::markdown("**One**\nTwo"));
        editor.select(cx, 0..7);
        editor.bullets(cx);
        assert_eq!(editor.document(cx).text(), "• One\n• Two");
        assert!(editor.document(cx).contains(4..7, &RichMark::Bold));
        editor.bullets(cx);
        assert_eq!(editor.document(cx).text(), "One\nTwo");
        assert!(editor.undo(cx));
        assert_eq!(editor.document(cx).text(), "• One\n• Two");
        div().into()
    });
}
