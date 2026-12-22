//! What a failing test says, and the checks that find what a person sees.
use craft_ui::{events::MouseButton, prelude::*, rx::{self, components::*}};

#[messages]
enum Msg {
    #[text("Go")] Go,
    #[text("Far down")] Far,
    #[text("Never")] Never,
    #[text("Name")] Name,
    #[text("Cost")] Cost,
}

/// A page whose own note goes away on press, moving the button up.
fn slipping(app: &mut TestApp) {
    app.mount(|cx| {
        let pressed = cx.input(false);
        column()
            .on(rx::MouseDown(MouseButton::Left), move |cx, _| cx[pressed] = true)
            .child(show(move |cx| !cx[pressed]).then(|_| div().h(px(60.)).into()))
            .child(Button::new(Msg::Go).on_press(|_| {}))
            .into()
    });
}

#[ui_test]
#[should_panic(expected = "clicking Role::Button.named(Msg::Go) missed: it moved 60 px up between the press and the release")]
fn a_click_that_misses_says_so(app: &mut TestApp) {
    slipping(app);
    app.button(Msg::Go).click();
}

fn long(app: &mut TestApp) {
    app.mount(|_| ScrollArea::new(column().child(label(Msg::Go)).child(div().h(px(4000.)).shrink(false)).child(label(Msg::Far))).size_full().into());
}

#[ui_test]
#[should_panic(expected = "message Msg::Far is in the window but can't be seen, scrolled out of view")]
fn a_message_out_of_view_is_not_called_missing(app: &mut TestApp) {
    long(app);
    app.expect_message(Msg::Far);
}

#[ui_test]
#[should_panic(expected = "expected visible message Msg::Never, which is nowhere in the window")]
fn a_missing_message_is(app: &mut TestApp) {
    long(app);
    app.expect_message(Msg::Never);
}

#[ui_test]
fn a_message_can_be_scrolled_to(app: &mut TestApp) {
    long(app);
    app.expect_message(Msg::Go);
    app.scroll_to_message(Msg::Far);
    app.expect_message(Msg::Far);
    app.expect_no_message(Msg::Go);
}

#[ui_test]
fn a_control_is_found_by_the_data_that_names_it(app: &mut TestApp) {
    app.mount(|cx| {
        let picked = cx.input(String::new());
        let button = move |name: &'static str| Button::new(Text::data(name)).on_press(move |cx| cx[picked] = name.into());
        column().child(button("Dee")).child(button("Ana")).child(TextInput::new(picked).label(Msg::Name)).into()
    });
    app.button("Dee").click();
    app.text_input(Msg::Name).expect_value("Dee");
    app.button(&String::from("Ana")).click();
    app.text_input("Name").expect_value("Ana");
}

fn table(app: &mut TestApp, width: f32) {
    app.mount(move |cx| {
        let rows = cx.keyed::<u32, &str>();
        cx.insert(rows, 1, "Cabin");
        ScrollArea::new(Table::new(rows).label(Msg::Name)
            .column(move |c| c.text(Msg::Name, |_, name| Text::data(*name)).width(px(width)))
            .column(move |c| c.text(Msg::Cost, |_, _| Text::data("$300")).width(px(100.)))).size_full().into()
    });
}

#[ui_test]
#[devices(phone)]
#[should_panic(expected = "cuts off content that goes 90 px past its side: ColumnHeader \"Cost\"")]
fn a_column_past_the_edge_is_reported(app: &mut TestApp) {
    table(app, 380.);
    // The table itself fits the window. Its last column does not fit it.
    app.expect_no_overflow();
    app.expect_no_sideways_overflow();
}

#[ui_test]
#[devices(phone, desktop)]
fn content_that_fits_or_only_scrolls_down_is_not(app: &mut TestApp) {
    table(app, 200.);
    app.expect_no_sideways_overflow();
    long(app);
    app.expect_no_sideways_overflow();
    app.mount(|cx| {
        let long = cx.input("a long line ".repeat(200));
        TextInput::new(long).label(Msg::Name).w(px(100.)).into()
    });
    app.expect_no_sideways_overflow();
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Bar }
impl Names<kind::Id> for Ids {}

