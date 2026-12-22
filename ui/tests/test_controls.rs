//! Public TestApp controls and diagnostics on actual mounted controls.
use craft_ui::{
    prelude::*,
    rx::components::{Button, ButtonGroup, Checkbox, Select, TextInput},
};

#[messages]
enum Msg {
    #[text("Customer")]
    Customer,
    #[text("Find order")]
    Search,
    #[text("Orders")]
    Orders,
    #[text("Production")]
    Production,
    #[text("Rush")]
    Rush,
    #[text("Paper")]
    Paper,
}

#[messages]
#[derive(Copy)]
enum Paper {
    #[text("Gloss")]
    Gloss,
    #[text("Matte")]
    Matte,
}

#[name(Id)]
enum Ids {
    Preview,
}

#[view]
fn desk(cx: &mut Ui) {
    let customer = cx.input(String::new());
    let page = cx.input(0usize);
    let paper = cx.input(Some(Paper::Gloss));
    column()
        .gap_2()
        .child(
            ButtonGroup::new()
                .selected(page)
                .option(0, Button::new(Msg::Orders))
                .option(1, Button::new(Msg::Production)),
        )
        .child(
            TextInput::new(customer)
                .label(Msg::Customer)
                .placeholder(Msg::Customer),
        )
        .child(TextInput::new(String::new()).search().label(Msg::Search))
        .child(Checkbox::new(false).label(Msg::Rush))
        .child(
            Select::new(paper)
                .accessibility_label(Msg::Paper)
                .items(Paper::ALL),
        )
        .child(text_of(move |cx| &cx[customer]).id(Ids::Preview))
}

#[ui_test]
fn fields_follow_user_input_and_keep_values_distinct_from_placeholders(app: &mut TestApp) {
    app.mount(desk);
    app.text_input(Msg::Customer)
        .expect_value("")
        .type_text("Ana")
        .expect_focused()
        .expect_value("Ana");
    app.get(Ids::Preview).expect_text("Ana");
    app.searchbox(Msg::Search)
        .type_text("Café")
        .expect_value("Café")
        .press(Key::Escape)
        .expect_value("");
    app.text_input(Msg::Customer).expect_value("Ana");
}

#[ui_test]
fn typed_queries_drive_group_options_checkboxes_and_selects(app: &mut TestApp) {
    app.mount(desk);
    app.radio(Msg::Production)
        .click()
        .expect_state(State::Checked, true);
    app.radio(Msg::Orders).expect_state(State::Checked, false);
    app.checkbox(Msg::Rush)
        .click()
        .expect_state(State::Checked, true);
    app.combobox(Msg::Paper).expect_value("Gloss").click();
    app.control(Role::Option, Paper::Matte).click();
    app.combobox(Msg::Paper).expect_value("Matte");
}

#[ui_test]
#[should_panic(expected = "Role::Radio.named(Msg::Production)")]
fn single_choice_button_suggests_the_typed_radio_query(app: &mut TestApp) {
    app.mount(desk);
    app.button(Msg::Production).click();
}

#[ui_test]
#[should_panic(expected = "Role::Searchbox.labeled(\"Find order\")")]
fn literal_role_miss_suggests_a_literal_query(app: &mut TestApp) {
    app.mount(desk);
    app.get(Role::TextInput.labeled("Find order"))
        .expect_focused();
}

#[ui_test]
#[should_panic(expected = "Role::Checkbox.named(Msg::Rush)")]
fn state_assertions_also_report_the_matching_query(app: &mut TestApp) {
    app.mount(desk);
    app.button(Msg::Rush).expect_state(State::Disabled, false);
}

#[ui_test]
#[should_panic(expected = "Role::TextInput.named(Msg::Customer) value")]
fn mismatched_value_names_the_field(app: &mut TestApp) {
    app.mount(desk);
    app.text_input(Msg::Customer).expect_value("wrong");
}

#[messages]
enum Summary {
    #[text("{0} prints")]
    Prints(u32),
}

struct German;

impl Strings<Summary> for German {
    fn text(&self, message: &Summary) -> String {
        let Summary::Prints(n) = message;
        format!("{n} Abzüge")
    }
}

#[ui_test]
#[locales(de)]
fn visible_messages_match_translated_arguments_and_ignore_hidden_or_literal_text(
    app: &mut TestApp,
) {
    app.mount(|_| {
        env::refine(env::Messages::<Summary>::KEY, German, |cx| {
            let count = cx.input(2u32);
            column()
                .child(text(move |cx| Summary::Prints(cx[count])).id(Ids::Preview))
                .child(label(Summary::Prints(4)).visible_if(false))
                .child(label(Text::data("3 Abzüge")))
                .child(Button::new(Msg::Orders).on_press(move |cx| cx[count] += 1))
        })
    });
    app.get(Ids::Preview).expect_text("2 Abzüge");
    app.expect_message(Summary::Prints(2));
    app.expect_no_message(Summary::Prints(3));
    app.expect_no_message(Summary::Prints(4));
    app.button(Msg::Orders).click();
    app.expect_message(Summary::Prints(3));
    app.expect_no_message(Summary::Prints(2));
}

#[ui_test]
#[should_panic(
    expected = "expected visible message Summary::Prints(3), which is nowhere in the window. Visible: [\"Summary::Prints(2)\"]"
)]
fn missing_message_names_expected_and_visible_arguments(app: &mut TestApp) {
    app.mount(|_| label(Summary::Prints(2)).into());
    app.expect_message(Summary::Prints(3));
}

#[ui_test]
#[should_panic(expected = "unexpected visible message Summary::Prints(2) at")]
fn unexpected_message_identifies_the_visible_value(app: &mut TestApp) {
    app.mount(|_| label(Summary::Prints(2)).into());
    app.expect_no_message(Summary::Prints(2));
}
