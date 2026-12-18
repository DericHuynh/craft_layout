//! The display components' options after the kit's (gpuikit's): an
//! alert's icon and close button, a progress bar's variants, a
//! breadcrumb's separators, code and bold text, key combinations, a
//! label's required mark and target, an avatar's picture, and the
//! spinners.

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::components::{AlertVariant, IconName, TextKind};
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Root, Log, Bar, Label }
impl Names<kind::Id> for Ids {}

fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> { app.accessibility().into_iter().filter(|n| n.role == role).collect() }
fn painted(app: &Harness, icon: IconName) -> bool { format!("{:?}", app.paint().ops).contains(icon.path()) }

#[test]
fn an_alert_takes_another_icon_or_none() {
    let app = Harness::rx(400.0, 200.0, |_| rx::column().child(Alert::new(AlertVariant::Info, Text::untranslated("Saved")).icon(IconName::Star)).into());
    assert!(painted(&app, IconName::Star) && !painted(&app, IconName::Info));
    let app = Harness::rx(400.0, 200.0, |_| rx::column().child(Alert::new(AlertVariant::Info, Text::untranslated("Saved")).no_icon()).into());
    assert!(!painted(&app, IconName::Info));
}

#[test]
fn a_neutral_alert_is_plain() {
    let app = Harness::rx(400.0, 200.0, |_| rx::column().child(Alert::new(AlertVariant::Neutral, Text::untranslated("A note"))).into());
    assert_eq!(nodes(&app, Role::Alert).len(), 1);
    assert!(app.text_contrasts().iter().all(|c| c.ratio >= 4.5), "legible");
}

#[test]
fn a_dismissible_alert_hides_and_says_so() {
    let mut app = Harness::rx(400.0, 200.0, |_| rx::column().id(Ids::Root).child(rx::view(|cx| {
        let log = cx.input(0u32);
        rx::div()
            .child(Alert::new(AlertVariant::Success, Text::untranslated("Uploaded")).on_dismiss(move |cx| cx[log] += 1))
            .child(rx::div().id(Ids::Log).child(rx::text(move |cx| Text::data(cx[log].to_string()))))
    })).into());
    assert!(app.exists("Uploaded"));
    app.click(Target::Named("Dismiss"));
    assert!(nodes(&app, Role::Alert).is_empty(), "the alert is gone");
    assert_eq!(app.text(Ids::Log), "1", "on_dismiss ran once");
}

#[test]
fn a_dismiss_button_answers_the_keyboard() {
    let mut app = Harness::rx(400.0, 200.0, |_| rx::column().child(Alert::new(AlertVariant::Info, Text::untranslated("Tip")).dismissible()).into());
    app.press(Key::Tab);
    assert!(app.accessibility().iter().any(|n| n.focused && n.name == "Dismiss"), "the close button takes focus");
    app.press(Key::Enter);
    assert!(nodes(&app, Role::Alert).is_empty());
}

#[test]
fn a_progress_variant_colors_its_fill() {
    let fill = |variant| {
        let app = Harness::rx(300.0, 100.0, move |_| rx::column().p(px(10.0)).child(Progress::new(|_| 50.0).variant(variant)).into());
        format!("{:?}", app.paint().ops)
    };
    let (plain, danger, success) = (fill(ProgressVariant::Default), fill(ProgressVariant::Danger), fill(ProgressVariant::Success));
    assert_ne!(plain, danger);
    assert_ne!(danger, success);
}

#[test]
fn a_breadcrumb_separates_its_steps_as_asked() {
    for (separator, mark) in [(BreadcrumbSeparator::Slash, Some("/")), (BreadcrumbSeparator::Dot, Some("·")), (BreadcrumbSeparator::Arrow, None)] {
        let app = Harness::rx(500.0, 100.0, move |_| rx::column().child(Breadcrumb::new().step(Text::untranslated("Home"), |_| {}).step(Text::untranslated("Docs"), |_| {}).current(Text::untranslated("Install")).separator(separator)).into());
        match mark {
            Some(mark) => assert_eq!(app.texts().iter().filter(|t| *t == mark).count(), 2, "{separator:?}"),
            None => assert!(painted(&app, IconName::ArrowRight) && !painted(&app, IconName::ChevronRight)),
        }
        let links = nodes(&app, Role::Link);
        assert_eq!(links.len(), 3, "each step is exposed as a link");
        assert!(links.iter().any(|link| link.name == "Install" && link.current && !link.focusable));
        assert!(!app.accessibility().iter().any(|n| n.name == "/" || n.name == "·"), "separators are not read");
    }
}

#[test]
fn code_and_bold_text_look_their_own() {
    let paint = |t: fn() -> Typography| { let app = Harness::rx(400.0, 100.0, move |_| rx::column().items_start().child(t()).into()); format!("{:?}", app.paint().ops) };
    let plain = paint(|| Typography::paragraph(Text::untranslated("cargo test")));
    let code = paint(|| Typography::code(Text::untranslated("cargo test")));
    let bold = paint(|| Typography::paragraph(Text::untranslated("cargo test")).bold());
    assert_ne!(plain, code, "code has its own face and a chip");
    assert!(code.matches("Quad").count() > plain.matches("Quad").count(), "a chip behind the code");
    assert_ne!(plain, bold, "bold is heavier");
    let _ = TextKind::Code;
}

