//! The form components' options after the kit's (gpuikit's): a field's
//! error, required mark, label beside, and any control; a fieldset's
//! description, error and disabling; a text field's read-only state,
//! prefix and suffix, and growing height; a slider's value; radios that
//! can't be chosen; a collapsible's own trigger.

use craft_ui::a11y::{A11yNode, Role};
use craft_ui::events::Key;
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Field, Caption, Other, Prefix, Body }
impl Names<kind::Id> for Ids {}

fn nodes(app: &Harness, role: Role) -> Vec<A11yNode> { app.accessibility().into_iter().filter(|n| n.role == role).collect() }
fn field(app: &Harness) -> A11yNode { nodes(app, Role::TextInput).remove(0) }

#[test]
fn a_field_says_what_is_wrong_and_marks_its_control() {
    let mut app = Harness::rx(400.0, 300.0, |_| rx::column().child(rx::view(|cx| {
        let name = cx.input(String::new());
        Field::new(Text::untranslated("Name"), TextInput::new(name).id(Ids::Field))
            .required()
            .error(move |cx| cx[name].is_empty().then(|| Text::untranslated("Say what to call you")))
    })).into());
    let n = field(&app);
    assert_eq!(n.name, "Name", "named by its label, once");
    assert!(n.required && n.invalid, "read as required and invalid");
    assert!(app.exists("Say what to call you"), "the error shows");
    assert!(app.accessibility().iter().any(|n| n.live && n.name.contains("Say what")), "and is announced: {:#?}", app.accessibility().iter().map(|n| (n.role, n.name.clone(), n.live)).collect::<Vec<_>>());
    assert_eq!(app.accessibility().iter().filter(|n| n.name == "Name").count(), 1, "the caption is not read again");
    app.click(Ids::Field).type_text("Ada");
    assert!(!field(&app).invalid && !app.exists("Say what to call you"), "fixed, the error goes");
}

#[test]
fn a_field_label_beside_its_control() {
    let app = Harness::rx(500.0, 200.0, |_| rx::column().child(rx::view(|cx| {
        let name = cx.input(String::new());
        Field::new(Text::untranslated("Name"), TextInput::new(name).id(Ids::Field)).beside()
    })).into());
    let (label, input) = (app.bounds("Name"), app.bounds(Ids::Field));
    assert!(label.x + label.width <= input.x, "the label is left of the field: {label:?} {input:?}");
    assert!((label.y - input.y).abs() < 12.0, "on its line");
}

#[test]
fn a_field_holds_any_control_and_its_label_focuses_it() {
    let mut app = Harness::rx(400.0, 300.0, |_| rx::column().child(rx::view(|cx| {
        let volume = cx.input(30.0f32);
        Field::control(Text::untranslated("Volume"), Slider::new(volume).accessibility_label(Text::untranslated("Volume level"))).required()
    })).into());
    let group = nodes(&app, Role::Group).into_iter().find(|n| n.name == "Volume").expect("grouped under its label");
    assert!(group.required);
    app.click("Volume");
    assert!(nodes(&app, Role::Slider)[0].focused, "a press on the label focuses the slider");
}

#[test]
fn a_fieldset_groups_describes_and_disables() {
    let app = Harness::rx(400.0, 400.0, |_| rx::column().child(rx::view(|cx| {
        let (a, b) = (cx.input(false), cx.input(false));
        Fieldset::new(Text::untranslated("Notifications"))
            .description(Text::untranslated("Where we reach you"))
            .error(move |cx| (!cx[a] && !cx[b]).then(|| Text::untranslated("Choose at least one")))
            .disabled(|_| true)
            .child(Checkbox::new(a).label(Text::untranslated("Email")))
            .child(Checkbox::new(b).label(Text::untranslated("Text message")))
    })).into());
    let group = nodes(&app, Role::Group).into_iter().find(|n| n.name == "Notifications").expect("named by its legend");
    assert_eq!(group.description, "Where we reach you");
    assert!(group.invalid && app.exists("Choose at least one"));
    assert!(nodes(&app, Role::Checkbox).iter().all(|n| n.disabled), "everything in it is disabled");
    assert_eq!(app.accessibility().iter().filter(|n| n.name == "Notifications").count(), 1, "the legend is read once");
}

