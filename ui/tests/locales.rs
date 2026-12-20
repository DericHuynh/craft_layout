//! Scoped language selection through the same public API an app uses.
use craft_ui::{
    intl::Language,
    language,
    prelude::*,
    strings::{Catalog, right_to_left},
};
use std::{cell::Cell, rc::Rc};

#[messages]
pub enum Actions {
    #[text("Save", Tooltip = "Save the document")]
    Save,
    #[text("Close")]
    Close,
}

#[messages]
pub enum Project {
    #[text("File {0}")]
    File(String),
}

craft_ui::message_root! { pub enum App { Actions(Actions), Project(Project) } }

const ES: &str = "# catalog Actions es version 1
Save = Guardar
Save.tooltip = Guardar el documento
Close = Cerrar

# catalog Project es version 1
File = Archivo {0}
";
const MX: &str = "# catalog Actions es-MX version 1\nClose = Cierra\n";

#[test]
fn all_namespaces_are_validated_with_file_lines() {
    assert_eq!(App::namespaces().len(), 2);
    assert!(App::check_catalog("es", ES).is_empty());
    for (source, expected) in [
        (ES.replace("{0}", "{1}"), "line 7"),
        (ES.replace("Project", "Other"), "unknown catalog Other"),
        (
            ES.replace("Project", "Actions"),
            "duplicate catalog Actions",
        ),
        (
            ES.replace("Save.tooltip", "Save.placeholder"),
            "Save.tooltip",
        ),
        (ES.replace("Save = Guardar", "Save = "), "line 2"),
        (
            ES.replace("Close = Cerrar", "Close = Cerrar\nClose = Cerrar"),
            "line 5",
        ),
    ] {
        let errors = App::check_catalog("es", &source).join("\n");
        assert!(errors.contains(expected), "{expected}: {errors}");
    }
    assert!(right_to_left("az-Arab"));
    assert!(!right_to_left("ar-Latn"));
}