#[test]
fn a_key_combination_has_a_cap_for_each_key() {
    let app = Harness::rx(400.0, 100.0, |_| rx::column().items_start().child(Kbd::combo([Text::untranslated("Ctrl"), Text::untranslated("Shift"), Text::untranslated("P")])).into());
    for key in ["Ctrl", "Shift", "P"] { assert!(app.exists(key), "{key}"); }
    let x = |t: &str| app.bounds(t).x;
    assert!(x("Ctrl") < x("Shift") && x("Shift") < x("P"), "in order");
    assert!(app.bounds("Shift").x - (app.bounds("Ctrl").x + app.bounds("Ctrl").width) > 4.0, "separate caps");
}

#[test]
fn a_required_label_marks_itself_and_focuses_its_control() {
    let mut app = Harness::rx(400.0, 200.0, |_| rx::column().child(rx::view(|cx| {
        let email = cx.input(String::new());
        let slot = cx.node_ref();
        rx::div().gap_2()
            .child(rx::div().id(Ids::Label).child(Label::new(Text::untranslated("Email")).required().for_control(slot)))
            .child(TextInput::new(email).node_ref(slot).label(Text::untranslated("Email")))
    })).into());
    assert!(app.exists("*"), "the mark shows");
    assert!(app.accessibility().iter().any(|n| n.name == "required"), "and is read as required");
    app.click(Ids::Label);
    assert!(app.accessibility().iter().any(|n| n.focused && n.role == Role::TextInput), "a press focuses the field");
}

fn label_app(off: bool) -> Harness {
    Harness::rx(400.0, 200.0, move |_| rx::column().child(rx::view(move |cx| {
        let email = cx.input(String::new());
        let slot = cx.node_ref();
        rx::div().gap_2()
            .child(rx::div().id(Ids::Label).child(Label::new(Text::untranslated("Email")).for_control(slot).disabled(move |_| off)))
            .child(TextInput::new(email).node_ref(slot).label(Text::untranslated("Email")))
    })).into())
}

#[test]
fn a_disabled_label_is_dimmed_and_focuses_nothing() {
    let enabled = format!("{:?}", label_app(false).paint().ops);
    let mut app = label_app(true);
    assert_ne!(format!("{:?}", app.paint().ops), enabled, "dimmed");
    app.click(Ids::Label);
    assert!(!app.accessibility().iter().any(|n| n.focused));
}

#[test]
fn an_avatar_shows_its_picture_else_initials() {
    let picture = craft_ui::image::add(2, 2, vec![255; 16]);
    let app = Harness::rx(300.0, 100.0, move |_| rx::row()
        .child(Avatar::new().name(Text::untranslated("Ada Lovelace")).image(picture))
        .child(Avatar::new().name(Text::untranslated("Grace Hopper")))
        .into());
    assert!(!app.exists("AL"), "the picture in place of initials");
    assert!(app.exists("GH"), "no picture: initials");
    assert!(app.accessibility().iter().any(|n| n.name == "Ada Lovelace"), "named for the person");
    assert!(format!("{:?}", app.paint().ops).contains("Image"), "the picture is painted");
}

#[test]
fn spinners_are_busy_progress_bars_and_pause() {
    for variant in [SpinnerVariant::Arc, SpinnerVariant::Dots, SpinnerVariant::Braille, SpinnerVariant::Ellipsis] {
        let mut app = Harness::rx(200.0, 100.0, move |_| rx::column().child(Spinner::new().variant(variant)).into());
        let bars = nodes(&app, Role::ProgressBar);
        assert_eq!(bars.len(), 1, "{variant:?}");
        assert_eq!(bars[0].name, "Loading");
        // What it draws, and its text (a text spinner's frames are glyphs).
        let look = |app: &Harness| (format!("{:?}", app.paint().ops), app.texts());
        let before = look(&app);
        app.advance(170.0);
        app.advance(170.0);
        assert_ne!(before, look(&app), "{variant:?} moves");
    }
    let mut app = Harness::rx(200.0, 100.0, |_| rx::column().child(Spinner::new().variant(SpinnerVariant::Braille).paused(|_| true)).into());
    let before = app.texts();
    app.advance(500.0);
    assert_eq!(before, app.texts(), "a paused spinner holds still");
}

#[test]
fn a_dismissible_alert_in_a_keyed_row_hides() {
    let mut app = Harness::rx(400.0, 200.0, |_| rx::column().child(rx::view(|cx| {
        let on = cx.input(true);
        rx::for_each(move |cx| [cx[on]]).key(|a: &bool| *a).row(|rx::Row { .. }| Alert::new(AlertVariant::Info, Text::untranslated("Tip")).dismissible().into())
    })).into());
    app.click(Target::Named("Dismiss"));
    assert!(!app.exists(Target::Named("Dismiss")), "gone: {:?}", app.accessibility().iter().map(|n| (n.role, n.name.clone())).collect::<Vec<_>>());
}

#[test]
fn a_dot_badge_shows_no_count_and_nothing_at_zero() {
    let mut app = Harness::rx(300.0, 200.0, |cx| {
        let n = cx.input(3usize);
        rx::column().p_4()
            .child(Badge::new().dot().count(move |cx| cx[n]).child(rx::div().w(px(20.0)).h(px(20.0))))
            .child(Badge::new().count(move |cx| cx[n]).child(rx::div().w(px(20.0)).h(px(20.0))))
            .child(Button::new(Text::untranslated("Clear")).on_click(move |cx| cx[n] = 0))
            .into()
    });
    let count_shown = |app: &Harness| app.texts().iter().filter(|t| *t == "3").count();
    assert_eq!(count_shown(&app), 1, "only the counting badge shows the number: {:?}", app.texts());
    let marks = |app: &Harness| app.paint().ops.len();
    let before = marks(&app);
    app.click("Clear");
    assert_eq!(count_shown(&app), 0);
    assert!(marks(&app) < before, "at zero the dot goes too");
}