#[ui_test]
#[should_panic(expected = "missed: it moved 60 px up")]
fn a_click_within_an_area_that_misses_says_so_too(app: &mut TestApp) {
    app.mount(|cx| {
        let pressed = cx.input(false);
        column().id(Ids::Bar)
            .on(rx::MouseDown(MouseButton::Left), move |cx, _| cx[pressed] = true)
            .child(show(move |cx| !cx[pressed]).then(|_| div().h(px(60.)).into()))
            .child(Button::new(Msg::Go).on_press(|_| {})).into()
    });
    app.harness().within(Ids::Bar).click(Role::Button.named(Msg::Go));
}

/// A list's row acts on the press, so where the release lands is no matter.
#[ui_test]
fn a_press_that_did_its_work_is_no_miss(app: &mut TestApp) {
    app.mount(|cx| {
        let picked = cx.input(Vec::<&'static str>::new());
        column()
            .child(show(move |cx| !cx[picked].is_empty()).then(|_| div().h(px(60.)).child(label(Msg::Go)).into()))
            .child(Listbox::labeled(|_, name: &&'static str| Text::data(*name)).items(["Ana", "Ben"]).selection(picked).accessibility_label(Msg::Name))
            .into()
    });
    app.control(Role::Option, "Ana").click();
    app.expect_message(Msg::Go);
}

/// What only takes focus has it from the press: there is no click to lose.
#[ui_test]
fn a_press_that_only_focuses_is_no_miss(app: &mut TestApp) {
    app.mount(|cx| {
        let pressed = cx.input(false);
        column()
            .on(rx::MouseDown(MouseButton::Left), move |cx, _| cx[pressed] = true)
            .child(show(move |cx| !cx[pressed]).then(|_| div().h(px(60.)).into()))
            .child(div().id(Ids::Bar).w(px(40.)).h(px(40.)).focusable())
            .into()
    });
    app.get(Ids::Bar).click().expect_focused();
}

#[ui_test]
#[should_panic(expected = "is in the window but can't be seen, hidden")]
fn a_hidden_message_is_called_hidden(app: &mut TestApp) {
    app.mount(|_| div().child(div().hidden().child(label(Msg::Far))).into());
    app.expect_message(Msg::Far);
}

#[ui_test]
#[should_panic(expected = "is in the window but can't be seen, made invisible")]
fn an_invisible_message_is_not_seen(app: &mut TestApp) {
    app.mount(|_| div().child(div().invisible().child(label(Msg::Far))).into());
    app.expect_no_message(Msg::Far);
    app.expect_message(Msg::Far);
}

#[ui_test]
#[devices(phone)]
#[should_panic(expected = "TextInput \"Name\"")]
fn a_field_past_the_edge_is_reported(app: &mut TestApp) {
    app.mount(|cx| {
        let v = cx.input(String::new());
        div().w(px(300.)).overflow_hidden().child(TextInput::new(v).label(Msg::Name).w(px(600.)).flex_shrink_0()).into()
    });
    app.expect_no_sideways_overflow();
}

#[ui_test]
#[devices(phone, desktop)]
fn a_long_choice_and_a_carousel_are_not(app: &mut TestApp) {
    app.mount(|cx| {
        let v = cx.input(Some("A very long option name that does not fit in here"));
        let at = cx.input(0usize);
        column().w(px(300.))
            .child(Combobox::new(v).items(["A very long option name that does not fit in here"]).accessibility_label(Msg::Name).w(px(120.)))
            .child(div().h(px(200.)).w_full().child(Carousel::new(at).slide(label(Msg::Go)).slide(label(Msg::Far))))
            .into()
    });
    app.expect_no_sideways_overflow();
}