#[test]
fn regional_overrides_and_refinements_follow_the_active_catalog() {
    let registry = Locales::<App>::new("en")
        .include("es", ES)
        .include("es-MX", MX);
    assert_eq!(
        registry.fallback_chain(&language!("es-MX")),
        ["es-MX", "es", "en"]
    );
    assert_eq!(registry.fallback_chain(&language!("ja")), ["en"]);
    let selection = HostCell::new(language!("en"));
    let read = selection.clone();
    let mounts = Rc::new(Cell::new(0));
    let count = mounts.clone();
    let mut app = Harness::rx(700.0, 400.0, move |_| {
        registry.provide(
            move |cx| read.get(cx),
            move |_| {
                count.set(count.get() + 1);
                let override_save =
                    Catalog::<Actions>::load("# catalog Actions en version 1\nSave = Store\n");
                column()
                    .child(label(App::Actions(Actions::Save)))
                    .child(label(Actions::Close))
                    .child(label(Project::File("demo".into())))
                    .child(text(|_| Text::data(craft_ui::intl::region().tag())))
                    .child(env::refine(
                        env::messages::<Actions>(),
                        override_save,
                        |_| {
                            row()
                                .child(label(App::Actions(Actions::Save)))
                                .child(label(Actions::Close))
                        },
                    ))
            },
        )
    });
    for (tag, save, close, name) in [
        ("en", "Save", "Close", "File demo"),
        ("es-MX", "Guardar", "Cierra", "Archivo demo"),
        ("es-AR", "Guardar", "Cerrar", "Archivo demo"),
        ("es-ES", "Guardar", "Cerrar", "Archivo demo"),
        ("fr", "Save", "Close", "File demo"),
    ] {
        selection.set(Language::parse(tag).unwrap());
        let _ = app.frame();
        assert_eq!(
            app.texts(),
            [save, close, name, tag, "Store", close],
            "{tag}"
        );
        assert_eq!(mounts.get(), 1);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Target {
    Field,
    First,
    Second,
    Third,
    Scroller,
    Marker,
}
impl Names<kind::Id> for Target {}

#[test]
fn an_edited_seed_never_reverts_to_automatic_translation() {
    let selection = HostCell::new(language!("en"));
    let read = selection.clone();
    let mut ui = Harness::rx(600.0, 200.0, move |_| {
        Locales::<App>::new("en").include("es", ES).provide(
            move |cx| read.get(cx),
            |cx| {
                let draft = cx.translated_input(Actions::Save);
                craft_ui::rx::components::TextInput::new(draft).id(Target::Field)
            },
        )
    });
    ui.click(Target::Field);
    selection.set(language!("es"));
    let _ = ui.frame();
    assert_eq!(ui.text_input_state().unwrap().text, "Guardar");
    ui.press(craft_ui::events::Key::End).type_text("!");
    let _ = ui.frame();
    ui.press(craft_ui::events::Key::Backspace);
    assert_eq!(ui.text_input_state().unwrap().text, "Guardar");
    selection.set(language!("en"));
    let _ = ui.frame();
    assert_eq!(ui.text_input_state().unwrap().text, "Guardar");
}

#[test]
fn a_direction_switch_retains_scroll_and_changes_keyboard_navigation() {
    use craft_ui::{
        events::Key,
        rx::components::{Button, Toolbar},
    };
    let selection = HostCell::new(language!("en"));
    let read = selection.clone();
    let mut ui = Harness::rx(600.0, 300.0, move |_| {
        Locales::<App>::new("en")
            .include(
                "ar",
                "# catalog Actions ar version 1\nSave = A\nClose = B\n",
            )
            .provide(
                move |cx| read.get(cx),
                |_| {
                    column()
                        .child(
                            Toolbar::new()
                                .child(Button::new(Actions::Save).id(Target::First))
                                .child(Button::new(Actions::Close).id(Target::Second))
                                .child(Button::new(Text::data("C")).id(Target::Third)),
                        )
                        .child(
                            div()
                                .id(Target::Scroller)
                                .scroll_y()
                                .w_full()
                                .h(px(100.0))
                                .child(
                                    div()
                                        .id(Target::Marker)
                                        .h(px(500.0))
                                        .flex_shrink_0()
                                        .w_full(),
                                ),
                        )
                },
            )
    });
    ui.click(Target::First);
    ui.press(Key::Right);
    assert!(ui.is_focused(Target::Second));
    let start = ui.bounds(Target::Marker).y;
    ui.scroll(Target::Scroller, 120.0);
    let scrolled = ui.bounds(Target::Marker).y;
    assert!(scrolled < start);
    selection.set(language!("ar"));
    let _ = ui.frame();
    assert_eq!(ui.bounds(Target::Marker).y, scrolled);
    assert!(ui.bounds(Target::First).x > ui.bounds(Target::Second).x);
    assert!(ui.is_focused(Target::Second));
    ui.press(Key::Right);
    assert!(ui.is_focused(Target::First));
}

#[test]
fn shipped_font_preflight_ignores_direction_controls_and_reports_missing_characters_once() {
    let missing = craft_ui::text::missing_glyphs("Save\u{2068}\u{10ffff}\u{2069}\u{10ffff}", &[]);
    assert_eq!(missing, ['\u{10ffff}']);
}

#[test]
fn a_picker_that_moves_on_selection_closes_on_the_first_click() {
    use craft_ui::{a11y::Role, rx::components::Select};
    let mut ui = Harness::rx(640.0, 320.0, |cx| {
        let tag = cx.input(Some("en"));
        let registry = Locales::<App>::new("en").include(
            "ar",
            "# catalog Actions ar version 1\nSave = A\nClose = B\n",
        );
        registry.provide(
            move |cx| Language::parse(cx[tag].unwrap()).unwrap(),
            move |_| {
                row().w_full().child(
                    Select::labeled(tag, |_, &tag| Text::data(tag))
                        .items(["en", "ar"])
                        .id(Target::Field)
                        .accessibility_label(Text::data("Language"))
                        .w(px(160.0)),
                )
            },
        )
    });
    let x = ui.bounds(Target::Field).x;
    ui.click(Target::Field);
    let option = ui.bounds(Role::Option.labeled("ar"));
    let point = (
        option.x + option.width / 2.0,
        option.y + option.height / 2.0,
    );
    ui.pointer_down(point);
    assert_eq!(
        ui.bounds(Target::Field).x,
        x,
        "the popup must stay under the pointer"
    );
    ui.pointer_up(point);
    assert!(!ui.exists(Role::Option.labeled("ar")));
    assert!(ui.bounds(Target::Field).x > x + 100.0);
    ui.click(Target::Field).click(Role::Option.labeled("en"));
    assert_eq!(ui.bounds(Target::Field).x, x);
}

#[test]
fn review_locations_keep_distinct_keys_and_drop_edited_defaults() {
    use craft_ui::name::Message;
    let mut ui = Harness::rx(600.0, 300.0, |_| {
        Locales::<App>::new("en")
            .include("es", "# catalog Actions es version 1\nSave = Igual\nClose = Igual\n")
            .provide(
                |_| language!("es"),
                |cx| {
                    let (draft, display) = cx.translated_draft(Actions::Save);
                    column()
                        .child(text(move |cx| cx[display].clone()))
                        .child(label(Actions::Close))
                        .child(label(Project::File("private filename".into())))
                        .child(craft_ui::rx::components::TextInput::new(draft).id(Target::Field))
                },
            )
    });
    let keys = |ui: &Harness| {
        ui.message_inks::<App>().into_iter().filter_map(|(m, _)| m.catalog_key()).collect::<Vec<_>>()
    };
    let initial = keys(&ui);
    assert!(initial.contains(&("Actions", "Save")));
    assert!(initial.contains(&("Actions", "Close")));
    assert!(initial.contains(&("Project", "File")));
    ui.click(Target::Field).press(craft_ui::events::Key::End).type_text("!");
    let _ = ui.frame();
    ui.press(craft_ui::events::Key::Backspace);
    assert_eq!(ui.text_input_state().unwrap().text, "Igual");
    assert!(!keys(&ui).contains(&("Actions", "Save")));
    assert!(keys(&ui).contains(&("Actions", "Close")));
}
