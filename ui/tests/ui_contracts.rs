//! These tests drive the real host and bindings through the public test API.
use craft_ui::{prelude::*, rx::components::*, testing::Appearance};

#[messages]
enum MailMsg {
    #[text("Navigation")]
    Panel,
    #[text("Inbox")]
    Inbox,
    #[text("Sent")]
    Sent,
}

#[component_test(Sidebar)]
#[contracts(Focusable, Scrollable, Accessible, Selectable, Resizable)]
fn navigation<'b>(cx: &mut Ui<'b>) -> impl IntoView<'b> {
    let selected = cx.input(0usize);
    row().size(Axes::BOTH, relative(1.0)).child(
        Sidebar::new()
            .label(MailMsg::Panel)
            .selection(selected)
            .resizable(256.)
            .child(SidebarItem::new(MailMsg::Inbox).value(0))
            .child(SidebarItem::new(MailMsg::Sent).value(1)),
    )
}

#[ui_test]
#[devices(phone, tablet, desktop)]
#[themes(light, dark)]
#[locales(en, ar, "es-MX")]
fn host_defaults(app: &mut TestApp) {
    app.mount(|_| Button::new(KitMessage::Close).into());
    let node = app
        .harness()
        .accessibility()
        .into_iter()
        .find(|node| node.role == Role::Button)
        .unwrap();
    assert_eq!(node.rtl, app.locale == "ar");
    let button = Role::Button.named(KitMessage::Close);
    assert_eq!(
        app.harness().theme_at(button).dark,
        app.appearance == Appearance::Dark
    );
    app.button(KitMessage::Close).focus().expect_focused();
    app.expect_accessible();
    app.expect_no_overflow();
    app.expect_no_text_overlap();
}

#[ui_test]
fn tracing_replacements_of_equal_size(app: &mut TestApp) {
    app.mount(|cx| {
        let next = cx.input(false);
        column()
            .size(Axes::BOTH, relative(1.0))
            .child(Button::new(KitMessage::Close).on_click(move |cx| cx[next] = true))
            .child(
                show(move |cx| cx[next])
                    .then(|_| label(MailMsg::Sent).into())
                    .otherwise(|_| label(MailMsg::Inbox).into()),
            )
            .into()
    });
    app.watch("inbox", |h| h.exists("Inbox"));
    app.watch("button", |h| {
        h.exists(Role::Button.named(KitMessage::Close))
    });
    let trace = app.trace_updates(|app| {
        app.button(KitMessage::Close).click();
    });
    assert!(trace.mounted > 0 && trace.unmounted > 0, "{trace:?}");
    assert_eq!(
        trace.changed,
        [("inbox", "true".to_owned(), "false".to_owned())]
    );
    assert_eq!(trace.unchanged, ["button"]);
    assert!(trace.work.painted > 0);
}

#[ui_test]
#[should_panic(expected = "accessibility findings")]
fn audit_finds_unnamed_button(app: &mut TestApp) {
    app.mount(|_| div().role(Role::Button).focusable().into());
    app.expect_accessible();
}

#[ui_test]
#[should_panic(expected = "overflows")]
fn overflow_is_reported(app: &mut TestApp) {
    app.mount(|_| {
        row()
            .size(Axes::BOTH, relative(1.0))
            .child(
                div()
                    .size(Axes::X, px(1400.))
                    .size(Axes::Y, px(100.))
                    .shrink(false),
            )
            .into()
    });
    app.expect_no_overflow();
}

#[cfg(feature = "inspector")]
#[ui_test]
fn tracing_reports_direct_dependencies(app: &mut TestApp) {
    app.mount(|cx| {
        let n = cx.input(0usize);
        column()
            .child(Button::new(KitMessage::Close).on_click(move |cx| cx[n] += 1))
            .child(text(move |cx| Text::data(cx[n].to_string())))
            .into()
    });
    let trace = app.trace_updates(|app| {
        app.button(KitMessage::Close).click();
    });
    assert!(
        trace
            .recomputed
            .iter()
            .any(|b| b.property == "text" && b.runs > 0 && !b.sources.is_empty()),
        "{trace:?}"
    );
}

#[component_test(Button)]
#[contracts(Pressable, Disabled)]
fn buttons<'b>() -> impl IntoView<'b> {
    column()
        .child(Button::new(MailMsg::Inbox).on_click(|_| {}))
        .child(
            Button::new(MailMsg::Sent)
                .disabled(|_| true)
                .on_click(|_| panic!("disabled handler must not run")),
        )
}
