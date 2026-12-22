//! The combobox (`rx::components::Combobox`), after the kit's: a field that
//! filters its options as you type, a highlight the arrows move while focus
//! stays in the field, Enter to choose, and a rule for text that names no
//! option when focus leaves.

use craft_ui::a11y::Role;
use craft_ui::prelude::Key;
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::{Button, Combobox, Unmatched}};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Root, Box, State, After, Set, Clear }
impl Names<kind::Id> for Ids {}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Fruit { Apple, Apricot, Banana, Cherry }
impl rx::ItemText for Fruit {
    fn item_text(&self) -> Text { Text::data(format!("{self:?}")) }
}
const ALL: [Fruit; 4] = [Fruit::Apple, Fruit::Apricot, Fruit::Banana, Fruit::Cherry];

/// A combobox over the fruits as `shape` makes it, the value shown below
/// it, a button after it (to move focus away), and buttons that choose
/// Cherry and clear from outside.
fn app(shape: impl for<'b> Fn(Combobox<'b, Fruit>) -> Combobox<'b, Fruit> + 'static) -> Harness {
    Harness::rx(500.0, 400.0, move |_| rx::column().id(Ids::Root).p(px(20.0)).items_start().child(rx::view(move |cx| {
        let fruit = cx.input(None::<Fruit>);
        // The buttons beside the field, where its list does not cover them.
        div().items_start().gap_2()
            .child(rx::row().gap_2().items_start()
                .child(shape(Combobox::new(fruit).id(Ids::Box).items(ALL).accessibility_label(Text::untranslated("Fruit")).w(px(220.0))))
                .child(Button::new(Text::untranslated("After")).id(Ids::After))
                .child(Button::new(Text::untranslated("Set")).id(Ids::Set).on_click(move |cx| cx[fruit] = Some(Fruit::Cherry)))
                .child(Button::new(Text::untranslated("Clear")).id(Ids::Clear).on_click(move |cx| cx[fruit] = None)))
            .child(div().id(Ids::State).child(rx::text(move |cx| Text::data(format!("{:?}", cx[fruit])))))
    })).into())
}

fn options(app: &Harness) -> Vec<String> { app.accessibility().into_iter().filter(|n| n.role == Role::Option).map(|n| n.name).collect() }
fn highlighted(app: &Harness) -> Option<String> { app.accessibility().into_iter().find(|n| n.role == Role::Option && n.selected == Some(true)).map(|n| n.name) }
fn is_open(app: &Harness) -> bool { app.accessibility().iter().any(|n| n.role == Role::Listbox) }
fn field_text(app: &Harness) -> String { app.accessibility().into_iter().find(|n| n.role == Role::Combobox).and_then(|n| n.value_text).unwrap_or_default() }

#[test]
fn typing_filters_highlights_the_first_match_and_enter_chooses_it() {
    let mut app = app(|c| c);
    app.click(Ids::Box);
    app.type_text("ap");
    assert!(is_open(&app), "typing opens the list");
    assert_eq!(options(&app), ["Apple", "Apricot"], "only the matches, ignoring case");
    assert_eq!(highlighted(&app).as_deref(), Some("Apple"), "the first match is highlighted");
    app.press(Key::Down);
    assert_eq!(highlighted(&app).as_deref(), Some("Apricot"));
    app.press(Key::Down);
    assert_eq!(highlighted(&app).as_deref(), Some("Apple"), "the highlight wraps");
    app.press(Key::Up);
    app.press(Key::Enter);
    assert_eq!(app.text(Ids::State), "Some(Apricot)");
    assert_eq!(field_text(&app), "Apricot", "the field shows the choice's name");
    assert!(!is_open(&app), "choosing closes the list");
    assert!(app.is_focused(Ids::Box) || app.accessibility().iter().any(|n| n.focused && n.role == Role::Combobox), "focus stays in the field");
}

#[test]
fn typing_clears_the_choice_and_the_whole_list_shows_until_then() {
    let mut app = app(|c| c);
    app.click(Ids::Set);
    assert_eq!(field_text(&app), "Cherry", "a choice from outside shows");
    app.click(Ids::Box);
    app.press(Key::Down);
    assert!(is_open(&app), "Down opens the list");
    assert_eq!(options(&app).len(), 4, "with the choice's name in the field, every option shows");
    app.press(Key::End);
    app.press(Key::Backspace);
    assert_eq!(app.text(Ids::State), "None", "typing clears the choice");
    assert_eq!(options(&app), ["Cherry"], "and the text filters");
    app.click(Ids::Clear);
    app.click(Ids::Set);
    assert_eq!(field_text(&app), "Cherry");
}

#[test]
fn escape_closes_the_list_and_leaves_the_text() {
    let mut app = app(|c| c);
    app.click(Ids::Box);
    app.type_text("b");
    assert!(is_open(&app));
    app.press(Key::Escape);
    assert!(!is_open(&app), "Escape closes");
    assert_eq!(field_text(&app), "b", "the text stays");
    assert_eq!(app.text(Ids::State), "None");
}