#[test]
fn a_read_only_field_can_be_selected_not_changed() {
    let mut app = Harness::rx(400.0, 200.0, |_| rx::column().child(rx::view(|cx| {
        let key = cx.input(String::from("sk-123"));
        TextInput::new(key).label(Text::untranslated("Key")).read_only().id(Ids::Field)
    })).into());
    assert!(field(&app).read_only, "read as read-only");
    app.click(Ids::Field).type_text("x").press(Key::Backspace);
    assert!(app.exists("sk-123"), "typing changes nothing");
}

#[test]
fn a_field_has_a_prefix_and_a_suffix_in_its_frame() {
    let mut app = Harness::rx(400.0, 200.0, |_| rx::column().child(rx::view(|cx| {
        let price = cx.input(String::new());
        TextInput::new(price).label(Text::untranslated("Price")).id(Ids::Field)
            .prefix(rx::div().id(Ids::Prefix).child(Text::untranslated("$")))
            .suffix(Text::untranslated("USD"))
    })).into());
    let (prefix, input, suffix) = (app.bounds(Ids::Prefix), app.bounds(Ids::Field), app.bounds("USD"));
    assert!(prefix.x + prefix.width <= input.x && input.x + input.width <= suffix.x, "in order: {prefix:?} {input:?} {suffix:?}");
    app.click(Ids::Field).type_text("12");
    assert_eq!(field(&app).name, "Price");
    assert!(app.exists("12"), "what is typed goes in the field, not beside it");
}

#[test]
fn a_growing_field_follows_its_lines_up_to_a_limit() {
    let mut app = Harness::rx(300.0, 600.0, |_| rx::column().child(rx::view(|cx| {
        let note = cx.input(String::new());
        TextInput::new(note).label(Text::untranslated("Note")).multiline(1).grows_to(3).id(Ids::Field)
    })).into());
    let one = app.bounds(Ids::Field).height;
    app.click(Ids::Field).press(Key::Enter);
    let two = app.bounds(Ids::Field).height;
    for _ in 0..5 { app.press(Key::Enter); }
    let most = app.bounds(Ids::Field).height;
    assert!(two > one, "a second line makes it taller: {one} {two}");
    assert!(most > two && most <= one + 2.0 * 20.0 + 0.5, "but not past three lines: {most}");
}

#[test]
fn a_slider_shows_its_value() {
    let mut app = Harness::rx(400.0, 200.0, |_| rx::column().child(rx::view(|cx| {
        let v = cx.input(0.5f32);
        Slider::new(v).range(0.0, 1.0).step(0.25).show_value().accessibility_label(Text::untranslated("Mix"))
    })).into());
    assert!(app.exists("0.50"), "as many decimals as its step");
    app.click("@Mix").press(Key::Right);
    assert!(app.exists("0.75"));
    assert_eq!(app.accessibility().iter().filter(|n| n.name.contains("0.75")).count(), 0, "read through the slider, not twice");
}

#[test]
fn radios_that_cannot_be_chosen_are_passed_over() {
    let mut app = Harness::rx(400.0, 300.0, |_| rx::column().child(rx::view(|cx| {
        let plan = cx.input(Some(1u8));
        RadioGroup::new(plan).option(1, Text::untranslated("Free")).option(2, Text::untranslated("Team")).option(3, Text::untranslated("Pro"))
            .disabled_options(|v| *v == 2)
            .id(Ids::Other)
    })).into());
    let radios = nodes(&app, Role::Radio);
    assert!(radios[1].disabled && !radios[0].disabled);
    app.click("Team");
    assert_eq!(nodes(&app, Role::Radio)[0].checked, Some(true), "a press on it does nothing");
    app.click("Free").press(Key::Down);
    let radios = nodes(&app, Role::Radio);
    assert_eq!(radios[2].checked, Some(true), "Down skips it");
    assert!(radios[2].focused);
}

