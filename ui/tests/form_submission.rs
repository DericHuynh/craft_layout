//! A form as a person uses it: fix what is wrong, click Save once, start
//! the next entry clean.
use craft_ui::intl::Date;
use craft_ui::{events::Key, prelude::*, rx::components::*};

#[messages]
enum Msg {
    #[text("Name")] Name,
    #[text("Amount")] Amount,
    #[text("Payer")] Payer,
    #[text("Due")] Due,
    #[text("Agree")] Agree,
    #[text("This is wrong")] Wrong,
    #[text("Save")] Save,
    #[text("Cancel")] Cancel,
    #[text("Saved {0}")] Saved(u32),
}

/// A form of one field, cleared by its own submit.
macro_rules! form {
    ($name:ident, $value:ident: $ty:ty, $field:expr) => {
        #[component_test]
        #[contracts(Submittable)]
        fn $name<'b>(cx: &mut Ui<'b>) -> impl IntoView<'b> {
            let $value = cx.input(<$ty>::default());
            let saved = cx.input(0u32);
            Form::new()
                .child($field)
                .child(Button::new(Msg::Cancel))
                .child(Button::new(Msg::Save).submit())
                .child(text(move |cx| Msg::Saved(cx[saved])))
                .on_submit(move |cx| { cx[saved] += 1; cx[$value] = Default::default(); })
        }
    };
}

form!(text_in_a_field, v: String, Field::new(Msg::Name, TextInput::new(v)).required()
    .error(move |cx| cx[v].is_empty().then_some(Msg::Wrong)));
form!(search, v: String, TextInput::new(v).search().label(Msg::Name).required());
form!(number_in_a_field, v: Option<f64>, Field::labelled(Msg::Amount).control(NumberInput::new(v)).required()
    .error(move |cx| cx[v].is_none().then_some(Msg::Wrong)));
form!(affixed_number_in_a_field, v: Option<f64>, Field::labelled(Msg::Amount).control(NumberInput::new(v).number_affixes("$", "")).required()
    .error(move |cx| cx[v].is_none().then_some(Msg::Wrong)));
form!(affixed_number_alone, v: Option<f64>, NumberInput::new(v).number_affixes("$", "").label(Msg::Amount).required());
form!(percent_alone, v: Option<f64>, NumberInput::new(v).percentage().label(Msg::Amount).required());
form!(number_alone, v: Option<f64>, NumberInput::new(v).label(Msg::Amount).required());
form!(number_with_its_own_error, v: Option<f64>, NumberInput::new(v).label(Msg::Amount)
    .error(move |cx| cx[v].is_none().then(|| Msg::Wrong.into())));