#[test]
fn leaving_with_unmatched_text_puts_back_what_was_chosen() {
    let mut app = app(|c| c);
    app.click(Ids::Box);
    app.type_text("zzz");
    assert_eq!(options(&app), Vec::<String>::new());
    assert!(!is_open(&app), "with nothing to show, the list closes");
    app.click(Ids::After);
    assert_eq!(field_text(&app), "", "typing cleared the choice, so the field empties");
    assert!(!is_open(&app));
}

#[test]
fn leaving_with_an_exact_name_chooses_it_whatever_the_case() {
    let mut app = app(|c| c);
    app.click(Ids::Box);
    app.type_text("banana");
    app.click(Ids::After);
    assert_eq!(app.text(Ids::State), "Some(Banana)");
    assert_eq!(field_text(&app), "Banana");
}

#[test]
fn keep_leaves_unmatched_text() {
    let mut app = app(|c| c.keep_unmatched_text());
    app.click(Ids::Box);
    app.type_text("Kiwi");
    app.click(Ids::After);
    assert_eq!(field_text(&app), "Kiwi");
    assert_eq!(app.text(Ids::State), "None");
}

#[test]
fn create_hands_unmatched_text_to_the_app() {
    let mut app = Harness::rx(500.0, 400.0, |_| rx::column().p(px(20.0)).items_start().child(rx::view(|cx| {
        let items = cx.input(vec![String::from("Red"), String::from("Green")]);
        let chosen = cx.input(None::<String>);
        rx::row().gap_2().items_start()
            .child(Combobox::labeled(chosen, |_, s: &String| Text::data(s.clone())).id(Ids::Box).items_with(move |cx| cx[items].clone()).accessibility_label(Text::untranslated("Colour"))
                .on_create(move |cx, name| { cx[items].push(name.clone()); cx[chosen] = Some(name); }))
            .child(div().id(Ids::State).child(rx::text(move |cx| Text::data(format!("{:?} of {}", cx[chosen], cx[items].len())))))
            .child(Button::new(Text::untranslated("After")).id(Ids::After))
    })).into());
    app.click(Ids::Box);
    app.type_text("Blue");
    app.click(Ids::After);
    assert_eq!(app.text(Ids::State), "Some(\"Blue\") of 3", "the app added the option and chose it");
    assert_eq!(field_text(&app), "Blue");
}

#[test]
fn a_filter_of_its_own_matches_what_the_row_does_not_show() {
    // Fruits by the first letter of their colour: r(ed), y(ellow), o(range).
    let mut app = app(|c| c.filter(|query, fruit, _| {
        let colour = match fruit { Fruit::Apple | Fruit::Cherry => "red", Fruit::Banana => "yellow", Fruit::Apricot => "orange" };
        colour.starts_with(query)
    }));
    app.click(Ids::Box);
    app.type_text("r");
    assert_eq!(options(&app), ["Apple", "Cherry"]);
}

#[test]
fn disabled_options_show_but_the_highlight_passes_them() {
    let mut app = app(|c| c.disabled_items(|f| *f == Fruit::Apricot));
    app.click(Ids::Box);
    app.type_text("a");
    assert_eq!(options(&app), ["Apple", "Apricot", "Banana"]);
    app.press(Key::Down);
    assert_eq!(highlighted(&app).as_deref(), Some("Banana"), "skips Apricot");
}

#[test]
fn a_click_on_an_option_chooses_it_and_the_button_toggles_the_list() {
    let mut app = app(|c| c);
    app.click(Target::Named("Show options"));
    assert!(is_open(&app), "the button opens the list");
    assert_eq!(options(&app).len(), 4);
    app.click(Target::Named("Banana"));
    assert_eq!(app.text(Ids::State), "Some(Banana)");
    assert!(!is_open(&app));
    app.click(Target::Named("Show options"));
    app.click(Target::Named("Show options"));
    assert!(!is_open(&app), "a second press closes it");
}

#[test]
fn it_reads_as_a_combobox_named_for_its_purpose() {
    let mut app = app(|c| c);
    let node = app.accessibility().into_iter().find(|n| n.role == Role::Combobox).expect("a combobox");
    assert_eq!(node.name, "Fruit");
    assert_eq!(node.expanded, Some(false));
    app.click(Ids::Box);
    app.type_text("c");
    assert!(app.accessibility().iter().any(|n| n.role == Role::Combobox && n.expanded == Some(true)));
    assert!(app.audit().is_empty(), "no accessibility findings: {:?}", app.audit());
}

#[test]
fn a_disabled_combobox_takes_no_input() {
    let mut app = app(|c| c.disabled(|_| true));
    app.click(Ids::Box);
    app.type_text("a");
    app.press(Key::Down);
    assert!(!is_open(&app));
    assert_eq!(field_text(&app), "");
    let _ = Unmatched::default();
}

#[test]
fn typing_after_escape_highlights_the_match_even_when_results_are_unchanged() {
    let mut app = app(|c| c);
    app.click(Ids::Box);
    app.type_text("b");
    assert_eq!(highlighted(&app).as_deref(), Some("Banana"));
    app.press(Key::Escape);
    app.type_text("a");
    assert_eq!(options(&app), ["Banana"]);
    assert_eq!(highlighted(&app).as_deref(), Some("Banana"));
    app.press(Key::Enter);
    assert_eq!(app.text(Ids::State), "Some(Banana)");
}