#[test]
fn a_collapsible_has_a_trigger_of_its_own() {
    let mut app = Harness::rx(400.0, 300.0, |_| rx::column().child(rx::view(|cx| {
        let open = cx.input(false);
        Collapsible::new(open).trigger_label(Text::untranslated("Details"))
            .content(|_| rx::div().id(Ids::Body).child(Text::untranslated("More")).into())
    })).into());
    let button = |app: &Harness| nodes(app, Role::Button).into_iter().find(|n| n.name == "Details").expect("a button named by its label");
    assert_eq!(button(&app).expanded, Some(false));
    assert!(!app.exists(Ids::Body));
    let closed = format!("{:?}", app.paint().ops);
    app.click("@Details");
    assert_eq!(button(&app).expanded, Some(true));
    assert!(app.exists(Ids::Body));
    assert!(closed.contains(craft_ui::components::IconName::ChevronRight.path()), "a chevron that turns");
    app.press(Key::Enter);
    assert!(!app.exists(Ids::Body), "Enter closes it");
    let _ = Ids::Caption;
}

#[test]
fn a_collapsible_trigger_without_its_chevron() {
    let app = Harness::rx(400.0, 300.0, |_| rx::column().child(rx::view(|cx| {
        let open = cx.input(false);
        Collapsible::new(open).trigger_label(Text::untranslated("Details")).show_indicator(false)
            .content(|_| rx::div().into())
    })).into());
    assert!(!format!("{:?}", app.paint().ops).contains(craft_ui::components::IconName::ChevronRight.path()));
}

/// A native form with a required name, a required box and a submit
/// button; `sent` counts what ran.
fn native_form(behavior: craft_ui::env::ValidationBehavior) -> Harness {
    Harness::rx(400.0, 400.0, move |_| rx::column().child(rx::view(move |cx| {
        let (name, agreed, sent) = (cx.input(String::new()), cx.input(false), cx.input(0u32));
        rx::column()
            .child(Form::new().validation(behavior).on_submit(move |cx| cx[sent] += 1)
                .child(Field::new(Text::untranslated("Name"), TextInput::new(name).id(Ids::Field)).required()
                    .error(move |cx| cx[name].is_empty().then(|| Text::untranslated("Say what to call you"))))
                .child(Checkbox::new(agreed).label(Text::untranslated("I agree")).required().id(Ids::Other))
                .child(Button::new(Text::untranslated("Save")).submit()))
            .child(rx::div().id(Ids::Caption).child(rx::text(move |cx| Text::data(alloc_count(cx[sent])))))
    })).into())
}

fn alloc_count(n: u32) -> String { format!("sent {n}") }

#[test]
fn a_form_holds_its_submit_back_and_focuses_what_is_wrong() {
    let mut app = native_form(craft_ui::env::ValidationBehavior::Native);
    assert!(!app.exists("Say what to call you") && !field(&app).invalid, "nothing shows before a submit");
    app.click("Save");
    assert!(app.exists("Say what to call you") && field(&app).invalid, "a submit shows what is wrong");
    assert!(app.is_focused(Ids::Field), "and focuses the first wrong field");
    assert!(app.exists("sent 0"), "and does not run");
    app.type_text("Ada");
    assert!(!app.exists("Say what to call you"), "then it follows the value");
    app.press(Key::Enter);
    assert!(app.is_focused(Ids::Other) && nodes(&app, Role::Checkbox)[0].invalid, "a required box left unchecked holds it back");
    app.press(Key::Space).click("Save");
    assert!(app.exists("sent 1"), "with nothing wrong it runs");
}

#[test]
fn a_form_in_aria_mode_shows_errors_at_once_and_submits() {
    let mut app = native_form(craft_ui::env::ValidationBehavior::Aria);
    assert!(app.exists("Say what to call you") && field(&app).invalid, "what is wrong shows at once");
    assert_eq!(field(&app).description, "Say what to call you", "and is read after the name");
    app.click("Save");
    assert!(app.exists("sent 1"), "nothing holds the submit back");
}

#[test]
fn a_form_shows_what_the_server_said_on_its_field() {
    let mut app = Harness::rx(400.0, 300.0, |_| rx::column().child(rx::view(|cx| {
        let name = cx.input(String::from("admin"));
        Form::new().errors(move |cx| if cx[name] == "admin" { vec![(Ids::Caption, Text::untranslated("That name is taken"))] } else { vec![] })
            .child(Field::new(Text::untranslated("Name"), TextInput::new(name).id(Ids::Field)).id(Ids::Caption))
    })).into());
    assert!(app.exists("That name is taken") && field(&app).invalid, "shown at once, before a submit");
    app.click(Ids::Field).press(Key::Backspace);
    assert!(!app.exists("That name is taken"), "gone once the value changes");
}