form!(select, v: Option<&'static str>, Select::new(v).items(["Ana", "Ben"]).accessibility_label(Msg::Payer).required());
form!(combobox, v: Option<&'static str>, Combobox::new(v).items(["Ana", "Ben"]).accessibility_label(Msg::Payer).required());
form!(date, v: Option<Date>, DateField::new(v).label(Msg::Due).required());
form!(checkbox, v: bool, Checkbox::new(v).label(Msg::Agree).required());
form!(select_in_a_group, v: Option<&'static str>, Field::control(Msg::Payer, Select::new(v).items(["Ana", "Ben"]).accessibility_label(Msg::Payer))
    .error(move |cx| cx[v].is_none().then_some(Msg::Wrong)));

/// An error raised or cleared by leaving a field moves nothing under the
/// press that left it, wherever that press ends.
#[ui_test]
fn a_press_that_leaves_a_field_keeps_the_page_still(app: &mut TestApp) {
    app.mount(|cx| {
        let amount = cx.input(None::<f64>);
        let cancelled = cx.input(false);
        Form::new()
            .child(NumberInput::new(amount).label(Msg::Amount).required())
            .child(Button::new(Msg::Cancel).on_press(move |cx| cx[cancelled] = true))
            .child(show(move |cx| cx[cancelled]).then(|_| label(Msg::Saved(0)).into()))
            .into()
    });
    let y = |app: &mut TestApp| app.harness().bounds(Role::Button.named(Msg::Cancel));
    let clean = y(app);
    // Leaving the empty field raises its error.
    app.text_input(Msg::Amount).focus();
    app.harness().pointer_down(clean.center());
    assert_eq!(y(app), clean, "the error waits for the press to end");
    app.harness().pointer_up(clean.center());
    app.expect_message(Msg::Saved(0));
    let wrong = y(app);
    assert!(wrong.y > clean.y, "then it takes its room");
    // And a press that ends elsewhere lets go of the room as well.
    app.text_input(Msg::Amount).click().type_text("5");
    app.harness().pointer_down(clean.center());
    app.harness().pointer_up((1.0, 890.0));
    assert_eq!(y(app), clean);
}

/// What was saved is not wrong once its fields are cleared, and the next
/// empty submit is held back as the first was.
#[ui_test]
fn each_entry_is_validated_afresh(app: &mut TestApp) {
    app.mount(|cx| {
        let name = cx.input(String::new());
        let saved = cx.input(0u32);
        Form::new()
            .child(Field::new(Msg::Name, TextInput::new(name)).required().error(move |cx| cx[name].is_empty().then_some(Msg::Wrong)))
            .child(Button::new(Msg::Save).submit())
            .child(text(move |cx| Msg::Saved(cx[saved])))
            .on_submit(move |cx| { cx[saved] += 1; cx[name].clear(); })
            .into()
    });
    for saved in 1..=2 {
        app.expect_no_message(Msg::Wrong);
        app.expect_submits(Msg::Save, |app| { app.text_input(Msg::Name).type_text("Ana"); });
        app.expect_message(Msg::Saved(saved));
    }
}

/// Saving from the keyboard leaves focus in the field: what it kept saying
/// until it was left is done with all the same.
#[ui_test]
fn enter_saves_and_leaves_no_error_behind(app: &mut TestApp) {
    fn check(app: &mut TestApp, role: Role, build: impl for<'b> Fn(&mut Ui<'b>, Input<'b, u32>) -> View<'b> + 'static, fill: impl Fn(&mut Harness)) {
        app.mount(move |cx| {
            let saved = cx.input(0u32);
            let form = build(cx, saved);
            column().child(form).child(text(move |cx| Msg::Saved(cx[saved]))).into()
        });
        for saved in 1..=2 {
            app.control(role, "Name").focus();
            app.harness().press(Key::Enter);
            assert!(app.harness().accessibility().iter().any(|n| n.invalid), "{role:?}: held back");
            fill(app.harness());
            app.harness().press(Key::Enter);
            app.expect_message(Msg::Saved(saved));
            let wrong: Vec<_> = app.harness().accessibility().into_iter().filter(|n| n.invalid).map(|n| (n.role, n.name)).collect();
            assert!(wrong.is_empty(), "{role:?}: still wrong after save {saved}: {wrong:?}");
            assert_eq!(app.harness().value(role.labeled("Name")), "", "{role:?}: the field shows what it holds");
        }
    }
    check(app, Role::Searchbox, |cx, saved| {
        let v = cx.input(String::new());
        Form::new().child(TextInput::new(v).search().label(Msg::Name).required())
            .on_submit(move |cx| { cx[v].clear(); cx[saved] += 1; }).into()
    }, |h| { h.type_text("x"); });
    check(app, Role::Combobox, |cx, saved| {
        let v = cx.input(None::<&'static str>);
        Form::new().child(Combobox::new(v).items(["Ana", "Ben"]).accessibility_label(Msg::Name).required())
            .on_submit(move |cx| { cx[v] = None; cx[saved] += 1; }).into()
    }, |h| { h.press(Key::Down).press(Key::Enter); });
    check(app, Role::TextInput, |cx, saved| {
        let v = cx.input(None::<f64>);
        Form::new().child(NumberInput::new(v).label(Msg::Name).required())
            .on_submit(move |cx| { cx[v] = None; cx[saved] += 1; }).into()
    }, |h| { h.type_text("5"); });
}

/// A handler that finds a sent value wrong refuses the submit: the field's
/// own error shows and takes focus, as it did before forms started over.
#[ui_test]
fn a_handler_can_refuse_what_was_sent(app: &mut TestApp) {
    app.mount(|cx| {
        let name = cx.input(String::new());
        let taken = cx.input(false);
        let saved = cx.input(0u32);
        Form::new()
            .child(Field::new(Msg::Name, TextInput::new(name)).required().error(move |cx| {
                (cx[name].is_empty() || cx[taken] && cx[name] == "Ana").then_some(Msg::Wrong)
            }))
            .child(Button::new(Msg::Save).submit())
            .child(text(move |cx| Msg::Saved(cx[saved])))
            .on_submit(move |cx| if cx[name] == "Ana" { cx[taken] = true } else { cx[name].clear(); cx[saved] += 1; })
            .into()
    });
    app.text_input(Msg::Name).type_text("Ana");
    app.button(Msg::Save).click();
    app.expect_message(Msg::Wrong);
    app.text_input(Msg::Name).expect_focused();
    app.text_input(Msg::Name).type_text("Ben");
    app.button(Msg::Save).click();
    app.expect_message(Msg::Saved(1));
    app.expect_no_message(Msg::Wrong);
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Group }
impl Names<kind::Id> for Ids {}

/// What the server says about a group of fields shows on the group.
#[ui_test]
fn a_fieldset_shows_what_the_server_says(app: &mut TestApp) {
    app.mount(|cx| {
        let said = cx.input(false);
        let name = cx.input(String::new());
        Form::new()
            .errors(move |cx| if cx[said] { vec![(Ids::Group, Msg::Wrong.into())] } else { vec![] })
            .child(Fieldset::new(Msg::Payer).id(Ids::Group).child(Field::new(Msg::Name, TextInput::new(name))))
            .child(Button::new(Msg::Save).submit())
            .on_submit(move |cx| cx[said] = true)
            .into()
    });
    app.expect_no_message(Msg::Wrong);
    app.button(Msg::Save).click();
    app.expect_message(Msg::Wrong);
}

/// A combobox outside a form takes an exact name as focus leaves it, which
/// clears its error under the press that left it.
#[ui_test]
fn a_combobox_that_commits_on_blur_keeps_the_page_still(app: &mut TestApp) {
    app.mount(|cx| {
        let v = cx.input(None::<&'static str>);
        let saved = cx.input(0u32);
        column()
            .child(Combobox::new(v).items(["Ana", "Ben"]).accessibility_label(Msg::Payer).required())
            .child(Button::new(Msg::Save).on_press(move |cx| cx[saved] += 1))
            .child(text(move |cx| Msg::Saved(cx[saved])))
            .into()
    });
    app.combobox(Msg::Payer).type_text("Ana");
    app.harness().press(Key::Escape);
    app.button(Msg::Save).click();
    app.combobox(Msg::Payer).expect_value("Ana");
    app.expect_message(Msg::Saved(1));
}
