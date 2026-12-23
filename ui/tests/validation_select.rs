use craft_ui::a11y::A11yNode;
use craft_ui::events::{Key, Modifiers, MouseButton};
use craft_ui::input::{Host, Input};
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::*};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Language, Submit, Count }
impl Names<kind::Id> for Ids {}

const ERROR: &str = "Choose one of these options.";

fn form(required: bool, initially_valid: bool) -> Harness {
    Harness::rx(500.0, 300.0, move |cx| {
        let choice = cx.input(initially_valid.then_some("Rust"));
        let select = Select::labeled(choice, |_, language| Text::untranslated(*language))
            .items(["Rust", "Go"])
            .accessibility_label(Text::untranslated("Language"))
            .id(Ids::Language)
            .w(px(220.0));
        let select = if required { select.required() } else { select };
        let submissions = cx.input(0usize);
        rx::column().gap_2().child(Form::new().child(select)
            .child(Button::new(Text::untranslated("Submit")).id(Ids::Submit).submit())
            .on_submit(move |cx| cx[submissions] += 1))
            .child(rx::div().id(Ids::Count).child(rx::text(move |cx| Text::data(cx[submissions].to_string()))))
            .into()
    })
}

fn field(app: &Harness) -> A11yNode {
    app.accessibility().into_iter().find(|node| node.role == Role::Combobox && node.name == "Language").unwrap()
}

fn gap(app: &Harness) -> f32 {
    let select = app.bounds(Ids::Language);
    app.bounds(Ids::Submit).y - select.y - select.height
}

fn assert_no_error(app: &Harness) {
    let select = field(app);
    assert!(select.required && !select.invalid && select.described_by.is_none());
    assert!(!app.accessibility().iter().any(|node| node.name == ERROR));
    assert!(!app.texts().iter().any(|text| text == ERROR));
}

#[test]
fn a_required_select_without_a_reported_error_has_no_extra_height() {
    let baseline = form(false, true);
    for initially_valid in [false, true] {
        let app = form(true, initially_valid);
        assert_no_error(&app);
        assert_eq!(gap(&app), gap(&baseline));
    }
}

#[test]
fn a_committed_select_choice_clears_the_native_error_and_allows_the_next_click() {
    for pointer in [false, true] {
        let mut app = form(true, false);
        let baseline = gap(&app);
        app.click(Ids::Submit);
        let invalid = field(&app);
        assert!(invalid.invalid && invalid.focused);
        let description = invalid.described_by.expect("the error is linked to the select");
        assert!(app.accessibility().iter().any(|node| node.id == description && node.name == ERROR));
        assert!(gap(&app) > baseline);
        assert_eq!(app.text(Ids::Count), "0");

        if pointer {
            app.click(Ids::Language);
            assert_eq!(field(&app).described_by, Some(description));
            let option_bounds = |app: &Harness| app.accessibility().into_iter()
                .find(|node| node.role == Role::Option && node.name == "Rust").unwrap().bounds;
            let option_before = option_bounds(&app);
            let (x, y) = (option_before.x + option_before.width / 2.0, option_before.y + option_before.height / 2.0);
            app.send(Input::PointerDown { x, y, button: MouseButton::Left, modifiers: Modifiers::default() }).unwrap();
            assert_no_error(&app);
            assert_eq!(gap(&app), baseline);
            assert_eq!(option_bounds(&app), option_before);
            app.send(Input::PointerUp { x, y, button: MouseButton::Left, modifiers: Modifiers::default() }).unwrap();
        } else {
            app.press(Key::Down).press(Key::Enter);
        }

        assert_no_error(&app);
        assert_eq!(field(&app).expanded, Some(false));
        assert_eq!(app.text(Ids::Language), "Rust");
        assert_eq!(gap(&app), baseline);
        assert_eq!(app.text(Ids::Count), "0");
        app.click(Ids::Submit);
        assert_eq!(app.text(Ids::Count), "1");
    }
}

#[test]
fn disabled_select_cannot_be_cleared() {
    let mut app = Harness::rx(500.0, 300.0, |cx| {
        let choice = cx.input(Some("Rust"));
        Select::labeled(choice, |_, language| Text::untranslated(*language))
            .items(["Rust", "Go"])
            .accessibility_label(Text::untranslated("Language"))
            .disabled(|_| true).clearable().w(px(220.0)).into()
    });
    app.click(Target::Named("Clear"));
    assert_eq!(field(&app).value_text.as_deref(), Some("Rust"));
    assert_eq!(field(&app).expanded, Some(false));
}

#[test]
fn select_all_in_a_multi_select_skips_disabled_options() {
    let mut app = Harness::rx(500.0, 300.0, |cx| {
        let choices = cx.input(Vec::<&'static str>::new());
        Select::new(choices).items(["Rust", "Go", "Ruby"])
            .accessibility_label(Text::untranslated("Language"))
            .disabled_items(|item| *item == "Go").id(Ids::Language).w(px(220.0)).into()
    });
    app.click(Ids::Language);
    app.press_with(Key::Char('a'), Modifiers { control: true, ..Modifiers::default() });
    let selected: Vec<_> = app.accessibility().into_iter()
        .filter(|node| node.role == Role::Option && node.selected == Some(true))
        .map(|node| node.name).collect();
    assert_eq!(selected, ["Rust", "Ruby"]);
    assert!(!field(&app).value_text.unwrap().contains("Go"));
}

/// Each tag of a multi-select says the option it stands for, whichever
/// came or left before it.
#[test]
fn a_multi_selects_tags_follow_what_is_chosen() {
    let mut app = Harness::rx(500.0, 300.0, |cx| {
        let choices = cx.input(vec!["Rust", "Go", "Ruby"]);
        column()
            .child(Button::new(Text::untranslated("Drop the first")).on_click(move |cx| { cx[choices].remove(0); }))
            .child(Select::new(choices).items(["Rust", "Go", "Ruby"])
                .accessibility_label(Text::untranslated("Language")).id(Ids::Language).w(px(220.0)))
            .into()
    });
    assert_eq!(app.text(Ids::Language), "Rust Go Ruby");
    app.click("Drop the first");
    assert_eq!(app.text(Ids::Language), "Go Ruby");
}
